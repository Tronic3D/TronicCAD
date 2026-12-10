//! Persistent board data. All lengths in nanometres.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use thiserror::Error;
use tronic_schematic::{ElementId, Point, Provenance, Rotation};

pub const MM: i64 = 1_000_000;
pub const ALLOWED_LAYER_COUNTS: [u8; 5] = [1, 2, 4, 6, 8];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PadShape {
    Rect,
    Round,
    Oblong,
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
    #[serde(default = "plated_default")]
    pub plated: bool,
    /// A surface pad on the other side of the part, such as the back row
    /// of a card edge.
    #[serde(default, skip_serializing_if = "is_false")]
    pub back: bool,
    /// Whether solder paste goes on a surface pad. Card edge contacts have none.
    #[serde(default = "plated_default", skip_serializing_if = "is_true")]
    pub paste: bool,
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

/// Triangles of an imported model, flat as x, y, z per corner, in file units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportedModel {
    pub name: String,
    pub positions: Vec<f32>,
    /// File units to millimetres.
    pub scale: f32,
    /// Lifts the model above the board, in millimetres.
    pub z_offset: f32,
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
    pub drill: Option<i64>,
    pub plated: bool,
    pub paste: bool,
    /// Copper layer of a surface pad, None for through-hole.
    pub layer: Option<u8>,
    /// The side the pad is on; for through-hole pads the side of the part.
    pub bottom: bool,
}

impl ResolvedPad {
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
            for pad in &definition.pads {
                let turned = matches!(instance.rotation, Rotation::R90 | Rotation::R270);
                let size = if turned {
                    Point::new(pad.size.y, pad.size.x)
                } else {
                    pad.size
                };
                let bottom = instance.bottom != (pad.back && pad.drill.is_none());
                let layer = pad
                    .drill
                    .is_none()
                    .then(|| if bottom { self.bottom_layer() } else { 0 });
                out.push(ResolvedPad {
                    instance: instance.id,
                    reference: instance.reference.clone(),
                    number: pad.number.clone(),
                    net: instance.pad_nets.get(&pad.number).cloned(),
                    at: place_on_board(pad.at, instance.at, instance.rotation, instance.bottom),
                    size,
                    shape: pad.shape,
                    drill: pad.drill,
                    plated: pad.plated,
                    paste: pad.paste,
                    layer,
                    bottom,
                });
            }
        }
        out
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
