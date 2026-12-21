//! The part designer: footprints from templates or a table of pads, checked
//! before they are stored. All lengths are in nanometres, like the board.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use tronic_pcb::{
    check_graphics, courtyard_of, silk_of, BodyKind, BodyPart, FootprintDef, FootprintGraphic,
    FootprintGraphicError, Opening, PadDef, PadShape,
};
use tronic_schematic::{Point, Provenance};

use crate::land_pattern::{land_pattern, Density, PackageDimensions, PackageError};

const UM: i64 = 1000;
const MM: i64 = 1_000_000;
/// Largest footprint the designer accepts, from its centre.
const MAX_REACH: i64 = 100 * MM;
const MAX_PADS: usize = 400;
/// Below this, pads are reported as tight: the default clearance rule.
const TIGHT: f64 = 200_000.0;

/// How the pads of a new footprint are laid out. Pads are numbered the usual
/// way: chips 1–2, dual rows counter-clockwise, quad packages counter-clockwise
/// from the top of the left side, headers row by row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FootprintTemplate {
    /// Two pads, as for resistors and capacitors.
    Chip {
        pitch: i64,
        pad_width: i64,
        pad_height: i64,
    },
    /// Two rows facing each other, as SOIC, SOP or, with a drill, DIP.
    Dual {
        pins: usize,
        pitch: i64,
        span: i64,
        pad_width: i64,
        pad_height: i64,
        drill: Option<i64>,
    },
    /// Four sides, as QFP and QFN.
    Quad {
        pins_per_side: usize,
        pitch: i64,
        span: i64,
        pad_width: i64,
        pad_height: i64,
    },
    /// A pin header in one or two rows; with one row also SIP, TO-92,
    /// TO-220, TO-247, terminal blocks and axial or radial parts.
    Header {
        pins: usize,
        rows: usize,
        pitch: i64,
        pad: i64,
        drill: i64,
    },
    /// Small outline transistor with 3, 5 or 6 leads (SOT-23, SOT-23-5,
    /// SOT-23-6, SC-70): pads 1.. along the lower row from the left, the
    /// rest along the upper row from the right; with 3 leads pin 3 sits
    /// alone in the middle at the top.
    Sot {
        pins: usize,
        pitch: i64,
        span: i64,
        pad_width: i64,
        pad_height: i64,
    },
    /// A row of leads below and a wide tab above, numbered after the leads
    /// (SOT-223, TO-252 and TO-263 with their tab as the last pad).
    Tab {
        pins: usize,
        pitch: i64,
        span: i64,
        pad_width: i64,
        pad_height: i64,
        tab_width: i64,
        tab_height: i64,
    },
    /// Four sides like `Quad`, with an exposed pad in the middle that gets
    /// the number after the last lead (QFN, DFN with four sides, VQFN).
    Qfn {
        pins_per_side: usize,
        pitch: i64,
        span: i64,
        pad_width: i64,
        pad_height: i64,
        thermal: i64,
    },
    /// A ball grid: rows named A, B, … without I, O, Q, S, X and Z, columns
    /// counted from 1, so the first ball is A1 at the top left.
    Bga {
        rows: usize,
        columns: usize,
        pitch: i64,
        ball: i64,
    },
}

/// Row names of a ball grid, as JEDEC names them: letters that look like
/// digits or other letters are left out, then AA, AB, ….
pub fn bga_row(index: usize) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHJKLMNPRTUVWY";
    let n = LETTERS.len();
    if index < n {
        (LETTERS[index] as char).to_string()
    } else {
        let first = LETTERS[(index / n - 1) % n] as char;
        let second = LETTERS[index % n] as char;
        format!("{first}{second}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum DesignError {
    #[error("the footprint needs a name")]
    NoName,
    #[error("the footprint needs at least one pad")]
    NoPads,
    #[error("too many pads")]
    TooManyPads,
    #[error("a size or distance is zero, negative or too large")]
    BadDimension,
    #[error("a drill must be smaller than its pad")]
    DrillTooLarge { number: String },
    #[error("pads {a} and {b} overlap")]
    Overlap { a: String, b: String },
    #[error("an even number of pins is needed")]
    OddPins,
    #[error("the dimension table does not work: {error}")]
    Package { error: PackageError },
    #[error("drawing {index} is not usable")]
    Graphic { index: usize },
    #[error("drawing {index} reaches too far")]
    GraphicTooFar { index: usize },
    #[error("too many drawings")]
    TooManyGraphics,
}

impl From<FootprintGraphicError> for DesignError {
    fn from(error: FootprintGraphicError) -> Self {
        match error {
            FootprintGraphicError::TooMany => Self::TooManyGraphics,
            FootprintGraphicError::Bad(index) => Self::Graphic { index },
            FootprintGraphicError::TooFar(index) => Self::GraphicTooFar { index },
        }
    }
}

impl From<PackageError> for DesignError {
    fn from(error: PackageError) -> Self {
        Self::Package { error }
    }
}

fn positive(values: &[i64]) -> Result<(), DesignError> {
    if values
        .iter()
        .all(|value| *value > 0 && *value <= 2 * MAX_REACH)
    {
        Ok(())
    } else {
        Err(DesignError::BadDimension)
    }
}

fn smd(number: usize, x: i64, y: i64, w: i64, h: i64) -> PadDef {
    PadDef {
        slot: None,
        number: number.to_string(),
        at: Point::new(x, y),
        size: Point::new(w, h),
        shape: PadShape::Rect,
        drill: None,
        plated: true,
        back: false,
        paste: true,
        form: Default::default(),
        extra: Vec::new(),
    }
}

fn hole(number: usize, x: i64, y: i64, diameter: i64, drill: i64) -> PadDef {
    PadDef {
        slot: None,
        number: number.to_string(),
        at: Point::new(x, y),
        size: Point::new(diameter, diameter),
        // Pin 1 is square, as usual.
        shape: if number == 1 {
            PadShape::Rect
        } else {
            PadShape::Round
        },
        drill: Some(drill),
        plated: true,
        back: false,
        paste: true,
        form: Default::default(),
        extra: Vec::new(),
    }
}

/// The pads a template gives; they can be edited afterwards.
pub fn template_pads(template: &FootprintTemplate) -> Result<Vec<PadDef>, DesignError> {
    let pads = match *template {
        FootprintTemplate::Chip {
            pitch,
            pad_width,
            pad_height,
        } => {
            positive(&[pitch, pad_width, pad_height])?;
            vec![
                smd(1, -pitch / 2, 0, pad_width, pad_height),
                smd(2, pitch / 2, 0, pad_width, pad_height),
            ]
        }
        FootprintTemplate::Dual {
            pins,
            pitch,
            span,
            pad_width,
            pad_height,
            drill,
        } => {
            positive(&[pitch, span, pad_width, pad_height])?;
            if pins == 0 || pins % 2 != 0 {
                return Err(DesignError::OddPins);
            }
            let rows = pins / 2;
            let top = -(pitch * (rows as i64 - 1)) / 2;
            let pad = |number: usize, x: i64, y: i64| match drill {
                Some(drill) => hole(number, x, y, pad_width.max(pad_height), drill),
                None => smd(number, x, y, pad_width, pad_height),
            };
            let mut pads = Vec::with_capacity(pins);
            for row in 0..rows {
                pads.push(pad(row + 1, -span / 2, top + pitch * row as i64));
            }
            for row in 0..rows {
                pads.push(pad(rows + row + 1, span / 2, -top - pitch * row as i64));
            }
            pads
        }
        FootprintTemplate::Quad {
            pins_per_side,
            pitch,
            span,
            pad_width,
            pad_height,
        } => {
            positive(&[pitch, span, pad_width, pad_height])?;
            if pins_per_side == 0 {
                return Err(DesignError::NoPads);
            }
            let first = -(pitch * (pins_per_side as i64 - 1)) / 2;
            let half = span / 2;
            let mut pads = Vec::with_capacity(4 * pins_per_side);
            let mut number = 0;
            // Left side downwards, bottom to the right, right upwards, top to the left.
            for side in 0..4 {
                for n in 0..pins_per_side {
                    number += 1;
                    let along = first + pitch * n as i64;
                    let (x, y, w, h) = match side {
                        0 => (-half, along, pad_width, pad_height),
                        1 => (along, half, pad_height, pad_width),
                        2 => (half, -along, pad_width, pad_height),
                        _ => (-along, -half, pad_height, pad_width),
                    };
                    pads.push(smd(number, x, y, w, h));
                }
            }
            pads
        }
        FootprintTemplate::Header {
            pins,
            rows,
            pitch,
            pad,
            drill,
        } => {
            positive(&[pitch, pad, drill])?;
            if pins == 0 || !(rows == 1 || rows == 2) || pins % rows != 0 {
                return Err(DesignError::OddPins);
            }
            let per_row = pins / rows;
            let top = -(pitch * (per_row as i64 - 1)) / 2;
            let left = -(pitch * (rows as i64 - 1)) / 2;
            let mut pads = Vec::with_capacity(pins);
            for n in 0..pins {
                let (row, column) = (n / rows, n % rows);
                pads.push(hole(
                    n + 1,
                    left + pitch * column as i64,
                    top + pitch * row as i64,
                    pad,
                    drill,
                ));
            }
            pads
        }
        FootprintTemplate::Sot {
            pins,
            pitch,
            span,
            pad_width,
            pad_height,
        } => {
            positive(&[pitch, span, pad_width, pad_height])?;
            let low = span / 2;
            let pad = |number: usize, x: i64, y: i64| smd(number, x, y, pad_width, pad_height);
            match pins {
                3 => vec![pad(1, -pitch, low), pad(2, pitch, low), pad(3, 0, -low)],
                5 => vec![
                    pad(1, -pitch, low),
                    pad(2, 0, low),
                    pad(3, pitch, low),
                    pad(4, pitch, -low),
                    pad(5, -pitch, -low),
                ],
                6 => vec![
                    pad(1, -pitch, low),
                    pad(2, 0, low),
                    pad(3, pitch, low),
                    pad(4, pitch, -low),
                    pad(5, 0, -low),
                    pad(6, -pitch, -low),
                ],
                _ => return Err(DesignError::OddPins),
            }
        }
        FootprintTemplate::Tab {
            pins,
            pitch,
            span,
            pad_width,
            pad_height,
            tab_width,
            tab_height,
        } => {
            positive(&[pitch, span, pad_width, pad_height, tab_width, tab_height])?;
            if pins == 0 {
                return Err(DesignError::NoPads);
            }
            let left = -(pitch * (pins as i64 - 1)) / 2;
            let mut pads: Vec<PadDef> = (0..pins)
                .map(|n| {
                    smd(
                        n + 1,
                        left + pitch * n as i64,
                        span / 2,
                        pad_width,
                        pad_height,
                    )
                })
                .collect();
            pads.push(smd(pins + 1, 0, -span / 2, tab_width, tab_height));
            pads
        }
        FootprintTemplate::Qfn {
            pins_per_side,
            pitch,
            span,
            pad_width,
            pad_height,
            thermal,
        } => {
            positive(&[thermal])?;
            let mut pads = template_pads(&FootprintTemplate::Quad {
                pins_per_side,
                pitch,
                span,
                pad_width,
                pad_height,
            })?;
            let mut exposed = smd(4 * pins_per_side + 1, 0, 0, thermal, thermal);
            // Paste on a large pad is usually split up; the user decides that.
            exposed.paste = true;
            pads.push(exposed);
            pads
        }
        FootprintTemplate::Bga {
            rows,
            columns,
            pitch,
            ball,
        } => {
            positive(&[pitch, ball])?;
            if rows == 0 || columns == 0 {
                return Err(DesignError::NoPads);
            }
            if rows * columns > MAX_PADS {
                return Err(DesignError::TooManyPads);
            }
            let top = -(pitch * (rows as i64 - 1)) / 2;
            let left = -(pitch * (columns as i64 - 1)) / 2;
            let mut pads = Vec::with_capacity(rows * columns);
            for row in 0..rows {
                for column in 0..columns {
                    let mut pad = smd(
                        1,
                        left + pitch * column as i64,
                        top + pitch * row as i64,
                        ball,
                        ball,
                    );
                    pad.number = format!("{}{}", bga_row(row), column + 1);
                    pad.shape = PadShape::Round;
                    pads.push(pad);
                }
            }
            pads
        }
    };
    if pads.len() > MAX_PADS {
        return Err(DesignError::TooManyPads);
    }
    Ok(pads)
}

/// The body drawn on the silkscreen and shown in 3D, centred on the part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BodySpec {
    pub width: i64,
    pub length: i64,
    pub height: i64,
    pub color: [u8; 3],
}

/// The dimension table a footprint was made from, with the chosen density.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TablePackage {
    pub dimensions: PackageDimensions,
    #[serde(default)]
    pub density: Density,
}

/// A footprint as the designer describes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintDesign {
    pub name: String,
    pub pads: Vec<PadDef>,
    pub body: BodySpec,
    /// `body` only gives the printed outline: the part has no 3D shape.
    #[serde(
        default,
        rename = "outlineOnly",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub outline_only: bool,
    /// When set, the 3D body (leads, balls, bevel, pin-1 mark) and the
    /// courtyard come from the table instead of a plain box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<TablePackage>,
    /// Drawn in the footprint editor. When given, silkscreen and courtyard
    /// come from it instead of the outline of the body.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub graphics: Vec<FootprintGraphic>,
    /// Openings in solder mask and paste of the footprint it came from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openings: Vec<Opening>,
}

/// Pads closer than the default clearance: allowed, but worth a look.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TightPads {
    pub a: String,
    pub b: String,
    pub gap: i64,
}

/// Distance of two pads; zero or negative where they touch.
fn gap_between(one: &PadDef, other: &PadDef) -> f64 {
    let others = other.areas();
    one.areas()
        .iter()
        .flat_map(|a| others.iter().map(move |b| a.gap(b)))
        .fold(f64::MAX, f64::min)
}

/// Checks a design and makes a footprint of it under `id`. Pads that only
/// come close are reported, pads that overlap are refused.
pub fn build_footprint(
    id: &str,
    design: &FootprintDesign,
    provenance: Provenance,
) -> Result<(FootprintDef, Vec<TightPads>), DesignError> {
    let name = design.name.trim();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return Err(DesignError::NoName);
    }
    if design.pads.is_empty() {
        return Err(DesignError::NoPads);
    }
    if design.pads.len() > MAX_PADS {
        return Err(DesignError::TooManyPads);
    }
    positive(&[design.body.width, design.body.length, design.body.height])?;
    let mut tight = Vec::new();
    for (index, pad) in design.pads.iter().enumerate() {
        positive(&[pad.size.x, pad.size.y])?;
        if pad.problem().is_some() {
            return Err(DesignError::BadDimension);
        }
        if pad.at.x.abs() > MAX_REACH
            || pad.at.y.abs() > MAX_REACH
            || pad.number.chars().count() > 16
        {
            return Err(DesignError::BadDimension);
        }
        if let Some(drill) = pad.drill {
            positive(&[drill])?;
            let fits =
                drill < pad.size.x.min(pad.size.y) && pad.ring().is_some_and(|ring| ring > 0.0);
            if !fits && pad.plated {
                return Err(DesignError::DrillTooLarge {
                    number: pad.number.clone(),
                });
            }
        }
        for other in &design.pads[..index] {
            // Pads of one number belong to the same pin and may touch.
            if !pad.number.is_empty() && other.number == pad.number {
                continue;
            }
            let gap = gap_between(pad, other);
            if gap <= 0.0 {
                return Err(DesignError::Overlap {
                    a: other.number.clone(),
                    b: pad.number.clone(),
                });
            }
            if gap < TIGHT {
                tight.push(TightPads {
                    a: other.number.clone(),
                    b: pad.number.clone(),
                    gap: gap as i64,
                });
            }
        }
    }

    if design.openings.len() > MAX_PADS
        || design.openings.iter().any(|opening| {
            opening.problem().is_some()
                || opening.at.x.abs() > MAX_REACH
                || opening.at.y.abs() > MAX_REACH
        })
    {
        return Err(DesignError::BadDimension);
    }

    let (half_w, half_l) = (design.body.width / 2, design.body.length / 2);
    let corner = |x: i64, y: i64| Point::new(x, y);
    let silk = vec![
        [corner(-half_w, -half_l), corner(half_w, -half_l)],
        [corner(half_w, -half_l), corner(half_w, half_l)],
        [corner(half_w, half_l), corner(-half_w, half_l)],
        [corner(-half_w, half_l), corner(-half_w, -half_l)],
    ];
    let pattern = match &design.package {
        Some(package) => Some(land_pattern(&package.dimensions, package.density)?),
        None => None,
    };
    let margin = pattern
        .as_ref()
        .map_or(250 * UM, |pattern| pattern.courtyard_margin);
    let (mut min, mut max) = (Point::new(-half_w, -half_l), Point::new(half_w, half_l));
    for pad in &design.pads {
        let (x0, y0, x1, y1) = pad.bounds();
        min = Point::new(min.x.min(x0.floor() as i64), min.y.min(y0.floor() as i64));
        max = Point::new(max.x.max(x1.ceil() as i64), max.y.max(y1.ceil() as i64));
    }
    let body = match pattern {
        Some(pattern) => pattern.body,
        None if design.outline_only => Vec::new(),
        None => plain_body(design),
    };
    let mut footprint = FootprintDef {
        openings: design.openings.clone(),
        id: id.to_owned(),
        name: name.to_owned(),
        pads: design.pads.clone(),
        silk,
        courtyard: [
            Point::new(min.x - margin, min.y - margin),
            Point::new(max.x + margin, max.y + margin),
        ],
        provenance,
        body,
        model: None,
        graphics: Vec::new(),
    };
    if !design.graphics.is_empty() {
        check_graphics(&design.graphics)?;
        footprint.silk = silk_of(&design.graphics);
        footprint.graphics = design.graphics.clone();
        footprint.courtyard = courtyard_of(&footprint);
    }
    Ok((footprint, tight))
}

/// A plain box for the body and metal under every pad, so that pads show
/// in the 3D view.
fn plain_body(design: &FootprintDesign) -> Vec<BodyPart> {
    let mut body = vec![BodyPart {
        shape: None,
        kind: BodyKind::Box,
        center: Point::new(0, 0),
        size: Point::new(design.body.width, design.body.length),
        z: 0,
        height: design.body.height,
        color: design.body.color,
    }];
    // Metal under every pad, so that pads show in the 3D view.
    body.extend(
        design
            .pads
            .iter()
            .filter(|pad| !pad.number.is_empty())
            .map(|pad| BodyPart {
                shape: None,
                kind: BodyKind::Box,
                center: pad.at,
                size: Point::new(
                    pad.size.x.min(pad.size.y) / 2,
                    pad.size.x.min(pad.size.y) / 2,
                ),
                z: 0,
                height: 100 * UM,
                color: [190, 190, 196],
            }),
    );
    body
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn provenance() -> Provenance {
        Provenance {
            source: "test".to_owned(),
            author: "test".to_owned(),
            license: "test".to_owned(),
            reviewed: false,
            changes: Vec::new(),
        }
    }

    fn body() -> BodySpec {
        BodySpec {
            width: 4 * MM,
            length: 5 * MM,
            height: MM,
            color: [30, 30, 30],
        }
    }

    #[test]
    fn a_soic_template_numbers_counter_clockwise() {
        let pads = template_pads(&FootprintTemplate::Dual {
            pins: 8,
            pitch: 1_270_000,
            span: 5_400_000,
            pad_width: 1_500_000,
            pad_height: 600_000,
            drill: None,
        })
        .unwrap();
        assert_eq!(pads.len(), 8);
        let at = |n: &str| pads.iter().find(|p| p.number == n).unwrap().at;
        assert!(at("1").x < 0 && at("4").x < 0 && at("5").x > 0);
        assert_eq!(at("8").y, at("1").y);
        assert_eq!(at("5").y, at("4").y);
        assert!(pads.iter().all(|p| p.drill.is_none()));
    }

    #[test]
    fn templates_match_the_built_in_footprints() {
        let pads = template_pads(&FootprintTemplate::Dual {
            pins: 8,
            pitch: 2_540_000,
            span: 7_620_000,
            pad_width: 1_600_000,
            pad_height: 1_600_000,
            drill: Some(800_000),
        })
        .unwrap();
        let builtin = crate::find_footprint("dip:8").unwrap();
        for pad in &builtin.pads {
            let ours = pads.iter().find(|p| p.number == pad.number).unwrap();
            assert_eq!(ours.at, pad.at, "pad {}", pad.number);
            assert_eq!(ours.shape, pad.shape, "pad {}", pad.number);
        }
    }

    #[test]
    fn a_footprint_from_a_table_gets_its_leads_and_courtyard() {
        use crate::land_pattern::{land_pattern, PackageFamily, Range};
        let r = |min: i64, nom: i64, max: i64| Range { min, nom, max };
        let dimensions = PackageDimensions {
            family: PackageFamily::GullWingDual,
            pins: 8,
            rows: 0,
            columns: 0,
            pitch: 1_270_000,
            body_length: r(4_800_000, 4_900_000, 5_000_000),
            body_width: r(3_800_000, 3_900_000, 4_000_000),
            span: Some(r(5_800_000, 6_000_000, 6_200_000)),
            height: Range::exact(1_750_000),
            standoff: Some(r(100_000, 175_000, 250_000)),
            lead_width: r(310_000, 410_000, 510_000),
            lead_length: Some(r(400_000, 835_000, 1_270_000)),
            lead_thickness: None,
            exposed_length: None,
            exposed_width: None,
        };
        let pattern = land_pattern(&dimensions, Density::Most).unwrap();
        let (fp, _) = build_footprint(
            "own:soic",
            &FootprintDesign {
                openings: Vec::new(),
                name: "SOIC".into(),
                pads: pattern.pads.clone(),
                body: body(),
                outline_only: false,
                package: Some(TablePackage {
                    dimensions: dimensions.clone(),
                    density: Density::Most,
                }),
                graphics: Vec::new(),
            },
            provenance(),
        )
        .unwrap();
        assert_eq!(fp.body, pattern.body);
        let leads = fp
            .body
            .iter()
            .filter(|b| matches!(b.shape, Some(tronic_pcb::BodyShape::GullWing { .. })))
            .count();
        assert_eq!(leads, 8);
        // The courtyard keeps 0.5 mm, density A, around the outermost pad.
        let outer = fp.pads.iter().map(|p| p.at.x + p.size.x / 2).max().unwrap();
        assert_eq!(fp.courtyard[1].x, outer + 500_000);
        // A broken table is refused with its reason.
        let mut broken = dimensions;
        broken.pins = 7;
        let error = build_footprint(
            "own:soic",
            &FootprintDesign {
                openings: Vec::new(),
                name: "SOIC".into(),
                pads: pattern.pads,
                body: body(),
                outline_only: false,
                package: Some(TablePackage {
                    dimensions: broken,
                    density: Density::Nominal,
                }),
                graphics: Vec::new(),
            },
            provenance(),
        )
        .unwrap_err();
        assert_eq!(
            error,
            DesignError::Package {
                error: PackageError::PinCount { pins: 7 }
            }
        );
    }

    #[test]
    fn a_quad_package_has_pins_on_all_four_sides() {
        let pads = template_pads(&FootprintTemplate::Quad {
            pins_per_side: 8,
            pitch: 500_000,
            span: 6_000_000,
            pad_width: 1_200_000,
            pad_height: 300_000,
        })
        .unwrap();
        assert_eq!(pads.len(), 32);
        let (fp, tight) = build_footprint(
            "own:qfn",
            &FootprintDesign {
                openings: Vec::new(),
                package: None,
                name: "QFN".into(),
                pads,
                body: body(),
                outline_only: false,
                graphics: Vec::new(),
            },
            provenance(),
        )
        .unwrap();
        assert!(tight.is_empty(), "{tight:?}");
        assert_eq!(fp.pads.len(), 32);
        let [min, max] = fp.courtyard;
        for pad in &fp.pads {
            let (x0, y0, x1, y1) = pad.area().bounds();
            assert!(
                x0 >= min.x as f64
                    && y0 >= min.y as f64
                    && x1 <= max.x as f64
                    && y1 <= max.y as f64
            );
        }
    }

    #[test]
    fn a_two_row_header_is_numbered_row_by_row() {
        let pads = template_pads(&FootprintTemplate::Header {
            pins: 6,
            rows: 2,
            pitch: 2_540_000,
            pad: 1_700_000,
            drill: 1_000_000,
        })
        .unwrap();
        let at = |n: &str| pads.iter().find(|p| p.number == n).unwrap().at;
        assert_eq!(at("1").y, at("2").y);
        assert!(at("1").x < at("2").x);
        assert!(at("3").y > at("1").y);
        assert!(template_pads(&FootprintTemplate::Header {
            pins: 5,
            rows: 2,
            pitch: 2_540_000,
            pad: 1_700_000,
            drill: 1_000_000
        })
        .is_err());
    }

    #[test]
    fn broken_designs_are_refused_with_the_reason() {
        let pads = template_pads(&FootprintTemplate::Chip {
            pitch: 2 * MM,
            pad_width: MM,
            pad_height: MM,
        })
        .unwrap();
        let design = |pads: Vec<PadDef>| FootprintDesign {
            openings: Vec::new(),
            package: None,
            name: "X".into(),
            pads,
            body: body(),
            outline_only: false,
            graphics: Vec::new(),
        };
        assert!(build_footprint("own:x", &design(pads.clone()), provenance()).is_ok());

        let mut same = pads.clone();
        same[1].number = "1".into();
        assert_eq!(
            build_footprint("own:x", &design(same), provenance())
                .unwrap()
                .0
                .pads
                .len(),
            2,
            "two pads of one pin"
        );

        let mut overlapping = pads.clone();
        overlapping[1].at = Point::new(-MM + MM / 2, 0);
        assert!(matches!(
            build_footprint("own:x", &design(overlapping), provenance()),
            Err(DesignError::Overlap { .. })
        ));

        let mut close = pads.clone();
        close[1].at = Point::new(-MM + MM + 100 * UM, 0);
        let (_, tight) = build_footprint("own:x", &design(close), provenance()).unwrap();
        assert_eq!(tight.len(), 1);

        let mut zero = pads.clone();
        zero[0].size = Point::new(0, MM);
        assert_eq!(
            build_footprint("own:x", &design(zero), provenance()).unwrap_err(),
            DesignError::BadDimension
        );

        assert_eq!(
            build_footprint("own:x", &design(Vec::new()), provenance()).unwrap_err(),
            DesignError::NoPads
        );
        let mut unnamed = design(pads);
        unnamed.name = "  ".into();
        assert_eq!(
            build_footprint("own:x", &unnamed, provenance()).unwrap_err(),
            DesignError::NoName
        );
        assert_eq!(
            template_pads(&FootprintTemplate::Dual {
                pins: 7,
                pitch: MM,
                span: 5 * MM,
                pad_width: MM,
                pad_height: MM / 2,
                drill: None
            }),
            Err(DesignError::OddPins)
        );
    }

    fn design(pads: Vec<PadDef>) -> Result<(FootprintDef, Vec<TightPads>), DesignError> {
        build_footprint(
            "t:new",
            &FootprintDesign {
                openings: Vec::new(),
                package: None,
                name: "Neu".to_owned(),
                pads,
                body: body(),
                outline_only: false,
                graphics: Vec::new(),
            },
            provenance(),
        )
    }

    #[test]
    fn a_sot23_has_two_leads_below_and_one_above() {
        let pads = template_pads(&FootprintTemplate::Sot {
            pins: 3,
            pitch: 950_000,
            span: 2_200_000,
            pad_width: 600_000,
            pad_height: MM,
        })
        .unwrap();
        let at: Vec<_> = pads
            .iter()
            .map(|p| (p.number.as_str(), p.at.x, p.at.y))
            .collect();
        assert_eq!(
            at,
            [
                ("1", -950_000, 1_100_000),
                ("2", 950_000, 1_100_000),
                ("3", 0, -1_100_000)
            ]
        );
        assert!(design(pads).is_ok());
        for pins in [5, 6] {
            let pads = template_pads(&FootprintTemplate::Sot {
                pins,
                pitch: 950_000,
                span: 2_200_000,
                pad_width: 600_000,
                pad_height: MM,
            })
            .unwrap();
            assert_eq!(pads.len(), pins);
            // Counter-clockwise: pin 4 sits above pin 3.
            assert_eq!(pads[3].at.x, pads[2].at.x);
            assert!(design(pads).is_ok());
        }
        assert_eq!(
            template_pads(&FootprintTemplate::Sot {
                pins: 4,
                pitch: 950_000,
                span: 2_200_000,
                pad_width: 600_000,
                pad_height: MM,
            }),
            Err(DesignError::OddPins)
        );
    }

    #[test]
    fn a_sot223_numbers_its_tab_last() {
        let pads = template_pads(&FootprintTemplate::Tab {
            pins: 3,
            pitch: 2_300_000,
            span: 6_300_000,
            pad_width: MM,
            pad_height: 2 * MM,
            tab_width: 3_600_000,
            tab_height: 2 * MM,
        })
        .unwrap();
        assert_eq!(pads.len(), 4);
        assert_eq!(pads[3].number, "4");
        assert_eq!(pads[3].size, Point::new(3_600_000, 2 * MM));
        assert_eq!((pads[0].at.x, pads[2].at.x), (-2_300_000, 2_300_000));
        assert!(design(pads).is_ok());
    }

    #[test]
    fn a_qfn_has_its_exposed_pad_after_the_leads() {
        let pads = template_pads(&FootprintTemplate::Qfn {
            pins_per_side: 8,
            pitch: 500_000,
            span: 4_900_000,
            pad_width: 800_000,
            pad_height: 250_000,
            thermal: 3_100_000,
        })
        .unwrap();
        assert_eq!(pads.len(), 33);
        let exposed = &pads[32];
        assert_eq!(exposed.number, "33");
        assert_eq!(
            (exposed.at, exposed.size),
            (Point::new(0, 0), Point::new(3_100_000, 3_100_000))
        );
        assert!(design(pads).is_ok());
        // An exposed pad as large as the package touches the leads.
        let crowded = template_pads(&FootprintTemplate::Qfn {
            pins_per_side: 8,
            pitch: 500_000,
            span: 4_900_000,
            pad_width: 800_000,
            pad_height: 250_000,
            thermal: 4_500_000,
        })
        .unwrap();
        assert!(matches!(design(crowded), Err(DesignError::Overlap { .. })));
    }

    #[test]
    fn a_ball_grid_names_rows_without_confusable_letters() {
        assert_eq!(bga_row(0), "A");
        assert_eq!(bga_row(7), "H");
        assert_eq!(bga_row(8), "J");
        assert_eq!(bga_row(19), "Y");
        assert_eq!(bga_row(20), "AA");
        assert_eq!(bga_row(21), "AB");
        let pads = template_pads(&FootprintTemplate::Bga {
            rows: 10,
            columns: 10,
            pitch: MM,
            ball: 500_000,
        })
        .unwrap();
        assert_eq!(pads.len(), 100);
        assert_eq!(pads[0].number, "A1");
        assert_eq!(pads[99].number, "K10");
        assert!(pads
            .iter()
            .all(|p| p.shape == PadShape::Round && p.drill.is_none()));
        assert!(!pads
            .iter()
            .any(|p| p.number.starts_with('I') || p.number.starts_with('O')));
        assert!(design(pads).is_ok());
        assert_eq!(
            template_pads(&FootprintTemplate::Bga {
                rows: 30,
                columns: 30,
                pitch: MM,
                ball: 500_000,
            }),
            Err(DesignError::TooManyPads)
        );
    }
}
