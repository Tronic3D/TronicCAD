//! Closed solids as boundary representation: planes and cylinders, edges
//! as lines and circle arcs. Every edge is used by exactly two faces, once
//! in each direction, so the shell is closed and oriented outwards.
//!
//! A full circle is split into two half arcs (at 0° and 180°), so that every
//! face has an ordinary loop and no seam edge is needed.

use crate::entities::{encode_string, real, Id, Writer};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

/// A hole through a board: round, or a slot milled from `a` to `b`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hole {
    pub a: (f64, f64),
    pub b: (f64, f64),
    pub r: f64,
}

impl Hole {
    pub fn middle(&self) -> (f64, f64) {
        ((self.a.0 + self.b.0) / 2.0, (self.a.1 + self.b.1) / 2.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Solid {
    /// A polygon extruded from `z0` to `z1`, with holes through it.
    Prism {
        name: String,
        color: [u8; 3],
        outline: Vec<(f64, f64)>,
        holes: Vec<Hole>,
        z0: f64,
        z1: f64,
    },
    Cylinder {
        name: String,
        color: [u8; 3],
        circle: Circle,
        z0: f64,
        z1: f64,
    },
    /// A closed solid with planar faces whose corners run counter-clockwise
    /// seen from outside: bevelled bodies, gull-wing leads, faceted balls.
    Polyhedron {
        name: String,
        color: [u8; 3],
        vertices: Vec<[f64; 3]>,
        faces: Vec<Vec<usize>>,
    },
}

const UP: [f64; 3] = [0.0, 0.0, 1.0];
const DOWN: [f64; 3] = [0.0, 0.0, -1.0];
const X: [f64; 3] = [1.0, 0.0, 0.0];

/// An edge with the way a loop runs along it.
#[derive(Clone, Copy)]
struct Use(Id, bool);

impl Use {
    fn reversed(self) -> Self {
        Use(self.0, !self.1)
    }
}

/// The two half arcs of a circle at one height, from 0° to 180° and back.
struct Ring {
    start: Id,
    half: Id,
    upper: Id,
    lower: Id,
}

impl Writer {
    fn vertex(&mut self, p: [f64; 3]) -> Id {
        let point = self.point(p);
        self.add(format!("VERTEX_POINT('',{point})"))
    }

    fn line(&mut self, from: (Id, [f64; 3]), to: (Id, [f64; 3])) -> Id {
        let (a, b) = (from.1, to.1);
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let start = self.point(a);
        let direction = self.direction(d.map(|v| v / length));
        let vector = self.add(format!("VECTOR('',{direction},{})", real(length)));
        let line = self.add(format!("LINE('',{start},{vector})"));
        self.add(format!("EDGE_CURVE('',{},{},{line},.T.)", from.0, to.0))
    }

    fn ring(&mut self, c: Circle, z: f64) -> (Ring, [f64; 3], [f64; 3]) {
        let a = [c.x + c.r, c.y, z];
        let b = [c.x - c.r, c.y, z];
        let start = self.vertex(a);
        let half = self.vertex(b);
        let placement = self.placement([c.x, c.y, z], UP, X);
        let circle = self.add(format!("CIRCLE('',{placement},{})", real(c.r)));
        // Counter-clockwise seen from above: 0° to 180°, then 180° to 360°.
        let upper = self.add(format!("EDGE_CURVE('',{start},{half},{circle},.T.)"));
        let lower = self.add(format!("EDGE_CURVE('',{half},{start},{circle},.T.)"));
        (
            Ring {
                start,
                half,
                upper,
                lower,
            },
            a,
            b,
        )
    }

    fn face(&mut self, surface: Id, same_sense: bool, loops: &[Vec<Use>]) -> Id {
        let mut bounds = Vec::new();
        for (index, edges) in loops.iter().enumerate() {
            let oriented: Vec<String> = edges
                .iter()
                .map(|Use(edge, forward)| {
                    let flag = if *forward { ".T." } else { ".F." };
                    self.add(format!("ORIENTED_EDGE('',*,*,{edge},{flag})"))
                        .to_string()
                })
                .collect();
            let edge_loop = self.add(format!("EDGE_LOOP('',({}))", oriented.join(",")));
            let kind = if index == 0 {
                "FACE_OUTER_BOUND"
            } else {
                "FACE_BOUND"
            };
            bounds.push(self.add(format!("{kind}('',{edge_loop},.T.)")).to_string());
        }
        let sense = if same_sense { ".T." } else { ".F." };
        self.add(format!(
            "ADVANCED_FACE('',({}),{surface},{sense})",
            bounds.join(",")
        ))
    }

    fn plane(&mut self, origin: [f64; 3], normal: [f64; 3], reference: [f64; 3]) -> Id {
        let placement = self.placement(origin, normal, reference);
        self.add(format!("PLANE('',{placement})"))
    }

    /// The wall of a circle from `bottom` to `top`: two half cylinders.
    /// `outward` is true for a cylinder body, false for a hole.
    fn wall(
        &mut self,
        c: Circle,
        z0: f64,
        bottom: &Ring,
        top: &Ring,
        corners: [[f64; 3]; 4],
        outward: bool,
    ) -> Vec<Id> {
        let [a0, b0, a1, b1] = corners;
        let side_a = self.line((bottom.start, a0), (top.start, a1));
        let side_b = self.line((bottom.half, b0), (top.half, b1));
        let placement = self.placement([c.x, c.y, z0], UP, X);
        let surface = self.add(format!("CYLINDRICAL_SURFACE('',{placement},{})", real(c.r)));
        // Loops for the body; a hole runs every loop the other way.
        let mut first = vec![
            Use(bottom.upper, true),
            Use(side_b, true),
            Use(top.upper, false),
            Use(side_a, false),
        ];
        let mut second = vec![
            Use(bottom.lower, true),
            Use(side_a, true),
            Use(top.lower, false),
            Use(side_b, false),
        ];
        if !outward {
            for edges in [&mut first, &mut second] {
                edges.reverse();
                for edge in edges.iter_mut() {
                    *edge = edge.reversed();
                }
            }
        }
        vec![
            self.face(surface, outward, &[first]),
            self.face(surface, outward, &[second]),
        ]
    }

    /// A slot from `z0` to `z1`: its edges at both ends, counter-clockwise seen
    /// from above, and its walls, two planes and two half cylinders.
    fn slot(&mut self, hole: &Hole, z0: f64, z1: f64) -> ([Id; 4], [Id; 4], Vec<Id>) {
        let (a, b, r) = (hole.a, hole.b, hole.r);
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        let along = [(b.0 - a.0) / length, (b.1 - a.1) / length, 0.0];
        let left = [-along[1], along[0], 0.0];
        let beside =
            |c: (f64, f64), way: f64, z: f64| [c.0 + way * r * left[0], c.1 + way * r * left[1], z];
        let corners = |z: f64| {
            [
                beside(a, -1.0, z),
                beside(b, -1.0, z),
                beside(b, 1.0, z),
                beside(a, 1.0, z),
            ]
        };
        let mut ends = Vec::with_capacity(2);
        for z in [z0, z1] {
            let at = corners(z);
            let v = at.map(|p| self.vertex(p));
            let there = self.line((v[0], at[0]), (v[1], at[1]));
            let around_b = self.arc(b, r, z, v[1], v[2]);
            let back = self.line((v[2], at[2]), (v[3], at[3]));
            let around_a = self.arc(a, r, z, v[3], v[0]);
            ends.push((v, at, [there, around_b, back, around_a]));
        }
        let (high, low) = (ends[1], ends[0]);
        let rising: [Id; 4] =
            std::array::from_fn(|i| self.line((low.0[i], low.1[i]), (high.0[i], high.1[i])));
        let back = along.map(|v| -v);
        let surfaces = [
            self.plane(low.1[0], left, back),
            self.pipe(b, r, z0),
            self.plane(low.1[2], left.map(|v| -v), along),
            self.pipe(a, r, z0),
        ];
        let walls = (0..4)
            .map(|i| {
                let edges = vec![
                    Use(rising[i], true),
                    Use(high.2[i], true),
                    Use(rising[(i + 1) % 4], false),
                    Use(low.2[i], false),
                ];
                // The outside of a cylinder is the board here.
                self.face(surfaces[i], i % 2 == 0, &[edges])
            })
            .collect();
        (low.2, high.2, walls)
    }

    /// Counter-clockwise on a circle from one vertex to the other.
    fn arc(&mut self, c: (f64, f64), r: f64, z: f64, from: Id, to: Id) -> Id {
        let placement = self.placement([c.0, c.1, z], UP, X);
        let circle = self.add(format!("CIRCLE('',{placement},{})", real(r)));
        self.add(format!("EDGE_CURVE('',{from},{to},{circle},.T.)"))
    }

    fn pipe(&mut self, c: (f64, f64), r: f64, z: f64) -> Id {
        let placement = self.placement([c.0, c.1, z], UP, X);
        self.add(format!("CYLINDRICAL_SURFACE('',{placement},{})", real(r)))
    }

    fn shell(&mut self, name: &str, faces: &[Id]) -> Id {
        let list: Vec<String> = faces.iter().map(Id::to_string).collect();
        let shell = self.add(format!("CLOSED_SHELL('',({}))", list.join(",")));
        self.add(format!(
            "MANIFOLD_SOLID_BREP({},{shell})",
            encode_string(name)
        ))
    }
}

/// Twice the signed area: positive when the polygon runs counter-clockwise.
fn signed_area(points: &[(f64, f64)]) -> f64 {
    (0..points.len())
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum()
}

impl Solid {
    pub fn color(&self) -> [u8; 3] {
        match self {
            Self::Prism { color, .. }
            | Self::Cylinder { color, .. }
            | Self::Polyhedron { color, .. } => *color,
        }
    }

    pub fn write(&self, w: &mut Writer) -> Id {
        match self {
            Self::Prism {
                name,
                outline,
                holes,
                z0,
                z1,
                ..
            } => prism(w, name, outline, holes, *z0, *z1),
            Self::Cylinder {
                name,
                circle,
                z0,
                z1,
                ..
            } => cylinder(w, name, *circle, *z0, *z1),
            Self::Polyhedron {
                name,
                vertices,
                faces,
                ..
            } => polyhedron(w, name, vertices, faces),
        }
    }
}

fn prism(
    w: &mut Writer,
    name: &str,
    outline: &[(f64, f64)],
    holes: &[Hole],
    z0: f64,
    z1: f64,
) -> Id {
    let mut points = outline.to_vec();
    if signed_area(&points) < 0.0 {
        points.reverse();
    }
    let n = points.len();
    let at = |i: usize, z: f64| [points[i].0, points[i].1, z];
    let bottom: Vec<Id> = (0..n).map(|i| w.vertex(at(i, z0))).collect();
    let top: Vec<Id> = (0..n).map(|i| w.vertex(at(i, z1))).collect();
    let next = |i: usize| (i + 1) % n;
    let bottom_edges: Vec<Id> = (0..n)
        .map(|i| w.line((bottom[i], at(i, z0)), (bottom[next(i)], at(next(i), z0))))
        .collect();
    let top_edges: Vec<Id> = (0..n)
        .map(|i| w.line((top[i], at(i, z1)), (top[next(i)], at(next(i), z1))))
        .collect();
    let rising: Vec<Id> = (0..n)
        .map(|i| w.line((bottom[i], at(i, z0)), (top[i], at(i, z1))))
        .collect();

    let mut faces = Vec::new();
    let mut top_loops = vec![top_edges.iter().map(|e| Use(*e, true)).collect::<Vec<_>>()];
    let mut bottom_loops = vec![bottom_edges
        .iter()
        .rev()
        .map(|e| Use(*e, false))
        .collect::<Vec<_>>()];
    for hole in holes {
        if hole.a != hole.b {
            let (low, high, walls) = w.slot(hole, z0, z1);
            top_loops.push(high.iter().rev().map(|e| Use(*e, false)).collect());
            bottom_loops.push(low.iter().map(|e| Use(*e, true)).collect());
            faces.extend(walls);
            continue;
        }
        let circle = Circle {
            x: hole.a.0,
            y: hole.a.1,
            r: hole.r,
        };
        let (low, a0, b0) = w.ring(circle, z0);
        let (high, a1, b1) = w.ring(circle, z1);
        // Seen from above a hole runs clockwise in the top face.
        top_loops.push(vec![Use(high.lower, false), Use(high.upper, false)]);
        bottom_loops.push(vec![Use(low.upper, true), Use(low.lower, true)]);
        faces.extend(w.wall(circle, z0, &low, &high, [a0, b0, a1, b1], false));
    }
    let top_plane = w.plane([0.0, 0.0, z1], UP, X);
    faces.push(w.face(top_plane, true, &top_loops));
    let bottom_plane = w.plane([0.0, 0.0, z0], DOWN, X);
    faces.push(w.face(bottom_plane, true, &bottom_loops));
    for i in 0..n {
        let (a, b) = (points[i], points[next(i)]);
        let length = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        let along = [(b.0 - a.0) / length, (b.1 - a.1) / length, 0.0];
        // Counter-clockwise outline: the outside is to the right.
        let normal = [along[1], -along[0], 0.0];
        let plane = w.plane(at(i, z0), normal, along);
        faces.push(w.face(
            plane,
            true,
            &[vec![
                Use(bottom_edges[i], true),
                Use(rising[next(i)], true),
                Use(top_edges[i], false),
                Use(rising[i], false),
            ]],
        ));
    }
    w.shell(name, &faces)
}

fn normalised(v: [f64; 3]) -> [f64; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length > 0.0 {
        v.map(|x| x / length)
    } else {
        UP
    }
}

/// Every face a plane, every edge a line shared by two faces.
fn polyhedron(w: &mut Writer, name: &str, vertices: &[[f64; 3]], faces: &[Vec<usize>]) -> Id {
    let ids: Vec<Id> = vertices.iter().map(|p| w.vertex(*p)).collect();
    // One edge per pair of corners, running from the lower index up.
    let mut edges: std::collections::HashMap<(usize, usize), Id> = std::collections::HashMap::new();
    let mut written = Vec::new();
    for face in faces {
        if face.len() < 3 {
            continue;
        }
        let mut loop_edges = Vec::with_capacity(face.len());
        for (i, &a) in face.iter().enumerate() {
            let b = face[(i + 1) % face.len()];
            let key = (a.min(b), a.max(b));
            let edge = match edges.get(&key) {
                Some(edge) => *edge,
                None => {
                    let edge = w.line((ids[key.0], vertices[key.0]), (ids[key.1], vertices[key.1]));
                    edges.insert(key, edge);
                    edge
                }
            };
            loop_edges.push(Use(edge, a < b));
        }
        let mut n = [0.0; 3];
        for (i, &index) in face.iter().enumerate() {
            let a = vertices[index];
            let b = vertices[face[(i + 1) % face.len()]];
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let first = vertices[face[0]];
        let second = vertices[face[1]];
        let along = normalised([
            second[0] - first[0],
            second[1] - first[1],
            second[2] - first[2],
        ]);
        let plane = w.plane(first, normalised(n), along);
        written.push(w.face(plane, true, &[loop_edges]));
    }
    w.shell(name, &written)
}

fn cylinder(w: &mut Writer, name: &str, c: Circle, z0: f64, z1: f64) -> Id {
    let (low, a0, b0) = w.ring(c, z0);
    let (high, a1, b1) = w.ring(c, z1);
    let mut faces = w.wall(c, z0, &low, &high, [a0, b0, a1, b1], true);
    let top_plane = w.plane([c.x, c.y, z1], UP, X);
    faces.push(w.face(
        top_plane,
        true,
        &[vec![Use(high.upper, true), Use(high.lower, true)]],
    ));
    let bottom_plane = w.plane([c.x, c.y, z0], DOWN, X);
    faces.push(w.face(
        bottom_plane,
        true,
        &[vec![Use(low.lower, false), Use(low.upper, false)]],
    ));
    w.shell(name, &faces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Every edge must appear twice in the shell, once in each direction.
    fn edge_uses(text: &str) -> HashMap<String, (usize, usize)> {
        let mut uses: HashMap<String, (usize, usize)> = HashMap::new();
        for line in text.lines() {
            if let Some(rest) = line.split("ORIENTED_EDGE('',*,*,").nth(1) {
                let mut parts = rest.split(',');
                let edge = parts.next().unwrap_or_default().to_owned();
                let entry = uses.entry(edge).or_default();
                if parts.next().unwrap_or_default().starts_with(".T.") {
                    entry.0 += 1;
                } else {
                    entry.1 += 1;
                }
            }
        }
        uses
    }

    fn written(solid: Solid) -> String {
        let mut w = Writer::new();
        w.file("t", "2026-11-20T00:00:00", &[solid])
    }

    #[test]
    fn a_board_with_holes_is_a_closed_shell() {
        let text = written(Solid::Prism {
            name: "Board".to_owned(),
            color: [0, 0, 0],
            // Clockwise on purpose: it is turned round.
            outline: vec![(0.0, 0.0), (0.0, 30.0), (40.0, 30.0), (40.0, 0.0)],
            holes: vec![
                Hole {
                    a: (10.0, 10.0),
                    b: (10.0, 10.0),
                    r: 1.5,
                },
                Hole {
                    a: (30.0, 20.0),
                    b: (30.0, 20.0),
                    r: 0.4,
                },
                Hole {
                    a: (20.0, 10.0),
                    b: (23.0, 14.0),
                    r: 0.5,
                },
            ],
            z0: -1.6,
            z1: 0.0,
        });
        let uses = edge_uses(&text);
        // 4 × 3 edges of the prism, 2 holes × 6 edges, a slot of 3 × 4.
        assert_eq!(uses.len(), 36);
        assert!(uses.values().all(|u| *u == (1, 1)), "{uses:?}");
        assert_eq!(text.matches("ADVANCED_FACE").count(), 2 + 4 + 2 * 2 + 4);
        assert_eq!(text.matches("CYLINDRICAL_SURFACE").count(), 4);
    }

    #[test]
    fn a_polyhedron_is_a_closed_shell() {
        // A pyramid on a square.
        let text = written(Solid::Polyhedron {
            name: "U1.2".to_owned(),
            color: [1, 2, 3],
            vertices: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.5, 0.5, 1.0],
            ],
            faces: vec![
                vec![0, 3, 2, 1],
                vec![0, 1, 4],
                vec![1, 2, 4],
                vec![2, 3, 4],
                vec![3, 0, 4],
            ],
        });
        let uses = edge_uses(&text);
        assert_eq!(uses.len(), 8);
        assert!(uses.values().all(|u| *u == (1, 1)), "{uses:?}");
        assert_eq!(text.matches("ADVANCED_FACE").count(), 5);
        assert_eq!(text.matches("PLANE(").count(), 5);
    }

    #[test]
    fn a_cylinder_is_a_closed_shell() {
        let text = written(Solid::Cylinder {
            name: "C1".to_owned(),
            color: [1, 2, 3],
            circle: Circle {
                x: 5.0,
                y: 5.0,
                r: 2.5,
            },
            z0: 0.0,
            z1: 7.0,
        });
        let uses = edge_uses(&text);
        assert_eq!(uses.len(), 6);
        assert!(uses.values().all(|u| *u == (1, 1)), "{uses:?}");
        assert_eq!(text.matches("ADVANCED_FACE").count(), 4);
    }
}
