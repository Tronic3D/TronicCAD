//! KiCad footprints (`.kicad_mod`) to TronicCAD footprints.
//!
//! Board coordinates have the Y axis downwards in both programs, so only the
//! unit changes. What cannot be carried over exactly is listed as a change.
//! The same reader takes the copies of footprints stored in a board file,
//! which KiCad keeps unrotated but already flipped for the bottom side.

use tronic_pcb::{FootprintDef, Opening, OpeningLayer, PadDef, PadForm, PadShape, Slot};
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
    pub openings: Vec<Opening>,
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
    let paste = kind != "smd" || copper.iter().any(|layer| layer.ends_with(".Paste"));
    let mut pad = shape_of(item, frame, kind, changes)?;
    if kind != "np_thru_hole" {
        pad.number = number;
    }
    pad.back = back;
    pad.paste = paste;
    Ok(Some(pad))
}

/// Openings in solder mask and paste: pads without copper, one for each layer
/// they are on.
fn openings(
    item: &Sexpr,
    frame: &Frame,
    changes: &mut Vec<String>,
) -> Result<Vec<Opening>, &'static str> {
    let on = layers(item);
    let surface = matches!(item.arg(1), Some("smd" | "connect"));
    if !surface || on.iter().any(|layer| layer.ends_with(".Cu")) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for (layer, name) in [(OpeningLayer::Paste, "Paste"), (OpeningLayer::Mask, "Mask")] {
        for (side, bottom) in [("F", false), ("B", true)] {
            let both = format!("*.{name}");
            if !on.contains(&format!("{side}.{name}").as_str()) && !on.contains(&both.as_str()) {
                continue;
            }
            let area = shape_of(item, frame, "smd", changes)?;
            out.push(Opening {
                layer,
                at: area.at,
                size: area.size,
                shape: area.shape,
                form: area.form,
                extra: area.extra,
                back: bottom != frame.bottom,
            });
        }
    }
    Ok(out)
}

/// Place, form and hole of a pad, without number and on the part's own side.
fn shape_of(
    item: &Sexpr,
    frame: &Frame,
    kind: &str,
    changes: &mut Vec<String>,
) -> Result<PadDef, &'static str> {
    let form = item.arg(2).ok_or("pad without shape")?;
    let at = item.child("at").ok_or("pad without position")?;
    let size = item
        .child("size")
        .and_then(point)
        .ok_or("pad without size")?;
    let mut extras = PadForm::default();
    let shape = match form {
        "rect" => PadShape::Rect,
        "roundrect" => {
            let ratio = item
                .child("roundrect_rratio")
                .and_then(|ratio| ratio.number(0))
                .unwrap_or(0.25)
                .clamp(0.0, 0.5);
            extras.corner = (size.x.min(size.y) as f64 * ratio).round() as i64;
            // Corners cut off at an angle are not drawn.
            if item.child("chamfer").is_some() {
                changes.push("customPad".to_owned());
            }
            PadShape::Rect
        }
        "trapezoid" => {
            // The change of width and height, the one the other way round.
            let delta = item.child("rect_delta").and_then(point);
            let delta = delta.unwrap_or(Point::new(0, 0));
            extras.taper_x = 2 * delta.y;
            extras.taper_y = -2 * delta.x;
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
    let mut slot = None;
    let drill = match item.child("drill") {
        Some(drill) => {
            // "(drill oval 1 2)": a slot, the smaller width is the drill.
            let values: Vec<f64> = drill
                .args()
                .iter()
                .filter_map(|value| value.atom()?.parse().ok())
                .collect();
            if let (Some("oval"), [w, h, ..]) = (drill.arg(0), values.as_slice()) {
                slot = (w != h).then(|| Point::new(nm(*w), nm(*h)));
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
    // The pad's angle on the board, counter-clockwise, as one in TronicCAD's
    // footprint: clockwise, and the other way on the bottom.
    let own = match frame.rotation {
        Rotation::R0 => 0.0,
        Rotation::R90 => 90.0,
        Rotation::R180 => 180.0,
        Rotation::R270 => 270.0,
    };
    let mut clockwise = -at.number(2).unwrap_or(0.0) - own;
    if frame.bottom {
        clockwise = -clockwise;
        extras.taper_y = -extras.taper_y;
    }
    extras.angle = (clockwise * 1000.0).round() as i64;
    let slot = slot.filter(|_| kind != "smd").map(|size| Slot {
        size,
        angle: extras.angle % 360_000,
    });
    let (size, mut extras) = extras.upright(size);
    if shape == PadShape::Round {
        extras = PadForm::default();
    }
    if !extras.fits(size) {
        return Err("pad with an impossible form");
    }
    let mut stored = Point::new(
        nm(at.number(0).unwrap_or(0.0)),
        nm(at.number(1).unwrap_or(0.0)),
    );
    // The copper of a surface pad may lie beside its position, turned with it.
    let offset = item
        .child("drill")
        .and_then(|drill| drill.child("offset"))
        .and_then(point);
    if let (true, Some(offset)) = (kind == "smd", offset) {
        let turned = Frame {
            at: stored,
            angle: at.number(2).unwrap_or(0.0) - frame.angle,
            ..Frame::LIBRARY
        };
        stored = turned.board(offset);
    }
    Ok(PadDef {
        number: String::new(),
        at: frame.local(stored),
        size,
        shape,
        drill: if kind == "smd" { None } else { drill },
        plated: kind != "np_thru_hole",
        back: false,
        paste: true,
        form: extras,
        extra: Vec::new(),
        slot,
    })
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
    changes: &mut Vec<String>,
) -> Result<Shapes, &'static str> {
    let mut pads = Vec::new();
    let mut open = Vec::new();
    for item in root.children("pad") {
        open.extend(openings(item, frame, changes)?);
        if let Some(converted) = pad(item, frame, changes)? {
            pads.push(converted);
        }
    }
    if pads.is_empty() {
        return Err("no pads");
    }
    let (silk_layer, courtyard_layer) = (frame.side("SilkS"), frame.side("CrtYd"));
    let mut silk = Vec::new();
    let mut courtyard: Vec<Point> = Vec::new();
    for item in root.args() {
        let pieces: Vec<[Point; 2]> = strokes(item)
            .into_iter()
            .map(|[a, b]| [frame.local(a), frame.local(b)])
            .collect();
        if on_layer(item, &silk_layer) {
            silk.extend(pieces);
        } else if on_layer(item, &courtyard_layer) {
            courtyard.extend(pieces.iter().flatten());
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
    if root.child("model").is_some() {
        changes.push("model".to_owned());
    }
    changes.sort();
    changes.dedup();
    Ok(Shapes {
        pads,
        silk,
        courtyard: area,
        openings: open,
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
    let shapes = convert(root, &Frame::LIBRARY, &mut changes)?;
    Ok(ImportedFootprint {
        footprint: FootprintDef {
            openings: shapes.openings,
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
            body: Vec::new(),
            model: None,
            graphics: Vec::new(),
        },
        changes,
        model: crate::model3d::model_ref(root),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::sexpr::parse;

    #[test]
    fn a_pad_turned_by_a_right_angle_swaps_its_sides() {
        let mut changes = Vec::new();
        let item = parse(r#"(pad "1" smd rect (at 1 2 90) (size 1 2) (layers "F.Cu"))"#).unwrap();
        let turned = pad(&item, &Frame::LIBRARY, &mut changes).unwrap().unwrap();
        assert_eq!(turned.size, Point::new(2_000_000, 1_000_000));
        assert_eq!(turned.at, Point::new(1_000_000, 2_000_000));
        assert!(changes.is_empty());
        let odd = parse(r#"(pad "1" smd rect (at 0 0 45) (size 1 2) (layers "F.Cu"))"#).unwrap();
        let odd = pad(&odd, &Frame::LIBRARY, &mut changes).unwrap().unwrap();
        assert_eq!(odd.form.angle, -45_000);
        assert!(changes.is_empty());
    }

    /// The corners of a pad as the original program places them on the board.
    fn original(frame: &Frame, at: Point, angle: f64, corners: [(f64, f64); 4]) -> [Point; 4] {
        let (sin, cos) = angle.to_radians().sin_cos();
        let centre = frame.board(at);
        corners.map(|(x, y)| {
            Point::new(
                centre.x + nm(x * cos + y * sin),
                centre.y + nm(-x * sin + y * cos),
            )
        })
    }

    #[test]
    fn trapezoids_lie_as_in_the_original_on_both_sides_and_at_every_angle() {
        for bottom in [false, true] {
            for part in [0.0, 90.0, 180.0, 270.0] {
                for own in [0.0, 30.0, 90.0, 200.0] {
                    let frame = Frame::placed(Point::new(5_000_000, 3_000_000), part, bottom);
                    let angle = part + own;
                    let side = if bottom { "B.Cu" } else { "F.Cu" };
                    let text = format!(
                        r#"(pad "1" smd trapezoid (at 1 2 {angle}) (size 3 2) (rect_delta 0 1) (layers "{side}"))"#
                    );
                    let mut changes = Vec::new();
                    let def = pad(&parse(&text).unwrap(), &frame, &mut changes)
                        .unwrap()
                        .unwrap();
                    // Half a millimetre more at the bottom, less at the top.
                    let expected = original(
                        &frame,
                        Point::new(1_000_000, 2_000_000),
                        angle,
                        [(-1.0, -1.0), (1.0, -1.0), (2.0, 1.0), (-2.0, 1.0)],
                    );
                    let tronic_pcb::geom::Shape::Hull { corners, .. } = def.area() else {
                        panic!("a trapezoid");
                    };
                    for corner in corners {
                        let local = Point::new(corner.0.round() as i64, corner.1.round() as i64);
                        let there = tronic_schematic::geometry::place(
                            local,
                            frame.at,
                            frame.rotation,
                            bottom,
                        );
                        assert!(
                            expected
                                .iter()
                                .any(|p| (p.x - there.x).abs() < 5 && (p.y - there.y).abs() < 5),
                            "{bottom} {part} {own}: {there:?} not in {expected:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn rounded_corners_keep_their_radius() {
        let mut changes = Vec::new();
        let item = parse(r#"(pad "1" smd roundrect (at 0 0) (size 1 2) (layers "F.Cu") (roundrect_rratio 0.25))"#).unwrap();
        let rounded = pad(&item, &Frame::LIBRARY, &mut changes).unwrap().unwrap();
        assert_eq!(rounded.form.corner, 250_000);
        assert!(changes.is_empty());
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
        let slot = pad(&slot, &library, &mut changes).unwrap().unwrap();
        assert_eq!(slot.drill, Some(1_000_000));
        assert_eq!(slot.slot.unwrap().size, Point::new(1_000_000, 2_000_000));
        let divided = parse(
            r#"(pad "" smd roundrect (at 1 0) (size 1 2) (layers "F.Paste") (roundrect_rratio 0.25))"#,
        )
        .unwrap();
        assert!(pad(&divided, &library, &mut changes).unwrap().is_none());
        let open = openings(&divided, &library, &mut changes).unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!((open[0].layer, open[0].back), (OpeningLayer::Paste, false));
        assert_eq!(open[0].form.corner, 250_000);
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
        assert!(changes.is_empty());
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

    #[test]
    fn a_surface_pad_lies_where_its_offset_puts_it() {
        let item = crate::sexpr::parse(
            r#"(pad "1" smd rect (at 1 2 90) (size 2 1) (drill (offset 0.5 0)) (layers "F.Cu"))"#,
        )
        .unwrap();
        let read = pad(&item, &Frame::LIBRARY, &mut Vec::new())
            .unwrap()
            .unwrap();
        // Half a millimetre to the right, turned counter-clockwise: up.
        assert_eq!(read.at, Point::new(1_000_000, 1_500_000));
        assert_eq!(read.drill, None);
    }
}
