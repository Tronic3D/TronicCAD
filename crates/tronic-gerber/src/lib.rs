//! Reads manufacturing files (Gerber X2 and Excellon) and compares what they
//! contain with the board they were made from. The viewer shows the files as
//! read here, not the board, so that it also shows mistakes of the export.
//! Specification: `docs/specs/next-version.md`, section N3.

mod excellon;
mod gerber;

pub use excellon::{read_excellon, DrillImage, Hole};
pub use gerber::{read_gerber, Aperture, GerberImage, MacroPart, Object, Primitive};

use serde::Serialize;
use std::collections::BTreeMap;
use tronic_pcb::geom::Shape;
use tronic_pcb::{pad_area, Board, PadShape, ResolvedPad};
use tronic_schematic::Point;

/// Arcs become straight pieces of at most this length.
pub(crate) const ARC_SEGMENT_NM: f64 = 100_000.0;

/// How far a position in a file may lie from the board, in nanometres. The
/// files are written in whole nanometres, so only rounding of the reader
/// itself (inch files) can add to it.
const TOLERANCE: i64 = 1_000;

/// Why a file could not be read: a stable code the interface translates, the
/// line, and the text in question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReadError {
    pub code: &'static str,
    pub line: usize,
    pub detail: String,
}

impl ReadError {
    pub(crate) fn new(code: &'static str, line: usize) -> Self {
        Self {
            code,
            line,
            detail: String::new(),
        }
    }

    pub(crate) fn with(mut self, detail: impl Into<String>) -> Self {
        let detail: String = detail.into();
        // Enough to recognise the place, not a whole file.
        self.detail = detail.chars().take(60).collect();
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Top,
    Inner,
    Bottom,
}

/// What a file is for, from its X2 attribute or, failing that, its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LayerKind {
    /// `number` counts from 1 at the top, as in the file.
    Copper {
        number: u8,
        side: Side,
    },
    Mask {
        side: Side,
    },
    Silk {
        side: Side,
    },
    Paste {
        side: Side,
    },
    Outline,
    Drill {
        plated: bool,
    },
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "format", rename_all = "snake_case")]
pub enum Content {
    Gerber(GerberImage),
    Drill(DrillImage),
    Error(ReadError),
}

/// One manufacturing file as read.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Layer {
    pub name: String,
    #[serde(flatten)]
    pub kind: LayerKind,
    pub content: Content,
}

/// Reads one file; the kind decides by the name whether it is a drill file.
pub fn read_file(name: &str, text: &str) -> Layer {
    let lower = name.to_ascii_lowercase();
    let drill = lower.ends_with(".drl") || lower.ends_with(".xln") || lower.ends_with(".exc");
    if drill {
        let content = match read_excellon(text) {
            Ok(image) => Content::Drill(image),
            Err(error) => Content::Error(error),
        };
        let plated = match &content {
            Content::Drill(image) => image
                .plated
                .unwrap_or(!lower.contains("nonplated") && !lower.contains("npth")),
            _ => !lower.contains("nonplated") && !lower.contains("npth"),
        };
        return Layer {
            name: name.to_owned(),
            kind: LayerKind::Drill { plated },
            content,
        };
    }
    match read_gerber(text) {
        Ok(image) => Layer {
            name: name.to_owned(),
            kind: kind_of(image.function.as_deref(), &lower),
            content: Content::Gerber(image),
        },
        Err(error) => Layer {
            name: name.to_owned(),
            kind: kind_of(None, &lower),
            content: Content::Error(error),
        },
    }
}

fn side_of(text: &str) -> Side {
    if text.contains("Bot") || text.contains("bottom") {
        Side::Bottom
    } else if text.contains("Inr") || text.contains("inner") {
        Side::Inner
    } else {
        Side::Top
    }
}

fn kind_of(function: Option<&str>, name: &str) -> LayerKind {
    if let Some(function) = function {
        let mut parts = function.split(',');
        let kind = parts.next().unwrap_or("");
        let rest = function;
        return match kind {
            "Copper" => {
                let number = parts
                    .next()
                    .and_then(|l| l.strip_prefix('L'))
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(1);
                LayerKind::Copper {
                    number,
                    side: side_of(rest),
                }
            }
            "Soldermask" => LayerKind::Mask {
                side: side_of(rest),
            },
            "Legend" => LayerKind::Silk {
                side: side_of(rest),
            },
            "Paste" => LayerKind::Paste {
                side: side_of(rest),
            },
            "Profile" => LayerKind::Outline,
            _ => LayerKind::Other,
        };
    }
    if name.contains("copper") {
        let number = name
            .split("copper-l")
            .nth(1)
            .and_then(|r| r.split('-').next())
            .and_then(|n| n.parse().ok())
            .unwrap_or(1);
        LayerKind::Copper {
            number,
            side: side_of(name),
        }
    } else if name.contains("mask") {
        LayerKind::Mask {
            side: side_of(name),
        }
    } else if name.contains("silk") {
        LayerKind::Silk {
            side: side_of(name),
        }
    } else if name.contains("paste") {
        LayerKind::Paste {
            side: side_of(name),
        }
    } else if name.contains("outline") || name.contains("profile") {
        LayerKind::Outline
    } else {
        LayerKind::Other
    }
}

/// A place where a file does not say what the board says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Mismatch {
    /// `missing_pad`, `missing_via`, `missing_hole`, `missing_outline_corner`
    /// or `missing_file`.
    pub code: &'static str,
    pub file: String,
    pub at: Option<Point>,
    pub params: BTreeMap<&'static str, String>,
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() <= TOLERANCE && (a.y - b.y).abs() <= TOLERANCE
}

fn size_fits(aperture: &Aperture, shape: PadShape, size: Point) -> bool {
    let close = |a: i64, b: i64| (a - b).abs() <= TOLERANCE;
    match (aperture, shape) {
        (Aperture::Circle { diameter }, PadShape::Round) => close(*diameter, size.x),
        (Aperture::Rect { width, height }, PadShape::Rect)
        | (Aperture::Obround { width, height }, PadShape::Oblong) => {
            close(*width, size.x) && close(*height, size.y)
        }
        _ => false,
    }
}

/// Whether a macro draws exactly this area, given about the origin.
fn macro_fits(parts: &[MacroPart], area: &Shape) -> bool {
    let same =
        |p: Point, q: (f64, f64)| near(p, Point::new(q.0.round() as i64, q.1.round() as i64));
    let disc = |q: (f64, f64), r: f64| {
        parts.iter().any(|part| {
            matches!(part, MacroPart::Disc { at, diameter }
                if same(*at, q) && (*diameter - (2.0 * r).round() as i64).abs() <= TOLERANCE)
        })
    };
    let stroke = |p: (f64, f64), q: (f64, f64), r: f64| {
        parts.iter().any(|part| {
            matches!(part, MacroPart::Stroke { a, b, width }
                if ((same(*a, p) && same(*b, q)) || (same(*a, q) && same(*b, p)))
                    && (*width - (2.0 * r).round() as i64).abs() <= TOLERANCE)
        })
    };
    match *area {
        Shape::Capsule { a, b, r } => disc(a, r) && disc(b, r) && stroke(a, b, r),
        Shape::Hull { corners, r } => {
            let outline = parts.iter().any(|part| {
                matches!(part, MacroPart::Outline { points }
                    if points.len() == 4
                        && points.iter().zip(corners).all(|(p, q)| same(*p, q)))
            });
            outline
                && (r == 0.0
                    || (0..4).all(|i| {
                        disc(corners[i], r) && stroke(corners[i], corners[(i + 1) % 4], r)
                    }))
        }
        Shape::Box { .. } => false,
    }
}

fn has_pad(image: &GerberImage, pad: &ResolvedPad) -> bool {
    if pad.form.is_plain() {
        return has_flash(image, pad.at, pad.shape, pad.size);
    }
    let area = pad_area(Point::new(0, 0), pad.size, pad.shape, pad.form);
    // A pad whose extras come to nothing is written with a plain aperture.
    let (shape, size) = match area {
        Shape::Capsule { a, b, r } if a == b => {
            let diameter = (2.0 * r).round() as i64;
            (PadShape::Round, Point::new(diameter, diameter))
        }
        _ => (pad.shape, pad.size),
    };
    image.objects.iter().any(|object| {
        object.dark
            && matches!(&object.primitive, Primitive::Flash { at, aperture }
            if near(*at, pad.at)
                && image.apertures.get(*aperture).is_some_and(|a| match a {
                    Aperture::Macro { parts } => macro_fits(parts, &area),
                    plain => !matches!(area, Shape::Hull { .. }) && size_fits(plain, shape, size),
                }))
    })
}

/// Whether the file fills exactly this area, from any corner on.
fn has_region(image: &GerberImage, area: &[Point]) -> bool {
    let n = area.len();
    image.objects.iter().any(|object| {
        let Primitive::Region { points } = &object.primitive else {
            return false;
        };
        // The contour may come back with its first corner at the end again.
        let closed = points.len() == n + 1 && near(points[0], points[n]);
        object.dark
            && (points.len() == n || closed)
            && (0..n).any(|start| (0..n).all(|i| near(points[i], area[(start + i) % n])))
    })
}

fn has_flash(image: &GerberImage, at: Point, shape: PadShape, size: Point) -> bool {
    image.objects.iter().any(|object| {
        object.dark
            && matches!(&object.primitive, Primitive::Flash { at: flash, aperture }
                if near(*flash, at)
                    && image.apertures.get(*aperture).is_some_and(|a| size_fits(a, shape, size)))
    })
}

/// Compares the files with the board: every pad and via on its copper
/// layers, every hole in its drill file, every corner of the outline.
pub fn compare(board: &Board, layers: &[Layer]) -> Vec<Mismatch> {
    let mut out = Vec::new();
    let pads = board.resolved_pads();
    let mismatch =
        |code, file: &str, at: Option<Point>, params: &[(&'static str, String)]| Mismatch {
            code,
            file: file.to_owned(),
            at,
            params: params.iter().cloned().collect(),
        };
    for number in 1..=board.copper_layers {
        let layer = number - 1;
        let Some(file) = layers
            .iter()
            .find(|l| matches!(l.kind, LayerKind::Copper { number: n, .. } if n == number))
        else {
            out.push(mismatch(
                "missing_file",
                "",
                None,
                &[("layer", number.to_string())],
            ));
            continue;
        };
        let Content::Gerber(image) = &file.content else {
            continue;
        };
        for pad in pads
            .iter()
            .filter(|pad| pad.plated && pad.layer.is_none_or(|own| own == layer))
        {
            if !has_pad(image, pad) || !pad.extra_on_board().all(|area| has_region(image, &area)) {
                out.push(mismatch(
                    "missing_pad",
                    &file.name,
                    Some(pad.at),
                    &[
                        ("reference", pad.reference.clone()),
                        ("pad", pad.number.clone()),
                    ],
                ));
            }
        }
        for via in board.vias.iter() {
            let size = Point::new(via.diameter, via.diameter);
            if !has_flash(image, via.at, PadShape::Round, size) {
                out.push(mismatch(
                    "missing_via",
                    &file.name,
                    Some(via.at),
                    &[("net", via.net.clone())],
                ));
            }
        }
    }

    let mut plated: Vec<(Point, Point, i64)> =
        board.vias.iter().map(|v| (v.at, v.at, v.drill)).collect();
    let mut bare = Vec::new();
    for pad in &pads {
        if let (Some(drill), Some((a, b))) = (pad.drill, pad.hole_ends()) {
            if pad.plated {
                plated.push((a, b, drill));
            } else {
                bare.push((a, b, drill));
            }
        }
    }
    for (holes, want_plated) in [(plated, true), (bare, false)] {
        let file = layers
            .iter()
            .find(|l| matches!(l.kind, LayerKind::Drill { plated } if plated == want_plated));
        let Some(file) = file else {
            if !holes.is_empty() {
                out.push(mismatch(
                    "missing_file",
                    "",
                    None,
                    &[("plated", want_plated.to_string())],
                ));
            }
            continue;
        };
        let Content::Drill(image) = &file.content else {
            continue;
        };
        for (at, end, diameter) in holes {
            let found = image.holes.iter().any(|hole| {
                let to = hole.to.unwrap_or(hole.at);
                ((near(hole.at, at) && near(to, end)) || (near(hole.at, end) && near(to, at)))
                    && (hole.diameter - diameter).abs() <= TOLERANCE
            });
            if !found {
                out.push(mismatch(
                    "missing_hole",
                    &file.name,
                    Some(at),
                    &[("diameter", format!("{:.3}", diameter as f64 / 1_000_000.0))],
                ));
            }
        }
    }

    if let Some(file) = layers.iter().find(|l| l.kind == LayerKind::Outline) {
        if let Content::Gerber(image) = &file.content {
            for corner in &board.outline {
                let found = image.objects.iter().any(|object| {
                    matches!(&object.primitive, Primitive::Line { a, b, .. } if near(*a, *corner) || near(*b, *corner))
                });
                if !found {
                    out.push(mismatch(
                        "missing_outline_corner",
                        &file.name,
                        Some(*corner),
                        &[],
                    ));
                }
            }
        }
    } else if !board.outline.is_empty() {
        out.push(mismatch(
            "missing_file",
            "",
            None,
            &[("layer", "outline".to_owned())],
        ));
    }
    out
}
