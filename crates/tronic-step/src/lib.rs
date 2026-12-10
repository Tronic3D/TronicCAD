//! Writes the board as a STEP file (ISO 10303-21, AP214) for enclosure CAD.
//!
//! The geometry is exact and needs no CAD kernel: the board is a prism with
//! cylindrical holes, each part a box or cylinder from its body, or a solid
//! with planar faces where the body has a finer shape (bevelled package,
//! gull-wing lead, ball; `docs/specs/package-dimensions.md`). A part with
//! an imported triangle model stands in as that model's bounding box; the
//! file says so in the solid's name. Millimetres, Z up, the board's top at
//! Z = 0, Y pointing up as in the 3D view.
//! Specification: `docs/specs/next-version.md`, section N6, stage 1.

mod entities;
mod solids;

use std::collections::BTreeSet;

use tronic_3d::scene::{fallback_box, world_box, WorldBox};
use tronic_pcb::{Board, BodyKind, MM};

use crate::entities::Writer;
use crate::solids::{Circle, Solid};

pub use crate::entities::encode_string;

/// The board color in the file: a solder mask green.
const BOARD_COLOR: [u8; 3] = [32, 96, 48];
const MODEL_COLOR: [u8; 3] = [170, 170, 180];
const FALLBACK_COLOR: [u8; 3] = [150, 150, 150];
/// Holes closer than this to each other or to the outline make no valid solid.
const MIN_WEB: f64 = 0.001;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StepError {
    #[error("the board has no outline")]
    NoOutline,
    #[error("a hole at {x} / {y} mm touches another hole or the outline")]
    HoleOverlap { x: String, y: String },
}

impl StepError {
    /// Error code for the UI, which translates it.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoOutline => "step.noOutline",
            Self::HoleOverlap { .. } => "step.holeOverlap",
        }
    }

    pub fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::NoOutline => Vec::new(),
            Self::HoleOverlap { x, y } => vec![("x", x.clone()), ("y", y.clone())],
        }
    }
}

/// What went into the file, for the message after the export.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Summary {
    pub holes: usize,
    pub parts: usize,
    /// Parts written as the bounding box of their imported model.
    pub model_boxes: usize,
    /// Parts without a body or model, written as a block over the courtyard.
    pub fallback_boxes: usize,
}

fn mm(nm: i64) -> f64 {
    nm as f64 / MM as f64
}

/// The through holes of the board: pad drills and vias, each place once.
fn holes(board: &Board) -> Vec<Circle> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let pads = board
        .resolved_pads()
        .into_iter()
        .filter_map(|pad| pad.drill.map(|drill| (pad.at, drill)));
    let vias = board.vias.iter().map(|via| (via.at, via.drill));
    for (at, drill) in pads.chain(vias) {
        if drill <= 0 || !seen.insert((at.x, at.y, drill)) {
            continue;
        }
        out.push(Circle {
            x: mm(at.x),
            y: -mm(at.y),
            r: mm(drill) / 2.0,
        });
    }
    out
}

fn distance_to_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    };
    let (qx, qy) = (a.0 + t * dx, a.1 + t * dy);
    ((p.0 - qx).powi(2) + (p.1 - qy).powi(2)).sqrt()
}

fn inside(p: (f64, f64), polygon: &[(f64, f64)]) -> bool {
    let mut inside = false;
    let mut j = polygon.len() - 1;
    for i in 0..polygon.len() {
        let (a, b) = (polygon[i], polygon[j]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Holes must lie inside the outline and apart from each other; otherwise
/// the board is no valid solid. Holes outside the board are left out.
fn check_holes(outline: &[(f64, f64)], holes: Vec<Circle>) -> Result<Vec<Circle>, StepError> {
    let overlap = |c: &Circle| StepError::HoleOverlap {
        x: format!("{:.3}", c.x),
        y: format!("{:.3}", -c.y),
    };
    let mut kept: Vec<Circle> = Vec::with_capacity(holes.len());
    for hole in holes {
        let centre = (hole.x, hole.y);
        let edge = (0..outline.len())
            .map(|i| distance_to_segment(centre, outline[i], outline[(i + 1) % outline.len()]))
            .fold(f64::INFINITY, f64::min);
        if !inside(centre, outline) {
            if edge < hole.r {
                return Err(overlap(&hole));
            }
            continue;
        }
        if edge < hole.r + MIN_WEB {
            return Err(overlap(&hole));
        }
        if kept.iter().any(|other| {
            ((other.x - hole.x).powi(2) + (other.y - hole.y).powi(2)).sqrt()
                < other.r + hole.r + MIN_WEB
        }) {
            return Err(overlap(&hole));
        }
        kept.push(hole);
    }
    Ok(kept)
}

fn box_solid(name: String, color: [u8; 3], world: &WorldBox) -> Solid {
    let [x0, y0, z0] = world.min;
    let [x1, y1, z1] = world.max;
    Solid::Prism {
        name,
        color,
        outline: vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)],
        holes: Vec::new(),
        z0,
        z1,
    }
}

fn bounds(positions: &[f32]) -> Option<WorldBox> {
    if positions.len() < 3 {
        return None;
    }
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for corner in positions.as_chunks::<3>().0 {
        for axis in 0..3 {
            let value = f64::from(corner[axis]);
            min[axis] = min[axis].min(value);
            max[axis] = max[axis].max(value);
        }
    }
    Some(WorldBox { min, max })
}

/// A solid needs extent in every direction.
fn usable(world: &WorldBox) -> bool {
    (0..3).all(|axis| world.max[axis] - world.min[axis] > 1e-4)
}

/// The board and its parts as a STEP file. `timestamp` goes into the header
/// as it is (ISO 8601), so that the same board gives the same file.
pub fn write(board: &Board, name: &str, timestamp: &str) -> Result<(Vec<u8>, Summary), StepError> {
    if board.outline.len() < 3 {
        return Err(StepError::NoOutline);
    }
    let thickness = mm(board.mechanics.thickness);
    let outline: Vec<(f64, f64)> = board.outline.iter().map(|p| (mm(p.x), -mm(p.y))).collect();
    let holes = check_holes(&outline, holes(board))?;
    let mut summary = Summary {
        holes: holes.len(),
        parts: 0,
        model_boxes: 0,
        fallback_boxes: 0,
    };
    let mut solids = vec![Solid::Prism {
        name: "Board".to_owned(),
        color: BOARD_COLOR,
        outline,
        holes,
        z0: -thickness,
        z1: 0.0,
    }];
    let scene = tronic_3d::build_scene(board);
    for instance in board.footprints.iter() {
        let Some(definition) = board.footprint_defs.get(&instance.footprint) else {
            continue;
        };
        let reference = &instance.reference;
        let before = solids.len();
        if definition.model.is_some() {
            let positions: Vec<f32> = scene
                .parts
                .iter()
                .filter(|part| part.id == instance.id)
                .flat_map(|part| {
                    part.meshes
                        .iter()
                        .flat_map(|m| m.mesh.positions.iter().copied())
                })
                .collect();
            if let Some(world) = bounds(&positions).filter(usable) {
                solids.push(box_solid(
                    format!("{reference} (model box)"),
                    MODEL_COLOR,
                    &world,
                ));
                summary.model_boxes += 1;
            }
        } else if definition.body.is_empty() {
            if let Some(world) = fallback_box(board, instance, thickness).filter(usable) {
                solids.push(box_solid(
                    format!("{reference} (block)"),
                    FALLBACK_COLOR,
                    &world,
                ));
                summary.fallback_boxes += 1;
            }
        } else {
            for (index, body) in definition.body.iter().enumerate() {
                let world = world_box(instance, thickness, body);
                if !usable(&world) {
                    continue;
                }
                let name = if definition.body.len() == 1 {
                    reference.clone()
                } else {
                    format!("{reference}.{}", index + 1)
                };
                if let Some(solid) = tronic_3d::placed_polyhedron(instance, thickness, body) {
                    solids.push(Solid::Polyhedron {
                        name,
                        color: body.color,
                        vertices: solid.vertices,
                        faces: solid.faces,
                    });
                    continue;
                }
                solids.push(match body.kind {
                    // Lying bodies go out as their box for now.
                    BodyKind::Box | BodyKind::Rod | BodyKind::ColorCode { .. } => {
                        box_solid(name, body.color, &world)
                    }
                    BodyKind::Cylinder => Solid::Cylinder {
                        name,
                        color: body.color,
                        circle: Circle {
                            x: (world.min[0] + world.max[0]) / 2.0,
                            y: (world.min[1] + world.max[1]) / 2.0,
                            r: (world.max[0] - world.min[0]) / 2.0,
                        },
                        z0: world.min[2],
                        z1: world.max[2],
                    },
                });
            }
        }
        if solids.len() > before {
            summary.parts += 1;
        }
    }
    let mut writer = Writer::new();
    let file = writer.file(name, timestamp, &solids);
    Ok((file.into_bytes(), summary))
}
