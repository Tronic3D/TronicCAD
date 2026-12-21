//! What an imported 3D model looks like from above, for the realistic board
//! view: per colour of the model, the area its triangles cover, with the
//! height of its highest point for the drawing order.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;
use tronic_schematic::Point;

use crate::model::{ImportedModel, MM, MODEL_GREY};

/// Models with more triangles keep their plain body in the top view.
const MAX_TRIANGLES: usize = 200_000;
/// Pieces smaller than this, in square millimetres, are left out.
const MIN_AREA: f64 = 1e-4;

/// One colour of a model from above, in footprint coordinates (nm, Y down).
#[derive(Debug, Clone, PartialEq)]
pub struct TopPiece {
    pub color: [u8; 3],
    /// Each shape: its outline first, then its holes.
    pub shapes: Vec<Vec<Vec<Point>>>,
    /// Height of the highest corner above the board, in nanometres.
    pub top: i64,
    /// Area covered, in square millimetres.
    area: f64,
}

type Contour = Vec<[f64; 2]>;

fn signed_area(contour: &[[f64; 2]]) -> f64 {
    let mut sum = 0.0;
    for (index, a) in contour.iter().enumerate() {
        let b = contour[(index + 1) % contour.len()];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    sum / 2.0
}

/// The colour of each triangle, from the model's runs.
fn triangle_colors(model: &ImportedModel, count: usize) -> Vec<[u8; 3]> {
    let mut colors = vec![MODEL_GREY; count];
    for (index, run) in model.colors.iter().enumerate() {
        let start = (run.first as usize).min(count);
        let end = model
            .colors
            .get(index + 1)
            .map_or(count, |next| (next.first as usize).min(count))
            .max(start);
        colors[start..end].fill(run.color);
    }
    colors
}

/// The model from above, lowest piece first; empty for a model that is too
/// large or shows nothing above the board.
pub fn top_view(model: &ImportedModel) -> Vec<TopPiece> {
    let count = model.positions.len() / 9;
    if count == 0 || count > MAX_TRIANGLES {
        return Vec::new();
    }
    let scale = f64::from(model.scale);
    let lift = f64::from(model.z_offset);
    let colors = triangle_colors(model, count);
    // Per colour: its triangles as seen from above, all turned the same way
    // so that overlapping ones add up, and the highest corner.
    let mut groups: Vec<([u8; 3], Vec<Contour>, f64)> = Vec::new();
    for (triangle, color) in model.positions.as_chunks::<9>().0.iter().zip(colors) {
        let corner = |i: usize| {
            let x = f64::from(triangle[i * 3]) * scale;
            // Model Y points up, footprint Y down.
            let y = -f64::from(triangle[i * 3 + 1]) * scale;
            let z = f64::from(triangle[i * 3 + 2]) * scale + lift;
            ([x, y], z)
        };
        let (a, za) = corner(0);
        let (b, zb) = corner(1);
        let (c, zc) = corner(2);
        let top = za.max(zb).max(zc);
        // What lies under the board does not show from above.
        if top <= 0.0 {
            continue;
        }
        let mut contour = vec![a, b, c];
        let area = signed_area(&contour);
        if area.abs() < 1e-9 || !area.is_finite() {
            continue;
        }
        if area < 0.0 {
            contour.reverse();
        }
        match groups.iter_mut().find(|group| group.0 == color) {
            Some(group) => {
                group.1.push(contour);
                group.2 = group.2.max(top);
            }
            None => groups.push((color, vec![contour], top)),
        }
    }
    let mut pieces: Vec<TopPiece> = groups
        .into_iter()
        .filter_map(|(color, triangles, top)| {
            let merged = triangles.overlay(
                &Vec::<Contour>::new(),
                OverlayRule::Subject,
                FillRule::NonZero,
            );
            let mut area = 0.0;
            let shapes: Vec<Vec<Vec<Point>>> = merged
                .into_iter()
                .filter(|shape| {
                    shape
                        .first()
                        .is_some_and(|outline| signed_area(outline).abs() >= MIN_AREA)
                })
                .map(|shape| {
                    area += shape
                        .first()
                        .map_or(0.0, |outline| signed_area(outline).abs());
                    shape
                        .into_iter()
                        .map(|contour| {
                            contour
                                .into_iter()
                                .map(|[x, y]| {
                                    Point::new(
                                        (x * MM as f64).round() as i64,
                                        (y * MM as f64).round() as i64,
                                    )
                                })
                                .collect()
                        })
                        .collect()
                })
                .collect();
            (!shapes.is_empty()).then(|| TopPiece {
                color,
                shapes,
                top: (top * MM as f64).round() as i64,
                area,
            })
        })
        .collect();
    // Lowest first; of equal height the larger first, so that a marking on
    // top of a body stays visible.
    pieces.sort_by(|a, b| {
        a.top.cmp(&b.top).then(
            b.area
                .partial_cmp(&a.area)
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    pieces
}

type Cache = HashMap<usize, (Weak<ImportedModel>, Arc<Vec<TopPiece>>)>;

/// The top view of a model, worked out once per model while it is in use.
pub fn cached_top_view(model: &Arc<ImportedModel>) -> Arc<Vec<TopPiece>> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = Arc::as_ptr(model) as usize;
    if let Ok(known) = cache.lock() {
        if let Some((weak, view)) = known.get(&key) {
            if weak
                .upgrade()
                .is_some_and(|alive| Arc::ptr_eq(&alive, model))
            {
                return view.clone();
            }
        }
    }
    let view = Arc::new(top_view(model));
    if let Ok(mut known) = cache.lock() {
        known.retain(|_, (weak, _)| weak.strong_count() > 0);
        known.insert(key, (Arc::downgrade(model), view.clone()));
    }
    view
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::ModelColor;

    /// A box from (x0, y0, z0) to (x1, y1, z1) in model coordinates, as
    /// twelve triangles turned every way.
    fn block(min: [f32; 3], max: [f32; 3]) -> Vec<f32> {
        let c = |i: usize| -> [f32; 3] {
            [
                if i & 1 == 0 { min[0] } else { max[0] },
                if i & 2 == 0 { min[1] } else { max[1] },
                if i & 4 == 0 { min[2] } else { max[2] },
            ]
        };
        let faces = [
            [0, 1, 3, 2],
            [4, 6, 7, 5],
            [0, 4, 5, 1],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 5, 7, 3],
        ];
        let mut out = Vec::new();
        for [a, b, c2, d] in faces {
            for corner in [a, b, c2, a, c2, d] {
                out.extend(c(corner));
            }
        }
        out
    }

    #[test]
    fn a_body_on_leads_shows_both_lowest_first() {
        // A black body 4 × 2 mm, 1.5 mm high, over silver leads reaching
        // out 1 mm on each side, 0.5 mm high; one lead also under the board.
        let mut positions = block([-2.0, -1.0, 0.2], [2.0, 1.0, 1.5]);
        let body = (positions.len() / 9) as u32;
        positions.extend(block([-3.0, -0.2, 0.0], [3.0, 0.2, 0.5]));
        positions.extend(block([-3.0, -0.2, -3.0], [-2.8, 0.2, 0.0]));
        let model = ImportedModel {
            name: "t.step".into(),
            positions,
            scale: 1.0,
            z_offset: 0.0,
            colors: vec![
                ModelColor {
                    first: 0,
                    color: [20, 20, 20],
                },
                ModelColor {
                    first: body,
                    color: [200, 200, 200],
                },
            ],
        };
        let view = top_view(&model);
        assert_eq!(view.len(), 2, "{view:?}");
        let (leads, black) = (&view[0], &view[1]);
        assert_eq!(leads.color, [200, 200, 200]);
        assert_eq!(leads.top, MM / 2);
        assert_eq!(black.color, [20, 20, 20]);
        assert_eq!(black.top, 3 * MM / 2);
        // The leads are one bar 6 × 0.4 mm, the body one rectangle 4 × 2 mm.
        assert_eq!(leads.shapes.len(), 1);
        assert!((leads.area - 2.4).abs() < 1e-6, "{}", leads.area);
        assert!((black.area - 8.0).abs() < 1e-6, "{}", black.area);
        let xs: Vec<i64> = black.shapes[0][0].iter().map(|p| p.x).collect();
        assert_eq!(xs.iter().min(), Some(&(-2 * MM)));
        assert_eq!(xs.iter().max(), Some(&(2 * MM)));
    }

    #[test]
    fn a_model_without_colours_is_grey_and_y_turns_downwards() {
        let model = ImportedModel {
            name: "t.stl".into(),
            positions: block([0.0, 1.0, 0.0], [1.0, 3.0, 1.0]),
            scale: 2.0,
            z_offset: 0.5,
            colors: Vec::new(),
        };
        let view = top_view(&model);
        assert_eq!(view.len(), 1);
        assert_eq!(view[0].color, MODEL_GREY);
        assert_eq!(view[0].top, 5 * MM / 2);
        let ys: Vec<i64> = view[0].shapes[0][0].iter().map(|p| p.y).collect();
        // Model y 1…3 mm, doubled, upwards: footprint y -6…-2 mm.
        assert_eq!(ys.iter().min(), Some(&(-6 * MM)));
        assert_eq!(ys.iter().max(), Some(&(-2 * MM)));
        // Worked out once per model.
        let shared = Arc::new(model);
        assert!(Arc::ptr_eq(
            &cached_top_view(&shared),
            &cached_top_view(&shared)
        ));
    }
}
