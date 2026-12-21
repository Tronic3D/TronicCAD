//! KiCad boards (`.kicad_pcb`) to TronicCAD boards.
//!
//! Parts come with the footprints stored in the board file, so no library is
//! needed. Tracks, vias, copper areas and the outline are taken over; what
//! TronicCAD cannot hold is counted in the notes. KiCad's net names are
//! replaced by those of the imported schematic, matched through the pads.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

use tronic_pcb::geom::{clean_polygon, polygon_is_invalid};
use tronic_pcb::{
    Board, DesignRules, FootprintDef, FootprintInstance, Track, Via, Zone, ALLOWED_LAYER_COUNTS,
};
use tronic_schematic::{Point, Provenance};

use crate::footprints::{arc, convert, nm, on_layer, point, strokes, Frame};
use crate::schematic::Notes;
use crate::sexpr::Sexpr;
use crate::KicadError;

/// Ends of outline pieces closer than this are taken as one point.
const JOIN: i64 = 2_000;

#[derive(Debug)]
pub struct BoardImport {
    pub board: Board,
    pub notes: Notes,
}

/// KiCad's copper layers in order from the top, and where they go.
struct Layers {
    target: HashMap<String, u8>,
    all: Vec<u8>,
}

impl Layers {
    fn read(tree: &Sexpr, notes: &mut Notes) -> (Self, u8) {
        let mut inner: Vec<(u32, String)> = Vec::new();
        let mut front = false;
        let mut back = false;
        if let Some(list) = tree.child("layers") {
            for layer in list.args() {
                match layer.arg(0) {
                    Some("F.Cu") => front = true,
                    Some("B.Cu") => back = true,
                    Some(name) => {
                        if let Some(n) = name
                            .strip_prefix("In")
                            .and_then(|rest| rest.strip_suffix(".Cu"))
                            .and_then(|n| n.parse().ok())
                        {
                            inner.push((n, name.to_owned()));
                        }
                    }
                    None => {}
                }
            }
        }
        inner.sort();
        let found = usize::from(front) + usize::from(back) + inner.len();
        let max = ALLOWED_LAYER_COUNTS[ALLOWED_LAYER_COUNTS.len() - 1];
        let count = ALLOWED_LAYER_COUNTS
            .iter()
            .copied()
            .find(|&allowed| usize::from(allowed) >= found)
            .unwrap_or(max);
        if usize::from(count) != found.max(1) {
            notes.add("boardLayerCount");
        }
        let mut target = HashMap::new();
        target.insert("F.Cu".to_owned(), 0);
        target.insert("B.Cu".to_owned(), count.saturating_sub(1));
        for (index, (_, name)) in inner.iter().enumerate() {
            // Inner layers beyond TronicCAD's count have no place.
            if index + 2 < usize::from(count) {
                target.insert(name.clone(), index as u8 + 1);
            }
        }
        let all = (0..count).collect();
        (Self { target, all }, count)
    }

    fn get(&self, name: &str) -> Option<u8> {
        self.target.get(name).copied()
    }

    /// The copper layers an item names, `*.Cu` and `F&B.Cu` included.
    fn of(&self, item: &Sexpr) -> Vec<Option<u8>> {
        let names: Vec<&str> = match item.child("layers") {
            Some(list) => list.args().iter().filter_map(Sexpr::atom).collect(),
            None => item
                .child("layer")
                .and_then(|layer| layer.arg(0))
                .into_iter()
                .collect(),
        };
        let mut out = Vec::new();
        for name in names {
            match name {
                "*.Cu" => out.extend(self.all.iter().map(|&l| Some(l))),
                "F&B.Cu" => out.extend([Some(0), self.all.last().copied()]),
                other if other.ends_with(".Cu") => out.push(self.get(other)),
                _ => {}
            }
        }
        out.dedup();
        out
    }
}

/// Net numbers of older files, which name their nets once at the top.
struct Nets(HashMap<String, String>);

impl Nets {
    fn of(&self, item: &Sexpr) -> Option<String> {
        let net = item.child("net")?;
        let name = match (net.arg(0), net.arg(1)) {
            (_, Some(name)) => name,
            (Some(number), None) => self.0.get(number).map_or(number, String::as_str),
            _ => return None,
        };
        (!name.is_empty()).then(|| name.to_owned())
    }
}

fn property<'a>(item: &'a Sexpr, name: &str) -> Option<&'a str> {
    item.children("property")
        .find(|property| property.arg(0) == Some(name))
        .and_then(|property| property.arg(1))
        .or_else(|| {
            item.children("fp_text")
                .find(|text| text.arg(0) == Some(&name.to_lowercase()))
                .and_then(|text| text.arg(1))
        })
}

/// The same footprint without what only describes where it came from.
fn same_shape(a: &FootprintDef, b: &FootprintDef) -> bool {
    a.pads == b.pads && a.silk == b.silk && a.courtyard == b.courtyard && a.body == b.body
}

/// Strokes in one order and direction, since KiCad's order varies between
/// copies of the same footprint.
fn sorted(mut silk: Vec<[Point; 2]>) -> Vec<[Point; 2]> {
    let key = |p: &Point| (p.x, p.y);
    for stroke in &mut silk {
        if key(&stroke[1]) < key(&stroke[0]) {
            stroke.swap(0, 1);
        }
    }
    silk.sort_by_key(|[a, b]| (key(a), key(b)));
    silk.dedup();
    silk
}

struct Builder<'a> {
    board: Board,
    notes: Notes,
    layers: Layers,
    nets: Nets,
    edges: Vec<[Point; 2]>,
    file: &'a str,
}

impl Builder<'_> {
    fn id(&mut self) -> tronic_schematic::ElementId {
        let id = self.board.next_id;
        self.board.next_id += 1;
        id
    }

    fn footprint(&mut self, item: &Sexpr) {
        let full = item.arg(0).unwrap_or("");
        let (library, name) = full.split_once(':').unwrap_or(("board", full));
        let Some(at) = item.child("at") else {
            self.notes.add("boardFootprintUnreadable");
            return;
        };
        let bottom = on_layer(item, "B.Cu");
        let frame = Frame::placed(
            Point::new(
                nm(at.number(0).unwrap_or(0.0)),
                nm(at.number(1).unwrap_or(0.0)),
            ),
            at.number(2).unwrap_or(0.0),
            bottom,
        );
        // The board outline may continue inside a part, such as a connector.
        for piece in item.args().iter().filter(|i| on_layer(i, "Edge.Cuts")) {
            self.edges.extend(
                strokes(piece)
                    .into_iter()
                    .map(|[a, b]| [frame.board(a), frame.board(b)]),
            );
        }
        let mut changes = Vec::new();
        let shapes = match convert(item, &frame, &mut changes) {
            Ok(shapes) => shapes,
            Err("no pads") => {
                self.notes.add("boardNoPads");
                return;
            }
            Err(_) => {
                self.notes.add("boardFootprintUnreadable");
                return;
            }
        };
        if !frame.right_angle() {
            self.notes.add("boardPartAngle");
        }
        let base = format!("kicad:{library}:{name}");
        let definition = FootprintDef {
            openings: shapes.openings,
            id: base.clone(),
            name: format!("{library}:{name}"),
            pads: shapes.pads,
            silk: sorted(shapes.silk),
            courtyard: shapes.courtyard,
            provenance: Provenance {
                source: format!("KiCad board {}", self.file),
                author: String::new(),
                license: "From the imported project".to_owned(),
                reviewed: false,
                changes,
            },
            body: Vec::new(),
            model: None,
            graphics: Vec::new(),
        };
        // Parts of one footprint may differ, edited on the board or turned
        // by an odd angle: each shape gets an id of its own.
        let mut id = base.clone();
        let mut n = 1;
        loop {
            match self.board.footprint_defs.get(&id) {
                Some(existing) if same_shape(existing, &definition) => break,
                Some(_) => {
                    n += 1;
                    id = format!("{base}#{n}");
                }
                None => {
                    if n > 1 {
                        self.notes.add("boardFootprintVariant");
                    }
                    self.board.footprint_defs.insert(
                        id.clone(),
                        Arc::new(FootprintDef {
                            openings: Vec::new(),
                            id: id.clone(),
                            ..definition
                        }),
                    );
                    break;
                }
            }
        }
        let mut pad_nets = BTreeMap::new();
        for pad in item.children("pad") {
            if let (Some(number), Some(net)) = (pad.arg(0), self.nets.of(pad)) {
                if !number.is_empty() {
                    pad_nets.insert(number.to_owned(), net);
                }
            }
        }
        let instance = FootprintInstance {
            source: None,
            reference_at: None,
            id: self.id(),
            reference: property(item, "Reference").unwrap_or("").to_owned(),
            value: property(item, "Value").unwrap_or("").to_owned(),
            footprint: id,
            at: frame.at,
            rotation: frame.rotation,
            bottom,
            pad_nets,
            locked: false,
        };
        Arc::make_mut(&mut self.board.footprints).push(instance);
    }

    fn track(&mut self, item: &Sexpr) {
        let get = |name: &str| item.child(name).and_then(point);
        let width = item.child("width").and_then(|w| w.number(0)).map(nm);
        let points = match (item.head(), get("start"), get("mid"), get("end")) {
            (Some("segment"), Some(a), _, Some(b)) => vec![a, b],
            (Some("arc"), Some(a), Some(m), Some(b)) => {
                self.notes.add("boardArcTrack");
                arc(a, m, b)
            }
            _ => {
                self.notes.add("boardTrackUnreadable");
                return;
            }
        };
        let (Some(width), Some(Some(layer))) = (width, self.layers.of(item).first().copied())
        else {
            self.notes.add("boardLayerDropped");
            return;
        };
        let net = self.nets.of(item).unwrap_or_default();
        for pair in points.windows(2) {
            if pair[0] == pair[1] || width <= 0 {
                continue;
            }
            let id = self.id();
            Arc::make_mut(&mut self.board.tracks).push(Track {
                id,
                net: net.clone(),
                layer,
                a: pair[0],
                b: pair[1],
                width,
            });
        }
    }

    fn via(&mut self, item: &Sexpr) {
        let (Some(at), Some(size), Some(drill)) = (
            item.child("at").and_then(point),
            item.child("size").and_then(|s| s.number(0)).map(nm),
            item.child("drill").and_then(|d| d.number(0)).map(nm),
        ) else {
            self.notes.add("boardTrackUnreadable");
            return;
        };
        let kind = item.child("type").and_then(|t| t.arg(0)).or_else(|| {
            item.arg(0)
                .filter(|a| matches!(*a, "blind" | "micro" | "buried"))
        });
        if kind.is_some_and(|kind| kind != "through") {
            self.notes.add("boardBlindVia");
        }
        if size <= 0 || drill <= 0 {
            self.notes.add("boardTrackUnreadable");
            return;
        }
        let id = self.id();
        Arc::make_mut(&mut self.board.vias).push(Via {
            id,
            net: self.nets.of(item).unwrap_or_default(),
            at,
            drill,
            diameter: size,
        });
    }

    fn zone(&mut self, item: &Sexpr) {
        if item.child("keepout").is_some() || item.child("rule_area").is_some() {
            self.notes.add("boardRuleArea");
            return;
        }
        // Teardrops widen a track where it meets a pad; KiCad makes them
        // again on its own, TronicCAD connects without them.
        if item
            .child("attr")
            .and_then(|attr| attr.child("teardrop"))
            .is_some()
        {
            self.notes.add("boardTeardrop");
            return;
        }
        let Some(net) = self
            .nets
            .of(item)
            .or_else(|| {
                item.child("net_name")
                    .and_then(|n| n.arg(0))
                    .map(str::to_owned)
            })
            .filter(|net| !net.is_empty())
        else {
            self.notes.add("boardZoneWithoutNet");
            return;
        };
        let mut polygons = item.children("polygon");
        let Some(polygon) = polygons.next() else {
            self.notes.add("boardZoneUnreadable");
            return;
        };
        if polygons.next().is_some() {
            self.notes.add("boardZonePart");
        }
        let mut outline = Vec::new();
        if let Some(pts) = polygon.child("pts") {
            for corner in pts.args() {
                match corner.head() {
                    Some("xy") => outline.extend(point(corner)),
                    Some("arc") => {
                        let get = |name: &str| corner.child(name).and_then(point);
                        if let (Some(a), Some(m), Some(b)) = (get("start"), get("mid"), get("end"))
                        {
                            outline.extend(arc(a, m, b));
                        }
                    }
                    _ => {}
                }
            }
        }
        let outline = clean_polygon(outline);
        if polygon_is_invalid(&outline) {
            self.notes.add("boardZoneUnreadable");
            return;
        }
        for layer in self.layers.of(item) {
            let Some(layer) = layer else {
                self.notes.add("boardLayerDropped");
                continue;
            };
            let id = self.id();
            Arc::make_mut(&mut self.board.zones).push(Zone {
                id,
                net: net.clone(),
                layer,
                outline: outline.clone(),
            });
        }
    }

    /// Joins the outline's pieces into closed shapes; the largest is the board.
    fn outline(&mut self) {
        let close = |a: Point, b: Point| (a.x - b.x).abs() <= JOIN && (a.y - b.y).abs() <= JOIN;
        let mut pieces = std::mem::take(&mut self.edges);
        pieces.retain(|[a, b]| a != b);
        let mut loops: Vec<Vec<Point>> = Vec::new();
        let mut open = false;
        while let Some([start, mut end]) = pieces.pop() {
            let mut shape = vec![start, end];
            loop {
                if close(end, start) && shape.len() > 2 {
                    shape.pop();
                    loops.push(shape);
                    break;
                }
                let Some(index) = pieces
                    .iter()
                    .position(|[a, b]| close(*a, end) || close(*b, end))
                else {
                    open = true;
                    break;
                };
                let [a, b] = pieces.swap_remove(index);
                end = if close(a, end) { b } else { a };
                shape.push(end);
            }
        }
        if open {
            self.notes.add("boardOpenOutline");
        }
        let area = |shape: &[Point]| {
            let n = shape.len();
            (0..n)
                .map(|i| {
                    let (p, q) = (shape[i], shape[(i + 1) % n]);
                    p.x as f64 * q.y as f64 - q.x as f64 * p.y as f64
                })
                .sum::<f64>()
                .abs()
        };
        loops.sort_by(|a, b| area(b).total_cmp(&area(a)));
        let mut loops = loops.into_iter();
        match loops.next().map(clean_polygon) {
            Some(shape) if !polygon_is_invalid(&shape) => self.board.outline = shape,
            _ => self.notes.add("boardNoOutline"),
        }
        for _ in loops {
            self.notes.add("boardCutout");
        }
    }
}

/// Design rules of a KiCad project file, where it sets them.
fn rules(project: &Path) -> Option<DesignRules> {
    let text = std::fs::read_to_string(project).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let board = &json["board"]["design_settings"]["rules"];
    let class = json["net_settings"]["classes"]
        .as_array()?
        .iter()
        .find(|class| class["name"] == "Default")?;
    let mut rules = DesignRules::default();
    let set = |target: &mut i64, value: &serde_json::Value| {
        if let Some(mm) = value.as_f64().filter(|mm| *mm > 0.0 && *mm < 100.0) {
            *target = nm(mm);
        }
    };
    set(&mut rules.min_clearance, &class["clearance"]);
    set(&mut rules.track_width, &class["track_width"]);
    set(&mut rules.via_drill, &class["via_drill"]);
    set(&mut rules.via_diameter, &class["via_diameter"]);
    set(&mut rules.min_track_width, &board["min_track_width"]);
    set(&mut rules.min_drill, &board["min_through_hole_diameter"]);
    set(&mut rules.min_annular_ring, &board["min_via_annular_width"]);
    set(&mut rules.min_hole_spacing, &board["min_hole_to_hole"]);
    set(
        &mut rules.edge_clearance,
        &board["min_copper_edge_clearance"],
    );
    // The defaults for new copper stay within the limits.
    rules.min_track_width = rules.min_track_width.min(rules.track_width);
    rules.min_drill = rules.min_drill.min(rules.via_drill);
    Some(rules)
}

/// Reads a board file. The KiCad project file next to it gives the rules.
pub fn import_board(path: &Path) -> Result<BoardImport, KicadError> {
    let tree = crate::read(path)?;
    if tree.head() != Some("kicad_pcb") {
        return Err(KicadError::Parse(format!(
            "{}: not a KiCad board",
            path.display()
        )));
    }
    let mut notes = Notes::default();
    let (layers, copper_layers) = Layers::read(&tree, &mut notes);
    let nets = Nets(
        tree.children("net")
            .filter_map(|net| Some((net.arg(0)?.to_owned(), net.arg(1)?.to_owned())))
            .collect(),
    );
    let file = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut builder = Builder {
        board: Board {
            copper_layers,
            ..Board::default()
        },
        notes,
        layers,
        nets,
        edges: Vec::new(),
        file: &file,
    };
    if let Some(thickness) = tree
        .child("general")
        .and_then(|general| general.child("thickness"))
        .and_then(|thickness| thickness.number(0))
        .filter(|mm| *mm > 0.0)
    {
        builder.board.mechanics.thickness = nm(thickness);
    }
    for item in tree.args() {
        match item.head() {
            Some("footprint" | "module") => builder.footprint(item),
            Some("segment" | "arc") => builder.track(item),
            Some("via") => builder.via(item),
            Some("zone") => builder.zone(item),
            Some(head) if head.starts_with("gr_") => {
                if on_layer(item, "Edge.Cuts") {
                    builder.edges.extend(strokes(item));
                } else {
                    builder.notes.add("boardDrawing");
                }
            }
            Some("dimension" | "target" | "image" | "table" | "group" | "generated") => {
                builder.notes.add("boardDrawing");
            }
            _ => {}
        }
    }
    builder.outline();
    if let Some(rules) = rules(&path.with_extension("kicad_pro")) {
        builder.board.rules = rules;
        builder.notes.add("boardRules");
    }
    builder
        .board
        .validate()
        .map_err(|error| KicadError::Parse(error.to_string()))?;
    Ok(BoardImport {
        board: builder.board,
        notes: builder.notes,
    })
}
