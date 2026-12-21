//! Exact distances between copper shapes, in nanometres as f64.

use std::collections::{HashMap, HashSet};
use tronic_schematic::Point;

type P = (f64, f64);

fn to_f(p: Point) -> P {
    (p.x as f64, p.y as f64)
}

/// Tracks and round pads are capsules, rectangular pads axis-parallel boxes,
/// and all other pads four corners with a radius around them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Capsule {
        a: P,
        b: P,
        r: f64,
    },
    Box {
        min: P,
        max: P,
    },
    /// Everything within `r` of a convex quadrilateral, whose corners run like
    /// those of a box: top left, top right, bottom right, bottom left.
    Hull {
        corners: [P; 4],
        r: f64,
    },
}

fn dot(a: P, b: P) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

fn sub(a: P, b: P) -> P {
    (a.0 - b.0, a.1 - b.1)
}

fn norm(a: P) -> f64 {
    a.0.hypot(a.1)
}

fn point_segment(p: P, a: P, b: P) -> f64 {
    let ab = sub(b, a);
    let len = dot(ab, ab);
    if len == 0.0 {
        return norm(sub(p, a));
    }
    let t = (dot(sub(p, a), ab) / len).clamp(0.0, 1.0);
    norm(sub(p, (a.0 + ab.0 * t, a.1 + ab.1 * t)))
}

fn cross(a: P, b: P) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

/// Whether two segments properly cross or touch.
pub fn segments_intersect(a: P, b: P, c: P, d: P) -> bool {
    let d1 = cross(sub(d, c), sub(a, c));
    let d2 = cross(sub(d, c), sub(b, c));
    let d3 = cross(sub(b, a), sub(c, a));
    let d4 = cross(sub(b, a), sub(d, a));
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return true;
    }
    (d1 == 0.0 && point_segment(a, c, d) == 0.0)
        || (d2 == 0.0 && point_segment(b, c, d) == 0.0)
        || (d3 == 0.0 && point_segment(c, a, b) == 0.0)
        || (d4 == 0.0 && point_segment(d, a, b) == 0.0)
}

fn segment_segment(a: P, b: P, c: P, d: P) -> f64 {
    if segments_intersect(a, b, c, d) {
        return 0.0;
    }
    point_segment(a, c, d)
        .min(point_segment(b, c, d))
        .min(point_segment(c, a, b))
        .min(point_segment(d, a, b))
}

fn point_box(p: P, min: P, max: P) -> f64 {
    let dx = (min.0 - p.0).max(p.0 - max.0).max(0.0);
    let dy = (min.1 - p.1).max(p.1 - max.1).max(0.0);
    dx.hypot(dy)
}

fn segment_box(a: P, b: P, min: P, max: P) -> f64 {
    let inside = |p: P| p.0 >= min.0 && p.0 <= max.0 && p.1 >= min.1 && p.1 <= max.1;
    if inside(a) || inside(b) {
        return 0.0;
    }
    let corners = [min, (max.0, min.1), max, (min.0, max.1)];
    let mut best = point_box(a, min, max).min(point_box(b, min, max));
    for i in 0..4 {
        best = best.min(segment_segment(a, b, corners[i], corners[(i + 1) % 4]));
    }
    best
}

/// Signed distance of a point from the edge of a convex polygon whose corners
/// run like those of a box: positive inside.
fn depth(p: P, corners: &[P; 4]) -> f64 {
    let mut least = f64::MAX;
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let edge = sub(b, a);
        let length = norm(edge);
        if length > 0.0 {
            least = least.min(cross(edge, sub(p, a)) / length);
        }
    }
    least
}

/// Distance of two convex cores: segments, points or quadrilaterals.
fn core_distance(one: &Core, other: &Core) -> f64 {
    let inside = |p: P, core: &Core| matches!(core, Core::Quad(q) if depth(p, q) >= 0.0);
    if inside(one.points()[0], other) || inside(other.points()[0], one) {
        return 0.0;
    }
    let mut best = f64::MAX;
    for (a, b) in one.edges() {
        for (c, d) in other.edges() {
            best = best.min(segment_segment(a, b, c, d));
        }
    }
    best
}

/// A shape without its radius.
enum Core {
    Segment([P; 2]),
    Quad([P; 4]),
}

impl Core {
    fn points(&self) -> &[P] {
        match self {
            Self::Segment(points) => points,
            Self::Quad(points) => points,
        }
    }

    fn edges(&self) -> Vec<(P, P)> {
        match self {
            Self::Segment([a, b]) => vec![(*a, *b)],
            Self::Quad(q) => (0..4).map(|i| (q[i], q[(i + 1) % 4])).collect(),
        }
    }
}

/// The corners of a convex quadrilateral with every edge moved outwards.
fn moved_out(corners: &[P; 4], by: f64) -> [P; 4] {
    let mut out = *corners;
    for (i, corner) in out.iter_mut().enumerate() {
        let here = corners[i];
        // A triangle has one corner twice; its neighbours are the next others.
        let other = |steps: [usize; 3]| {
            steps
                .map(|s| corners[(i + s) % 4])
                .into_iter()
                .find(|q| *q != here)
        };
        let (Some(before), Some(after)) = (other([3, 2, 1]), other([1, 2, 3])) else {
            continue;
        };
        let (u, v) = (sub(here, before), sub(after, here));
        let (lu, lv) = (norm(u), norm(v));
        if lu == 0.0 || lv == 0.0 {
            continue;
        }
        let (u, v) = ((u.0 / lu, u.1 / lu), (v.0 / lv, v.1 / lv));
        let sin = cross(u, v);
        if sin.abs() < 1e-9 {
            continue;
        }
        *corner = (
            here.0 + by * (u.0 - v.0) / sin,
            here.1 + by * (u.1 - v.1) / sin,
        );
    }
    out
}

/// Turns a point about another one, clockwise on screen (Y down).
fn turned(p: P, about: P, degrees: f64) -> P {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let d = sub(p, about);
    (
        about.0 + d.0 * cos - d.1 * sin,
        about.1 + d.0 * sin + d.1 * cos,
    )
}

impl Shape {
    /// A rectangle of which the opposite sides may differ in length, with
    /// rounded corners. `taper.0` is how much wider the bottom is than the
    /// top, `taper.1` how much higher the right side is than the left.
    pub fn quad(at: Point, size: Point, taper: Point, corner: i64) -> Self {
        let c = to_f(at);
        let (w, h) = (size.x as f64 / 2.0, size.y as f64 / 2.0);
        let (tx, ty) = (taper.x as f64 / 4.0, taper.y as f64 / 4.0);
        let corners = [
            (c.0 - (w - tx), c.1 - (h - ty)),
            (c.0 + (w - tx), c.1 - (h + ty)),
            (c.0 + (w + tx), c.1 + (h + ty)),
            (c.0 - (w + tx), c.1 + (h - ty)),
        ];
        let r = corner as f64;
        if r <= 0.0 {
            return Self::Hull { corners, r: 0.0 };
        }
        Self::Hull {
            corners: moved_out(&corners, -r),
            r,
        }
    }

    /// The shape turned about a point, clockwise on screen.
    pub fn rotated(&self, about: Point, degrees: f64) -> Self {
        if degrees == 0.0 {
            return *self;
        }
        let about = to_f(about);
        match *self {
            Self::Capsule { a, b, r } => Self::Capsule {
                a: turned(a, about, degrees),
                b: turned(b, about, degrees),
                r,
            },
            Self::Box { min, max } => Self::Hull {
                corners: [min, (max.0, min.1), max, (min.0, max.1)]
                    .map(|p| turned(p, about, degrees)),
                r: 0.0,
            },
            Self::Hull { corners, r } => Self::Hull {
                corners: corners.map(|p| turned(p, about, degrees)),
                r,
            },
        }
    }

    /// The shape with its edge moved outwards. Sharp corners stay sharp.
    pub fn grown(&self, by: f64) -> Self {
        match *self {
            Self::Capsule { a, b, r } => Self::Capsule { a, b, r: r + by },
            Self::Box { min, max } => Self::Box {
                min: (min.0 - by, min.1 - by),
                max: (max.0 + by, max.1 + by),
            },
            Self::Hull { corners, r } if r > 0.0 => Self::Hull { corners, r: r + by },
            Self::Hull { corners, r } => Self::Hull {
                corners: moved_out(&corners, by),
                r,
            },
        }
    }

    /// How far a point lies inside the shape, up to its nearest edge;
    /// negative outside.
    pub fn depth_of(&self, p: Point) -> f64 {
        let p = to_f(p);
        match self {
            Self::Capsule { a, b, r } => r - point_segment(p, *a, *b),
            Self::Box { min, max } => (p.0 - min.0)
                .min(max.0 - p.0)
                .min(p.1 - min.1)
                .min(max.1 - p.1),
            Self::Hull { corners, r } => {
                let inner = depth(p, corners);
                if inner >= 0.0 {
                    inner + r
                } else {
                    r - core_distance(&Core::Segment([p, p]), &Core::Quad(*corners))
                }
            }
        }
    }

    fn core(&self) -> (Core, f64) {
        match *self {
            Self::Capsule { a, b, r } => (Core::Segment([a, b]), r),
            Self::Box { min, max } => (Core::Quad([min, (max.0, min.1), max, (min.0, max.1)]), 0.0),
            Self::Hull { corners, r } => (Core::Quad(corners), r),
        }
    }

    pub fn track(a: Point, b: Point, width: i64) -> Self {
        Self::Capsule {
            a: to_f(a),
            b: to_f(b),
            r: width as f64 / 2.0,
        }
    }

    pub fn circle(at: Point, diameter: i64) -> Self {
        Self::track(at, at, diameter)
    }

    /// An oblong pad: a capsule along its longer side.
    pub fn oblong(at: Point, size: Point) -> Self {
        let c = to_f(at);
        let (w, h) = (size.x as f64, size.y as f64);
        if w >= h {
            let half = (w - h) / 2.0;
            Self::Capsule {
                a: (c.0 - half, c.1),
                b: (c.0 + half, c.1),
                r: h / 2.0,
            }
        } else {
            let half = (h - w) / 2.0;
            Self::Capsule {
                a: (c.0, c.1 - half),
                b: (c.0, c.1 + half),
                r: w / 2.0,
            }
        }
    }

    pub fn rect(at: Point, size: Point) -> Self {
        let c = to_f(at);
        let (w, h) = (size.x as f64 / 2.0, size.y as f64 / 2.0);
        Self::Box {
            min: (c.0 - w, c.1 - h),
            max: (c.0 + w, c.1 + h),
        }
    }

    /// Gap between two shapes; zero or negative means they touch or overlap.
    pub fn gap(&self, other: &Shape) -> f64 {
        match (self, other) {
            (
                Self::Capsule { a, b, r },
                Self::Capsule {
                    a: c,
                    b: d,
                    r: other_r,
                },
            ) => segment_segment(*a, *b, *c, *d) - r - other_r,
            (Self::Capsule { a, b, r }, Self::Box { min, max })
            | (Self::Box { min, max }, Self::Capsule { a, b, r }) => {
                segment_box(*a, *b, *min, *max) - r
            }
            (Self::Box { min, max }, Self::Box { min: c, max: d }) => {
                let dx = (c.0 - max.0).max(min.0 - d.0);
                let dy = (c.1 - max.1).max(min.1 - d.1);
                if dx <= 0.0 && dy <= 0.0 {
                    dx.max(dy)
                } else {
                    dx.max(0.0).hypot(dy.max(0.0))
                }
            }
            (Self::Hull { .. }, _) | (_, Self::Hull { .. }) => {
                let ((one, r), (two, other_r)) = (self.core(), other.core());
                core_distance(&one, &two) - r - other_r
            }
        }
    }

    pub fn distance_to_segment(&self, a: Point, b: Point) -> f64 {
        self.gap(&Shape::track(a, b, 0))
    }

    /// (min x, min y, max x, max y)
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        match self {
            Self::Capsule { a, b, r } => (
                a.0.min(b.0) - r,
                a.1.min(b.1) - r,
                a.0.max(b.0) + r,
                a.1.max(b.1) + r,
            ),
            Self::Box { min, max } => (min.0, min.1, max.0, max.1),
            Self::Hull { corners, r } => corners.iter().fold(
                (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
                |(x0, y0, x1, y1), p| {
                    (
                        x0.min(p.0 - r),
                        y0.min(p.1 - r),
                        x1.max(p.0 + r),
                        y1.max(p.1 + r),
                    )
                },
            ),
        }
    }

    /// A point on the centre of the shape.
    pub fn center(&self) -> P {
        match self {
            Self::Capsule { a, b, .. } => ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
            Self::Box { min, max } => ((min.0 + max.0) / 2.0, (min.1 + max.1) / 2.0),
            Self::Hull { corners, .. } => {
                let sum = corners
                    .iter()
                    .fold((0.0, 0.0), |sum, p| (sum.0 + p.0, sum.1 + p.1));
                (sum.0 / 4.0, sum.1 / 4.0)
            }
        }
    }

    /// An outline polygon around the shape, grown by `margin`, counter-clockwise
    /// and never smaller than the true shape.
    pub fn polygon(&self, margin: f64) -> Vec<[f64; 2]> {
        match self {
            Self::Box { min, max } => vec![
                [min.0 - margin, min.1 - margin],
                [max.0 + margin, min.1 - margin],
                [max.0 + margin, max.1 + margin],
                [min.0 - margin, max.1 + margin],
            ],
            Self::Hull { corners, r } => {
                if *r == 0.0 {
                    return moved_out(corners, margin).map(|p| [p.0, p.1]).to_vec();
                }
                let radius = r + margin;
                let normal = |i: usize| {
                    let edge = sub(corners[(i + 1) % 4], corners[i % 4]);
                    (-edge.0).atan2(edge.1)
                };
                let mut points = Vec::new();
                for (i, corner) in corners.iter().enumerate() {
                    let from = normal(i + 3);
                    let turn = (normal(i) - from).rem_euclid(std::f64::consts::TAU);
                    let steps = (turn / std::f64::consts::FRAC_PI_8).ceil().max(1.0);
                    let half = turn / (2.0 * steps);
                    // Circumscribed, so that the polygon contains the round corner.
                    let outer = radius / half.cos();
                    for step in 0..steps as usize {
                        let t = from + half * (2 * step + 1) as f64;
                        points.push([corner.0 + outer * t.cos(), corner.1 + outer * t.sin()]);
                    }
                }
                points
            }
            Self::Capsule { a, b, r } => {
                let radius = r + margin;
                let angle = (b.1 - a.1).atan2(b.0 - a.0);
                const STEPS: usize = 8;
                // Circumscribed, so that the polygon contains the round end.
                let outer = radius / (std::f64::consts::PI / (2.0 * STEPS as f64)).cos();
                let mut points = Vec::with_capacity(2 * STEPS + 2);
                for i in 0..=STEPS {
                    let t = angle - std::f64::consts::FRAC_PI_2
                        + std::f64::consts::PI * i as f64 / STEPS as f64;
                    points.push([b.0 + outer * t.cos(), b.1 + outer * t.sin()]);
                }
                for i in 0..=STEPS {
                    let t = angle
                        + std::f64::consts::FRAC_PI_2
                        + std::f64::consts::PI * i as f64 / STEPS as f64;
                    points.push([a.0 + outer * t.cos(), a.1 + outer * t.sin()]);
                }
                points
            }
        }
    }
}

/// Point in polygon set, even-odd over all contours, so holes count.
pub fn in_polygons(p: P, contours: &[Vec<[f64; 2]>]) -> bool {
    let mut inside = false;
    for contour in contours {
        let mut j = contour.len().wrapping_sub(1);
        for i in 0..contour.len() {
            let (a, b) = (contour[i], contour[j]);
            if (a[1] > p.1) != (b[1] > p.1)
                && p.0 < (b[0] - a[0]) * (p.1 - a[1]) / (b[1] - a[1]) + a[0]
            {
                inside = !inside;
            }
            j = i;
        }
    }
    inside
}

/// Removes repeated points, as a double click or closing on the first point
/// produces, so that they are not taken for a crossing.
pub fn clean_polygon(mut points: Vec<Point>) -> Vec<Point> {
    points.dedup();
    while points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    points
}

/// Whether a closed polygon crosses itself or is degenerate.
pub fn polygon_is_invalid(points: &[Point]) -> bool {
    if points.len() < 3 {
        return true;
    }
    let n = points.len();
    for i in 0..n {
        let (a, b) = (to_f(points[i]), to_f(points[(i + 1) % n]));
        for j in i + 1..n {
            // Neighbouring edges share a point by construction.
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            let (c, d) = (to_f(points[j]), to_f(points[(j + 1) % n]));
            if segments_intersect(a, b, c, d) {
                return true;
            }
        }
    }
    let area: f64 = (0..n)
        .map(|i| cross(to_f(points[i]), to_f(points[(i + 1) % n])))
        .sum();
    area == 0.0
}

/// How far a point lies inside a polygon, up to its nearest edge; negative
/// outside.
pub fn polygon_depth(p: Point, polygon: &[Point]) -> f64 {
    let at = to_f(p);
    let n = polygon.len();
    let edge = (0..n)
        .map(|i| point_segment(at, to_f(polygon[i]), to_f(polygon[(i + 1) % n])))
        .fold(f64::MAX, f64::min);
    let contour: Vec<[f64; 2]> = polygon.iter().map(|p| [p.x as f64, p.y as f64]).collect();
    if in_polygons(at, &[contour]) {
        edge
    } else {
        -edge
    }
}

/// A simple polygon as triangles that cover it exactly, each a shape without
/// radius. Nothing for an outline that crosses itself.
pub fn polygon_pieces(points: &[Point]) -> Vec<Shape> {
    let mut left: Vec<P> = points.iter().map(|p| to_f(*p)).collect();
    let n = left.len();
    let area: f64 = (0..n).map(|i| cross(left[i], left[(i + 1) % n])).sum();
    if area < 0.0 {
        left.reverse();
    }
    let mut pieces = Vec::new();
    while left.len() >= 3 {
        let n = left.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (left[(i + n - 1) % n], left[i], left[(i + 1) % n]);
            let turn = cross(sub(b, a), sub(c, b));
            // Corners on a straight line go without leaving a triangle.
            turn == 0.0
                || (turn > 0.0
                    && left.iter().all(|p| {
                        *p == a
                            || *p == b
                            || *p == c
                            || cross(sub(b, a), sub(*p, a)) < 0.0
                            || cross(sub(c, b), sub(*p, b)) < 0.0
                            || cross(sub(a, c), sub(*p, c)) < 0.0
                    }))
        });
        let Some(i) = ear else {
            return Vec::new();
        };
        let (a, b, c) = (left[(i + n - 1) % n], left[i], left[(i + 1) % n]);
        if cross(sub(b, a), sub(c, b)) > 0.0 {
            pieces.push(Shape::Hull {
                corners: [a, b, c, c],
                r: 0.0,
            });
        }
        left.remove(i);
    }
    pieces
}

/// Spatial index over bounding boxes.
pub struct Grid {
    cell: f64,
    cells: HashMap<(i64, i64), Vec<usize>>,
}

impl Grid {
    pub fn new(cell: f64) -> Self {
        Self {
            cell,
            cells: HashMap::new(),
        }
    }

    fn range(&self, bounds: (f64, f64, f64, f64)) -> impl Iterator<Item = (i64, i64)> {
        let c = self.cell;
        let (x0, y0) = ((bounds.0 / c).floor() as i64, (bounds.1 / c).floor() as i64);
        let (x1, y1) = ((bounds.2 / c).floor() as i64, (bounds.3 / c).floor() as i64);
        (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
    }

    pub fn insert(&mut self, index: usize, bounds: (f64, f64, f64, f64)) {
        for key in self.range(bounds).collect::<Vec<_>>() {
            self.cells.entry(key).or_default().push(index);
        }
    }

    /// Indices whose cells overlap the bounds, each once.
    pub fn query(&self, bounds: (f64, f64, f64, f64)) -> Vec<usize> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for key in self.range(bounds) {
            if let Some(list) = self.cells.get(&key) {
                for &index in list {
                    if seen.insert(index) {
                        out.push(index);
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
#[allow(clippy::panic)]
mod tests {
    use super::*;

    const MM: i64 = 1_000_000;

    fn p(x: i64, y: i64) -> Point {
        Point::new(x * MM, y * MM)
    }

    #[test]
    fn parallel_tracks_measure_edge_to_edge() {
        let a = Shape::track(p(0, 0), p(10, 0), MM);
        let b = Shape::track(p(0, 3), p(10, 3), MM);
        assert_eq!(a.gap(&b), 2.0 * MM as f64);
    }

    #[test]
    fn crossing_tracks_overlap() {
        let a = Shape::track(p(0, 0), p(10, 0), MM);
        let b = Shape::track(p(5, -5), p(5, 5), MM);
        assert!(a.gap(&b) < 0.0);
    }

    #[test]
    fn diagonal_distance_is_exact() {
        let a = Shape::circle(p(0, 0), 0);
        let b = Shape::circle(p(3, 4), 0);
        assert_eq!(a.gap(&b), 5.0 * MM as f64);
    }

    #[test]
    fn box_gaps_cover_all_cases() {
        let a = Shape::rect(p(0, 0), p(2, 2));
        assert_eq!(a.gap(&Shape::rect(p(5, 0), p(2, 2))), 3.0 * MM as f64);
        let diagonal = a.gap(&Shape::rect(p(4, 4), p(2, 2)));
        assert!((diagonal - 2f64.hypot(2.0) * MM as f64).abs() < 1.0);
        assert!(a.gap(&Shape::rect(p(1, 0), p(2, 2))) < 0.0);
        assert_eq!(a.gap(&Shape::circle(p(4, 0), 2 * MM)), 2.0 * MM as f64);
        assert!(a.gap(&Shape::track(p(-5, 0), p(5, 0), 0)) <= 0.0);
    }

    #[test]
    fn oblong_pads_are_capsules_along_the_long_side() {
        let shape = Shape::oblong(p(0, 0), p(4, 2));
        assert_eq!(shape.bounds(), (-2.0e6, -1.0e6, 2.0e6, 1.0e6));
        let tall = Shape::oblong(p(0, 0), p(2, 4));
        assert_eq!(tall.bounds(), (-1.0e6, -2.0e6, 1.0e6, 2.0e6));
    }

    #[test]
    fn capsule_polygon_contains_the_shape() {
        let shape = Shape::track(p(0, 0), p(10, 5), 2 * MM);
        let polygon = shape.polygon(0.0);
        for t in 0..64 {
            let angle = t as f64 / 64.0 * std::f64::consts::TAU;
            let q = (1.99e6 / 2.0 * angle.cos(), 1.99e6 / 2.0 * angle.sin());
            assert!(in_polygons(q, std::slice::from_ref(&polygon)), "{q:?}");
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1.0
    }

    #[test]
    fn a_hull_without_extras_measures_like_a_box() {
        let hull = Shape::quad(p(0, 0), p(4, 2), p(0, 0), 0);
        let plain = Shape::rect(p(0, 0), p(4, 2));
        for other in [
            Shape::rect(p(5, 0), p(2, 2)),
            Shape::rect(p(5, 5), p(2, 2)),
            Shape::circle(p(4, 4), MM),
            Shape::track(p(-5, 3), p(5, 2), MM),
        ] {
            assert!(close(hull.gap(&other), plain.gap(&other)), "{other:?}");
            assert!(close(other.gap(&hull), plain.gap(&other)), "{other:?}");
        }
        assert_eq!(hull.bounds(), plain.bounds());
        // One inside the other touches, whichever way it is asked.
        let small = Shape::circle(p(0, 0), MM / 2);
        assert!(hull.gap(&small) <= 0.0 && small.gap(&hull) <= 0.0);
    }

    #[test]
    fn rounded_corners_give_room_at_the_corner_only() {
        let rounded = Shape::quad(p(0, 0), p(4, 4), p(0, 0), MM);
        assert!(close(
            rounded.gap(&Shape::circle(p(5, 0), 0)),
            3.0 * MM as f64
        ));
        // From the centre of the corner (1, 1): 3-4-5 triangle.
        let gap = rounded.gap(&Shape::circle(p(4, 5), 0));
        assert!(close(gap, 4.0 * MM as f64), "{gap}");
        let (x0, y0, x1, y1) = rounded.bounds();
        assert!(close(x0, -2e6) && close(y0, -2e6) && close(x1, 2e6) && close(y1, 2e6));
    }

    #[test]
    fn turned_shapes_lie_where_they_should() {
        let square = Shape::rect(p(0, 0), p(2, 2)).rotated(p(0, 0), 45.0);
        let reach = 2f64.sqrt() * 1e6;
        assert!(close(square.bounds().2, reach), "{:?}", square.bounds());
        // Clockwise on screen: the right end of a lying pad goes down.
        let Shape::Capsule { b, .. } = Shape::oblong(p(0, 0), p(4, 2)).rotated(p(0, 0), 30.0)
        else {
            panic!("an oblong stays a capsule");
        };
        assert!(b.1 > 0.0);
    }

    #[test]
    fn a_taper_widens_the_bottom_and_the_right() {
        let Shape::Hull { corners, .. } = Shape::quad(p(0, 0), p(4, 2), p(2, 0), 0) else {
            panic!("a hull");
        };
        assert!(close(corners[1].0 - corners[0].0, 3e6));
        assert!(close(corners[2].0 - corners[3].0, 5e6));
        let Shape::Hull { corners, .. } = Shape::quad(p(0, 0), p(4, 2), p(0, 1), 0) else {
            panic!("a hull");
        };
        assert!(close(corners[3].1 - corners[0].1, 1.5e6));
        assert!(close(corners[2].1 - corners[1].1, 2.5e6));
    }

    #[test]
    fn a_grown_polygon_keeps_its_distance_from_the_shape() {
        let margin = 0.3e6;
        for shape in [
            Shape::quad(p(1, 2), p(4, 2), p(0, 0), MM / 2).rotated(p(1, 2), 20.0),
            Shape::quad(p(1, 2), p(4, 2), p(1, 0), 0).rotated(p(1, 2), -33.0),
            Shape::quad(p(1, 2), p(4, 2), p(0, 1), MM / 4),
        ] {
            let polygon = shape.polygon(margin);
            let n = polygon.len();
            for i in 0..n {
                let (a, b) = (polygon[i], polygon[(i + 1) % n]);
                let edge = Shape::Capsule {
                    a: (a[0], a[1]),
                    b: (b[0], b[1]),
                    r: 0.0,
                };
                let gap = shape.gap(&edge);
                assert!(gap > margin - 1.0 && gap < margin * 1.5, "{gap} {shape:?}");
            }
            assert!(in_polygons(shape.center(), &[polygon]));
            let grown = shape.grown(margin);
            let far = Shape::circle(p(20, 11), 0);
            assert!((shape.gap(&far) - grown.gap(&far)) >= margin - 1.0);
        }
    }

    #[test]
    fn depth_is_the_way_to_the_nearest_edge() {
        let at = p(0, 0);
        assert!(close(Shape::rect(at, p(4, 2)).depth_of(at), 1e6));
        assert!(close(Shape::circle(at, 2 * MM).depth_of(at), 1e6));
        assert!(close(
            Shape::quad(at, p(4, 2), at, MM / 2).depth_of(at),
            1e6
        ));
        assert!(Shape::quad(at, p(4, 2), at, MM / 2).depth_of(p(9, 0)) < 0.0);
    }

    #[test]
    fn point_in_polygon_respects_holes() {
        let outer = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let hole = vec![[4.0, 4.0], [6.0, 4.0], [6.0, 6.0], [4.0, 6.0]];
        let shape = [outer, hole];
        assert!(in_polygons((1.0, 1.0), &shape));
        assert!(!in_polygons((5.0, 5.0), &shape));
        assert!(!in_polygons((20.0, 5.0), &shape));
    }

    #[test]
    fn detects_self_crossing_outlines() {
        let square = [p(0, 0), p(10, 0), p(10, 10), p(0, 10)];
        assert!(!polygon_is_invalid(&square));
        let bow_tie = [p(0, 0), p(10, 10), p(10, 0), p(0, 10)];
        assert!(polygon_is_invalid(&bow_tie));
        assert!(polygon_is_invalid(&[p(0, 0), p(1, 1)]));
        assert!(polygon_is_invalid(&[p(0, 0), p(5, 0), p(10, 0)]));
    }

    #[test]
    fn repeated_points_are_not_a_crossing() {
        let square = vec![p(0, 0), p(10, 0), p(10, 10), p(0, 10)];
        // A double click on the last corner, and closing on the first.
        let clicked = vec![p(0, 0), p(10, 0), p(10, 10), p(0, 10), p(0, 10), p(0, 0)];
        assert!(polygon_is_invalid(&clicked));
        assert_eq!(clean_polygon(clicked), square);
        assert_eq!(clean_polygon(vec![p(0, 0), p(0, 0)]), vec![p(0, 0)]);
        assert!(polygon_is_invalid(&clean_polygon(vec![
            p(0, 0),
            p(10, 0),
            p(10, 0),
            p(0, 0)
        ])));
    }

    #[test]
    fn grid_finds_overlapping_items_once() {
        let mut grid = Grid::new(10.0);
        grid.insert(1, (0.0, 0.0, 25.0, 5.0));
        grid.insert(2, (100.0, 100.0, 101.0, 101.0));
        assert_eq!(grid.query((5.0, 1.0, 22.0, 2.0)), vec![1]);
        assert!(grid.query((50.0, 50.0, 51.0, 51.0)).is_empty());
    }

    #[test]
    fn polygons_fall_into_triangles_of_the_same_area() {
        // An L, once each way round, with a corner on a straight side.
        let mut corners = vec![
            p(0, 0),
            p(2, 0),
            p(4, 0),
            p(4, 1),
            p(1, 1),
            p(1, 3),
            p(0, 3),
        ];
        for _ in 0..2 {
            let pieces = polygon_pieces(&corners);
            let area: f64 = pieces
                .iter()
                .map(|piece| {
                    let Shape::Hull {
                        corners: [a, b, c, _],
                        ..
                    } = piece
                    else {
                        panic!("a triangle");
                    };
                    cross(sub(*b, *a), sub(*c, *a)) / 2.0
                })
                .sum();
            assert_eq!(area, 6.0 * (MM * MM) as f64);
            let near = |q: Point| {
                pieces
                    .iter()
                    .map(|piece| piece.gap(&Shape::circle(q, 0)))
                    .fold(f64::MAX, f64::min)
            };
            assert!(near(p(3, 1)) <= 0.0);
            assert_eq!(near(p(2, 2)), MM as f64);
            corners.reverse();
        }
        let crossed = [p(0, 0), p(2, 2), p(2, 0), p(0, 2)];
        assert!(polygon_is_invalid(&crossed));
    }

    #[test]
    fn a_triangle_grows_on_all_sides() {
        let piece = polygon_pieces(&[p(0, 0), p(4, 0), p(0, 4)])[0];
        let grown = piece.grown(MM as f64);
        assert!((grown.depth_of(p(0, 2)) - MM as f64).abs() < 1.0);
        assert!((grown.depth_of(p(2, 0)) - MM as f64).abs() < 1.0);
        assert!((grown.depth_of(p(2, 2)) - MM as f64).abs() < 1.0);
    }
}
