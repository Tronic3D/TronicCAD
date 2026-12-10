//! Graphics from SVG files for the board: the filled area of every path and
//! line, as outer contours with their holes, in nanometres.
//!
//! Colours, images and text that was not turned into paths are left out. The
//! graphic is scaled to the width asked for and centred on the origin. Like
//! text, it is kept as seen from above and mirrored for the bottom on export.

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;
use tronic_schematic::Point;
use usvg::tiny_skia_path::{Path, PathSegment, Transform};

use crate::zones::FillShape;

/// Largest SVG file read: 5 MB.
pub const MAX_SVG_BYTES: usize = 5 * 1024 * 1024;
/// Most corners a graphic may have, so that drawing and Gerber stay quick.
pub const MAX_GRAPHIC_POINTS: usize = 200_000;
/// Smallest and largest width of a graphic: 0.5 mm to 300 mm.
pub const MIN_GRAPHIC_WIDTH: i64 = 500_000;
pub const MAX_GRAPHIC_WIDTH: i64 = 300_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GraphicError {
    #[error("the file is not a readable SVG")]
    Unreadable,
    #[error("the SVG has no filled area or line")]
    Empty,
    #[error("the SVG is too large or too detailed")]
    TooLarge,
    #[error("the width is out of range")]
    InvalidWidth,
}

type Contour = Vec<[f64; 2]>;

/// The area of an SVG, `width` nanometres wide, centred on the origin.
pub fn svg_shapes(data: &[u8], width: i64) -> Result<Vec<FillShape>, GraphicError> {
    if !(MIN_GRAPHIC_WIDTH..=MAX_GRAPHIC_WIDTH).contains(&width) {
        return Err(GraphicError::InvalidWidth);
    }
    if data.len() > MAX_SVG_BYTES {
        return Err(GraphicError::TooLarge);
    }
    let options = usvg::Options {
        // Never load images or other files the SVG points to.
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_data(data, &options).map_err(|_| GraphicError::Unreadable)?;
    let size = tree.size();
    let tolerance = f64::from(size.width().max(size.height())) / 4000.0;

    let mut parts: Vec<Contour> = Vec::new();
    collect(tree.root(), tolerance.max(1e-6), &mut parts)?;
    // All pieces together: overlapping ones merge, holes stay holes.
    let merged = parts.overlay(
        &Vec::<Contour>::new(),
        OverlayRule::Subject,
        FillRule::NonZero,
    );
    if merged.is_empty() {
        return Err(GraphicError::Empty);
    }

    let (mut min, mut max) = ([f64::MAX; 2], [f64::MIN; 2]);
    for point in merged.iter().flatten().flatten() {
        for axis in 0..2 {
            min[axis] = min[axis].min(point[axis]);
            max[axis] = max[axis].max(point[axis]);
        }
    }
    let span = max[0] - min[0];
    if span <= 0.0 || max[1] - min[1] <= 0.0 {
        return Err(GraphicError::Empty);
    }
    let scale = width as f64 / span;
    let centre = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];

    let mut count = 0;
    let mut shapes: Vec<FillShape> = Vec::with_capacity(merged.len());
    for shape in merged {
        let mut contours = Vec::with_capacity(shape.len());
        for contour in shape {
            let mut points: Vec<Point> = contour
                .iter()
                .map(|[x, y]| {
                    Point::new(
                        ((x - centre[0]) * scale).round() as i64,
                        ((y - centre[1]) * scale).round() as i64,
                    )
                })
                .collect();
            points.dedup();
            if points.len() >= 3 {
                count += points.len();
                contours.push(points);
            }
        }
        if !contours.is_empty() {
            shapes.push(contours);
        }
    }
    if count > MAX_GRAPHIC_POINTS {
        return Err(GraphicError::TooLarge);
    }
    if shapes.is_empty() {
        return Err(GraphicError::Empty);
    }
    Ok(shapes)
}

fn collect(
    group: &usvg::Group,
    tolerance: f64,
    out: &mut Vec<Contour>,
) -> Result<(), GraphicError> {
    for node in group.children() {
        match node {
            usvg::Node::Group(group) => collect(group, tolerance, out)?,
            usvg::Node::Path(path) if path.is_visible() => {
                let transform = path.abs_transform();
                if let Some(fill) = path.fill() {
                    let rule = match fill.rule() {
                        usvg::FillRule::NonZero => FillRule::NonZero,
                        usvg::FillRule::EvenOdd => FillRule::EvenOdd,
                    };
                    let contours = flatten(path.data(), transform, tolerance);
                    simplified(&contours, rule, out);
                }
                if let Some(stroke) = path.stroke() {
                    if let Some(outline) = path.data().stroke(&stroke.to_tiny_skia(), 1.0) {
                        let contours = flatten(&outline, transform, tolerance);
                        simplified(&contours, FillRule::NonZero, out);
                    }
                }
                if out.iter().map(Vec::len).sum::<usize>() > MAX_GRAPHIC_POINTS * 4 {
                    return Err(GraphicError::TooLarge);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// One path's area under its own fill rule, as contours that a non-zero union keeps.
fn simplified(contours: &[Contour], rule: FillRule, out: &mut Vec<Contour>) {
    if contours.is_empty() {
        return;
    }
    let shapes = contours.overlay(&Vec::<Contour>::new(), OverlayRule::Subject, rule);
    out.extend(shapes.into_iter().flatten());
}

/// Straight pieces of a path, curves split finely enough for the board.
fn flatten(path: &Path, transform: Transform, tolerance: f64) -> Vec<Contour> {
    let map = |p: usvg::tiny_skia_path::Point| {
        let mut points = [p];
        transform.map_points(&mut points);
        [f64::from(points[0].x), f64::from(points[0].y)]
    };
    let mut contours = Vec::new();
    let mut current: Contour = Vec::new();
    let mut last = [0.0, 0.0];
    let finish = |current: &mut Contour, contours: &mut Vec<Contour>| {
        if current.len() >= 3 {
            contours.push(std::mem::take(current));
        } else {
            current.clear();
        }
    };
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => {
                finish(&mut current, &mut contours);
                last = map(p);
                current.push(last);
            }
            PathSegment::LineTo(p) => {
                last = map(p);
                current.push(last);
            }
            PathSegment::QuadTo(c, p) => {
                let (c, p) = (map(c), map(p));
                let steps = steps(&[last, c, p], tolerance);
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    let u = 1.0 - t;
                    current.push([
                        u * u * last[0] + 2.0 * u * t * c[0] + t * t * p[0],
                        u * u * last[1] + 2.0 * u * t * c[1] + t * t * p[1],
                    ]);
                }
                last = p;
            }
            PathSegment::CubicTo(c1, c2, p) => {
                let (c1, c2, p) = (map(c1), map(c2), map(p));
                let steps = steps(&[last, c1, c2, p], tolerance);
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    let u = 1.0 - t;
                    current.push([
                        u * u * u * last[0]
                            + 3.0 * u * u * t * c1[0]
                            + 3.0 * u * t * t * c2[0]
                            + t * t * t * p[0],
                        u * u * u * last[1]
                            + 3.0 * u * u * t * c1[1]
                            + 3.0 * u * t * t * c2[1]
                            + t * t * t * p[1],
                    ]);
                }
                last = p;
            }
            PathSegment::Close => finish(&mut current, &mut contours),
        }
    }
    finish(&mut current, &mut contours);
    contours
}

/// Pieces for a curve: its control polygon's length over the tolerance, 2 to 64.
fn steps(points: &[[f64; 2]], tolerance: f64) -> usize {
    let length: f64 = points
        .windows(2)
        .map(|pair| (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]))
        .sum();
    ((length / tolerance).sqrt().ceil() as usize).clamp(2, 64)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const SQUARE_WITH_HOLE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">
        <path fill-rule="evenodd" d="M0 0H10V10H0Z M3 3H7V7H3Z"/></svg>"#;

    fn area(contour: &[Point]) -> f64 {
        let n = contour.len();
        (0..n)
            .map(|i| {
                let (a, b) = (contour[i], contour[(i + 1) % n]);
                a.x as f64 * b.y as f64 - a.y as f64 * b.x as f64
            })
            .sum::<f64>()
            .abs()
            / 2.0
    }

    #[test]
    fn a_square_with_a_hole_keeps_the_hole_and_the_width() {
        let shapes = svg_shapes(SQUARE_WITH_HOLE.as_bytes(), 20_000_000).unwrap();
        assert_eq!(shapes.len(), 1);
        assert_eq!(shapes[0].len(), 2, "outer contour and hole");
        let xs: Vec<i64> = shapes[0][0].iter().map(|p| p.x).collect();
        assert_eq!(xs.iter().min(), Some(&-10_000_000));
        assert_eq!(xs.iter().max(), Some(&10_000_000));
        // 20 × 20 mm with an 8 × 8 mm hole.
        let filled = area(&shapes[0][0]) - area(&shapes[0][1]);
        assert!((filled - (400.0 - 64.0) * 1e12).abs() < 1e10, "{filled}");
    }

    #[test]
    fn lines_count_with_their_width_and_circles_are_round() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
            <line x1="0" y1="50" x2="100" y2="50" stroke="black" stroke-width="10"/>
            <circle cx="50" cy="50" r="20" fill="red"/></svg>"#;
        let shapes = svg_shapes(svg.as_bytes(), 10_000_000).unwrap();
        assert_eq!(shapes.len(), 1, "line and circle overlap into one area");
        assert!(
            shapes[0][0].len() > 12,
            "the circle is made of many corners"
        );
    }

    #[test]
    fn unreadable_empty_and_out_of_range_are_refused() {
        assert_eq!(
            svg_shapes(b"no svg", 10_000_000),
            Err(GraphicError::Unreadable)
        );
        let empty = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><text x="1" y="5">Hi</text></svg>"#;
        assert_eq!(
            svg_shapes(empty.as_bytes(), 10_000_000),
            Err(GraphicError::Empty)
        );
        assert_eq!(
            svg_shapes(SQUARE_WITH_HOLE.as_bytes(), 1),
            Err(GraphicError::InvalidWidth)
        );
        let huge = vec![b' '; MAX_SVG_BYTES + 1];
        assert_eq!(svg_shapes(&huge, 10_000_000), Err(GraphicError::TooLarge));
    }

    #[test]
    fn images_the_svg_points_to_are_not_loaded() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 10 10">
            <image href="C:/Windows/win.ini" width="10" height="10"/><rect width="2" height="2"/></svg>"#;
        let shapes = svg_shapes(svg.as_bytes(), 10_000_000).unwrap();
        assert_eq!(shapes.len(), 1);
    }
}
