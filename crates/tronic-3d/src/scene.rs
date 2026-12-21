//! Builds what the viewer shows: the board body and the parts.

use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use tronic_pcb::{Board, BodyKind, BodyPart, FootprintInstance, Mechanics, MM};
use tronic_schematic::{ElementId, Point, Rotation, Schematic};

use crate::collision::{check_mechanics, MechanicsReport};
use crate::colorcode::{rings_for_value, Ring};
use crate::mesh::{triangulate, Mesh};

/// How far the provisional plate of a board without outline reaches beyond
/// its parts.
const PROVISIONAL_MARGIN: i64 = 3 * MM;

/// A coloured group of triangles.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ColoredMesh {
    pub color: [u8; 3],
    pub mesh: Mesh,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScenePart {
    pub id: ElementId,
    pub reference: String,
    pub footprint: String,
    /// File name of an imported model.
    pub model_name: Option<String>,
    /// False if the footprint has no model and a plain block stands in.
    pub has_model: bool,
    /// The colour rings shown on an axial resistor, from left to right.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_code: Option<Vec<Ring>>,
    pub meshes: Vec<ColoredMesh>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scene {
    pub thickness: f32,
    pub rules: Mechanics,
    /// Top face of the board, outline corners in scene coordinates.
    pub outline: Vec<[f32; 2]>,
    /// True when the board has no outline yet and a plate around the parts
    /// stands in for it.
    pub provisional_outline: bool,
    pub board: Mesh,
    pub parts: Vec<ScenePart>,
    pub mechanics: MechanicsReport,
}

fn mm(nm: i64) -> f64 {
    nm as f64 / MM as f64
}

/// A body in footprint space, in millimetres, Z above the mounting surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

/// Where a footprint point lands, Y turned upwards, Z on the board's axis.
fn place(instance: &FootprintInstance, x: f64, y: f64) -> (f64, f64) {
    let local = Point::new(
        (x * MM as f64).round() as i64,
        (y * MM as f64).round() as i64,
    );
    let p = tronic_pcb::place_on_board(local, instance.at, instance.rotation, instance.bottom);
    (mm(p.x), -mm(p.y))
}

fn z_range(instance: &FootprintInstance, thickness: f64, z0: f64, z1: f64) -> (f64, f64) {
    if instance.bottom {
        (-thickness - z1, -thickness - z0)
    } else {
        (z0, z1)
    }
}

/// Where a point of a footprint lands in the scene: millimetres in, X and Y
/// of the footprint (Y downwards), Z above its mounting surface.
pub fn place_point(instance: &FootprintInstance, thickness: f64, p: [f64; 3]) -> [f64; 3] {
    let (x, y) = place(instance, p[0], p[1]);
    let (z, _) = z_range(instance, thickness, p[2], p[2]);
    [x, y, z]
}

/// The bounding box of a body part on the board.
pub fn world_box(instance: &FootprintInstance, thickness: f64, body: &BodyPart) -> WorldBox {
    let (cx, cy) = (mm(body.center.x), mm(body.center.y));
    let (hx, hy) = (mm(body.size.x) / 2.0, mm(body.size.y) / 2.0);
    let (ax, ay) = place(instance, cx - hx, cy - hy);
    let (bx, by) = place(instance, cx + hx, cy + hy);
    let (z0, z1) = z_range(instance, thickness, mm(body.z), mm(body.z + body.height));
    WorldBox {
        min: [ax.min(bx), ay.min(by), z0],
        max: [ax.max(bx), ay.max(by), z1],
    }
}

fn body_mesh(instance: &FootprintInstance, thickness: f64, body: &BodyPart) -> Mesh {
    if let Some(solid) = crate::shapes::placed_polyhedron(instance, thickness, body) {
        return solid.mesh();
    }
    let world = world_box(instance, thickness, body);
    let mut mesh = Mesh::default();
    let to = |values: [f64; 3]| values.map(|v| v as f32);
    match body.kind {
        BodyKind::Box => mesh.cuboid(to(world.min), to(world.max)),
        BodyKind::Cylinder => mesh.cylinder(
            [
                ((world.min[0] + world.max[0]) / 2.0) as f32,
                ((world.min[1] + world.max[1]) / 2.0) as f32,
            ],
            ((world.max[0] - world.min[0]) / 2.0) as f32,
            world.min[2] as f32,
            world.max[2] as f32,
        ),
        BodyKind::Rod | BodyKind::ColorCode { .. } => {
            // Along the footprint's X axis, which a quarter turn lays along Y.
            let axis = usize::from(matches!(instance.rotation, Rotation::R90 | Rotation::R270));
            let across = 1 - axis;
            let center = [
                ((world.min[across] + world.max[across]) / 2.0) as f32,
                ((world.min[2] + world.max[2]) / 2.0) as f32,
            ];
            let radius = ((world.max[2] - world.min[2]) / 2.0) as f32;
            mesh.rod(
                axis,
                center,
                radius,
                world.min[axis] as f32,
                world.max[axis] as f32,
            );
        }
    }
    mesh
}

/// A piece of a lying body from `from` to `to` (fractions of its length),
/// with its diameter scaled by `scale`.
fn rod_piece(body: &BodyPart, from: f64, to: f64, scale: f64) -> BodyPart {
    let length = body.size.x as f64;
    let left = body.center.x as f64 - length / 2.0;
    let diameter = body.height as f64 * scale;
    let middle_z = body.z as f64 + body.height as f64 / 2.0;
    BodyPart {
        shape: None,
        kind: BodyKind::Rod,
        center: Point::new(
            (left + length * (from + to) / 2.0).round() as i64,
            body.center.y,
        ),
        size: Point::new(
            (length * (to - from)).round() as i64,
            diameter.round() as i64,
        ),
        z: (middle_z - diameter / 2.0).round() as i64,
        height: diameter.round() as i64,
        color: body.color,
    }
}

/// End caps as thick as the body, a thinner waist between them.
const CAP: f64 = 0.2;
const WAIST: f64 = 0.86;

/// Where the rings sit, as fractions of the body length: digits and
/// multiplier from the left, the tolerance near the right end.
fn ring_places(count: usize) -> Vec<(f64, f64)> {
    let (starts, width): (&[f64], f64) = match count {
        4 => (&[0.10, 0.28, 0.43, 0.80], 0.08),
        _ => (&[0.08, 0.23, 0.36, 0.49, 0.83], 0.07),
    };
    starts.iter().map(|start| (*start, start + width)).collect()
}

/// The meshes of one body. A resistor body brings its profile and rings,
/// and the rings it shows.
fn body_meshes(
    instance: &FootprintInstance,
    thickness: f64,
    body: &BodyPart,
) -> (Vec<ColoredMesh>, Option<Vec<Ring>>) {
    let BodyKind::ColorCode { bands } = body.kind else {
        return (
            vec![ColoredMesh {
                color: body.color,
                mesh: body_mesh(instance, thickness, body),
            }],
            None,
        );
    };
    let mut profile = Mesh::default();
    for piece in [
        rod_piece(body, 0.0, CAP, 1.0),
        rod_piece(body, CAP, 1.0 - CAP, WAIST),
        rod_piece(body, 1.0 - CAP, 1.0, 1.0),
    ] {
        profile.append(&body_mesh(instance, thickness, &piece));
    }
    let mut meshes = vec![ColoredMesh {
        color: body.color,
        mesh: profile,
    }];
    let rings = rings_for_value(&instance.value, bands);
    if let Some(rings) = &rings {
        for (ring, (from, to)) in rings.iter().zip(ring_places(rings.len())) {
            // Painted on: a hair thicker than the body where it sits.
            let on_cap = to <= CAP || from >= 1.0 - CAP;
            let scale = if on_cap { 1.04 } else { WAIST * 1.04 };
            meshes.push(ColoredMesh {
                color: ring.rgb(),
                mesh: body_mesh(instance, thickness, &rod_piece(body, from, to, scale)),
            });
        }
    }
    (meshes, rings)
}

/// The bodies of a footprint on their own, for a preview: placed at the
/// origin on the top side, Y turned upwards like the scene.
pub fn footprint_meshes(body: &[BodyPart]) -> Vec<ColoredMesh> {
    let instance = FootprintInstance {
        source: None,
        id: 0,
        reference: String::new(),
        value: String::new(),
        footprint: String::new(),
        at: Point::new(0, 0),
        rotation: Rotation::R0,
        bottom: false,
        pad_nets: Default::default(),
        locked: false,
        reference_at: None,
    };
    body.iter()
        .flat_map(|part| body_meshes(&instance, 0.0, part).0)
        .collect()
}

/// Moves an imported model onto its part: same rule as footprint geometry.
fn placed_model(
    instance: &FootprintInstance,
    thickness: f64,
    source: &tronic_pcb::ImportedModel,
) -> Mesh {
    placed_model_part(instance, thickness, source, 0..source.positions.len() / 9)
}

/// An imported model on its part, one mesh per colour of its file.
fn placed_model_colored(
    instance: &FootprintInstance,
    thickness: f64,
    source: &tronic_pcb::ImportedModel,
) -> Vec<ColoredMesh> {
    let count = source.positions.len() / 9;
    if source.colors.is_empty() {
        return vec![ColoredMesh {
            color: tronic_pcb::MODEL_GREY,
            mesh: placed_model(instance, thickness, source),
        }];
    }
    // Triangles before the first run, if any, are grey.
    let mut runs = vec![(0usize, tronic_pcb::MODEL_GREY)];
    runs.extend(
        source
            .colors
            .iter()
            .map(|run| ((run.first as usize).min(count), run.color)),
    );
    let mut meshes: Vec<ColoredMesh> = Vec::new();
    for (index, &(start, color)) in runs.iter().enumerate() {
        let end = runs.get(index + 1).map_or(count, |next| next.0).max(start);
        if end == start {
            continue;
        }
        let mesh = placed_model_part(instance, thickness, source, start..end);
        // Runs of one colour share a mesh, so a part draws in few calls.
        match meshes.iter_mut().find(|known| known.color == color) {
            Some(known) => {
                known.mesh.positions.extend(mesh.positions);
                known.mesh.normals.extend(mesh.normals);
            }
            None => meshes.push(ColoredMesh { color, mesh }),
        }
    }
    meshes
}

fn placed_model_part(
    instance: &FootprintInstance,
    thickness: f64,
    source: &tronic_pcb::ImportedModel,
    range: std::ops::Range<usize>,
) -> Mesh {
    let mut mesh = Mesh::default();
    let turn = |x: f64, y: f64| match instance.rotation {
        Rotation::R0 => (x, y),
        Rotation::R90 => (-y, x),
        Rotation::R180 => (-x, -y),
        Rotation::R270 => (y, -x),
    };
    let (ox, oy) = (mm(instance.at.x), mm(instance.at.y));
    let scale = f64::from(source.scale);
    let corner = |p: &[f32]| -> [f32; 3] {
        // Model Y points up, footprint Y down; the bottom side mirrors X and Z.
        let x = f64::from(p[0]) * scale;
        let y = -f64::from(p[1]) * scale;
        let z = f64::from(p[2]) * scale + f64::from(source.z_offset);
        let (mx, my) = if instance.bottom { (-x, y) } else { (x, y) };
        let (tx, ty) = turn(mx, my);
        let world_z = if instance.bottom { -thickness - z } else { z };
        [(ox + tx) as f32, -(oy + ty) as f32, world_z as f32]
    };
    for triangle in source.positions[range.start * 9..range.end * 9]
        .as_chunks::<9>()
        .0
    {
        let a = corner(&triangle[0..3]);
        let b = corner(&triangle[3..6]);
        let c = corner(&triangle[6..9]);
        // A mirrored model must keep its faces pointing outwards.
        if instance.bottom {
            mesh.triangle(a, c, b);
        } else {
            mesh.triangle(a, b, c);
        }
    }
    mesh
}

fn board_mesh(outline: &[[f32; 2]], thickness: f32) -> Mesh {
    let mut mesh = Mesh::default();
    for [a, b, c] in triangulate(outline) {
        let (pa, pb, pc) = (outline[a], outline[b], outline[c]);
        mesh.triangle(
            [pa[0], pa[1], 0.0],
            [pb[0], pb[1], 0.0],
            [pc[0], pc[1], 0.0],
        );
        mesh.triangle(
            [pa[0], pa[1], -thickness],
            [pc[0], pc[1], -thickness],
            [pb[0], pb[1], -thickness],
        );
    }
    let area: f32 = (0..outline.len())
        .map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
            a[0] * b[1] - a[1] * b[0]
        })
        .sum();
    for i in 0..outline.len() {
        let (mut a, mut b) = (outline[i], outline[(i + 1) % outline.len()]);
        if area < 0.0 {
            std::mem::swap(&mut a, &mut b);
        }
        mesh.quad(
            [a[0], a[1], -thickness],
            [b[0], b[1], -thickness],
            [b[0], b[1], 0.0],
            [a[0], a[1], 0.0],
        );
    }
    mesh
}

/// A rectangle around all parts, for a board that has no outline yet.
fn provisional_outline(board: &Board) -> Vec<Point> {
    let corners: Vec<(Point, Point)> = board
        .footprints
        .iter()
        .filter_map(|instance| board.courtyard(instance))
        .collect();
    let (Some(min_x), Some(min_y), Some(max_x), Some(max_y)) = (
        corners.iter().map(|(a, _)| a.x).min(),
        corners.iter().map(|(a, _)| a.y).min(),
        corners.iter().map(|(_, b)| b.x).max(),
        corners.iter().map(|(_, b)| b.y).max(),
    ) else {
        return Vec::new();
    };
    let m = PROVISIONAL_MARGIN;
    vec![
        Point::new(min_x - m, min_y - m),
        Point::new(max_x + m, min_y - m),
        Point::new(max_x + m, max_y + m),
        Point::new(min_x - m, max_y + m),
    ]
}

/// Builds the 3D scene of a board.
/// The scene with each part's value as it stands in the schematic's
/// properties, so that colour rings follow a changed value at once. Parts
/// not in the schematic keep the value stored with the board.
pub fn build_scene_with_values(board: &Board, schematic: &Schematic) -> Scene {
    let values: HashMap<&str, &str> = schematic
        .sheets
        .iter()
        .flat_map(|sheet| sheet.components.iter())
        .map(|component| (component.reference.as_str(), component.value.as_str()))
        .collect();
    let stale = board.footprints.iter().any(|instance| {
        values
            .get(instance.reference.as_str())
            .is_some_and(|value| *value != instance.value)
    });
    if !stale {
        return build_scene(board);
    }
    let mut current = board.clone();
    for instance in Arc::make_mut(&mut current.footprints) {
        if let Some(value) = values.get(instance.reference.as_str()) {
            instance.value = (*value).to_owned();
        }
    }
    build_scene(&current)
}

pub fn build_scene(board: &Board) -> Scene {
    let thickness = mm(board.mechanics.thickness);
    let provisional = board.outline.len() < 3;
    let corners = if provisional {
        provisional_outline(board)
    } else {
        board.outline.clone()
    };
    let outline: Vec<[f32; 2]> = corners
        .iter()
        .map(|p| [mm(p.x) as f32, -mm(p.y) as f32])
        .collect();
    let mut parts = Vec::with_capacity(board.footprints.len());
    for instance in board.footprints.iter() {
        let Some(definition) = board.footprint_defs.get(&instance.footprint) else {
            continue;
        };
        let mut meshes = Vec::new();
        let mut color_code = None;
        let has_model = definition.has_3d();
        if let Some(model) = &definition.model {
            meshes.extend(placed_model_colored(instance, thickness, model));
        } else {
            for body in definition.solids() {
                let (pieces, rings) = body_meshes(instance, thickness, body);
                meshes.extend(pieces);
                color_code = color_code.or(rings);
            }
        }
        parts.push(ScenePart {
            id: instance.id,
            reference: instance.reference.clone(),
            footprint: instance.footprint.clone(),
            model_name: definition.model.as_ref().map(|model| model.name.clone()),
            has_model,
            color_code,
            meshes,
        });
    }
    Scene {
        thickness: thickness as f32,
        rules: board.mechanics.clone(),
        board: if outline.len() >= 3 {
            board_mesh(&outline, thickness as f32)
        } else {
            Mesh::default()
        },
        outline,
        provisional_outline: provisional && !corners.is_empty(),
        parts,
        mechanics: check_mechanics(board),
    }
}
