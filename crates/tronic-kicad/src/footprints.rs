//! KiCad footprints (`.kicad_mod`) to TronicCAD footprints.
//!
//! Board coordinates have the Y axis downwards in both programs, so only the
//! unit changes. What cannot be carried over exactly is listed as a change.
//! The same reader takes the copies of footprints stored in a board file,
//! which KiCad keeps unrotated but already flipped for the bottom side.

use tronic_pcb::{BodyKind, BodyPart, FootprintDef, PadDef, PadShape};
use tronic_schematic::{Point, Provenance, Rotation};

use crate::sexpr::Sexpr;

const NM_PER_MM: f64 = 1_000_000.0;
const MARGIN: i64 = 250_000;

pub(crate) fn nm(mm: f64) -> i64 {
    (mm * NM_PER_MM).round() as i64
}

pub(crate) fn point(item: &Sexpr) -> Option<Point> {
    Some(Point::new(nm(item.number(0)?), nm(item.number(1)?)))
}

fn layers(item: &Sexpr) -> Vec<&str> {
    item.child("layers")
        .map(|layers| layers.args().iter().filter_map(Sexpr::atom).collect())
        .unwrap_or_default()
}

pub(crate) fn on_layer(item: &Sexpr, name: &str) -> bool {
    item.child("layer").and_then(|layer| layer.arg(0)) == Some(name)
}

fn inverse(rotation: Rotation) -> Rotation {
    match rotation {
        Rotation::R0 => Rotation::R0,
        Rotation::R90 => Rotation::R270,
        Rotation::R180 => Rotation::R180,
        Rotation::R270 => Rotation::R90,
    }
}

fn is_right_angle(degrees: f64) -> bool {
    let quarters = degrees / 90.0;
    (quarters - quarters.round()).abs() < 1e-6
}

/// Whether an angle turns a shape by a quarter or three quarters.
fn turned(degrees: f64) -> bool {
    ((degrees / 90.0).round() as i64).rem_euclid(2) == 1
}

/// Where the stored coordinates of a footprint go.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Frame {
    pub at: Point,
    /// KiCad's angle of the part, counter-clockwise in degrees.
    pub angle: f64,
    /// TronicCAD's right angle that comes closest.
    pub rotation: Rotation,
    pub bottom: bool,
}

impl Frame {
    /// A footprint of a library, taken as drawn.
    pub const LIBRARY: Frame = Frame {
        at: Point { x: 0, y: 0 },
        angle: 0.0,
        rotation: Rotation::R0,
        bottom: false,
    };

    /// A part placed on a board.
    pub fn placed(at: Point, angle: f64, bottom: bool) -> Self {
        // KiCad turns counter-clockwise and flips a part top to bottom;
        // TronicCAD turns clockwise and mirrors left to right, which is the
        // same as KiCad's flip with half a turn more.
        let clockwise = if bottom { 180.0 - angle } else { -angle };
        let rotation = match ((clockwise / 90.0).round() as i64).rem_euclid(4) {
            0 => Rotation::R0,
            1 => Rotation::R90,
            2 => Rotation::R180,
            _ => Rotation::R270,
        };
        Self {
            at,
            angle,
            rotation,
            bottom,
        }
    }

    pub fn right_angle(&self) -> bool {
        is_right_angle(self.angle)
    }

    /// Stored position to board position, as KiCad places it.
    pub fn board(&self, p: Point) -> Point {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let (x, y) = (p.x as f64, p.y as f64);
        Point::new(
            self.at.x + (x * cos + y * sin).round() as i64,
            self.at.y + (-x * sin + y * cos).round() as i64,
        )
    }

    /// Stored position to TronicCAD's footprint coordinates: the board
    /// position taken back through TronicCAD's placement, so that the part
    /// lands exactly where KiCad has it.
    pub fn local(&self, p: Point) -> Point {
        let board = self.board(p);
        let back =
            inverse(self.rotation).apply(Point::new(board.x - self.at.x, board.y - self.at.y));
        if self.bottom {
            Point::new(-back.x, back.y)
        } else {
            back
        }
    }

    /// The copper layer of surface pads on the part's own side.
    fn copper(&self) -> &'static str {
        if self.bottom {
            "B.Cu"
        } else {
            "F.Cu"
        }
    }

    fn other_copper(&self) -> &'static str {
        if self.bottom {
            "F.Cu"
        } else {
            "B.Cu"
        }
    }

    fn side(&self, layer: &str) -> String {
        format!("{}.{layer}", if self.bottom { "B" } else { "F" })
    }
}

const BLACK: [u8; 3] = [32, 32, 36];
const METAL: [u8; 3] = [190, 190, 196];
const TAN: [u8; 3] = [186, 150, 96];
const WHITE: [u8; 3] = [226, 226, 216];
const GREY: [u8; 3] = [96, 96, 104];
const RED: [u8; 3] = [200, 40, 36];
const BLUE: [u8; 3] = [36, 56, 120];
const ORANGE: [u8; 3] = [214, 140, 44];
const UM: i64 = 1_000;
/// How far a lead reaches below the mounting surface: a 1.6 mm board and the
/// usual 1.4 mm of cut lead, as for TronicCAD's own parts.
const LEAD_BELOW: i64 = 3_000 * UM;

/// The height a KiCad name states, as in "C_Rect_L7.0mm_W2.5mm_P5.00mm_H7mm".
fn named_height(name: &str) -> Option<i64> {
    name.split('_').find_map(|part| {
        let number = part.strip_prefix('H')?.strip_suffix("mm")?;
        let value: f64 = number.parse().ok()?;
        (value > 0.0).then(|| (value * 1_000_000.0).round() as i64)
    })
}

/// The size code of a chip part, as "0805" in "R_0805_2012Metric".
fn chip_size(name: &str) -> Option<&str> {
    name.split('_')
        .nth(1)
        .filter(|code| code.len() == 4 && code.chars().all(|c| c.is_ascii_digit()))
}

fn cuboid(area: [Point; 2], z: i64, height: i64, color: [u8; 3]) -> BodyPart {
    BodyPart {
        shape: None,
        kind: BodyKind::Box,
        center: Point::new((area[0].x + area[1].x) / 2, (area[0].y + area[1].y) / 2),
        size: Point::new(
            (area[1].x - area[0].x).max(100_000),
            (area[1].y - area[0].y).max(100_000),
        ),
        z,
        height,
        color,
    }
}

fn square(at: Point, side: i64) -> [Point; 2] {
    [
        Point::new(at.x - side / 2, at.y - side / 2),
        Point::new(at.x + side / 2, at.y + side / 2),
    ]
}

/// The body of a chip part, if it is one: a body between metal end caps along
/// the longer side.
fn chip_body(library: &str, name: &str, fab: [Point; 2]) -> Option<Vec<BodyPart>> {
    let color = match library {
        "Resistor_SMD" | "Diode_SMD" => BLACK,
        "Capacitor_SMD" => TAN,
        "Inductor_SMD" => GREY,
        "LED_SMD" | "Fuse" => WHITE,
        _ => return None,
    };
    let height = match chip_size(name)? {
        "0201" => 230,
        "0402" => 350,
        "0603" => 500,
        "0805" => 600,
        "1206" | "1210" | "2010" | "2512" => 700,
        "1812" | "2220" => 900,
        _ => return None,
    };
    let height = named_height(name).unwrap_or(height * UM);
    let [min, max] = fab;
    let along_x = max.x - min.x >= max.y - min.y;
    let (start, end) = if along_x {
        (min.x, max.x)
    } else {
        (min.y, max.y)
    };
    let cap = ((end - start) / 5).max(100 * UM);
    let piece = |from: i64, to: i64| {
        if along_x {
            [Point::new(from, min.y), Point::new(to, max.y)]
        } else {
            [Point::new(min.x, from), Point::new(max.x, to)]
        }
    };
    Some(vec![
        cuboid(piece(start + cap, end - cap), 0, height, color),
        cuboid(piece(start, start + cap), 0, height, METAL),
        cuboid(piece(end - cap, end), 0, height, METAL),
    ])
}

/// Bottom, height in µm, colour and whether the body is round, after the
/// library and the name of the footprint.
fn body_kind(library: &str, name: &str) -> (i64, i64, [u8; 3], bool) {
    let starts = |prefixes: &[&str]| prefixes.iter().any(|prefix| name.starts_with(prefix));
    match library {
        "Package_DIP" => (500, 3_300, BLACK, false),
        "Package_SO" if starts(&["TSSOP", "MSOP", "SSOP", "HTSSOP", "VSSOP", "HVSSOP"]) => {
            (100, 1_100, BLACK, false)
        }
        "Package_SO" => (150, 1_500, BLACK, false),
        "Package_QFP" => (100, 1_400, BLACK, false),
        "Package_DFN_QFN" => (0, 900, BLACK, false),
        "Package_BGA" | "Package_CSP" => (300, 1_200, BLACK, false),
        "Package_TO_SOT_SMD" if starts(&["SOT-223"]) => (0, 1_800, BLACK, false),
        "Package_TO_SOT_SMD" if starts(&["TO-252"]) => (0, 2_300, BLACK, false),
        "Package_TO_SOT_SMD" if starts(&["TO-263"]) => (0, 4_500, BLACK, false),
        "Package_TO_SOT_SMD" => (0, 1_100, BLACK, false),
        "Package_TO_SOT_THT" if starts(&["TO-92"]) => (1_000, 4_500, BLACK, true),
        "Package_TO_SOT_THT" => (0, 9_000, BLACK, false),
        "LED_THT" if name.contains("D3.0mm") => (1_000, 5_300, RED, true),
        "LED_THT" => (1_000, 8_600, RED, true),
        "Capacitor_THT" if starts(&["CP_Radial", "C_Radial"]) => (500, 11_000, BLUE, true),
        "Capacitor_THT" if starts(&["C_Disc"]) => (1_500, 5_000, ORANGE, false),
        "Capacitor_THT" => (0, 5_000, TAN, false),
        "Resistor_THT" => (0, 2_500, TAN, false),
        "Diode_THT" => (0, 2_700, BLACK, false),
        "Crystal" => (0, 3_500, METAL, false),
        other if other.starts_with("Connector_PinHeader") => (0, 2_540, BLACK, false),
        other if other.starts_with("Connector_PinSocket") => (0, 8_500, BLACK, false),
        other if other.starts_with("Connector") => (0, 5_000, BLACK, false),
        _ => (0, 1_000, GREY, false),
    }
}

/// A body after the kind of part: typical shapes and heights, not the exact
/// outline of any manufacturer's part. KiCad's own 3D models are STEP files,
/// which TronicCAD cannot read yet.
pub(crate) fn kicad_body(
    library: &str,
    name: &str,
    fab: [Point; 2],
    pads: &[PadDef],
) -> Vec<BodyPart> {
    if let Some(parts) = chip_body(library, name, fab) {
        return parts;
    }
    let (z, height, color, round) = body_kind(library, name);
    let z = z * UM;
    let height = named_height(name).map_or(height * UM, |top| (top - z).max(100 * UM));
    let mut body = cuboid(fab, z, height, color);
    if round {
        body.kind = BodyKind::Cylinder;
    }
    let mut parts = vec![body];

    // Leads through every plated hole; a pin header's square pins stand out
    // of the plastic.
    let header = library.starts_with("Connector_PinHeader");
    for pad in pads.iter().filter(|pad| pad.plated && pad.drill.is_some()) {
        let (side, top) = if header {
            (640 * UM, 8_500 * UM)
        } else {
            let drill = pad.drill.unwrap_or(800 * UM);
            ((drill * 7 / 10).min(800 * UM), z + 300 * UM)
        };
        parts.push(cuboid(
            square(pad.at, side),
            -LEAD_BELOW,
            LEAD_BELOW + top,
            METAL,
        ));
    }
    // Surface leads beside the body, as of gull-wing packages.
    if matches!(library, "Package_SO" | "Package_QFP" | "Package_TO_SOT_SMD") {
        let [min, max] = fab;
        for pad in pads.iter().filter(|pad| pad.drill.is_none()) {
            let inside =
                pad.at.x > min.x && pad.at.x < max.x && pad.at.y > min.y && pad.at.y < max.y;
            if !inside {
                let (hx, hy) = (pad.size.x * 4 / 10, pad.size.y * 4 / 10);
                parts.push(cuboid(
                    [
                        Point::new(pad.at.x - hx, pad.at.y - hy),
                        Point::new(pad.at.x + hx, pad.at.y + hy),
                    ],
                    0,
                    150 * UM,
                    METAL,
                ));
            }
        }
    }
    parts
}

/// A footprint and what differs from the original.
#[derive(Debug, Clone)]
pub struct ImportedFootprint {
    pub footprint: FootprintDef,
    pub changes: Vec<String>,
    /// The 3D model KiCad names for it, not loaded yet.
    pub model: Option<crate::model3d::ModelRef>,
}

/// The converted contents of a footprint.
pub(crate) struct Shapes {
    pub pads: Vec<PadDef>,
    pub silk: Vec<[Point; 2]>,
    pub courtyard: [Point; 2],
    pub body: Vec<BodyPart>,
}

fn pad(
    item: &Sexpr,
    frame: &Frame,
    changes: &mut Vec<String>,
) -> Result<Option<PadDef>, &'static str> {
    let number = item.arg(0).unwrap_or("").to_owned();
    // "connect" is a surface pad without solder paste, as on card edges.
    let kind = match item.arg(1).ok_or("pad without type")? {
        "connect" => "smd",
        other => other,
    };
    let form = item.arg(2).ok_or("pad without shape")?;
    let copper = layers(item);
    // Surface pads on the other side, or without copper, are left out.
    // A surface pad on the other side of the part, as on a card edge.
    let back = kind == "smd"
        && !copper
            .iter()
            .any(|layer| *layer == frame.copper() || *layer == "*.Cu");
    if back && !copper.contains(&frame.other_copper()) {
        return Ok(None);
    }
    if copper.iter().all(|layer| !layer.ends_with(".Cu")) && kind != "np_thru_hole" {
        return Ok(None);
    }
    let at = item.child("at").ok_or("pad without position")?;
    let mut size = item
        .child("size")
        .and_then(point)
        .ok_or("pad without size")?;
    // The pad's angle on the board; turned by a right angle, its sides swap.
    // Other angles are approached.
    let angle = at.number(2).unwrap_or(0.0);
    if !is_right_angle(angle) {
        changes.push("padAngle".to_owned());
    }
    let local_turned = turned(angle) != matches!(frame.rotation, Rotation::R90 | Rotation::R270);
    if local_turned {
        size = Point::new(size.y, size.x);
    }
    let shape = match form {
        "rect" => PadShape::Rect,
        "roundrect" => {
            changes.push("roundrect".to_owned());
            PadShape::Rect
        }
        "circle" => PadShape::Round,
        "oval" => {
            if size.x == size.y {
                PadShape::Round
            } else {
                PadShape::Oblong
            }
        }
        _ => {
            changes.push("customPad".to_owned());
            PadShape::Rect
        }
    };
    let drill = match item.child("drill") {
        Some(drill) => {
            // "(drill oval 1 2)": the smaller width is the hole.
            let values: Vec<f64> = drill
                .args()
                .iter()
                .filter_map(|value| value.atom()?.parse().ok())
                .collect();
            if drill.arg(0) == Some("oval") {
                changes.push("slot".to_owned());
            }
            values.iter().copied().reduce(f64::min).map(nm)
        }
        None => None,
    };
    if kind != "smd" && drill.is_none() {
        return Err("hole without drill");
    }
    if size.x <= 0 || size.y <= 0 {
        return Err("pad without size");
    }
    let stored = Point::new(
        nm(at.number(0).unwrap_or(0.0)),
        nm(at.number(1).unwrap_or(0.0)),
    );
    Ok(Some(PadDef {
        number: if kind == "np_thru_hole" {
            String::new()
        } else {
            number
        },
        at: frame.local(stored),
        size,
        shape,
        drill: if kind == "smd" { None } else { drill },
        plated: kind != "np_thru_hole",
        back,
        paste: kind != "smd" || copper.iter().any(|layer| layer.ends_with(".Paste")),
    }))
}

/// The strokes of a drawing as straight pieces, in stored coordinates.
/// Footprint drawings start with `fp_`, board drawings with `gr_`.
pub(crate) fn strokes(item: &Sexpr) -> Vec<[Point; 2]> {
    let get = |name: &str| item.child(name).and_then(point);
    let kind = item.head().and_then(|head| {
        head.strip_prefix("fp_")
            .or_else(|| head.strip_prefix("gr_"))
    });
    match kind {
        Some("line") => match (get("start"), get("end")) {
            (Some(a), Some(b)) => vec![[a, b]],
            _ => Vec::new(),
        },
        Some("rect") => match (get("start"), get("end")) {
            (Some(a), Some(c)) => {
                let (b, d) = (Point::new(c.x, a.y), Point::new(a.x, c.y));
                vec![[a, b], [b, c], [c, d], [d, a]]
            }
            _ => Vec::new(),
        },
        Some("poly") => {
            let points: Vec<Point> = item
                .child("pts")
                .map(|pts| pts.children("xy").filter_map(point).collect())
                .unwrap_or_default();
            points
                .windows(2)
                .map(|pair| [pair[0], pair[1]])
                .chain(points.last().zip(points.first()).map(|(a, b)| [*a, *b]))
                .collect()
        }
        Some("circle") => match (get("center"), get("end")) {
            (Some(c), Some(e)) => {
                let r = (((e.x - c.x) as f64).powi(2) + ((e.y - c.y) as f64).powi(2)).sqrt();
                let at = |i: i32| {
                    let a = f64::from(i) * std::f64::consts::PI / 18.0;
                    Point::new(
                        c.x + (r * a.cos()).round() as i64,
                        c.y + (r * a.sin()).round() as i64,
                    )
                };
                (0..36).map(|i| [at(i), at(i + 1)]).collect()
            }
            _ => Vec::new(),
        },
        Some("arc") => match (get("start"), get("mid"), get("end")) {
            (Some(a), Some(m), Some(b)) => arc(a, m, b)
                .windows(2)
                .map(|pair| [pair[0], pair[1]])
                .collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// An arc through three points as a line of short pieces, about 10° each.
pub(crate) fn arc(a: Point, m: Point, b: Point) -> Vec<Point> {
    let f = |p: Point| (p.x as f64, p.y as f64);
    let ((ax, ay), (mx, my), (bx, by)) = (f(a), f(m), f(b));
    let d = 2.0 * (ax * (my - by) + mx * (by - ay) + bx * (ay - my));
    if d.abs() < 1.0 {
        return vec![a, b];
    }
    let sq = |x: f64, y: f64| x * x + y * y;
    let cx = (sq(ax, ay) * (my - by) + sq(mx, my) * (by - ay) + sq(bx, by) * (ay - my)) / d;
    let cy = (sq(ax, ay) * (bx - mx) + sq(mx, my) * (ax - bx) + sq(bx, by) * (mx - ax)) / d;
    let r = sq(ax - cx, ay - cy).sqrt();
    let angle = |x: f64, y: f64| (y - cy).atan2(x - cx);
    let (start, middle, end) = (angle(ax, ay), angle(mx, my), angle(bx, by));
    let tau = std::f64::consts::TAU;
    // The sweep from start to end that passes the middle point.
    let mut sweep = (end - start).rem_euclid(tau);
    if (middle - start).rem_euclid(tau) > sweep {
        sweep -= tau;
    }
    let steps = ((sweep.abs() / 10f64.to_radians()).ceil() as usize).max(2);
    let mut points = vec![a];
    for i in 1..steps {
        let t = start + sweep * i as f64 / steps as f64;
        points.push(Point::new(
            (cx + r * t.cos()).round() as i64,
            (cy + r * t.sin()).round() as i64,
        ));
    }
    points.push(b);
    points
}

fn bounds(points: &[Point]) -> Option<[Point; 2]> {
    let min_x = points.iter().map(|p| p.x).min()?;
    let min_y = points.iter().map(|p| p.y).min()?;
    let max_x = points.iter().map(|p| p.x).max()?;
    let max_y = points.iter().map(|p| p.y).max()?;
    Some([Point::new(min_x, min_y), Point::new(max_x, max_y)])
}

/// The pads and drawings of a footprint in TronicCAD's coordinates.
pub(crate) fn convert(
    root: &Sexpr,
    frame: &Frame,
    library: &str,
    name: &str,
    changes: &mut Vec<String>,
) -> Result<Shapes, &'static str> {
    let mut pads = Vec::new();
    for item in root.children("pad") {
        if let Some(converted) = pad(item, frame, changes)? {
            pads.push(converted);
        }
    }
    if pads.is_empty() {
        return Err("no pads");
    }
    let (silk_layer, courtyard_layer, fab_layer) =
        (frame.side("SilkS"), frame.side("CrtYd"), frame.side("Fab"));
    let mut silk = Vec::new();
    let mut courtyard: Vec<Point> = Vec::new();
    let mut fab: Vec<Point> = Vec::new();
    for item in root.args() {
        let pieces: Vec<[Point; 2]> = strokes(item)
            .into_iter()
            .map(|[a, b]| [frame.local(a), frame.local(b)])
            .collect();
        if on_layer(item, &silk_layer) {
            silk.extend(pieces);
        } else if on_layer(item, &courtyard_layer) {
            courtyard.extend(pieces.iter().flatten());
        } else if on_layer(item, &fab_layer) {
            fab.extend(pieces.iter().flatten());
        }
    }
    let pad_corners: Vec<Point> = pads
        .iter()
        .flat_map(|pad| {
            [
                Point::new(pad.at.x - pad.size.x / 2, pad.at.y - pad.size.y / 2),
                Point::new(pad.at.x + pad.size.x / 2, pad.at.y + pad.size.y / 2),
            ]
        })
        .collect();
    // The courtyard must hold every pad, as TronicCAD's checks expect.
    let mut area = bounds(&courtyard).unwrap_or_else(|| {
        bounds(&pad_corners).map_or([Point::new(0, 0); 2], |[a, b]| {
            [
                Point::new(a.x - MARGIN, a.y - MARGIN),
                Point::new(b.x + MARGIN, b.y + MARGIN),
            ]
        })
    });
    if let Some([a, b]) = bounds(&pad_corners) {
        area = [
            Point::new(area[0].x.min(a.x), area[0].y.min(a.y)),
            Point::new(area[1].x.max(b.x), area[1].y.max(b.y)),
        ];
    }
    // A body for the 3D view, from the fabrication outline and the kind of part.
    let body = kicad_body(library, name, bounds(&fab).unwrap_or(area), &pads);
    if root.child("model").is_some() {
        changes.push("model".to_owned());
    }
    changes.sort();
    changes.dedup();
    Ok(Shapes {
        pads,
        silk,
        courtyard: area,
        body,
    })
}

/// Converts a footprint file. `library` is the `.pretty` folder's name.
pub fn import_footprint(
    root: &Sexpr,
    library: &str,
    source: &str,
    license: &str,
) -> Result<ImportedFootprint, &'static str> {
    if !matches!(root.head(), Some("footprint" | "module")) {
        return Err("not a footprint");
    }
    let name = root.arg(0).ok_or("no name")?;
    let mut changes = Vec::new();
    let shapes = convert(root, &Frame::LIBRARY, library, name, &mut changes)?;
    Ok(ImportedFootprint {
        footprint: FootprintDef {
            id: format!("kicad:{library}:{name}"),
            name: format!("{library}:{name}"),
            pads: shapes.pads,
            silk: shapes.silk,
            courtyard: shapes.courtyard,
            provenance: Provenance {
                source: format!("{source} {library}"),
                author: "KiCad Libraries Team and contributors".to_owned(),
                license: license.to_owned(),
                reviewed: false,
                changes: changes.clone(),
            },
            body: shapes.body,
            model: None,
            graphics: Vec::new(),
        },
        changes,
        model: crate::model3d::model_ref(root),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::sexpr::parse;

    fn imported(library: &str, text: &str) -> FootprintDef {
        import_footprint(&parse(text).unwrap(), library, "KiCad", "CC-BY-SA-4.0")
            .unwrap()
            .footprint
    }

    #[test]
    fn kicad_footprints_get_a_body_after_their_kind() {
        // A chip resistor: a dark body between metal end caps, 0.6 mm high.
        let chip = imported(
            "Resistor_SMD",
            r#"(footprint "R_0805_2012Metric"
              (fp_rect (start -1 -0.625) (end 1 0.625) (layer "F.Fab"))
              (pad "1" smd roundrect (at -0.9125 0) (size 1.025 1.4) (layers "F.Cu"))
              (pad "2" smd roundrect (at 0.9125 0) (size 1.025 1.4) (layers "F.Cu")))"#,
        );
        assert_eq!(chip.body.len(), 3, "{:?}", chip.body);
        assert!(chip.body.iter().all(|part| part.height == 600_000));
        assert_eq!(
            chip.body.iter().filter(|part| part.color == METAL).count(),
            2
        );
        let middle = &chip.body[0];
        assert_eq!(middle.size, Point::new(1_200_000, 1_250_000));

        // A DIP: a black body above the board and a lead through every hole.
        let pads: String = (1..=4)
            .map(|n| {
                format!(
                    r#"(pad "{n}" thru_hole circle (at {} {}) (size 1.6 1.6) (drill 0.8) (layers "*.Cu"))"#,
                    if n <= 2 { 0.0 } else { 7.62 },
                    if n <= 2 { (n - 1) as f64 * 2.54 } else { (4 - n) as f64 * 2.54 }
                )
            })
            .collect();
        let dip = imported(
            "Package_DIP",
            &format!(
                r#"(footprint "DIP-4_W7.62mm" (fp_rect (start 0.635 -1.27) (end 6.985 3.81) (layer "F.Fab")) {pads})"#
            ),
        );
        let body = dip.body.iter().find(|part| part.color == BLACK).unwrap();
        assert_eq!((body.z, body.height), (500_000, 3_300_000));
        let leads: Vec<_> = dip.body.iter().filter(|part| part.color == METAL).collect();
        assert_eq!(leads.len(), 4);
        assert!(leads.iter().all(|lead| lead.z < 0), "through the board");

        // A height in the name wins.
        let tall = imported(
            "Capacitor_THT",
            r#"(footprint "C_Rect_L7.0mm_W2.5mm_P5.00mm_H7mm"
              (fp_rect (start -1 -1.25) (end 6 1.25) (layer "F.Fab"))
              (pad "1" thru_hole circle (at 0 0) (size 1.6 1.6) (drill 0.8) (layers "*.Cu"))
              (pad "2" thru_hole circle (at 5 0) (size 1.6 1.6) (drill 0.8) (layers "*.Cu")))"#,
        );
        let top = tall
            .body
            .iter()
            .map(|part| part.z + part.height)
            .max()
            .unwrap();
        assert_eq!(top, 7_000_000);
    }

    #[test]
    fn a_pad_turned_by_a_right_angle_swaps_its_sides() {
        let mut changes = Vec::new();
        let item = parse(r#"(pad "1" smd rect (at 1 2 90) (size 1 2) (layers "F.Cu"))"#).unwrap();
        let turned = pad(&item, &Frame::LIBRARY, &mut changes).unwrap().unwrap();
        assert_eq!(turned.size, Point::new(2_000_000, 1_000_000));
        assert_eq!(turned.at, Point::new(1_000_000, 2_000_000));
        assert!(changes.is_empty());
        let odd = parse(r#"(pad "1" smd rect (at 0 0 45) (size 1 2) (layers "F.Cu"))"#).unwrap();
        pad(&odd, &Frame::LIBRARY, &mut changes).unwrap();
        assert_eq!(changes, ["padAngle"]);
    }

    #[test]
    fn holes_slots_and_bottom_pads() {
        let mut changes = Vec::new();
        let library = Frame::LIBRARY;
        let hole = parse(r#"(pad "" np_thru_hole circle (at 0 0) (size 3 3) (drill 3) (layers "*.Cu" "*.Mask"))"#).unwrap();
        let converted = pad(&hole, &library, &mut changes).unwrap().unwrap();
        assert!(
            converted.number.is_empty() && !converted.plated && converted.drill == Some(3_000_000)
        );
        let slot = parse(
            r#"(pad "2" thru_hole oval (at 0 0) (size 2 3) (drill oval 1 2) (layers "*.Cu"))"#,
        )
        .unwrap();
        assert_eq!(
            pad(&slot, &library, &mut changes).unwrap().unwrap().drill,
            Some(1_000_000)
        );
        let bottom = parse(r#"(pad "3" smd rect (at 0 0) (size 1 1) (layers "B.Cu"))"#).unwrap();
        let bottom = pad(&bottom, &library, &mut changes).unwrap().unwrap();
        assert!(bottom.back && !bottom.paste);
        let contact =
            parse(r#"(pad "4" connect rect (at 0 0) (size 1 1) (layers "F.Cu" "F.Mask"))"#)
                .unwrap();
        let contact = pad(&contact, &library, &mut changes).unwrap().unwrap();
        assert!(!contact.back && !contact.paste && contact.drill.is_none());
        let surface =
            parse(r#"(pad "5" smd rect (at 0 0) (size 1 1) (layers "F.Cu" "F.Paste"))"#).unwrap();
        assert!(
            pad(&surface, &library, &mut changes)
                .unwrap()
                .unwrap()
                .paste
        );
        assert_eq!(changes, ["slot"]);
    }

    /// A part placed by KiCad lands with its pads where KiCad has them, on
    /// both sides and at every right angle.
    #[test]
    fn placed_parts_keep_their_pads_where_kicad_has_them() {
        let at = Point::new(10_000_000, 20_000_000);
        let stored = Point::new(-1_000_000, 430_000);
        for bottom in [false, true] {
            for angle in [0.0, 90.0, -90.0, 180.0, 270.0] {
                let frame = Frame::placed(at, angle, bottom);
                let local = frame.local(stored);
                let placed = tronic_pcb::place_on_board(local, at, frame.rotation, bottom);
                assert_eq!(placed, frame.board(stored), "{bottom} {angle}");
            }
        }
        // KiCad stores a part on the bottom flipped top to bottom: unflipped
        // it is the library's footprint again.
        let frame = Frame::placed(at, 0.0, true);
        assert_eq!(
            frame.local(Point::new(-1_000_000, -430_000)),
            Point::new(-1_000_000, 430_000)
        );
        // KiCad's angle -90 is a quarter turn clockwise.
        assert_eq!(Frame::placed(at, -90.0, false).rotation, Rotation::R90);
    }

    #[test]
    fn an_arc_passes_its_middle_point() {
        let points = arc(
            Point::new(-1_000_000, 0),
            Point::new(0, -1_000_000),
            Point::new(1_000_000, 0),
        );
        assert!(points.len() > 10);
        assert!(points.iter().all(|p| p.y <= 0));
        assert_eq!(points.last(), Some(&Point::new(1_000_000, 0)));
    }
}
