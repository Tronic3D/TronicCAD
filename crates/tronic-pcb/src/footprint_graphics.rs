//! The drawing of a footprint as made in the footprint editor, and what the
//! rest of the program reads from it: the silkscreen strokes and the
//! courtyard. Board view, Gerber, 3D and DRC keep reading only those two, so
//! a footprint with a drawing needs nothing new downstream.

use thiserror::Error;
use tronic_schematic::Point;

use crate::font::text_strokes;
use crate::model::{FootprintDef, FootprintGraphic, FootprintLayer, FootprintShape};

const MM: i64 = 1_000_000;
/// No drawing reaches farther from the origin than this.
pub const MAX_REACH: i64 = 100 * MM;
/// Most drawings of one footprint.
pub const MAX_GRAPHICS: usize = 2000;
/// Most points of one line or area.
pub const MAX_POINTS: usize = 500;
/// Longest text, in characters.
pub const MAX_TEXT: usize = 100;
/// Widest stroke.
pub const MAX_WIDTH: i64 = 5 * MM;
/// Courtyard margin around pads and drawing when none is drawn.
pub const COURTYARD_MARGIN: i64 = 250_000;
/// Longest straight piece of a circle or an arc on the silkscreen, in degrees.
const STEP_DEG: f64 = 10.0;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FootprintGraphicError {
    #[error("too many drawings")]
    TooMany,
    /// The drawing at this index reaches too far or has no size.
    #[error("drawing {0} is not usable")]
    Bad(usize),
    #[error("drawing {0} reaches too far")]
    TooFar(usize),
}

fn in_reach(p: Point) -> bool {
    p.x.abs() <= MAX_REACH && p.y.abs() <= MAX_REACH
}

/// Checks every drawing: sizes, reach, counts and text.
pub fn check_graphics(graphics: &[FootprintGraphic]) -> Result<(), FootprintGraphicError> {
    if graphics.len() > MAX_GRAPHICS {
        return Err(FootprintGraphicError::TooMany);
    }
    for (index, graphic) in graphics.iter().enumerate() {
        let bad = Err(FootprintGraphicError::Bad(index));
        let far = Err(FootprintGraphicError::TooFar(index));
        if graphic.width < 0 || graphic.width > MAX_WIDTH {
            return bad;
        }
        match &graphic.shape {
            FootprintShape::Line { points } | FootprintShape::Polygon { points, .. } => {
                let least = if matches!(graphic.shape, FootprintShape::Line { .. }) {
                    2
                } else {
                    3
                };
                if points.len() < least || points.len() > MAX_POINTS {
                    return bad;
                }
                if !points.iter().all(|p| in_reach(*p)) {
                    return far;
                }
            }
            FootprintShape::Rect { a, b, .. } => {
                if a.x == b.x || a.y == b.y {
                    return bad;
                }
                if !in_reach(*a) || !in_reach(*b) {
                    return far;
                }
            }
            FootprintShape::Circle { center, radius, .. }
            | FootprintShape::Arc { center, radius, .. } => {
                if *radius <= 0 {
                    return bad;
                }
                if !in_reach(*center) || *radius > MAX_REACH {
                    return far;
                }
                if let FootprintShape::Arc {
                    start_deg, end_deg, ..
                } = graphic.shape
                {
                    if start_deg == end_deg
                        || start_deg.unsigned_abs() > 720
                        || end_deg.unsigned_abs() > 720
                    {
                        return bad;
                    }
                }
            }
            FootprintShape::Text { at, text, height } => {
                let length = text.chars().count();
                if text.trim().is_empty()
                    || length > MAX_TEXT
                    || text.chars().any(char::is_control)
                    || *height < 300_000
                    || *height > 20 * MM
                {
                    return bad;
                }
                if !in_reach(*at) {
                    return far;
                }
            }
        }
    }
    Ok(())
}

/// The sweep of an arc in degrees, always positive and at most a full turn.
fn sweep(start_deg: i32, end_deg: i32) -> f64 {
    let mut sweep = f64::from(end_deg - start_deg) % 360.0;
    if sweep <= 0.0 {
        sweep += 360.0;
    }
    sweep
}

fn on_circle(center: Point, radius: i64, deg: f64) -> Point {
    let rad = deg.to_radians();
    Point::new(
        center.x + (radius as f64 * rad.cos()).round() as i64,
        center.y + (radius as f64 * rad.sin()).round() as i64,
    )
}

/// Points along an arc, both ends included.
fn arc_points(center: Point, radius: i64, start_deg: f64, sweep: f64) -> Vec<Point> {
    let steps = (sweep / STEP_DEG).ceil().max(1.0) as usize;
    (0..=steps)
        .map(|i| on_circle(center, radius, start_deg + sweep * i as f64 / steps as f64))
        .collect()
}

fn chain(points: &[Point], closed: bool) -> Vec<[Point; 2]> {
    let mut strokes: Vec<[Point; 2]> = points.windows(2).map(|w| [w[0], w[1]]).collect();
    if closed {
        if let (Some(first), Some(last)) = (points.first(), points.last()) {
            if first != last {
                strokes.push([*last, *first]);
            }
        }
    }
    strokes
}

/// The strokes of one drawing. Filled shapes give their outline.
fn strokes(shape: &FootprintShape) -> Vec<[Point; 2]> {
    match shape {
        FootprintShape::Line { points } => chain(points, false),
        FootprintShape::Polygon { points, .. } => chain(points, true),
        FootprintShape::Rect { a, b, .. } => {
            chain(&[*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y)], true)
        }
        FootprintShape::Circle { center, radius, .. } => {
            chain(&arc_points(*center, *radius, 0.0, 360.0), false)
        }
        FootprintShape::Arc {
            center,
            radius,
            start_deg,
            end_deg,
        } => chain(
            &arc_points(
                *center,
                *radius,
                f64::from(*start_deg),
                sweep(*start_deg, *end_deg),
            ),
            false,
        ),
        FootprintShape::Text { at, text, height } => text_strokes(text, *at, *height, false)
            .into_iter()
            .map(|(a, b)| [a, b])
            .collect(),
    }
}

impl FootprintDef {
    /// The silkscreen strokes to print: from the drawing when there is one,
    /// since footprints from a library folder keep only the drawing.
    pub fn silk_strokes(&self) -> Vec<[Point; 2]> {
        if self.graphics.is_empty() {
            self.silk.clone()
        } else {
            silk_of(&self.graphics)
        }
    }
}

/// The silkscreen strokes of a drawing.
pub fn silk_of(graphics: &[FootprintGraphic]) -> Vec<[Point; 2]> {
    graphics
        .iter()
        .filter(|graphic| graphic.layer == FootprintLayer::Silk)
        .flat_map(|graphic| strokes(&graphic.shape))
        .collect()
}

fn grow(bounds: &mut Option<(Point, Point)>, p: Point, margin: i64) {
    let (min, max) = bounds.get_or_insert((p, p));
    *min = Point::new(min.x.min(p.x - margin), min.y.min(p.y - margin));
    *max = Point::new(max.x.max(p.x + margin), max.y.max(p.y + margin));
}

/// The courtyard: around the courtyard drawings, or, without them, around
/// pads and every other drawing with the usual margin.
pub fn courtyard_of(footprint: &FootprintDef) -> [Point; 2] {
    let mut drawn = None;
    for graphic in &footprint.graphics {
        if graphic.layer == FootprintLayer::Courtyard {
            for [a, b] in strokes(&graphic.shape) {
                grow(&mut drawn, a, 0);
                grow(&mut drawn, b, 0);
            }
        }
    }
    if let Some((min, max)) = drawn {
        return [min, max];
    }
    let mut around = None;
    for pad in &footprint.pads {
        let (x0, y0, x1, y1) = pad.bounds();
        grow(
            &mut around,
            Point::new(x0.floor() as i64, y0.floor() as i64),
            0,
        );
        grow(
            &mut around,
            Point::new(x1.ceil() as i64, y1.ceil() as i64),
            0,
        );
    }
    for graphic in &footprint.graphics {
        let half = graphic.width / 2;
        for [a, b] in strokes(&graphic.shape) {
            grow(&mut around, a, half);
            grow(&mut around, b, half);
        }
    }
    let (min, max) = around.unwrap_or((Point::new(0, 0), Point::new(0, 0)));
    [
        Point::new(min.x - COURTYARD_MARGIN, min.y - COURTYARD_MARGIN),
        Point::new(max.x + COURTYARD_MARGIN, max.y + COURTYARD_MARGIN),
    ]
}

/// The drawing of a footprint for the editor. Footprints made before the
/// editor existed have none: their silkscreen strokes become lines and their
/// courtyard a rectangle.
pub fn graphics_or_legacy(footprint: &FootprintDef) -> Vec<FootprintGraphic> {
    if !footprint.graphics.is_empty() {
        return footprint.graphics.clone();
    }
    const WIDTH: i64 = 120_000;
    let mut graphics: Vec<FootprintGraphic> = footprint
        .silk
        .iter()
        .map(|[a, b]| FootprintGraphic {
            layer: FootprintLayer::Silk,
            width: WIDTH,
            shape: FootprintShape::Line {
                points: vec![*a, *b],
            },
        })
        .collect();
    let [a, b] = footprint.courtyard;
    if a.x != b.x && a.y != b.y {
        graphics.push(FootprintGraphic {
            layer: FootprintLayer::Courtyard,
            width: 50_000,
            shape: FootprintShape::Rect {
                a,
                b,
                filled: false,
            },
        });
    }
    graphics
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{PadDef, PadShape};
    use tronic_schematic::Provenance;

    fn graphic(layer: FootprintLayer, shape: FootprintShape) -> FootprintGraphic {
        FootprintGraphic {
            layer,
            width: 120_000,
            shape,
        }
    }

    fn footprint(graphics: Vec<FootprintGraphic>) -> FootprintDef {
        FootprintDef {
            openings: Vec::new(),
            id: "own:test".to_owned(),
            name: "test".to_owned(),
            pads: vec![PadDef {
                slot: None,
                number: "1".to_owned(),
                at: Point::new(0, 0),
                size: Point::new(MM, 2 * MM),
                shape: PadShape::Rect,
                drill: None,
                plated: true,
                back: false,
                paste: true,
                form: Default::default(),
                extra: Vec::new(),
            }],
            silk: Vec::new(),
            courtyard: [Point::new(0, 0), Point::new(0, 0)],
            provenance: Provenance {
                source: String::new(),
                author: String::new(),
                license: String::new(),
                reviewed: false,
                changes: Vec::new(),
            },
            body: Vec::new(),
            model: None,
            graphics,
        }
    }

    #[test]
    fn only_the_silkscreen_layer_is_printed() {
        let graphics = vec![
            graphic(
                FootprintLayer::Silk,
                FootprintShape::Rect {
                    a: Point::new(-MM, -MM),
                    b: Point::new(MM, MM),
                    filled: true,
                },
            ),
            graphic(
                FootprintLayer::Fab,
                FootprintShape::Line {
                    points: vec![Point::new(0, 0), Point::new(MM, 0)],
                },
            ),
        ];
        let silk = silk_of(&graphics);
        // A filled rectangle prints its outline: four strokes, nothing of the fab layer.
        assert_eq!(silk.len(), 4);
        assert!(silk.contains(&[Point::new(MM, -MM), Point::new(MM, MM)]));
    }

    #[test]
    fn circles_and_arcs_become_short_strokes_on_the_circle() {
        let circle = silk_of(&[graphic(
            FootprintLayer::Silk,
            FootprintShape::Circle {
                center: Point::new(MM, 0),
                radius: 2 * MM,
                filled: false,
            },
        )]);
        assert_eq!(circle.len(), 36);
        for [a, _] in &circle {
            let r = ((a.x - MM) as f64).hypot(a.y as f64);
            assert!((r - 2.0 * MM as f64).abs() < 2.0);
        }
        // A quarter arc from 0° to 90° runs from the right to the bottom (Y down).
        let arc = silk_of(&[graphic(
            FootprintLayer::Silk,
            FootprintShape::Arc {
                center: Point::new(0, 0),
                radius: MM,
                start_deg: 0,
                end_deg: 90,
            },
        )]);
        assert_eq!(arc.len(), 9);
        assert_eq!(arc[0][0], Point::new(MM, 0));
        assert_eq!(arc[8][1], Point::new(0, MM));
        // From 270° to 0° goes the short way round, not backwards.
        let wrapped = silk_of(&[graphic(
            FootprintLayer::Silk,
            FootprintShape::Arc {
                center: Point::new(0, 0),
                radius: MM,
                start_deg: 270,
                end_deg: 0,
            },
        )]);
        assert_eq!(wrapped.len(), 9);
    }

    #[test]
    fn text_on_the_silkscreen_uses_the_board_font() {
        let silk = silk_of(&[graphic(
            FootprintLayer::Silk,
            FootprintShape::Text {
                at: Point::new(0, 0),
                text: "H".to_owned(),
                height: 1_200_000,
            },
        )]);
        assert_eq!(silk.len(), 3);
        // The text stands above its anchor.
        assert!(silk.iter().all(|[a, b]| a.y <= 0 && b.y <= 0));
    }

    #[test]
    fn the_courtyard_follows_its_drawing_or_else_pads_and_drawing() {
        let drawn = footprint(vec![graphic(
            FootprintLayer::Courtyard,
            FootprintShape::Rect {
                a: Point::new(-3 * MM, -2 * MM),
                b: Point::new(3 * MM, 2 * MM),
                filled: false,
            },
        )]);
        assert_eq!(
            courtyard_of(&drawn),
            [Point::new(-3 * MM, -2 * MM), Point::new(3 * MM, 2 * MM)]
        );
        let around = footprint(vec![graphic(
            FootprintLayer::Silk,
            FootprintShape::Line {
                points: vec![Point::new(0, 0), Point::new(4 * MM, 0)],
            },
        )]);
        // Pad from (-0.5, -1) to (0.5, 1) mm, line to x = 4 mm with half its width.
        assert_eq!(
            courtyard_of(&around),
            [
                Point::new(-MM / 2 - COURTYARD_MARGIN, -MM - COURTYARD_MARGIN),
                Point::new(4 * MM + 60_000 + COURTYARD_MARGIN, MM + COURTYARD_MARGIN)
            ]
        );
    }

    #[test]
    fn old_footprints_open_with_lines_and_a_courtyard() {
        let mut old = footprint(Vec::new());
        old.silk = vec![[Point::new(0, 0), Point::new(MM, 0)]];
        old.courtyard = [Point::new(-MM, -MM), Point::new(MM, MM)];
        let graphics = graphics_or_legacy(&old);
        assert_eq!(graphics.len(), 2);
        assert_eq!(graphics[0].layer, FootprintLayer::Silk);
        assert_eq!(graphics[1].layer, FootprintLayer::Courtyard);
        // Drawn back, the silkscreen is the same.
        assert_eq!(silk_of(&graphics), old.silk);
    }

    #[test]
    fn drawings_that_reach_too_far_or_have_no_size_are_refused() {
        let ok = graphic(
            FootprintLayer::Silk,
            FootprintShape::Circle {
                center: Point::new(0, 0),
                radius: MM,
                filled: false,
            },
        );
        assert_eq!(check_graphics(std::slice::from_ref(&ok)), Ok(()));
        let far = graphic(
            FootprintLayer::Silk,
            FootprintShape::Line {
                points: vec![Point::new(0, 0), Point::new(MAX_REACH + 1, 0)],
            },
        );
        assert_eq!(
            check_graphics(&[ok.clone(), far]),
            Err(FootprintGraphicError::TooFar(1))
        );
        let flat = graphic(
            FootprintLayer::Fab,
            FootprintShape::Rect {
                a: Point::new(0, 0),
                b: Point::new(MM, 0),
                filled: false,
            },
        );
        assert_eq!(check_graphics(&[flat]), Err(FootprintGraphicError::Bad(0)));
        let empty_text = graphic(
            FootprintLayer::Silk,
            FootprintShape::Text {
                at: Point::new(0, 0),
                text: "  ".to_owned(),
                height: MM,
            },
        );
        assert_eq!(
            check_graphics(&[empty_text]),
            Err(FootprintGraphicError::Bad(0))
        );
        let many = vec![ok; MAX_GRAPHICS + 1];
        assert_eq!(check_graphics(&many), Err(FootprintGraphicError::TooMany));
    }
}
