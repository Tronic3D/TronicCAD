//! Persistent board data. All lengths in nanometres.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use thiserror::Error;
use tronic_schematic::{ElementId, Point, Provenance, Rotation};

use crate::geom::Shape;

pub const MM: i64 = 1_000_000;
pub const ALLOWED_LAYER_COUNTS: [u8; 5] = [1, 2, 4, 6, 8];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PadShape {
    Rect,
    Round,
    Oblong,
}

/// What makes a pad differ from its plain shape. All of it is left out of
/// files where it is zero, so that plain pads are stored as ever, and older
/// versions read a pad with extras as its plain shape.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PadForm {
    /// Radius of the corners of a rectangular pad, in nanometres.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub corner: i64,
    /// Of a rectangular pad: how much wider the bottom is than the top, in
    /// nanometres. The size is the middle between both.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub taper_x: i64,
    /// How much higher the right side is than the left.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub taper_y: i64,
    /// Turned about its position, clockwise, in thousandths of a degree.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angle: i64,
}

impl PadForm {
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    /// Whether these extras fit a pad of this size.
    pub fn fits(&self, size: Point) -> bool {
        let half = size.x.min(size.y) / 2;
        (0..=half).contains(&self.corner)
            && self.taper_x.abs() < 2 * size.x
            && self.taper_y.abs() < 2 * size.y
            && self.angle.abs() <= 360_000
    }

    /// The same pad with its sides swapped, as after a quarter turn clockwise.
    pub fn quarter_turn(self) -> Self {
        Self {
            taper_x: self.taper_y,
            taper_y: -self.taper_x,
            ..self
        }
    }

    /// The same pad mirrored left to right.
    pub fn mirrored(self) -> Self {
        Self {
            taper_y: -self.taper_y,
            angle: -self.angle,
            ..self
        }
    }

    /// Size and form with the angle brought within 45 degrees either way;
    /// whole quarter turns go into the sides.
    pub fn upright(mut self, mut size: Point) -> (Point, Self) {
        self.angle = (self.angle + 180_000).rem_euclid(360_000) - 180_000;
        let quarters = (self.angle.abs() + 44_999) / 90_000 * self.angle.signum();
        self.angle -= quarters * 90_000;
        for _ in 0..quarters.rem_euclid(4) {
            size = Point::new(size.y, size.x);
            self = self.quarter_turn();
        }
        (size, self)
    }
}

fn is_zero(value: &i64) -> bool {
    *value == 0
}

/// The area of a pad. Extras that do not fit the pad are cut back, so that
/// damaged data still gives a sound shape.
pub fn pad_area(at: Point, size: Point, shape: PadShape, form: PadForm) -> Shape {
    let angle = form.angle as f64 / 1000.0;
    match shape {
        PadShape::Round => Shape::circle(at, size.x),
        PadShape::Oblong => Shape::oblong(at, size).rotated(at, angle),
        PadShape::Rect => {
            let limit =
                |value: i64, side: i64| value.clamp(-(2 * side * 9 / 10), 2 * side * 9 / 10);
            let taper = Point::new(limit(form.taper_x, size.x), limit(form.taper_y, size.y));
            let tapered = taper != Point::new(0, 0);
            let half = size.x.min(size.y) / 2;
            if !tapered && form.corner >= half && half > 0 {
                return Shape::oblong(at, size).rotated(at, angle);
            }
            if !tapered && form.corner <= 0 {
                return Shape::rect(at, size).rotated(at, angle);
            }
            // The shorter sides of a trapezoid leave less room for corners.
            let room = (size.x - taper.x.abs() / 2).min(size.y - taper.y.abs() / 2) * 2 / 5;
            let most = if tapered { room.max(0) } else { half };
            Shape::quad(at, size, taper, form.corner.clamp(0, most)).rotated(at, angle)
        }
    }
}

fn moved(polygon: &[Point], at: Point) -> Vec<Point> {
    polygon
        .iter()
        .map(|p| Point::new(p.x + at.x, p.y + at.y))
        .collect()
}

fn pad_areas(area: Shape, at: Point, extra: &[Vec<Point>]) -> Vec<Shape> {
    let mut out = vec![area];
    for polygon in extra {
        out.extend(crate::geom::polygon_pieces(&moved(polygon, at)));
    }
    out
}

fn hole_ends(at: Point, drill: i64, slot: Option<Slot>) -> (Point, Point) {
    slot.map_or((at, at), |slot| slot.ends(at, drill))
}

/// Copper around a hole. Of a composed pad, the area that holds it best counts.
fn ring_of(
    area: Shape,
    at: Point,
    extra: &[Vec<Point>],
    (a, b): (Point, Point),
    drill: i64,
) -> f64 {
    extra
        .iter()
        .map(|polygon| {
            let polygon = moved(polygon, at);
            crate::geom::polygon_depth(a, &polygon).min(crate::geom::polygon_depth(b, &polygon))
        })
        .fold(area.depth_of(a).min(area.depth_of(b)), f64::max)
        - drill as f64 / 2.0
}

fn bounds_of(area: Shape, at: Point, extra: &[Vec<Point>]) -> (f64, f64, f64, f64) {
    extra
        .iter()
        .flatten()
        .map(|p| ((p.x + at.x) as f64, (p.y + at.y) as f64))
        .fold(area.bounds(), |(x0, y0, x1, y1), (x, y)| {
            (x0.min(x), y0.min(y), x1.max(x), y1.max(y))
        })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PadDef {
    /// Matches the pin number of the symbol. Empty for mounting holes.
    pub number: String,
    pub at: Point,
    /// Width and height. For round pads the width is the diameter.
    pub size: Point,
    pub shape: PadShape,
    /// Through-hole pads have a drill; pads without one are surface mounted.
    pub drill: Option<i64>,
    /// Whether a hole has a copper sleeve. Only meaningful with a drill:
    /// a surface pad is always copper, see [`PadDef::has_copper`].
    #[serde(default = "plated_default")]
    pub plated: bool,
    /// A surface pad on the other side of the part, such as the back row
    /// of a card edge.
    #[serde(default, skip_serializing_if = "is_false")]
    pub back: bool,
    /// Whether solder paste goes on a surface pad. Card edge contacts have none.
    #[serde(default = "plated_default", skip_serializing_if = "is_true")]
    pub paste: bool,
    #[serde(flatten)]
    pub form: PadForm,
    /// Further copper of a pad composed of several shapes: simple polygons
    /// relative to `at`, joined with the shape above. They do not turn with
    /// the angle of the form.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<Vec<Point>>,
    /// Makes the hole a slot as wide as `drill`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<Slot>,
}

/// The length and direction of a slot. Its width is the drill of the pad, so
/// that whoever reads only the drill still has the right tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    /// Width and height; the longer side is the length of the slot.
    pub size: Point,
    /// Turned about the middle of the pad, in thousandths of a degree clockwise.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angle: i64,
}

impl Slot {
    /// The same slot after a quarter turn clockwise.
    fn quarter_turn(self) -> Self {
        Self {
            size: Point::new(self.size.y, self.size.x),
            ..self
        }
    }

    fn mirrored(self) -> Self {
        Self {
            angle: -self.angle,
            ..self
        }
    }

    /// Where the drill starts and ends, for a slot around `at`.
    pub fn ends(&self, at: Point, drill: i64) -> (Point, Point) {
        let half = (self.size.x.max(self.size.y) - drill).max(0) as f64 / 2.0;
        let mut angle = (self.angle as f64 / 1000.0).to_radians();
        if self.size.y > self.size.x {
            angle += std::f64::consts::FRAC_PI_2;
        }
        let (dx, dy) = (
            (half * angle.cos()).round() as i64,
            (half * angle.sin()).round() as i64,
        );
        (
            Point::new(at.x - dx, at.y - dy),
            Point::new(at.x + dx, at.y + dy),
        )
    }
}

/// An opening in solder mask or paste that is no pad of its own, such as the
/// divided paste on the thermal pad of a QFN.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opening {
    pub layer: OpeningLayer,
    pub at: Point,
    pub size: Point,
    pub shape: PadShape,
    #[serde(flatten)]
    pub form: PadForm,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<Vec<Point>>,
    /// On the other side than the part.
    #[serde(default, skip_serializing_if = "is_false")]
    pub back: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningLayer {
    Paste,
    Mask,
}

impl Opening {
    /// The opening as a surface pad, to place and draw it like one.
    fn as_pad(&self) -> PadDef {
        PadDef {
            number: String::new(),
            at: self.at,
            size: self.size,
            shape: self.shape,
            drill: None,
            plated: true,
            back: self.back,
            paste: true,
            form: self.form,
            extra: self.extra.clone(),
            slot: None,
        }
    }

    /// What makes the opening unusable, if anything.
    pub fn problem(&self) -> Option<&'static str> {
        self.as_pad().problem()
    }
}

/// The most polygons and corners a composed pad may have.
const MAX_EXTRA: usize = 64;
const MAX_EXTRA_POINTS: usize = 500;

impl PadDef {
    /// The plain shape of the pad in the coordinates of the footprint,
    /// without further copper.
    pub fn area(&self) -> Shape {
        pad_area(self.at, self.size, self.shape, self.form)
    }

    /// All copper of the pad, in convex pieces.
    pub fn areas(&self) -> Vec<Shape> {
        pad_areas(self.area(), self.at, &self.extra)
    }

    /// (min x, min y, max x, max y) of all copper.
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        bounds_of(self.area(), self.at, &self.extra)
    }

    /// What makes the pad unusable, if anything.
    pub fn problem(&self) -> Option<&'static str> {
        if self.size.x <= 0 || self.size.y <= 0 || self.drill.is_some_and(|drill| drill <= 0) {
            return Some("has no size");
        }
        if !self.form.fits(self.size) {
            return Some("has an impossible form");
        }
        if self
            .slot
            .is_some_and(|slot| slot.size.x <= 0 || slot.size.y <= 0 || slot.angle.abs() > 360_000)
        {
            return Some("has an impossible slot");
        }
        let sound = self.extra.len() <= MAX_EXTRA
            && self.extra.iter().all(|polygon| {
                polygon.len() <= MAX_EXTRA_POINTS && !crate::geom::polygon_is_invalid(polygon)
            });
        (!sound).then_some("has an unusable extra area")
    }

    /// The room for the drill and, along a slot, its way: how far the copper
    /// reaches beyond the hole at its narrowest. None without a hole.
    pub fn ring(&self) -> Option<f64> {
        let drill = self.drill?;
        Some(ring_of(
            self.area(),
            self.at,
            &self.extra,
            hole_ends(self.at, drill, self.slot),
            drill,
        ))
    }

    /// Whether the pad carries copper. A bare mounting hole does not; a
    /// surface pad always does, even if its file says `plated: false`, as
    /// the converted base library does for every surface pad.
    pub fn has_copper(&self) -> bool {
        self.plated || self.drill.is_none()
    }
}

fn plated_default() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(value: &bool) -> bool {
    !*value
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_true(value: &bool) -> bool {
    *value
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintDef {
    pub id: String,
    pub name: String,
    pub pads: Vec<PadDef>,
    /// Silkscreen strokes as pairs of points.
    pub silk: Vec<[Point; 2]>,
    /// Keep-out area of the part, corners relative to its origin.
    pub courtyard: [Point; 2],
    pub provenance: Provenance,
    /// The part's 3D shape, built from simple bodies.
    #[serde(default)]
    pub body: Vec<BodyPart>,
    /// A model imported by the user, used instead of the bodies.
    #[serde(default)]
    pub model: Option<Arc<ImportedModel>>,
    /// The drawing as made in the footprint editor. When there is one, `silk`
    /// and `courtyard` are made from it (`crate::footprint_graphics`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub graphics: Vec<FootprintGraphic>,
    /// Openings in solder mask and paste beside those of the pads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openings: Vec<Opening>,
}

/// The layer a drawing of a footprint lies on, seen from the top side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FootprintLayer {
    /// Printed on the board.
    Silk,
    /// The outline of the part for assembly drawings; not printed.
    Fab,
    /// The area the part needs, kept free of other parts.
    Courtyard,
}

/// The shape of a drawing of a footprint, in nanometres relative to its origin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FootprintShape {
    /// A polyline.
    Line { points: Vec<Point> },
    Rect {
        a: Point,
        b: Point,
        #[serde(default)]
        filled: bool,
    },
    Circle {
        center: Point,
        radius: i64,
        #[serde(default)]
        filled: bool,
    },
    /// From `start_deg` to `end_deg` with growing angle; Y points down.
    Arc {
        center: Point,
        radius: i64,
        start_deg: i32,
        end_deg: i32,
    },
    Polygon {
        points: Vec<Point>,
        #[serde(default)]
        filled: bool,
    },
    /// One line of text, centred above `at`.
    Text {
        at: Point,
        text: String,
        height: i64,
    },
}

/// One drawing of a footprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintGraphic {
    pub layer: FootprintLayer,
    /// Stroke width.
    pub width: i64,
    pub shape: FootprintShape,
}

impl FootprintDef {
    /// Only holes or marks without pin numbers, such as a mounting hole: it
    /// belongs to the board alone, not to the schematic.
    pub fn is_mechanical(&self) -> bool {
        !self.pads.is_empty() && self.pads.iter().all(|pad| pad.number.is_empty())
    }

    /// The bodies that are the part's 3D shape. Footprints of the base
    /// library and of imports have a 3D model or none at all: earlier
    /// versions stored a body guessed from their name, which nothing shows.
    pub fn solids(&self) -> &[BodyPart] {
        let guessed = ["lib:", "kicad:", "easyeda:"]
            .iter()
            .any(|prefix| self.id.starts_with(prefix));
        if guessed {
            &[]
        } else {
            &self.body
        }
    }

    /// Whether the part has a 3D shape: an imported model or its own bodies.
    pub fn has_3d(&self) -> bool {
        self.model.is_some() || !self.solids().is_empty()
    }

    /// Whether a numbered pad is held by a hole alone. Holes inside a surface
    /// pad of the same number, as under a thermal pad, do not count.
    pub fn is_through_hole(&self) -> bool {
        let surface: HashSet<&str> = self
            .pads
            .iter()
            .filter(|pad| pad.drill.is_none())
            .map(|pad| pad.number.as_str())
            .collect();
        self.pads.iter().any(|pad| {
            pad.drill.is_some()
                && pad.plated
                && !pad.number.is_empty()
                && !surface.contains(pad.number.as_str())
        })
    }

    /// One pad for each number, the largest, in the order of the footprint.
    pub fn main_pads(&self) -> Vec<&PadDef> {
        let mut out: Vec<&PadDef> = Vec::new();
        let mut places: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        let size = |pad: &PadDef| i128::from(pad.size.x) * i128::from(pad.size.y);
        for pad in self.pads.iter().filter(|pad| !pad.number.is_empty()) {
            match places.get(pad.number.as_str()) {
                Some(&place) if size(pad) > size(out[place]) => out[place] = pad,
                Some(_) => {}
                None => {
                    places.insert(&pad.number, out.len());
                    out.push(pad);
                }
            }
        }
        out
    }

    /// The number all pads share, if there is only one: a mounting hole, a
    /// test point. Such a footprint has nothing standing on the board.
    pub fn only_pad_number(&self) -> Option<&str> {
        let mut numbers = self
            .pads
            .iter()
            .map(|pad| pad.number.as_str())
            .filter(|number| !number.is_empty());
        let first = numbers.next()?;
        numbers.all(|number| number == first).then_some(first)
    }

    /// The pad a pin belongs to: the one with its number. A part with a
    /// single pin on a footprint with a single pad number needs no equal
    /// numbers: a mounting hole's symbol may call its pin MP, the footprint
    /// its pad 1. `pins` is how many pins the part has.
    pub fn pad_of_pin<'a>(&'a self, pin: &'a str, pins: usize) -> Option<&'a str> {
        if self.pads.iter().any(|pad| pad.number == pin) {
            return Some(pin);
        }
        self.only_pad_number().filter(|_| pins == 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyKind {
    Box,
    /// Standing on the board: the axis points up, `size.x` is the diameter.
    Cylinder,
    /// Lying on the board along the footprint's X axis: `size.x` is the
    /// length, `height` the diameter. Wires of axial parts.
    Rod,
    /// The body of an axial resistor: lying like a rod, with colour rings
    /// for the part's value (`bands` is 4 or 5). `color` is the body colour.
    ColorCode {
        bands: u8,
    },
}

/// The side of a footprint a lead points to, in footprint coordinates
/// (Y downwards): left is -X, right +X, top -Y, bottom +Y.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// The finer form of a body part inside its box. Older versions do not know
/// it and draw the plain `kind` (a box), so a part never goes missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BodyShape {
    /// A moulded body whose top edges are bevelled by `chamfer` all round.
    Chamfered { chamfer: i64 },
    /// A gull-wing lead: it leaves the body at the top of the box on the
    /// side away from `outward`, bends down and ends in a flat foot of
    /// length `foot` on the board. `thickness` is the metal thickness.
    GullWing {
        outward: Side,
        thickness: i64,
        foot: i64,
    },
    /// A solder ball filling its box (ball grid arrays).
    Ball,
}

/// One simple body of a part. Z counts from the mounting surface of the board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BodyPart {
    pub kind: BodyKind,
    pub center: Point,
    pub size: Point,
    pub z: i64,
    pub height: i64,
    pub color: [u8; 3],
    /// The finer form, if the part has one; `kind` is then `Box`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<BodyShape>,
}

/// The colour a model has where its file gives none.
pub const MODEL_GREY: [u8; 3] = [170, 170, 180];

/// From triangle `first` on, a model has this colour, up to the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelColor {
    pub first: u32,
    pub color: [u8; 3],
}

/// Triangles of an imported model, flat as x, y, z per corner, in file units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportedModel {
    pub name: String,
    pub positions: Vec<f32>,
    /// File units to millimetres.
    pub scale: f32,
    /// Lifts the model above the board, in millimetres.
    pub z_offset: f32,
    /// The colours of its faces as read from the file, in runs of
    /// triangles; empty for a model without colours, shown grey.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<ModelColor>,
}

// Models hold floats but never NaN: the importer rejects them.
impl Eq for ImportedModel {}

/// Mechanical data of a board. All lengths in nanometres.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mechanics {
    pub thickness: i64,
    pub part_clearance: i64,
    pub max_height_top: Option<i64>,
    pub max_height_bottom: Option<i64>,
}

impl Default for Mechanics {
    fn default() -> Self {
        Self {
            thickness: 1_600_000,
            part_clearance: 250_000,
            max_height_top: None,
            max_height_bottom: None,
        }
    }
}

/// A placed part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintInstance {
    pub id: ElementId,
    pub reference: String,
    pub value: String,
    pub footprint: String,
    pub at: Point,
    pub rotation: Rotation,
    pub bottom: bool,
    /// Pad number to net name, from the netlist.
    pub pad_nets: BTreeMap<String, String>,
    /// Fixed in place, as the header of a board template: it cannot be
    /// moved, turned or flipped until it is unlocked.
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// Where the reference sits on the silkscreen when the user moved it: the
    /// bottom centre of the text, from `at`. None puts it above the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_at: Option<Point>,
    /// The part in the schematic, so that it is found again after its
    /// reference changed. None on boards from before and for parts of the
    /// board alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<ElementId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    pub id: ElementId,
    pub net: String,
    pub layer: u8,
    pub a: Point,
    pub b: Point,
    pub width: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Via {
    pub id: ElementId,
    pub net: String,
    pub at: Point,
    pub drill: i64,
    pub diameter: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Zone {
    pub id: ElementId,
    pub net: String,
    pub layer: u8,
    pub outline: Vec<Point>,
}

/// The layers that carry drawings rather than copper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawLayer {
    SilkTop,
    SilkBottom,
    /// Openings in the solder mask.
    MaskTop,
    MaskBottom,
    /// Solder paste beyond the pads.
    PasteTop,
    PasteBottom,
    /// Mechanical notes such as cut-outs, fixing or folding lines.
    Mechanical,
    /// Dimensions and notes for people; not manufactured.
    Documentation,
    /// No copper may be placed inside, on any layer. Checked by the DRC.
    Keepout,
    /// Text and graphics in copper without a net, on the outer layers.
    /// Checked by the DRC; zones and the router keep clear of them.
    CopperTop,
    CopperBottom,
}

impl DrawLayer {
    pub const ALL: [DrawLayer; 11] = [
        DrawLayer::SilkTop,
        DrawLayer::SilkBottom,
        DrawLayer::MaskTop,
        DrawLayer::MaskBottom,
        DrawLayer::PasteTop,
        DrawLayer::PasteBottom,
        DrawLayer::Mechanical,
        DrawLayer::Documentation,
        DrawLayer::Keepout,
        DrawLayer::CopperTop,
        DrawLayer::CopperBottom,
    ];

    /// Layers of the bottom side only exist on boards with two copper layers or more.
    pub fn is_bottom(self) -> bool {
        matches!(
            self,
            DrawLayer::SilkBottom
                | DrawLayer::MaskBottom
                | DrawLayer::PasteBottom
                | DrawLayer::CopperBottom
        )
    }

    pub fn is_copper(self) -> bool {
        matches!(self, DrawLayer::CopperTop | DrawLayer::CopperBottom)
    }

    /// The copper layer a copper drawing lies on: 0 on top, the last layer below.
    pub fn copper_layer(self, copper_layers: u8) -> Option<u8> {
        match self {
            DrawLayer::CopperTop => Some(0),
            // A board with one layer has no bottom copper.
            DrawLayer::CopperBottom if copper_layers >= 2 => Some(copper_layers - 1),
            _ => None,
        }
    }
}

/// What a drawing is. Lengths in nanometres, like the board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DrawShape {
    /// An open line through the points.
    Line {
        points: Vec<Point>,
    },
    /// A closed area.
    Polygon {
        points: Vec<Point>,
    },
    Rect {
        a: Point,
        b: Point,
    },
    Circle {
        center: Point,
        radius: i64,
    },
    /// One line of text, centred on `at` at its baseline.
    Text {
        at: Point,
        text: String,
        height: i64,
    },
    /// A filled graphic, from an SVG file: pieces of outer contour and holes.
    Graphic {
        shapes: Vec<Vec<Vec<Point>>>,
    },
}

/// A line, area or text on a non-copper layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drawing {
    pub id: ElementId,
    pub layer: DrawLayer,
    pub shape: DrawShape,
    /// Stroke width of lines and outlines, and of the letters of text.
    pub width: i64,
    /// Closed shapes filled rather than outlined. Keepouts always count as filled.
    #[serde(default)]
    pub filled: bool,
    /// Copper drawings only: the solder mask is opened over them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mask_open: bool,
}

/// Points of a circle drawn as a polygon.
const CIRCLE_STEPS: usize = 36;

impl DrawShape {
    /// The area of a closed shape as a polygon; None for lines and text.
    pub fn area(&self) -> Option<Vec<Point>> {
        match self {
            DrawShape::Polygon { points } => Some(points.clone()),
            DrawShape::Rect { a, b } => Some(vec![
                Point::new(a.x, a.y),
                Point::new(b.x, a.y),
                Point::new(b.x, b.y),
                Point::new(a.x, b.y),
            ]),
            DrawShape::Circle { center, radius } => Some(
                (0..CIRCLE_STEPS)
                    .map(|step| {
                        let angle = step as f64 / CIRCLE_STEPS as f64 * std::f64::consts::TAU;
                        Point::new(
                            center.x + (*radius as f64 * angle.cos()).round() as i64,
                            center.y + (*radius as f64 * angle.sin()).round() as i64,
                        )
                    })
                    .collect(),
            ),
            DrawShape::Line { .. } | DrawShape::Text { .. } | DrawShape::Graphic { .. } => None,
        }
    }

    /// Every point that defines the shape, for moving it.
    pub fn points_mut(&mut self) -> Vec<&mut Point> {
        match self {
            DrawShape::Line { points } | DrawShape::Polygon { points } => {
                points.iter_mut().collect()
            }
            DrawShape::Rect { a, b } => vec![a, b],
            DrawShape::Circle { center, .. } => vec![center],
            DrawShape::Text { at, .. } => vec![at],
            DrawShape::Graphic { shapes } => shapes.iter_mut().flatten().flatten().collect(),
        }
    }
}

/// Limits for the check and defaults for new copper. These are presets,
/// not the capabilities of a particular manufacturer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignRules {
    pub min_clearance: i64,
    pub min_track_width: i64,
    pub track_width: i64,
    pub via_drill: i64,
    pub via_diameter: i64,
    pub min_drill: i64,
    pub max_drill: i64,
    pub min_annular_ring: i64,
    pub min_hole_spacing: i64,
    pub edge_clearance: i64,
    pub mask_margin: i64,
    /// Smallest via drill, where it differs from `min_drill` (holes of pads).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_via_drill: Option<i64>,
    /// Smallest ring around a via, where it differs from `min_annular_ring`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_via_annular_ring: Option<i64>,
}

impl DesignRules {
    /// Smallest drill of a via.
    pub fn via_drill_minimum(&self) -> i64 {
        self.min_via_drill.unwrap_or(self.min_drill)
    }

    /// Smallest ring around a via.
    pub fn via_ring_minimum(&self) -> i64 {
        self.min_via_annular_ring.unwrap_or(self.min_annular_ring)
    }
}

impl Default for DesignRules {
    fn default() -> Self {
        Self {
            min_clearance: 200_000,
            min_track_width: 200_000,
            track_width: 250_000,
            via_drill: 300_000,
            via_diameter: 600_000,
            min_drill: 300_000,
            max_drill: 6_300_000,
            min_annular_ring: 130_000,
            min_hole_spacing: 250_000,
            edge_clearance: 300_000,
            mask_margin: 50_000,
            min_via_drill: None,
            min_via_annular_ring: None,
        }
    }
}

/// A complete board. Lists are shared between undo states.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    pub next_id: ElementId,
    pub copper_layers: u8,
    pub rules: DesignRules,
    /// Closed polygon. Empty until the user draws one.
    pub outline: Vec<Point>,
    pub footprints: Arc<Vec<FootprintInstance>>,
    pub tracks: Arc<Vec<Track>>,
    pub vias: Arc<Vec<Via>>,
    pub zones: Arc<Vec<Zone>>,
    /// Lines, areas and text on silkscreen, mask, paste and the other
    /// non-copper layers. Optional in the file: older versions skip them.
    #[serde(default, skip_serializing_if = "drawings_empty")]
    pub drawings: Arc<Vec<Drawing>>,
    pub footprint_defs: BTreeMap<String, Arc<FootprintDef>>,
    #[serde(default)]
    pub mechanics: Mechanics,
    /// The manufacturer profile the rules were last set from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<AppliedProfile>,
}

/// Which manufacturer profile was applied, and the values it set then.
/// Comparing them with the board shows later changes by hand; comparing
/// the revision with the shipped profile shows an update of its values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppliedProfile {
    pub id: String,
    pub name: String,
    pub manufacturer: String,
    pub source: String,
    /// Day the values were read from the source, `YYYY-MM-DD`.
    pub retrieved: String,
    pub revision: u32,
    /// Shipped with TronicCAD, as opposed to the user's own.
    pub builtin: bool,
    /// A person checked the values against the source.
    pub reviewed: bool,
    pub rules: DesignRules,
    pub layers: Option<u8>,
    pub thickness: Option<i64>,
}

impl AppliedProfile {
    /// The board's rules, layers or thickness differ from what the profile set.
    pub fn changed_on(&self, board: &Board) -> bool {
        self.rules != board.rules
            || self
                .layers
                .is_some_and(|layers| layers != board.copper_layers)
            || self
                .thickness
                .is_some_and(|thickness| thickness != board.mechanics.thickness)
    }
}

fn drawings_empty(drawings: &Arc<Vec<Drawing>>) -> bool {
    drawings.is_empty()
}

impl Default for Board {
    fn default() -> Self {
        Self {
            next_id: 1,
            copper_layers: 2,
            rules: DesignRules::default(),
            outline: Vec::new(),
            footprints: Arc::new(Vec::new()),
            tracks: Arc::new(Vec::new()),
            vias: Arc::new(Vec::new()),
            zones: Arc::new(Vec::new()),
            drawings: Arc::new(Vec::new()),
            footprint_defs: BTreeMap::new(),
            mechanics: Mechanics::default(),
            profile: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("board is inconsistent: {0}")]
pub struct InvalidBoard(pub String);

/// Which copper layers something occupies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadLayers {
    Single(u8),
    All,
}

/// A pad in board coordinates, with its net resolved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResolvedPad {
    pub instance: ElementId,
    pub reference: String,
    pub number: String,
    pub net: Option<String>,
    pub at: Point,
    pub size: Point,
    pub shape: PadShape,
    #[serde(flatten)]
    pub form: PadForm,
    /// Further copper, relative to `at`, as it lies on the board.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<Vec<Point>>,
    pub drill: Option<i64>,
    /// Makes the hole a slot, as it lies on the board.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<Slot>,
    /// Whether the pad carries copper; false only for a bare hole.
    pub plated: bool,
    pub paste: bool,
    /// Copper layer of a surface pad, None for through-hole.
    pub layer: Option<u8>,
    /// The side the pad is on; for through-hole pads the side of the part.
    pub bottom: bool,
}

impl ResolvedPad {
    /// The plain shape of the pad on the board, without further copper.
    pub fn area(&self) -> Shape {
        pad_area(self.at, self.size, self.shape, self.form)
    }

    /// Where the drill starts and ends, the same point for a round hole.
    pub fn hole_ends(&self) -> Option<(Point, Point)> {
        self.drill.map(|drill| hole_ends(self.at, drill, self.slot))
    }

    /// The area of the hole.
    pub fn hole(&self) -> Option<Shape> {
        let (a, b) = self.hole_ends()?;
        Some(Shape::track(a, b, self.drill?))
    }

    /// See [`PadDef::ring`].
    pub fn ring(&self) -> Option<f64> {
        let ends = self.hole_ends()?;
        Some(ring_of(
            self.area(),
            self.at,
            &self.extra,
            ends,
            self.drill?,
        ))
    }

    /// Further copper in board coordinates.
    pub fn extra_on_board(&self) -> impl Iterator<Item = Vec<Point>> + '_ {
        self.extra.iter().map(|polygon| moved(polygon, self.at))
    }

    /// (min x, min y, max x, max y) of all copper.
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        bounds_of(self.area(), self.at, &self.extra)
    }

    pub fn layers(&self) -> PadLayers {
        match self.layer {
            Some(layer) => PadLayers::Single(layer),
            None => PadLayers::All,
        }
    }
}

/// Footprint space to board space: mirror for the bottom side, rotate, translate.
pub fn place_on_board(local: Point, at: Point, rotation: Rotation, bottom: bool) -> Point {
    tronic_schematic::geometry::place(local, at, rotation, bottom)
}

impl Board {
    pub fn bottom_layer(&self) -> u8 {
        self.copper_layers.saturating_sub(1)
    }

    /// All pads with their position, orientation and net on the board.
    pub fn resolved_pads(&self) -> Vec<ResolvedPad> {
        let mut out = Vec::new();
        for instance in self.footprints.iter() {
            let Some(definition) = self.footprint_defs.get(&instance.footprint) else {
                continue;
            };
            out.extend(
                definition
                    .pads
                    .iter()
                    .map(|pad| self.resolve(instance, pad)),
            );
        }
        out
    }

    /// The openings in solder mask and paste of all parts, as pads on the
    /// board: they have a place, a side and a shape, but no copper of their own.
    pub fn resolved_openings(&self) -> Vec<(OpeningLayer, ResolvedPad)> {
        self.footprints
            .iter()
            .filter_map(|instance| {
                let definition = self.footprint_defs.get(&instance.footprint)?;
                Some((instance, definition))
            })
            .flat_map(|(instance, definition)| {
                definition
                    .openings
                    .iter()
                    .map(|opening| (opening.layer, self.resolve(instance, &opening.as_pad())))
            })
            .collect()
    }

    /// A pad of a part as it lies on the board.
    fn resolve(&self, instance: &FootprintInstance, pad: &PadDef) -> ResolvedPad {
        let mut size = pad.size;
        let mut form = if instance.bottom {
            pad.form.mirrored()
        } else {
            pad.form
        };
        let mut slot = if instance.bottom {
            pad.slot.map(Slot::mirrored)
        } else {
            pad.slot
        };
        let quarters = match instance.rotation {
            Rotation::R0 => 0,
            Rotation::R90 => 1,
            Rotation::R180 => 2,
            Rotation::R270 => 3,
        };
        for _ in 0..quarters {
            size = Point::new(size.y, size.x);
            form = form.quarter_turn();
            slot = slot.map(Slot::quarter_turn);
        }
        let extra = pad
            .extra
            .iter()
            .map(|polygon| {
                polygon
                    .iter()
                    .map(|p| {
                        place_on_board(*p, Point::new(0, 0), instance.rotation, instance.bottom)
                    })
                    .collect()
            })
            .collect();
        let bottom = instance.bottom != (pad.back && pad.drill.is_none());
        let layer = pad
            .drill
            .is_none()
            .then(|| if bottom { self.bottom_layer() } else { 0 });
        ResolvedPad {
            instance: instance.id,
            reference: instance.reference.clone(),
            number: pad.number.clone(),
            net: instance.pad_nets.get(&pad.number).cloned(),
            at: place_on_board(pad.at, instance.at, instance.rotation, instance.bottom),
            size,
            shape: pad.shape,
            form,
            extra,
            drill: pad.drill,
            slot,
            plated: pad.has_copper(),
            paste: pad.paste,
            layer,
            bottom,
        }
    }

    /// The keep-out rectangle of a placed part, as min and max corner.
    pub fn courtyard(&self, instance: &FootprintInstance) -> Option<(Point, Point)> {
        let definition = self.footprint_defs.get(&instance.footprint)?;
        let a = place_on_board(
            definition.courtyard[0],
            instance.at,
            instance.rotation,
            instance.bottom,
        );
        let b = place_on_board(
            definition.courtyard[1],
            instance.at,
            instance.rotation,
            instance.bottom,
        );
        Some((
            Point::new(a.x.min(b.x), a.y.min(b.y)),
            Point::new(a.x.max(b.x), a.y.max(b.y)),
        ))
    }

    /// The areas of all keepouts, as polygons.
    pub fn keepouts(&self) -> Vec<Vec<Point>> {
        self.drawings
            .iter()
            .filter(|drawing| drawing.layer == DrawLayer::Keepout)
            .filter_map(|drawing| drawing.shape.area())
            .filter(|area| !crate::geom::polygon_is_invalid(area))
            .collect()
    }

    /// Checks structural rules of data read from outside.
    pub fn validate(&self) -> Result<(), InvalidBoard> {
        let fail = |message: String| Err(InvalidBoard(message));
        if !ALLOWED_LAYER_COUNTS.contains(&self.copper_layers) {
            return fail(format!("{} copper layers", self.copper_layers));
        }
        let mut seen = HashSet::new();
        let ids = self
            .footprints
            .iter()
            .map(|e| e.id)
            .chain(self.tracks.iter().map(|e| e.id))
            .chain(self.vias.iter().map(|e| e.id))
            .chain(self.zones.iter().map(|e| e.id))
            .chain(self.drawings.iter().map(|e| e.id));
        for id in ids {
            if id >= self.next_id || !seen.insert(id) {
                return fail(format!("bad element id {id}"));
            }
        }
        for instance in self.footprints.iter() {
            if !self.footprint_defs.contains_key(&instance.footprint) {
                return fail(format!("unknown footprint {}", instance.footprint));
            }
        }
        if self.mechanics.thickness <= 0 {
            return fail("board thickness must be positive".to_owned());
        }
        for track in self.tracks.iter() {
            if track.width <= 0 {
                return fail(format!("track {} has no width", track.id));
            }
        }
        for via in self.vias.iter() {
            if via.drill <= 0 || via.diameter <= 0 {
                return fail(format!("via {} has no size", via.id));
            }
        }
        Ok(())
    }
}
