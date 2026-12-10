//! EasyEDA Standard boards (`docType` 3) to TronicCAD boards.
//!
//! Parts carry their footprints in the file, at board positions. Each
//! footprint is turned back into the part's own frame with TronicCAD's
//! placement, so that its pads land exactly where EasyEDA has them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::Value;
use tronic_pcb::geom::{clean_polygon, polygon_is_invalid};
use tronic_pcb::model::place_on_board;
use tronic_pcb::{
    Board, BodyKind, BodyPart, DesignRules, FootprintDef, FootprintInstance, PadDef, PadShape,
    Track, Via, Zone, ALLOWED_LAYER_COUNTS,
};
use tronic_schematic::{Point, Provenance, Rotation};

use crate::path::{circle, points};
use crate::{DocumentKind, EasyedaError, Notes};

/// Nanometres per file unit (10 mil).
pub(crate) const NM_PER_UNIT: f64 = 254_000.0;
/// Room around the pads for a part's courtyard.
const MARGIN: i64 = 250_000;
/// Copies of a footprint closer than this are the same; the file rounds
/// board positions to a thousandth of a unit (254 nm).
pub(crate) const SAME: i64 = 2_000;
/// Ends of outline pieces closer than this are taken as one point.
const JOIN: i64 = 5_000;
/// EasyEDA's layers.
const TOP: &str = "1";
const BOTTOM: &str = "2";
const TOP_SILK: &str = "3";
const BOTTOM_SILK: &str = "4";
const OUTLINE: &str = "10";
const MULTI: &str = "11";
const FIRST_INNER: u32 = 21;
const LAST_INNER: u32 = 52;

#[derive(Debug)]
pub struct BoardImport {
    pub board: Board,
    pub notes: Notes,
}

/// A pad as EasyEDA places it, for checking an import against its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePad {
    pub reference: String,
    pub number: String,
    /// Position on the board in nanometres, after the origin is moved.
    pub at: Point,
    pub net: String,
}

/// The document, checked to be a board of EasyEDA Standard.
pub(crate) fn document(text: &str) -> Result<Value, EasyedaError> {
    let json = crate::parse(text)?;
    match crate::kind_of(&json)? {
        DocumentKind::Board => Ok(json),
        DocumentKind::Schematic => Err(EasyedaError::NotBoard(
            json["head"]["docType"]
                .as_str()
                .or_else(|| json["docType"].as_str())
                .unwrap_or("1")
                .to_owned(),
        )),
        DocumentKind::Other(kind) => Err(EasyedaError::NotBoard(kind)),
    }
}

pub(crate) fn number(field: Option<&str>) -> Option<f64> {
    field
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .and_then(|f| f.parse::<f64>().ok())
        .filter(|f| f.is_finite())
}

/// File units to nanometres, from the moved origin.
#[derive(Clone, Copy)]
pub(crate) struct Units {
    pub(crate) origin: [f64; 2],
}

impl Units {
    pub(crate) fn length(self, units: f64) -> i64 {
        (units * NM_PER_UNIT).round() as i64
    }

    pub(crate) fn point(self, p: [f64; 2]) -> Point {
        Point::new(
            self.length(p[0] - self.origin[0]),
            self.length(p[1] - self.origin[1]),
        )
    }
}

pub(crate) fn rotation_of(quarter_turns: i64) -> Rotation {
    match quarter_turns.rem_euclid(4) {
        0 => Rotation::R0,
        1 => Rotation::R90,
        2 => Rotation::R180,
        _ => Rotation::R270,
    }
}

/// Whether an angle in degrees is a multiple of a quarter turn.
pub(crate) fn right_angle(degrees: f64) -> bool {
    let rest = degrees.rem_euclid(90.0);
    rest < 0.01 || rest > 89.99
}

/// The position of a board point in a part's own frame: the inverse of
/// TronicCAD's placement.
fn unplace(p: Point, at: Point, rotation: Rotation, bottom: bool) -> Point {
    let back = match rotation {
        Rotation::R90 => Rotation::R270,
        Rotation::R270 => Rotation::R90,
        other => other,
    };
    let local = back.apply(Point::new(p.x - at.x, p.y - at.y));
    if bottom {
        Point::new(-local.x, local.y)
    } else {
        local
    }
}

/// The size of a rectangle turned by an angle, as the box around it.
fn turned_size(w: f64, h: f64, degrees: f64) -> (f64, f64, bool) {
    let a = degrees.to_radians();
    let (s, c) = (a.sin().abs(), a.cos().abs());
    let quarter = right_angle(degrees);
    if quarter {
        if ((degrees / 90.0).round() as i64).rem_euclid(2) == 1 {
            (h, w, true)
        } else {
            (w, h, true)
        }
    } else {
        (w * c + h * s, w * s + h * c, false)
    }
}

fn bounds(points: impl IntoIterator<Item = Point>) -> Option<[Point; 2]> {
    let mut it = points.into_iter();
    let first = it.next()?;
    Some(it.fold([first, first], |[a, b], p| {
        [
            Point::new(a.x.min(p.x), a.y.min(p.y)),
            Point::new(b.x.max(p.x), b.y.max(p.y)),
        ]
    }))
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() <= SAME && (a.y - b.y).abs() <= SAME
}

/// The same footprint, apart from rounding and what only describes where it
/// came from.
fn same_shape(a: &FootprintDef, b: &FootprintDef) -> bool {
    a.pads.len() == b.pads.len()
        && a.pads.iter().zip(&b.pads).all(|(p, q)| {
            p.number == q.number
                && near(p.at, q.at)
                && near(p.size, q.size)
                && p.shape == q.shape
                && p.drill
                    .zip(q.drill)
                    .map_or(p.drill == q.drill, |(x, y)| (x - y).abs() <= SAME)
                && (p.plated, p.back, p.paste) == (q.plated, q.back, q.paste)
        })
        && a.silk.len() == b.silk.len()
        && a.silk
            .iter()
            .zip(&b.silk)
            .all(|(s, t)| near(s[0], t[0]) && near(s[1], t[1]))
}

/// Strokes in one order and direction, so that copies compare equal.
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

/// The `key`value`key`value attributes of a part.
pub(crate) fn attributes(text: &str) -> BTreeMap<String, String> {
    let parts: Vec<&str> = text.split('`').collect();
    parts
        .chunks(2)
        .filter_map(|pair| match pair {
            [key, value] if !key.is_empty() => Some(((*key).to_owned(), (*value).to_owned())),
            _ => None,
        })
        .collect()
}

/// A pad read from the file, at its board position.
struct RawPad {
    shape: String,
    centre: [f64; 2],
    width: f64,
    height: f64,
    layer: String,
    net: String,
    number: String,
    hole_radius: f64,
    corners: Vec<[f64; 2]>,
    rotation: f64,
    slot: f64,
    plated: bool,
}

fn raw_pad(f: &[&str]) -> Option<RawPad> {
    Some(RawPad {
        shape: f.get(1)?.to_string(),
        centre: [number(f.get(2).copied())?, number(f.get(3).copied())?],
        width: number(f.get(4).copied())?,
        height: number(f.get(5).copied())?,
        layer: f.get(6)?.to_string(),
        net: f.get(7).copied().unwrap_or("").to_owned(),
        number: f.get(8).copied().unwrap_or("").trim().to_owned(),
        hole_radius: number(f.get(9).copied()).unwrap_or(0.0),
        corners: f
            .get(10)
            .map(|corners| {
                let values: Vec<f64> = corners
                    .split_whitespace()
                    .filter_map(|v| v.parse().ok())
                    .collect();
                values.as_chunks::<2>().0.to_vec()
            })
            .unwrap_or_default(),
        rotation: number(f.get(11).copied()).unwrap_or(0.0),
        slot: number(f.get(13).copied()).unwrap_or(0.0),
        plated: f.get(15).is_none_or(|p| *p != "N"),
    })
}

/// Pairs of points of a flat list `x y x y …`.
fn pairs(text: &str) -> Vec<[f64; 2]> {
    let values: Vec<f64> = text
        .split([' ', ','])
        .filter_map(|v| v.parse().ok())
        .filter(|v: &f64| v.is_finite())
        .collect();
    values.as_chunks::<2>().0.to_vec()
}

/// A piece of copper that needs a net found for it.
struct Netless {
    layer: u8,
    outline: Vec<Point>,
}

struct Builder<'a> {
    board: Board,
    notes: Notes,
    units: Units,
    inner: BTreeMap<u32, u8>,
    edges: Vec<[Point; 2]>,
    netless: Vec<Netless>,
    /// Pads with their layers, position and net, for finding nets of copper.
    pads: Vec<(Vec<u8>, Point, String)>,
    source: Vec<SourcePad>,
    holes: usize,
    file: &'a str,
}

impl Builder<'_> {
    fn id(&mut self) -> tronic_schematic::ElementId {
        let id = self.board.next_id;
        self.board.next_id += 1;
        id
    }

    fn copper(&self, layer: &str) -> Option<u8> {
        match layer {
            TOP => Some(0),
            BOTTOM => Some(self.board.copper_layers.saturating_sub(1)),
            other => other
                .parse::<u32>()
                .ok()
                .and_then(|n| self.inner.get(&n).copied()),
        }
    }

    fn is_copper_name(layer: &str) -> bool {
        layer == TOP
            || layer == BOTTOM
            || layer
                .parse::<u32>()
                .is_ok_and(|n| (FIRST_INNER..=LAST_INNER).contains(&n))
    }

    fn part(&mut self, line: &str) {
        let mut shapes = line.split("#@$");
        let head: Vec<&str> = shapes.next().unwrap_or("").split('~').collect();
        let (Some(x), Some(y)) = (number(head.get(1).copied()), number(head.get(2).copied()))
        else {
            self.notes.add("boardFootprintUnreadable");
            return;
        };
        let attrs = attributes(head.get(3).copied().unwrap_or(""));
        let angle = number(head.get(4).copied()).unwrap_or(0.0);
        let shapes: Vec<Vec<&str>> = shapes.map(|s| s.split('~').collect()).collect();
        let mut pads = Vec::new();
        for f in shapes.iter().filter(|f| f.first() == Some(&"PAD")) {
            match raw_pad(f) {
                Some(pad) => pads.push(pad),
                None => self.notes.add("padUnreadable"),
            }
        }
        if pads.is_empty() {
            self.notes.add("boardNoPads");
            return;
        }
        let text = |kind: &str| {
            shapes
                .iter()
                .find(|f| f.first() == Some(&"TEXT") && f.get(1) == Some(&kind))
                .and_then(|f| f.get(10))
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
        };
        let reference = text("P")
            .or_else(|| attrs.get("pre").map(|p| p.replace('?', "")))
            .unwrap_or_default();
        let value = attrs
            .get("value")
            .cloned()
            .filter(|v| !v.is_empty())
            .or_else(|| text("N"))
            .unwrap_or_default();
        let package = attrs
            .get("package")
            .cloned()
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| "EasyEDA".to_owned());
        let silk_on = |layer: &str| {
            shapes.iter().any(|f| {
                matches!(f.first(), Some(&"TRACK") | Some(&"ARC") | Some(&"CIRCLE")) && {
                    let index = if f.first() == Some(&"CIRCLE") { 5 } else { 2 };
                    f.get(index) == Some(&layer)
                }
            })
        };
        let smd_bottom = pads.iter().any(|p| p.layer == BOTTOM);
        let smd_top = pads.iter().any(|p| p.layer == TOP);
        let bottom = (smd_bottom && !smd_top)
            || (!smd_top && !smd_bottom && silk_on(BOTTOM_SILK) && !silk_on(TOP_SILK));
        // EasyEDA turns counter-clockwise on screen, TronicCAD clockwise; a
        // part on the bottom is mirrored, and its angle counts the other way.
        let turns = (angle / 90.0).round() as i64;
        let rotation = rotation_of(if bottom { turns } else { -turns });
        if !right_angle(angle) {
            self.notes.add("boardPartAngle");
        }
        let at = self.units.point([x, y]);
        let local = |p: [f64; 2]| unplace(self.units.point(p), at, rotation, bottom);
        let mut changes = Vec::new();
        let mut defs = Vec::new();
        let mut pad_nets = BTreeMap::new();
        for pad in &pads {
            let relative = if bottom {
                -(pad.rotation - angle)
            } else {
                pad.rotation - angle
            };
            let (shape, w, h) = match pad.shape.as_str() {
                "RECT" => (PadShape::Rect, pad.width, pad.height),
                "ELLIPSE" if (pad.width - pad.height).abs() < 1e-6 => {
                    (PadShape::Round, pad.width, pad.height)
                }
                "ELLIPSE" | "OVAL" => (PadShape::Oblong, pad.width, pad.height),
                _ => {
                    // A polygon pad: the box around its corners, in the part's frame.
                    changes.push("padPolygon".to_owned());
                    self.notes.add("padPolygon");
                    let corners: Vec<Point> = pad.corners.iter().map(|&c| local(c)).collect();
                    match bounds(corners) {
                        Some([a, b]) => (
                            PadShape::Rect,
                            (b.x - a.x) as f64 / NM_PER_UNIT,
                            (b.y - a.y) as f64 / NM_PER_UNIT,
                        ),
                        None => (PadShape::Rect, pad.width, pad.height),
                    }
                }
            };
            let (w, h, exact) = if pad.shape == "POLYGON" {
                (w, h, true)
            } else {
                turned_size(w, h, relative)
            };
            if !exact {
                changes.push("padAngle".to_owned());
            }
            let through = pad.layer == MULTI;
            let drill = (pad.hole_radius > 0.0).then(|| self.units.length(pad.hole_radius * 2.0));
            if through && drill.is_none() {
                self.notes.add("padWithoutDrill");
            }
            if pad.slot > 0.0 {
                changes.push("slot".to_owned());
                self.notes.add("padSlot");
            }
            let def = PadDef {
                number: pad.number.clone(),
                at: local(pad.centre),
                size: Point::new(self.units.length(w), self.units.length(h)),
                shape,
                drill: if through { drill } else { None },
                plated: pad.plated,
                // A surface pad on the other side than the part.
                back: !through && (pad.layer == BOTTOM) != bottom,
                paste: !through,
            };
            let layers: Vec<u8> = if through {
                (0..self.board.copper_layers).collect()
            } else {
                self.copper(&pad.layer).into_iter().collect()
            };
            self.pads
                .push((layers, self.units.point(pad.centre), pad.net.clone()));
            self.source.push(SourcePad {
                reference: reference.clone(),
                number: pad.number.clone(),
                at: self.units.point(pad.centre),
                net: pad.net.clone(),
            });
            if !pad.number.is_empty() && !pad.net.is_empty() {
                pad_nets.insert(pad.number.clone(), pad.net.clone());
            }
            defs.push(def);
        }
        // The part's own print, from its silkscreen strokes.
        let silk_layer = if bottom { BOTTOM_SILK } else { TOP_SILK };
        let mut silk = Vec::new();
        for f in &shapes {
            let strokes: Vec<[f64; 2]> = match f.first() {
                Some(&"TRACK") if f.get(2) == Some(&silk_layer) => {
                    pairs(f.get(4).copied().unwrap_or(""))
                }
                Some(&"ARC") if f.get(2) == Some(&silk_layer) => {
                    points(f.get(4).copied().unwrap_or("")).unwrap_or_default()
                }
                Some(&"CIRCLE") if f.get(5) == Some(&silk_layer) => {
                    match (
                        number(f.get(1).copied()),
                        number(f.get(2).copied()),
                        number(f.get(3).copied()),
                    ) {
                        (Some(cx), Some(cy), Some(r)) => {
                            let mut ring = circle([cx, cy], r);
                            ring.extend(ring.first().copied());
                            ring
                        }
                        _ => Vec::new(),
                    }
                }
                _ => continue,
            };
            for pair in strokes.windows(2) {
                let (a, b) = (local(pair[0]), local(pair[1]));
                // Pieces shorter than the file's rounding say nothing.
                if !near(a, b) {
                    silk.push([a, b]);
                }
            }
        }
        let pad_corners: Vec<Point> = defs
            .iter()
            .flat_map(|pad| {
                [
                    Point::new(pad.at.x - pad.size.x / 2, pad.at.y - pad.size.y / 2),
                    Point::new(pad.at.x + pad.size.x / 2, pad.at.y + pad.size.y / 2),
                ]
            })
            .collect();
        let pad_area = bounds(pad_corners.iter().copied()).unwrap_or([Point::new(0, 0); 2]);
        let courtyard = [
            Point::new(pad_area[0].x - MARGIN, pad_area[0].y - MARGIN),
            Point::new(pad_area[1].x + MARGIN, pad_area[1].y + MARGIN),
        ];
        // A plain body for the 3D view, within the print or over the pads.
        let body_area = bounds(silk.iter().flatten().copied()).unwrap_or(pad_area);
        let body = vec![BodyPart {
            shape: None,
            kind: BodyKind::Box,
            center: Point::new(
                (body_area[0].x + body_area[1].x) / 2,
                (body_area[0].y + body_area[1].y) / 2,
            ),
            size: Point::new(
                (body_area[1].x - body_area[0].x).max(100_000),
                (body_area[1].y - body_area[0].y).max(100_000),
            ),
            z: 0,
            height: 1_000_000,
            color: [60, 60, 66],
        }];
        changes.push("model".to_owned());
        changes.sort();
        changes.dedup();
        let base = format!("easyeda:{package}");
        let definition = FootprintDef {
            id: base.clone(),
            name: package,
            pads: defs,
            silk: sorted(silk),
            courtyard,
            provenance: Provenance {
                source: format!("EasyEDA board {}", self.file),
                author: String::new(),
                license: "From the imported project".to_owned(),
                reviewed: false,
                changes,
            },
            body,
            model: None,
            graphics: Vec::new(),
        };
        let id = self.define(base, definition);
        let instance = FootprintInstance {
            reference_at: None,
            id: self.id(),
            reference,
            value,
            footprint: id,
            at,
            rotation,
            bottom,
            pad_nets,
            locked: false,
        };
        Arc::make_mut(&mut self.board.footprints).push(instance);
    }

    /// Stores a footprint; a differing one of the same name gets an id of its own.
    fn define(&mut self, base: String, definition: FootprintDef) -> String {
        let mut id = base.clone();
        let mut n = 1;
        loop {
            match self.board.footprint_defs.get(&id) {
                Some(existing) if same_shape(existing, &definition) => return id,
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
                            id: id.clone(),
                            ..definition
                        }),
                    );
                    return id;
                }
            }
        }
    }

    fn track(&mut self, f: &[&str]) {
        let layer = f.get(2).copied().unwrap_or("");
        let corners = pairs(f.get(4).copied().unwrap_or(""));
        if layer == OUTLINE {
            for pair in corners.windows(2) {
                self.edges
                    .push([self.units.point(pair[0]), self.units.point(pair[1])]);
            }
            return;
        }
        if !Self::is_copper_name(layer) {
            self.notes.add("boardDrawing");
            return;
        }
        let (Some(width), Some(target)) = (number(f.get(1).copied()), self.copper(layer)) else {
            self.notes.add("boardLayerDropped");
            return;
        };
        let width = self.units.length(width);
        let net = f.get(3).copied().unwrap_or("").to_owned();
        if corners.len() < 2 || width <= 0 {
            self.notes.add("boardTrackUnreadable");
            return;
        }
        self.add_track(&net, target, width, &corners);
    }

    fn add_track(&mut self, net: &str, layer: u8, width: i64, corners: &[[f64; 2]]) {
        for pair in corners.windows(2) {
            let (a, b) = (self.units.point(pair[0]), self.units.point(pair[1]));
            if a == b {
                continue;
            }
            let id = self.id();
            Arc::make_mut(&mut self.board.tracks).push(Track {
                id,
                net: net.to_owned(),
                layer,
                a,
                b,
                width,
            });
        }
    }

    fn arc_shape(&mut self, f: &[&str]) {
        let layer = f.get(2).copied().unwrap_or("");
        let Some(corners) = points(f.get(4).copied().unwrap_or("")) else {
            self.notes.add("boardTrackUnreadable");
            return;
        };
        if layer == OUTLINE {
            for pair in corners.windows(2) {
                self.edges
                    .push([self.units.point(pair[0]), self.units.point(pair[1])]);
            }
        } else if Self::is_copper_name(layer) {
            match (number(f.get(1).copied()), self.copper(layer)) {
                (Some(width), Some(target)) => {
                    self.notes.add("boardArcTrack");
                    let width = self.units.length(width);
                    let net = f.get(3).copied().unwrap_or("").to_owned();
                    self.add_track(&net, target, width, &corners);
                }
                _ => self.notes.add("boardLayerDropped"),
            }
        } else {
            self.notes.add("boardDrawing");
        }
    }

    fn circle_shape(&mut self, f: &[&str]) {
        let layer = f.get(5).copied().unwrap_or("");
        if layer != OUTLINE {
            self.notes.add("boardDrawing");
            return;
        }
        if let (Some(cx), Some(cy), Some(r)) = (
            number(f.get(1).copied()),
            number(f.get(2).copied()),
            number(f.get(3).copied()),
        ) {
            let mut ring = circle([cx, cy], r);
            ring.extend(ring.first().copied());
            for pair in ring.windows(2) {
                self.edges
                    .push([self.units.point(pair[0]), self.units.point(pair[1])]);
            }
        }
    }

    fn via(&mut self, f: &[&str]) {
        let (Some(x), Some(y), Some(diameter), Some(radius)) = (
            number(f.get(1).copied()),
            number(f.get(2).copied()),
            number(f.get(3).copied()),
            number(f.get(5).copied()),
        ) else {
            self.notes.add("boardTrackUnreadable");
            return;
        };
        let (diameter, drill) = (self.units.length(diameter), self.units.length(radius * 2.0));
        if diameter <= 0 || drill <= 0 || drill >= diameter {
            self.notes.add("boardTrackUnreadable");
            return;
        }
        let id = self.id();
        Arc::make_mut(&mut self.board.vias).push(Via {
            id,
            net: f.get(4).copied().unwrap_or("").to_owned(),
            at: self.units.point([x, y]),
            drill,
            diameter,
        });
    }

    /// A copper area, a solid region or a filled rectangle on copper.
    fn copper_area(&mut self, layer: &str, net: &str, corners: &[[f64; 2]], note: Option<&str>) {
        let Some(target) = self.copper(layer) else {
            self.notes.add("boardLayerDropped");
            return;
        };
        let outline = clean_polygon(corners.iter().map(|&c| self.units.point(c)).collect());
        if polygon_is_invalid(&outline) {
            self.notes.add("boardZoneUnreadable");
            return;
        }
        if let Some(note) = note {
            self.notes.add(note);
        }
        if net.is_empty() {
            self.netless.push(Netless {
                layer: target,
                outline,
            });
            return;
        }
        let id = self.id();
        Arc::make_mut(&mut self.board.zones).push(Zone {
            id,
            net: net.to_owned(),
            layer: target,
            outline,
        });
    }

    fn hole(&mut self, f: &[&str]) {
        let (Some(x), Some(y), Some(radius)) = (
            number(f.get(1).copied()),
            number(f.get(2).copied()),
            number(f.get(3).copied()),
        ) else {
            self.notes.add("boardDrawing");
            return;
        };
        let drill = self.units.length(radius * 2.0);
        if drill <= 0 {
            return;
        }
        let pad = PadDef {
            number: String::new(),
            at: Point::new(0, 0),
            size: Point::new(drill, drill),
            shape: PadShape::Round,
            drill: Some(drill),
            plated: false,
            back: false,
            paste: false,
        };
        let half = drill / 2 + MARGIN;
        let definition = FootprintDef {
            id: String::new(),
            name: format!("Hole {:.2} mm", drill as f64 / 1e6),
            pads: vec![pad],
            silk: Vec::new(),
            courtyard: [Point::new(-half, -half), Point::new(half, half)],
            provenance: Provenance {
                source: format!("EasyEDA board {}", self.file),
                author: String::new(),
                license: "From the imported project".to_owned(),
                reviewed: false,
                changes: vec!["hole".to_owned()],
            },
            body: Vec::new(),
            model: None,
            graphics: Vec::new(),
        };
        let id = self.define(format!("easyeda:hole:{drill}"), definition);
        self.holes += 1;
        let instance = FootprintInstance {
            reference_at: None,
            id: self.id(),
            reference: format!("H{}", self.holes),
            value: String::new(),
            footprint: id,
            at: self.units.point([x, y]),
            rotation: Rotation::R0,
            bottom: false,
            pad_nets: BTreeMap::new(),
            locked: false,
        };
        Arc::make_mut(&mut self.board.footprints).push(instance);
    }

    /// Gives copper without a net the one net it touches.
    fn find_nets(&mut self) {
        let pieces = std::mem::take(&mut self.netless);
        for piece in pieces {
            let contours: [Vec<[f64; 2]>; 1] = [piece
                .outline
                .iter()
                .map(|p| [p.x as f64, p.y as f64])
                .collect()];
            let inside =
                |p: Point| tronic_pcb::geom::in_polygons((p.x as f64, p.y as f64), &contours);
            let mut nets = BTreeSet::new();
            for track in self.board.tracks.iter().filter(|t| t.layer == piece.layer) {
                if inside(track.a) || inside(track.b) {
                    nets.insert(track.net.clone());
                }
            }
            for via in self.board.vias.iter() {
                if inside(via.at) {
                    nets.insert(via.net.clone());
                }
            }
            for (layers, at, net) in &self.pads {
                if layers.contains(&piece.layer) && inside(*at) {
                    nets.insert(net.clone());
                }
            }
            nets.remove("");
            if nets.len() == 1 {
                let net = nets.into_iter().next().unwrap_or_default();
                self.notes.add("boardCopperNetFound");
                let id = self.id();
                Arc::make_mut(&mut self.board.zones).push(Zone {
                    id,
                    net,
                    layer: piece.layer,
                    outline: piece.outline,
                });
            } else {
                self.notes.add("boardCopperWithoutNet");
            }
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

/// Inner copper layers in use and the layer count that holds them.
fn layer_plan(shapes: &[&str], notes: &mut Notes) -> (u8, BTreeMap<u32, u8>) {
    let mut inner = BTreeSet::new();
    for line in shapes {
        for shape in line.split("#@$") {
            let f: Vec<&str> = shape.split('~').collect();
            let layer = match f.first() {
                Some(&"TRACK") | Some(&"ARC") | Some(&"COPPERAREA") => f.get(2),
                Some(&"SOLIDREGION") => f.get(1),
                Some(&"RECT") | Some(&"CIRCLE") => f.get(5),
                _ => None,
            };
            if let Some(n) = layer.and_then(|l| l.parse::<u32>().ok()) {
                if (FIRST_INNER..=LAST_INNER).contains(&n) {
                    inner.insert(n);
                }
            }
        }
    }
    let found = 2 + inner.len();
    let max = ALLOWED_LAYER_COUNTS[ALLOWED_LAYER_COUNTS.len() - 1];
    let count = ALLOWED_LAYER_COUNTS
        .iter()
        .copied()
        .find(|&allowed| usize::from(allowed) >= found)
        .unwrap_or(max);
    if usize::from(count) < found {
        notes.add("boardLayerCount");
    }
    let mut map = BTreeMap::new();
    for (index, n) in inner.into_iter().enumerate() {
        if index + 2 < usize::from(count) {
            map.insert(n, index as u8 + 1);
        }
    }
    (count, map)
}

/// The design rules EasyEDA keeps as its default class.
fn rules(json: &Value, units: Units) -> DesignRules {
    let mut rules = DesignRules::default();
    let default = &json["DRCRULE"]["Default"];
    let set = |target: &mut i64, value: &Value| {
        if let Some(v) = value
            .as_f64()
            .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
            .filter(|v: &f64| *v > 0.0 && *v < 400.0)
        {
            *target = units.length(v);
        }
    };
    set(&mut rules.track_width, &default["trackWidth"]);
    set(&mut rules.min_clearance, &default["clearance"]);
    set(&mut rules.via_diameter, &default["viaHoleDiameter"]);
    set(&mut rules.via_drill, &default["viaHoleD"]);
    rules.min_track_width = rules.min_track_width.min(rules.track_width);
    rules.min_drill = rules.min_drill.min(rules.via_drill);
    rules
}

pub(crate) fn origin(json: &Value) -> [f64; 2] {
    let read = |v: &Value| {
        v.as_f64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            .unwrap_or(0.0)
    };
    [read(&json["head"]["x"]), read(&json["head"]["y"])]
}

/// Reads a board exported from EasyEDA Standard. `file` names it in the
/// footprints' origin.
pub fn import_board(text: &str, file: &str) -> Result<BoardImport, EasyedaError> {
    let json = document(text)?;
    let lines: Vec<&str> = json["shape"]
        .as_array()
        .map(|shapes| shapes.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut notes = Notes::default();
    let (copper_layers, inner) = layer_plan(&lines, &mut notes);
    let units = Units {
        origin: origin(&json),
    };
    let mut builder = Builder {
        board: Board {
            copper_layers,
            rules: rules(&json, units),
            ..Board::default()
        },
        notes,
        units,
        inner,
        edges: Vec::new(),
        netless: Vec::new(),
        pads: Vec::new(),
        source: Vec::new(),
        holes: 0,
        file,
    };
    for line in &lines {
        let f: Vec<&str> = line.split('~').collect();
        match f.first().copied() {
            Some("LIB") => builder.part(line),
            Some("TRACK") => builder.track(&f),
            Some("ARC") => builder.arc_shape(&f),
            Some("CIRCLE") => builder.circle_shape(&f),
            Some("VIA") => builder.via(&f),
            Some("HOLE") => builder.hole(&f),
            Some("COPPERAREA") => {
                let layer = f.get(2).copied().unwrap_or("");
                match points(f.get(4).copied().unwrap_or("")) {
                    Some(corners) => {
                        let net = f.get(3).copied().unwrap_or("");
                        builder.copper_area(layer, net, &corners, None);
                    }
                    None => builder.notes.add("boardZoneUnreadable"),
                }
            }
            Some("SOLIDREGION") => {
                let layer = f.get(1).copied().unwrap_or("");
                let kind = f.get(4).copied().unwrap_or("solid");
                if !Builder::is_copper_name(layer) {
                    builder.notes.add(match layer {
                        "5" | "6" | "7" | "8" => "boardMaskOpening",
                        OUTLINE => "boardCutout",
                        _ => "boardDrawing",
                    });
                } else if kind != "solid" {
                    builder.notes.add("boardRuleArea");
                } else {
                    match points(f.get(3).copied().unwrap_or("")) {
                        Some(corners) => {
                            let net = f.get(2).copied().unwrap_or("");
                            builder.copper_area(layer, net, &corners, Some("boardSolidRegion"));
                        }
                        None => builder.notes.add("boardZoneUnreadable"),
                    }
                }
            }
            Some("RECT") => {
                let layer = f.get(5).copied().unwrap_or("");
                let (Some(x), Some(y), Some(w), Some(h)) = (
                    number(f.get(1).copied()),
                    number(f.get(2).copied()),
                    number(f.get(3).copied()),
                    number(f.get(4).copied()),
                ) else {
                    builder.notes.add("boardDrawing");
                    continue;
                };
                let corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
                if Builder::is_copper_name(layer) {
                    builder.copper_area(layer, "", &corners, Some("boardSolidRegion"));
                } else if layer == OUTLINE {
                    for i in 0..4 {
                        let (a, b) = (corners[i], corners[(i + 1) % 4]);
                        builder.edges.push([units.point(a), units.point(b)]);
                    }
                } else if matches!(layer, "5" | "6" | "7" | "8") {
                    builder.notes.add("boardMaskOpening");
                } else {
                    builder.notes.add("boardDrawing");
                }
            }
            Some("TEXT" | "DIMENSION" | "SVGNODE" | "PROTRACTOR" | "IMAGE" | "SHEET") => {
                builder.notes.add("boardDrawing");
            }
            Some("PAD") => builder.notes.add("boardFreePad"),
            _ => builder.notes.add("boardUnknownShape"),
        }
    }
    builder.find_nets();
    builder.outline();
    Ok(BoardImport {
        board: builder.board,
        notes: builder.notes,
    })
}

/// Every pad of a board file where EasyEDA puts it, for checking an import.
pub fn source_pads(text: &str) -> Result<Vec<SourcePad>, EasyedaError> {
    let json = document(text)?;
    let lines: Vec<&str> = json["shape"]
        .as_array()
        .map(|shapes| shapes.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut notes = Notes::default();
    let (copper_layers, inner) = layer_plan(&lines, &mut notes);
    let mut builder = Builder {
        board: Board {
            copper_layers,
            ..Board::default()
        },
        notes,
        units: Units {
            origin: origin(&json),
        },
        inner,
        edges: Vec::new(),
        netless: Vec::new(),
        pads: Vec::new(),
        source: Vec::new(),
        holes: 0,
        file: "",
    };
    for line in lines.iter().filter(|line| line.starts_with("LIB~")) {
        builder.part(line);
    }
    Ok(builder.source)
}

/// Where a pad of an imported board lies: TronicCAD's own placement.
pub fn placed_pad(board: &Board, instance: &FootprintInstance, number: &str) -> Option<Point> {
    let definition = board.footprint_defs.get(&instance.footprint)?;
    let pad = definition.pads.iter().find(|pad| pad.number == number)?;
    Some(place_on_board(
        pad.at,
        instance.at,
        instance.rotation,
        instance.bottom,
    ))
}
