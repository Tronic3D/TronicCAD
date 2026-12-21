//! The finer forms of body parts (`BodyShape`) as closed polyhedra with
//! planar faces: a bevelled moulded body, gull-wing leads and solder balls.
//! The 3D view triangulates them, the STEP export writes their faces as
//! planes, so both show the same form.

use tronic_pcb::{BodyPart, BodyShape, FootprintInstance, Side, MM};

use crate::mesh::{triangulate, Mesh};
use crate::scene::place_point;

/// A closed solid. Every face is a planar polygon whose corners run
/// counter-clockwise seen from outside.
#[derive(Debug, Clone, PartialEq)]
pub struct Polyhedron {
    pub vertices: Vec<[f64; 3]>,
    pub faces: Vec<Vec<usize>>,
}

/// Rings and segments of a ball: enough to look round in a small part.
const BALL_RINGS: usize = 6;
const BALL_SEGMENTS: usize = 12;

fn mm(nm: i64) -> f64 {
    nm as f64 / MM as f64
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Polyhedron {
    /// The normal of a face (Newell's method), not normalised.
    pub fn face_normal(&self, face: &[usize]) -> [f64; 3] {
        let mut n = [0.0; 3];
        for (i, &index) in face.iter().enumerate() {
            let a = self.vertices[index];
            let b = self.vertices[face[(i + 1) % face.len()]];
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        n
    }

    /// The enclosed volume: positive when the faces point outwards.
    pub fn volume(&self) -> f64 {
        let origin = self.vertices.first().copied().unwrap_or_default();
        self.faces
            .iter()
            .map(|face| {
                (1..face.len().saturating_sub(1))
                    .map(|i| {
                        let a = sub(self.vertices[face[0]], origin);
                        let b = sub(self.vertices[face[i]], origin);
                        let c = sub(self.vertices[face[i + 1]], origin);
                        dot(a, cross(b, c))
                    })
                    .sum::<f64>()
            })
            .sum::<f64>()
            / 6.0
    }

    /// Turns every face round if the solid was built inside out.
    fn oriented(mut self) -> Self {
        if self.volume() < 0.0 {
            for face in &mut self.faces {
                face.reverse();
            }
        }
        self
    }

    /// The triangles of all faces, for the viewer.
    pub fn mesh(&self) -> Mesh {
        let mut mesh = Mesh::default();
        let point = |i: usize| self.vertices[i].map(|v| v as f32);
        for face in &self.faces {
            if face.len() < 3 {
                continue;
            }
            let n = self.face_normal(face);
            // Two axes in the face's plane with e1 × e2 along the normal, so
            // counter-clockwise in the plane stays counter-clockwise outside.
            let helper = if n[0].abs() < n[1].abs().max(n[2].abs()) * 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            let e1 = cross(helper, n);
            let e2 = cross(n, e1);
            let flat: Vec<[f32; 2]> = face
                .iter()
                .map(|&i| {
                    let p = self.vertices[i];
                    [dot(p, e1) as f32, dot(p, e2) as f32]
                })
                .collect();
            for [a, b, c] in triangulate(&flat) {
                mesh.triangle(point(face[a]), point(face[b]), point(face[c]));
            }
        }
        mesh
    }
}

/// An extrusion of a profile in the (u, z) plane across `v0..v1`. `map`
/// turns (u, v, z) into footprint coordinates.
fn extrusion(
    profile: &[(f64, f64)],
    v0: f64,
    v1: f64,
    map: impl Fn(f64, f64, f64) -> [f64; 3],
) -> Polyhedron {
    let n = profile.len();
    let mut vertices: Vec<[f64; 3]> = profile.iter().map(|&(u, z)| map(u, v0, z)).collect();
    vertices.extend(profile.iter().map(|&(u, z)| map(u, v1, z)));
    let mut faces = vec![(0..n).collect::<Vec<_>>(), (n..2 * n).rev().collect()];
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(vec![i, n + i, n + j, j]);
    }
    Polyhedron { vertices, faces }.oriented()
}

/// A box whose top edges are bevelled all round.
fn chamfered(center: (f64, f64), half: (f64, f64), z0: f64, z1: f64, chamfer: f64) -> Polyhedron {
    let c = chamfer
        .min(half.0 * 0.9)
        .min(half.1 * 0.9)
        .min((z1 - z0) * 0.9)
        .max(0.0);
    let (cx, cy) = center;
    let (hx, hy) = half;
    let ring = |inset: f64, z: f64| {
        [
            [cx - hx + inset, cy - hy + inset, z],
            [cx + hx - inset, cy - hy + inset, z],
            [cx + hx - inset, cy + hy - inset, z],
            [cx - hx + inset, cy + hy - inset, z],
        ]
    };
    let mut vertices = Vec::with_capacity(12);
    vertices.extend(ring(0.0, z0));
    vertices.extend(ring(0.0, z1 - c));
    vertices.extend(ring(c, z1));
    let mut faces = vec![vec![0, 3, 2, 1], vec![8, 9, 10, 11]];
    for i in 0..4 {
        let j = (i + 1) % 4;
        faces.push(vec![i, j, 4 + j, 4 + i]);
        faces.push(vec![4 + i, 4 + j, 8 + j, 8 + i]);
    }
    Polyhedron { vertices, faces }.oriented()
}

/// A faceted ball inside its box.
fn ball(center: (f64, f64), half: (f64, f64), z0: f64, z1: f64) -> Polyhedron {
    let (rx, ry, rz) = (half.0, half.1, (z1 - z0) / 2.0);
    let cz = (z0 + z1) / 2.0;
    let mut vertices = vec![[center.0, center.1, z1]];
    for ring in 1..BALL_RINGS {
        let polar = std::f64::consts::PI * ring as f64 / BALL_RINGS as f64;
        for segment in 0..BALL_SEGMENTS {
            let azimuth = std::f64::consts::TAU * segment as f64 / BALL_SEGMENTS as f64;
            vertices.push([
                center.0 + rx * polar.sin() * azimuth.cos(),
                center.1 + ry * polar.sin() * azimuth.sin(),
                cz + rz * polar.cos(),
            ]);
        }
    }
    let bottom = vertices.len();
    vertices.push([center.0, center.1, z0]);
    let at = |ring: usize, segment: usize| 1 + (ring - 1) * BALL_SEGMENTS + segment % BALL_SEGMENTS;
    let mut faces = Vec::new();
    for s in 0..BALL_SEGMENTS {
        faces.push(vec![0, at(1, s), at(1, s + 1)]);
        for ring in 1..BALL_RINGS - 1 {
            faces.push(vec![
                at(ring, s),
                at(ring + 1, s),
                at(ring + 1, s + 1),
                at(ring, s + 1),
            ]);
        }
        faces.push(vec![
            bottom,
            at(BALL_RINGS - 1, s + 1),
            at(BALL_RINGS - 1, s),
        ]);
    }
    Polyhedron { vertices, faces }.oriented()
}

/// A gull-wing lead in its box: a level shoulder from the body, a slope,
/// and a foot on the board, all `thickness` thick.
fn gull_wing(body: &BodyPart, outward: Side, thickness: f64, foot: f64) -> Polyhedron {
    let (cx, cy) = (mm(body.center.x), mm(body.center.y));
    let (hx, hy) = (mm(body.size.x) / 2.0, mm(body.size.y) / 2.0);
    let (z0, z1) = (mm(body.z), mm(body.z + body.height));
    // Length along the lead and half its width across.
    let (length, half_width) = match outward {
        Side::Left | Side::Right => (2.0 * hx, hy),
        Side::Top | Side::Bottom => (2.0 * hy, hx),
    };
    let c = thickness.min((z1 - z0) / 2.0).max(0.01);
    let f = foot.min(length * 0.8).max(0.0);
    let shoulder = (length - f) * 0.3;
    let profile = [
        (0.0, z1),
        (shoulder, z1),
        (length - f, z0 + c),
        (length, z0 + c),
        (length, z0),
        (length - f, z0),
        (shoulder, z1 - c),
        (0.0, z1 - c),
    ];
    // u runs from the body outwards.
    let map = move |u: f64, v: f64, z: f64| match outward {
        Side::Right => [cx - hx + u, cy + v, z],
        Side::Left => [cx + hx - u, cy + v, z],
        Side::Bottom => [cx + v, cy - hy + u, z],
        Side::Top => [cx + v, cy + hy - u, z],
    };
    extrusion(&profile, -half_width, half_width, map)
}

/// The finer form of a body part in footprint millimetres (Y downwards), if
/// it has one.
pub fn local_polyhedron(body: &BodyPart) -> Option<Polyhedron> {
    let shape = body.shape?;
    let center = (mm(body.center.x), mm(body.center.y));
    let half = (mm(body.size.x) / 2.0, mm(body.size.y) / 2.0);
    let (z0, z1) = (mm(body.z), mm(body.z + body.height));
    if half.0 <= 0.0 || half.1 <= 0.0 || z1 <= z0 {
        return None;
    }
    Some(match shape {
        BodyShape::Chamfered { chamfer } => chamfered(center, half, z0, z1, mm(chamfer)),
        BodyShape::GullWing {
            outward,
            thickness,
            foot,
        } => gull_wing(body, outward, mm(thickness), mm(foot)),
        BodyShape::Ball => ball(center, half, z0, z1),
    })
}

/// The finer form of a body part placed on the board, in scene coordinates.
pub fn placed_polyhedron(
    instance: &FootprintInstance,
    thickness: f64,
    body: &BodyPart,
) -> Option<Polyhedron> {
    let local = local_polyhedron(body)?;
    let vertices = local
        .vertices
        .iter()
        .map(|&p| place_point(instance, thickness, p))
        .collect();
    Some(
        Polyhedron {
            vertices,
            faces: local.faces,
        }
        .oriented(),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use tronic_pcb::BodyKind;
    use tronic_schematic::{Point, Rotation};

    fn part(center: (i64, i64), size: (i64, i64), height: i64, shape: BodyShape) -> BodyPart {
        BodyPart {
            kind: BodyKind::Box,
            center: Point::new(center.0, center.1),
            size: Point::new(size.0, size.1),
            z: 0,
            height,
            color: [0, 0, 0],
            shape: Some(shape),
        }
    }

    fn instance(rotation: Rotation, bottom: bool) -> FootprintInstance {
        FootprintInstance {
            source: None,
            id: 1,
            reference: "U1".to_owned(),
            value: String::new(),
            footprint: "x".to_owned(),
            at: Point::new(10 * MM, 20 * MM),
            rotation,
            bottom,
            pad_nets: Default::default(),
            reference_at: None,
            locked: false,
        }
    }

    fn bounds(p: &Polyhedron) -> ([f64; 3], [f64; 3]) {
        let mut min = [f64::MAX; 3];
        let mut max = [f64::MIN; 3];
        for v in &p.vertices {
            for a in 0..3 {
                min[a] = min[a].min(v[a]);
                max[a] = max[a].max(v[a]);
            }
        }
        (min, max)
    }

    /// Every edge is used twice, once in each direction: the solid is closed.
    fn closed(p: &Polyhedron) -> bool {
        let mut edges = std::collections::HashMap::new();
        for face in &p.faces {
            for i in 0..face.len() {
                let (a, b) = (face[i], face[(i + 1) % face.len()]);
                *edges.entry((a, b)).or_insert(0) += 1;
            }
        }
        edges
            .iter()
            .all(|(&(a, b), &n)| n == 1 && edges.get(&(b, a)) == Some(&1))
    }

    #[test]
    fn a_chamfered_body_keeps_its_box_and_loses_its_top_edges() {
        let body = part(
            (0, 0),
            (4 * MM, 5 * MM),
            MM,
            BodyShape::Chamfered { chamfer: MM / 5 },
        );
        let p = local_polyhedron(&body).unwrap();
        assert!(closed(&p));
        let (min, max) = bounds(&p);
        assert_eq!((min, max), ([-2.0, -2.5, 0.0], [2.0, 2.5, 1.0]));
        // The box less the bevels: 4·5·1 minus the cut-away wedges and corners.
        let full = 20.0;
        assert!(
            p.volume() < full && p.volume() > full * 0.9,
            "{}",
            p.volume()
        );
    }

    #[test]
    fn a_gull_wing_lead_stands_on_its_foot() {
        // A lead pointing right from x = 2 to x = 3, 0.4 wide, 1.5 high.
        let body = part(
            (2_500_000, 0),
            (MM, 400_000),
            1_500_000,
            BodyShape::GullWing {
                outward: Side::Right,
                thickness: 150_000,
                foot: 600_000,
            },
        );
        let p = local_polyhedron(&body).unwrap();
        assert!(closed(&p));
        let (min, max) = bounds(&p);
        assert!((min[0] - 2.0).abs() < 1e-9 && (max[0] - 3.0).abs() < 1e-9);
        assert!((max[2] - 1.5).abs() < 1e-9 && min[2].abs() < 1e-9);
        // The foot lies flat on the board from x = 2.4 outwards.
        let on_board: Vec<_> = p.vertices.iter().filter(|v| v[2].abs() < 1e-9).collect();
        assert!(on_board.iter().all(|v| v[0] >= 2.4 - 1e-9), "{on_board:?}");
        assert!(p.volume() > 0.0);
    }

    #[test]
    fn a_ball_is_round_and_closed() {
        let body = part((0, 0), (500_000, 500_000), 400_000, BodyShape::Ball);
        let p = local_polyhedron(&body).unwrap();
        assert!(closed(&p));
        let (min, max) = bounds(&p);
        assert!((max[2] - 0.4).abs() < 1e-9 && min[2].abs() < 1e-9);
        assert!((max[0] - 0.25).abs() < 1e-9);
        // Between the inscribed and the full ellipsoid.
        let ellipsoid = 4.0 / 3.0 * std::f64::consts::PI * 0.25 * 0.25 * 0.2;
        assert!(p.volume() < ellipsoid && p.volume() > ellipsoid * 0.8);
    }

    #[test]
    fn placed_shapes_point_outwards_on_both_sides_and_in_every_turn() {
        let body = part(
            (2_500_000, 1_000_000),
            (MM, 400_000),
            1_500_000,
            BodyShape::GullWing {
                outward: Side::Right,
                thickness: 150_000,
                foot: 600_000,
            },
        );
        let local = local_polyhedron(&body).unwrap().volume();
        for rotation in [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270] {
            for bottom in [false, true] {
                let p = placed_polyhedron(&instance(rotation, bottom), 1.6, &body).unwrap();
                assert!((p.volume() - local).abs() < 1e-9, "{rotation:?} {bottom}");
                let mesh = p.mesh();
                // The mesh encloses the same volume: its triangles point outwards too.
                let v: f64 = mesh
                    .positions
                    .chunks(9)
                    .map(|t| {
                        let a = [t[0], t[1], t[2]].map(f64::from);
                        let b = [t[3], t[4], t[5]].map(f64::from);
                        let c = [t[6], t[7], t[8]].map(f64::from);
                        dot(a, cross(b, c)) / 6.0
                    })
                    .sum();
                assert!(
                    (v - local).abs() < 1e-3,
                    "{rotation:?} {bottom}: {v} vs {local}"
                );
                let (min, max) = bounds(&p);
                if bottom {
                    assert!(max[2] <= -1.6 + 1e-9 && min[2] < -1.6);
                } else {
                    assert!(min[2] >= -1e-9);
                }
            }
        }
    }
}
