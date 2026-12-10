//! Footprint and 3D body from the dimension table of a datasheet.
//! Specification: `docs/specs/package-dimensions.md`.
//!
//! Pads of surface-mount leads follow the land pattern method of IPC-7351B:
//! the outer edge, the inner edge and the width of the pads come from the
//! lead dimensions, their tolerances (combined as root of the sum of
//! squares), the fabrication and placement tolerance and a solder fillet
//! goal at toe, heel and side. The goals are those of IPC-7351B for the
//! three density levels, as transcribed in the KiCad footprint generator
//! (`scripts/Packages/ipc_definitions.yaml`); only the numbers are used.
//! Through-hole leads use a rule of thumb (hole 0.2 mm over the lead's
//! diagonal, ring 0.3 mm), ball grids the land sizes for collapsible balls.
//!
//! All lengths are nanometres. Pads are numbered by the templates of the
//! designer, so a part from a table and one from a template agree.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tronic_pcb::{BodyKind, BodyPart, BodyShape, PadDef, Side};
use tronic_schematic::Point;

use crate::designer::{template_pads, DesignError, FootprintTemplate};

const MM: f64 = 1_000_000.0;
/// Fabrication tolerance of the board (F) and placement tolerance (P).
const FABRICATION: f64 = 0.1;
const PLACEMENT: f64 = 0.05;
/// Pads are rounded to this grid, outwards where that is safe.
const GRID: f64 = 0.01;
/// Least gap between an exposed pad and the pads around it.
const EXPOSED_GAP: f64 = 0.2;
const BODY_COLOR: [u8; 3] = [32, 32, 36];
const METAL: [u8; 3] = [196, 196, 202];
const MARK: [u8; 3] = [150, 150, 156];

/// A dimension as the table gives it. A table with only a typical value
/// has min = nom = max.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub min: i64,
    pub nom: i64,
    pub max: i64,
}

impl Range {
    pub fn exact(value: i64) -> Self {
        Self {
            min: value,
            nom: value,
            max: value,
        }
    }

    fn mm(&self) -> (f64, f64, f64) {
        (
            self.min as f64 / MM,
            self.nom as f64 / MM,
            self.max as f64 / MM,
        )
    }

    fn tolerance(&self) -> f64 {
        (self.max - self.min) as f64 / MM
    }
}

/// The package families a footprint can be computed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageFamily {
    /// Two rows of gull-wing leads: SOIC, SOP, SSOP, TSSOP, MSOP.
    GullWingDual,
    /// Gull-wing leads on four sides: QFP, LQFP, TQFP (square).
    GullWingQuad,
    /// Small outline transistor with 3, 5 or 6 gull-wing leads.
    Sot,
    /// Dual in-line, through hole.
    Dip,
    /// Flat no-lead on two sides with an exposed pad: DFN, SON.
    NoLeadDual,
    /// Flat no-lead on four sides with an exposed pad: QFN.
    NoLeadQuad,
    /// Ball grid array.
    Bga,
}

/// How much room the pads get: IPC-7351 density levels A, B and C.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    Most,
    #[default]
    Nominal,
    Least,
}

/// The dimensions of a package, named as JEDEC tables name them.
/// "Length" runs along the rows of leads (D), "width" across them (E1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageDimensions {
    pub family: PackageFamily,
    /// Leads without the exposed pad; for a ball grid rows × columns.
    pub pins: usize,
    #[serde(default)]
    pub rows: usize,
    #[serde(default)]
    pub columns: usize,
    /// e
    pub pitch: i64,
    /// D
    pub body_length: Range,
    /// E1 (E for no-lead packages and ball grids)
    pub body_width: Range,
    /// E (HE): over the lead tips; for DIP the distance of the rows (eA).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Range>,
    /// A: the whole height above the board.
    pub height: Range,
    /// A1: from the board to the underside of the body (ball height for BGA).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standoff: Option<Range>,
    /// b: lead width, ball diameter for BGA.
    pub lead_width: Range,
    /// L: foot length; for DIP the lead below the seating plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead_length: Option<Range>,
    /// c: lead thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead_thickness: Option<Range>,
    /// D2 × E2: exposed pad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposed_length: Option<Range>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposed_width: Option<Range>,
}

/// What is wrong with a dimension table. `symbol` is the JEDEC name.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum PackageError {
    #[error("dimension {symbol} is missing")]
    Missing { symbol: String },
    #[error("dimension {symbol} has min > nom or nom > max, or is not positive")]
    Inconsistent { symbol: String },
    #[error("the span over the leads must be wider than the body")]
    SpanTooSmall,
    #[error("{pins} leads do not fit this family")]
    PinCount { pins: usize },
    #[error("the leads do not fit along the body at this pitch")]
    PitchTooLarge,
    #[error("the leads are wider than the pitch")]
    LeadTooWide,
    #[error("the pads would overlap")]
    PadsOverlap,
}

/// A footprint and body computed from a table.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LandPattern {
    pub template: FootprintTemplate,
    pub pads: Vec<PadDef>,
    /// Body, leads, balls and pin-1 mark for the 3D view and STEP.
    pub body: Vec<BodyPart>,
    /// Body outline for the silkscreen: across × along.
    pub body_size: Point,
    pub height: i64,
    /// Courtyard margin around pads and body for the density level.
    pub courtyard_margin: i64,
}

struct Goals {
    toe: f64,
    heel: f64,
    side: f64,
    courtyard: f64,
}

fn goals(family: PackageFamily, pitch: f64, density: Density) -> Goals {
    let pick = |most: f64, nominal: f64, least: f64| match density {
        Density::Most => most,
        Density::Nominal => nominal,
        Density::Least => least,
    };
    let courtyard = pick(0.5, 0.25, 0.1);
    match family {
        PackageFamily::NoLeadDual | PackageFamily::NoLeadQuad => Goals {
            toe: pick(0.4, 0.3, 0.2),
            heel: 0.0,
            side: -0.04,
            courtyard,
        },
        _ if pitch > 0.625 => Goals {
            toe: pick(0.55, 0.35, 0.15),
            heel: pick(0.45, 0.35, 0.25),
            side: pick(0.05, 0.03, 0.01),
            courtyard,
        },
        _ => Goals {
            toe: pick(0.55, 0.35, 0.15),
            heel: pick(0.45, 0.35, 0.25),
            side: pick(0.01, -0.02, -0.04),
            courtyard,
        },
    }
}

fn nm(mm: f64) -> i64 {
    (mm * MM).round() as i64
}

fn up(mm: f64) -> f64 {
    (mm / GRID - 1e-9).ceil() * GRID
}

fn down(mm: f64) -> f64 {
    (mm / GRID + 1e-9).floor() * GRID
}

fn check(symbol: &str, range: Range, zero_allowed: bool) -> Result<Range, PackageError> {
    let lowest = if zero_allowed { 0 } else { 1 };
    if range.min < lowest || range.min > range.nom || range.nom > range.max {
        return Err(PackageError::Inconsistent {
            symbol: symbol.to_owned(),
        });
    }
    Ok(range)
}

fn needed(symbol: &str, range: Option<Range>) -> Result<Range, PackageError> {
    check(
        symbol,
        range.ok_or_else(|| PackageError::Missing {
            symbol: symbol.to_owned(),
        })?,
        false,
    )
}

/// Pad of a surface-mount lead: (length along the lead, width across it,
/// distance of the pad centres of opposite rows).
fn smd_land(
    outer: Range,
    foot: Range,
    width: Range,
    goals: &Goals,
) -> Result<(f64, f64, f64), PackageError> {
    let (outer_min, _, _) = outer.mm();
    let (_, _, foot_max) = foot.mm();
    let (width_min, _, _) = width.mm();
    let cl = outer.tolerance();
    let ct = foot.tolerance();
    let cw = width.tolerance();
    // The inner edge of the leads, S = L - 2T, its tolerance by RMS.
    let s_min = outer_min - 2.0 * foot_max;
    let cs = (cl * cl + 2.0 * ct * ct).sqrt();
    let s_max = s_min + cs;
    let rms = |c: f64| (c * c + FABRICATION * FABRICATION + PLACEMENT * PLACEMENT).sqrt();
    let z_max = up(outer_min + 2.0 * goals.toe + rms(cl));
    let g_min = down((s_max - 2.0 * goals.heel - rms(cs)).max(0.0));
    let x_max = up(width_min + 2.0 * goals.side + rms(cw));
    if z_max <= g_min || x_max <= 0.0 {
        return Err(PackageError::PadsOverlap);
    }
    Ok(((z_max - g_min) / 2.0, x_max, (z_max + g_min) / 2.0))
}

/// Land diameter for a collapsible ball (IPC-7351B, nominal), between the
/// listed sizes by straight lines.
fn ball_land(ball: f64) -> f64 {
    const TABLE: [(f64, f64); 3] = [(0.3, 0.25), (0.5, 0.4), (0.75, 0.55)];
    if ball <= TABLE[0].0 {
        return ball * TABLE[0].1 / TABLE[0].0;
    }
    for pair in TABLE.windows(2) {
        let ((b0, l0), (b1, l1)) = (pair[0], pair[1]);
        if ball <= b1 {
            return l0 + (l1 - l0) * (ball - b0) / (b1 - b0);
        }
    }
    ball * TABLE[2].1 / TABLE[2].0
}

fn design(error: DesignError) -> PackageError {
    match error {
        DesignError::OddPins | DesignError::NoPads | DesignError::TooManyPads => {
            PackageError::PinCount { pins: 0 }
        }
        _ => PackageError::PadsOverlap,
    }
}

fn part(center: (f64, f64), size: (f64, f64), z: f64, height: f64, color: [u8; 3]) -> BodyPart {
    BodyPart {
        kind: BodyKind::Box,
        center: Point::new(nm(center.0), nm(center.1)),
        size: Point::new(nm(size.0), nm(size.1)),
        z: nm(z),
        height: nm(height),
        color,
        shape: None,
    }
}

/// Which side of the body a pad sits on, measured against the body's size
/// so that a long narrow package is judged right.
fn side_of(pad: &PadDef, across: f64, along: f64) -> Side {
    let (x, y) = (pad.at.x, pad.at.y);
    if (x as f64 / across).abs() >= (y as f64 / along).abs() {
        if x < 0 {
            Side::Left
        } else {
            Side::Right
        }
    } else if y < 0 {
        Side::Top
    } else {
        Side::Bottom
    }
}

/// The pin-1 dot on top of the body, clear of the bevel.
fn pin_one_mark(across: f64, along: f64, top: f64, inset: f64, first: Option<&PadDef>) -> BodyPart {
    let diameter = (across.min(along) * 0.15).clamp(0.3, 1.0);
    let (sx, sy) = match first {
        Some(pad) if pad.at.x > 0 => (1.0, (pad.at.y as f64).signum()),
        Some(pad) => (-1.0, if pad.at.y > 0 { 1.0 } else { -1.0 }),
        None => (-1.0, -1.0),
    };
    let reach_x = (across / 2.0 - inset - diameter).max(0.0);
    let reach_y = (along / 2.0 - inset - diameter).max(0.0);
    let mut mark = part(
        (sx * reach_x, sy * reach_y),
        (diameter, diameter),
        top,
        0.02,
        MARK,
    );
    mark.kind = BodyKind::Cylinder;
    mark
}

/// The footprint and body of a package from its dimensions.
pub fn land_pattern(d: &PackageDimensions, density: Density) -> Result<LandPattern, PackageError> {
    if d.pitch <= 0 {
        return Err(PackageError::Inconsistent {
            symbol: "e".to_owned(),
        });
    }
    let pitch = d.pitch as f64 / MM;
    let length = check("D", d.body_length, false)?;
    let width = check(
        match d.family {
            PackageFamily::NoLeadDual | PackageFamily::NoLeadQuad | PackageFamily::Bga => "E",
            _ => "E1",
        },
        d.body_width,
        false,
    )?;
    let height = check("A", d.height, false)?;
    let lead = check("b", d.lead_width, false)?;
    let standoff = match d.standoff {
        Some(range) => Some(check("A1", range, true)?),
        None => None,
    };
    if lead.min as f64 / MM >= pitch && d.family != PackageFamily::Sot {
        return Err(PackageError::LeadTooWide);
    }
    let g = goals(d.family, pitch, density);
    let (_, d_nom, d_max) = length.mm();
    let (_, e1_nom, _) = width.mm();
    let (_, a_nom, a_max) = height.mm();
    let a = if a_nom > 0.0 { a_nom } else { a_max };
    let (_, b_nom, b_max) = lead.mm();
    let along_fits = |per_row: usize| pitch * (per_row as f64 - 1.0) + b_nom <= d_max + 1e-9;

    let (template, body) = match d.family {
        PackageFamily::GullWingDual | PackageFamily::GullWingQuad | PackageFamily::Sot => {
            let span = needed("E", d.span)?;
            let foot = needed("L", d.lead_length)?;
            if span.min <= width.max {
                return Err(PackageError::SpanTooSmall);
            }
            let (pad_length, pad_width, centres) = smd_land(span, foot, lead, &g)?;
            let template = match d.family {
                PackageFamily::GullWingDual => {
                    if d.pins < 2 || !d.pins.is_multiple_of(2) {
                        return Err(PackageError::PinCount { pins: d.pins });
                    }
                    if !along_fits(d.pins / 2) {
                        return Err(PackageError::PitchTooLarge);
                    }
                    FootprintTemplate::Dual {
                        pins: d.pins,
                        pitch: d.pitch,
                        span: nm(centres),
                        pad_width: nm(pad_length),
                        pad_height: nm(pad_width),
                        drill: None,
                    }
                }
                PackageFamily::GullWingQuad => {
                    if d.pins < 4 || !d.pins.is_multiple_of(4) {
                        return Err(PackageError::PinCount { pins: d.pins });
                    }
                    if !along_fits(d.pins / 4) {
                        return Err(PackageError::PitchTooLarge);
                    }
                    FootprintTemplate::Quad {
                        pins_per_side: d.pins / 4,
                        pitch: d.pitch,
                        span: nm(centres),
                        pad_width: nm(pad_length),
                        pad_height: nm(pad_width),
                    }
                }
                _ => {
                    if !matches!(d.pins, 3 | 5 | 6) {
                        return Err(PackageError::PinCount { pins: d.pins });
                    }
                    FootprintTemplate::Sot {
                        pins: d.pins,
                        pitch: d.pitch,
                        span: nm(centres),
                        pad_width: nm(pad_width),
                        pad_height: nm(pad_length),
                    }
                }
            };
            (template, Some((span, foot)))
        }
        PackageFamily::NoLeadDual | PackageFamily::NoLeadQuad => {
            let foot = needed("L", d.lead_length)?;
            // The leads end at the body edge.
            let (pad_length, pad_width, centres) = smd_land(width, foot, lead, &g)?;
            let template = if d.family == PackageFamily::NoLeadDual {
                if d.pins < 2 || !d.pins.is_multiple_of(2) {
                    return Err(PackageError::PinCount { pins: d.pins });
                }
                if !along_fits(d.pins / 2) {
                    return Err(PackageError::PitchTooLarge);
                }
                FootprintTemplate::Dual {
                    pins: d.pins,
                    pitch: d.pitch,
                    span: nm(centres),
                    pad_width: nm(pad_length),
                    pad_height: nm(pad_width),
                    drill: None,
                }
            } else {
                if d.pins < 4 || !d.pins.is_multiple_of(4) {
                    return Err(PackageError::PinCount { pins: d.pins });
                }
                if !along_fits(d.pins / 4) {
                    return Err(PackageError::PitchTooLarge);
                }
                FootprintTemplate::Quad {
                    pins_per_side: d.pins / 4,
                    pitch: d.pitch,
                    span: nm(centres),
                    pad_width: nm(pad_length),
                    pad_height: nm(pad_width),
                }
            };
            (template, None)
        }
        PackageFamily::Dip => {
            let span = needed("eA", d.span)?;
            if d.pins < 2 || !d.pins.is_multiple_of(2) {
                return Err(PackageError::PinCount { pins: d.pins });
            }
            if !along_fits(d.pins / 2) {
                return Err(PackageError::PitchTooLarge);
            }
            let c_max = d.lead_thickness.map_or(0.0, |c| c.max as f64 / MM);
            let drill = up((b_max * b_max + c_max * c_max).sqrt() + 0.2);
            let pad = up(drill + 0.6).min(pitch - 0.2).max(drill + 0.3);
            (
                FootprintTemplate::Dual {
                    pins: d.pins,
                    pitch: d.pitch,
                    span: span.nom,
                    pad_width: nm(pad),
                    pad_height: nm(pad),
                    drill: Some(nm(drill)),
                },
                None,
            )
        }
        PackageFamily::Bga => {
            if d.rows == 0 || d.columns == 0 || d.rows * d.columns != d.pins {
                return Err(PackageError::PinCount { pins: d.pins });
            }
            if pitch * (d.columns.max(d.rows) as f64 - 1.0) > d_max.max(width.max as f64 / MM) {
                return Err(PackageError::PitchTooLarge);
            }
            (
                FootprintTemplate::Bga {
                    rows: d.rows,
                    columns: d.columns,
                    pitch: d.pitch,
                    ball: nm(up(ball_land(b_nom))),
                },
                None,
            )
        }
    };
    let mut pads = template_pads(&template).map_err(design)?;
    // Sizes across (x) and along (y) the footprint; a SOT lies with its
    // leads up and down, so its length runs along x.
    let (across, along) = match d.family {
        PackageFamily::Sot => (d_nom, e1_nom),
        _ => (e1_nom, d_nom),
    };

    // Exposed pad of no-lead packages, kept clear of the leads.
    if matches!(
        d.family,
        PackageFamily::NoLeadDual | PackageFamily::NoLeadQuad
    ) {
        if let (Some(d2), Some(e2)) = (d.exposed_length, d.exposed_width) {
            let (d2, e2) = (check("D2", d2, false)?, check("E2", e2, false)?);
            let inner_x = pads
                .iter()
                .filter(|pad| matches!(side_of(pad, across, along), Side::Left | Side::Right))
                .map(|pad| (pad.at.x.abs() - pad.size.x / 2) as f64 / MM)
                .fold(f64::MAX, f64::min);
            let inner_y = pads
                .iter()
                .filter(|pad| matches!(side_of(pad, across, along), Side::Top | Side::Bottom))
                .map(|pad| (pad.at.y.abs() - pad.size.y / 2) as f64 / MM)
                .fold(f64::MAX, f64::min);
            let across = (e2.nom as f64 / MM).min(2.0 * (inner_x - EXPOSED_GAP));
            let along = (d2.nom as f64 / MM).min(2.0 * (inner_y - EXPOSED_GAP));
            if across <= 0.0 || along <= 0.0 {
                return Err(PackageError::PadsOverlap);
            }
            let mut exposed = pads[0].clone();
            exposed.number = (d.pins + 1).to_string();
            exposed.at = Point::new(0, 0);
            exposed.size = Point::new(nm(down(across)), nm(down(along)));
            pads.push(exposed);
        }
    }
    // Pads of neighbouring leads must stay apart.
    for pair in pads.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let gap_x = (a.at.x - b.at.x).abs() - (a.size.x + b.size.x) / 2;
        let gap_y = (a.at.y - b.at.y).abs() - (a.size.y + b.size.y) / 2;
        if gap_x <= 0 && gap_y <= 0 {
            return Err(PackageError::PadsOverlap);
        }
    }

    // The 3D body.
    let first = pads
        .iter()
        .find(|pad| pad.number == "1" || pad.number == "A1");
    let mut parts = Vec::new();
    match d.family {
        PackageFamily::GullWingDual | PackageFamily::GullWingQuad | PackageFamily::Sot => {
            let (span, foot) = body.ok_or(PackageError::Missing {
                symbol: "E".to_owned(),
            })?;
            let a1 = standoff.map_or(0.1, |r| r.nom as f64 / MM);
            let c = d.lead_thickness.map_or(0.15, |r| r.nom as f64 / MM);
            let chamfer = ((a - a1) * 0.15).clamp(0.05, 0.25);
            let mut moulded = part((0.0, 0.0), (across, along), a1, a - a1, BODY_COLOR);
            moulded.shape = Some(BodyShape::Chamfered {
                chamfer: nm(chamfer),
            });
            parts.push(moulded);
            parts.push(pin_one_mark(across, along, a, chamfer, first));
            let tip = span.nom as f64 / MM / 2.0;
            // The leads leave the body halfway up.
            let shoulder = a1 + (a - a1) * 0.5;
            for pad in &pads {
                let side = side_of(pad, across, along);
                let (px, py) = (pad.at.x as f64 / MM, pad.at.y as f64 / MM);
                let (edge, reach) = match side {
                    Side::Left | Side::Right => (across / 2.0, tip - across / 2.0),
                    Side::Top | Side::Bottom => (along / 2.0, tip - along / 2.0),
                };
                if reach <= 0.0 {
                    continue;
                }
                let middle = edge + reach / 2.0;
                let (center, size) = match side {
                    Side::Left => ((-middle, py), (reach, b_nom)),
                    Side::Right => ((middle, py), (reach, b_nom)),
                    Side::Top => ((px, -middle), (b_nom, reach)),
                    Side::Bottom => ((px, middle), (b_nom, reach)),
                };
                let mut lead = part(center, size, 0.0, shoulder + c / 2.0, METAL);
                lead.shape = Some(BodyShape::GullWing {
                    outward: side,
                    thickness: nm(c),
                    foot: nm((foot.nom as f64 / MM).min(reach * 0.8)),
                });
                parts.push(lead);
            }
        }
        PackageFamily::NoLeadDual | PackageFamily::NoLeadQuad => {
            parts.push(part((0.0, 0.0), (across, along), 0.0, a, BODY_COLOR));
            parts.push(pin_one_mark(across, along, a, 0.0, first));
            let foot = d.lead_length.map_or(0.4, |r| r.nom as f64 / MM);
            for pad in pads
                .iter()
                .filter(|pad| pad.number.parse::<usize>().is_ok_and(|n| n <= d.pins))
            {
                let (px, py) = (pad.at.x as f64 / MM, pad.at.y as f64 / MM);
                // Flush with the underside and the edge of the body.
                let (center, size) = match side_of(pad, across, along) {
                    Side::Left => ((-across / 2.0 + foot / 2.0, py), (foot, b_nom)),
                    Side::Right => ((across / 2.0 - foot / 2.0, py), (foot, b_nom)),
                    Side::Top => ((px, -along / 2.0 + foot / 2.0), (b_nom, foot)),
                    Side::Bottom => ((px, along / 2.0 - foot / 2.0), (b_nom, foot)),
                };
                parts.push(part(center, size, -0.005, 0.2_f64.min(a / 3.0), METAL));
            }
            if let (Some(d2), Some(e2)) = (d.exposed_length, d.exposed_width) {
                let (x, y) = (e2.nom as f64 / MM, d2.nom as f64 / MM);
                parts.push(part((0.0, 0.0), (x, y), -0.005, 0.03, METAL));
            }
        }
        PackageFamily::Dip => {
            let a1 = standoff.map_or(0.5, |r| r.nom as f64 / MM);
            let c = d.lead_thickness.map_or(0.25, |r| r.nom as f64 / MM);
            let below = d.lead_length.map_or(3.0, |r| r.nom as f64 / MM);
            let chamfer = ((a - a1) * 0.1).clamp(0.1, 0.4);
            let mut moulded = part((0.0, 0.0), (across, along), a1, a - a1, BODY_COLOR);
            moulded.shape = Some(BodyShape::Chamfered {
                chamfer: nm(chamfer),
            });
            parts.push(moulded);
            parts.push(pin_one_mark(across, along, a, chamfer, first));
            let row = d.span.map_or(across / 2.0, |r| r.nom as f64 / MM / 2.0);
            let shoulder = a1 + (a - a1) * 0.4;
            for pad in &pads {
                let (px, py) = (pad.at.x as f64 / MM, pad.at.y as f64 / MM);
                let sign = px.signum();
                // Out of the body, then straight down through the board.
                let reach = (row - across / 2.0).max(c);
                parts.push(part(
                    (sign * (across / 2.0 + reach / 2.0), py),
                    (reach + c / 2.0, b_nom * 2.5),
                    shoulder,
                    c,
                    METAL,
                ));
                parts.push(part(
                    (px, py),
                    (c, b_nom),
                    -below,
                    below + shoulder + c,
                    METAL,
                ));
            }
        }
        PackageFamily::Bga => {
            let a1 = standoff.map_or(b_nom * 0.6, |r| r.nom as f64 / MM);
            let chamfer = ((a - a1) * 0.1).clamp(0.03, 0.15);
            let mut moulded = part((0.0, 0.0), (across, along), a1, a - a1, BODY_COLOR);
            moulded.shape = Some(BodyShape::Chamfered {
                chamfer: nm(chamfer),
            });
            parts.push(moulded);
            parts.push(pin_one_mark(across, along, a, chamfer, first));
            for pad in &pads {
                let (px, py) = (pad.at.x as f64 / MM, pad.at.y as f64 / MM);
                let mut ball = part((px, py), (b_nom, b_nom), 0.0, a1, METAL);
                ball.shape = Some(BodyShape::Ball);
                parts.push(ball);
            }
        }
    }
    Ok(LandPattern {
        template,
        pads,
        body: parts,
        body_size: Point::new(nm(across), nm(along)),
        height: nm(a),
        courtyard_margin: nm(g.courtyard),
    })
}

/// One line of a dimension table as printed, in nanometres. A table may
/// leave out any of the three columns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DimensionRow {
    pub symbol: String,
    #[serde(default)]
    pub min: Option<i64>,
    #[serde(default)]
    pub nom: Option<i64>,
    #[serde(default)]
    pub max: Option<i64>,
}

impl DimensionRow {
    /// The row as a range: a missing typical value is the middle, a single
    /// value stands for all three.
    fn range(&self) -> Option<Range> {
        let (min, nom, max) = match (self.min, self.nom, self.max) {
            (Some(min), Some(nom), Some(max)) => (min, nom, max),
            (Some(min), None, Some(max)) => (min, (min + max) / 2, max),
            (None, Some(nom), Some(max)) => (nom, nom, max),
            (Some(min), Some(nom), None) => (min, nom, nom),
            (None, Some(v), None) | (Some(v), None, None) | (None, None, Some(v)) => (v, v, v),
            (None, None, None) => return None,
        };
        Some(Range { min, nom, max })
    }
}

/// The dimensions of a package from the rows of its table. Which symbol
/// means what depends on the family: for gull-wing packages E is the span
/// over the leads and E1 the body (older tables: HE and E), for no-lead
/// packages and ball grids E is the body, for DIP eA is the distance of
/// the rows.
pub fn dimensions_from_rows(
    family: PackageFamily,
    pins: usize,
    rows: usize,
    columns: usize,
    table: &[DimensionRow],
) -> Result<PackageDimensions, PackageError> {
    let find = |symbol: &str| {
        table
            .iter()
            .find(|row| row.symbol == symbol)
            .and_then(DimensionRow::range)
    };
    let need = |symbol: &str| {
        find(symbol).ok_or_else(|| PackageError::Missing {
            symbol: symbol.to_owned(),
        })
    };
    let gull = matches!(
        family,
        PackageFamily::GullWingDual | PackageFamily::GullWingQuad | PackageFamily::Sot
    );
    let (body_width, span) = match family {
        _ if gull => match find("E1") {
            Some(body) => (body, find("E").or_else(|| find("HE"))),
            None => (need("E")?, find("HE")),
        },
        PackageFamily::Dip => (
            need("E1")?,
            find("eA").or_else(|| find("eB")).or_else(|| find("E")),
        ),
        _ => (need("E")?, None),
    };
    // The height is often only given as a maximum: then it is that height.
    let height = need("A")?;
    let pitch = need("e")?.nom;
    Ok(PackageDimensions {
        family,
        pins,
        rows,
        columns,
        pitch,
        body_length: need("D")?,
        body_width,
        span,
        height,
        standoff: find("A1"),
        lead_width: need("b")?,
        lead_length: find("L"),
        lead_thickness: find("c"),
        exposed_length: find("D2"),
        exposed_width: find("E2"),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn r(min: f64, nom: f64, max: f64) -> Range {
        Range {
            min: nm(min),
            nom: nm(nom),
            max: nm(max),
        }
    }

    /// SOIC-8 after JEDEC MS-012 AA.
    fn soic8() -> PackageDimensions {
        PackageDimensions {
            family: PackageFamily::GullWingDual,
            pins: 8,
            rows: 0,
            columns: 0,
            pitch: nm(1.27),
            body_length: r(4.8, 4.9, 5.0),
            body_width: r(3.8, 3.9, 4.0),
            span: Some(r(5.8, 6.0, 6.2)),
            height: r(1.35, 1.55, 1.75),
            standoff: Some(r(0.1, 0.175, 0.25)),
            lead_width: r(0.31, 0.41, 0.51),
            lead_length: Some(r(0.4, 0.835, 1.27)),
            lead_thickness: Some(r(0.17, 0.21, 0.25)),
            exposed_length: None,
            exposed_width: None,
        }
    }

    fn mm(value: i64) -> f64 {
        value as f64 / MM
    }

    #[test]
    fn a_soic8_gets_the_pads_computed_by_hand() {
        let pattern = land_pattern(&soic8(), Density::Nominal).unwrap();
        // By hand: CL = 0.4, CT = 0.87, CW = 0.2, F = 0.1, P = 0.05.
        // Zmax = 5.8 + 0.7 + √(0.16 + 0.0125) = 6.9153 → 6.92
        // Smin = 5.8 − 2.54 = 3.26, CS = √(0.16 + 2·0.7569) = 1.2940,
        // Smax = 4.5540, Gmin = 4.5540 − 0.7 − √(1.6745 + 0.0125) = 2.5551 → 2.55
        // Xmax = 0.31 + 0.06 + √(0.04 + 0.0125) = 0.5991 → 0.60
        let FootprintTemplate::Dual {
            span,
            pad_width,
            pad_height,
            ..
        } = pattern.template
        else {
            panic!("{:?}", pattern.template)
        };
        assert!(
            (mm(pad_width) - (6.92 - 2.55) / 2.0).abs() < 1e-6,
            "{pad_width}"
        );
        assert!((mm(pad_height) - 0.60).abs() < 1e-6, "{pad_height}");
        assert!((mm(span) - (6.92 + 2.55) / 2.0).abs() < 1e-6, "{span}");
        assert_eq!(pattern.pads.len(), 8);
        assert_eq!(pattern.courtyard_margin, nm(0.25));
    }

    #[test]
    fn more_density_means_smaller_pads() {
        let most = land_pattern(&soic8(), Density::Most).unwrap();
        let least = land_pattern(&soic8(), Density::Least).unwrap();
        let length = |p: &LandPattern| p.pads[0].size.x;
        assert!(length(&most) > length(&least));
        assert!(most.courtyard_margin > least.courtyard_margin);
    }

    #[test]
    fn the_soic_body_has_its_leads_where_the_table_says() {
        let pattern = land_pattern(&soic8(), Density::Nominal).unwrap();
        let leads: Vec<_> = pattern
            .body
            .iter()
            .filter(|b| matches!(b.shape, Some(BodyShape::GullWing { .. })))
            .collect();
        assert_eq!(leads.len(), 8);
        for lead in &leads {
            // From the body edge (E1/2 = 1.95) to the tip (E/2 = 3.0).
            let outer = mm(lead.center.x.abs() + lead.size.x / 2);
            let inner = mm(lead.center.x.abs() - lead.size.x / 2);
            assert!((outer - 3.0).abs() < 1e-6 && (inner - 1.95).abs() < 1e-6);
            assert!((mm(lead.size.y) - 0.41).abs() < 1e-6);
            assert_eq!(lead.z, 0);
        }
        let moulded = &pattern.body[0];
        assert_eq!(moulded.size, Point::new(nm(3.9), nm(4.9)));
        assert_eq!(
            (moulded.z, moulded.z + moulded.height),
            (nm(0.175), nm(1.55))
        );
        assert!(matches!(moulded.shape, Some(BodyShape::Chamfered { .. })));
        // Pin 1 sits at the top left, and so does the mark.
        let mark = pattern
            .body
            .iter()
            .find(|b| b.kind == BodyKind::Cylinder)
            .unwrap();
        assert!(mark.center.x < 0 && mark.center.y < 0);
    }

    #[test]
    fn a_qfn_gets_an_exposed_pad_clear_of_the_leads() {
        // QFN-16, 3 × 3 mm, 0.5 mm pitch (JEDEC MO-220 VEED-6 like).
        let d = PackageDimensions {
            family: PackageFamily::NoLeadQuad,
            pins: 16,
            rows: 0,
            columns: 0,
            pitch: nm(0.5),
            body_length: r(2.9, 3.0, 3.1),
            body_width: r(2.9, 3.0, 3.1),
            span: None,
            height: r(0.8, 0.9, 1.0),
            standoff: Some(r(0.0, 0.02, 0.05)),
            lead_width: r(0.18, 0.25, 0.3),
            lead_length: Some(r(0.3, 0.4, 0.5)),
            lead_thickness: None,
            exposed_length: Some(r(1.55, 1.7, 1.8)),
            exposed_width: Some(r(1.55, 1.7, 1.8)),
        };
        let pattern = land_pattern(&d, Density::Nominal).unwrap();
        assert_eq!(pattern.pads.len(), 17);
        let exposed = pattern.pads.iter().find(|p| p.number == "17").unwrap();
        for pad in pattern.pads.iter().filter(|p| p.number != "17") {
            let gap_x = (pad.at.x.abs() - pad.size.x / 2) - exposed.size.x / 2;
            let gap_y = (pad.at.y.abs() - pad.size.y / 2) - exposed.size.y / 2;
            assert!(gap_x.max(gap_y) >= nm(0.2) - 1, "pad {}", pad.number);
        }
        // Terminals flush with the body edge.
        let terminals = pattern.body.iter().filter(|b| b.color == METAL).count();
        assert_eq!(terminals, 17);
    }

    #[test]
    fn a_dip_gets_holes_for_its_leads() {
        let d = PackageDimensions {
            family: PackageFamily::Dip,
            pins: 8,
            rows: 0,
            columns: 0,
            pitch: nm(2.54),
            body_length: r(9.02, 9.27, 10.16),
            body_width: r(6.1, 6.35, 7.11),
            span: Some(Range::exact(nm(7.62))),
            height: r(5.33, 5.33, 5.33),
            standoff: Some(r(0.38, 0.38, 0.38)),
            lead_width: r(0.36, 0.46, 0.56),
            lead_length: Some(r(2.92, 3.3, 3.81)),
            lead_thickness: Some(r(0.2, 0.25, 0.36)),
            exposed_length: None,
            exposed_width: None,
        };
        let pattern = land_pattern(&d, Density::Nominal).unwrap();
        let pad = &pattern.pads[0];
        // √(0.56² + 0.36²) + 0.2 = 0.8657 → 0.87; ring 0.3 → 1.47.
        assert_eq!(pad.drill, Some(nm(0.87)));
        assert_eq!(pad.size.x, nm(1.47));
        assert_eq!(pad.at.x, -nm(3.81));
        // Pins reach through the board.
        assert!(pattern.body.iter().any(|b| b.z < 0));
    }

    #[test]
    fn a_bga_gets_round_lands_smaller_than_its_balls() {
        let d = PackageDimensions {
            family: PackageFamily::Bga,
            pins: 16,
            rows: 4,
            columns: 4,
            pitch: nm(0.8),
            body_length: r(4.9, 5.0, 5.1),
            body_width: r(4.9, 5.0, 5.1),
            span: None,
            height: r(1.0, 1.1, 1.2),
            standoff: Some(r(0.25, 0.3, 0.35)),
            lead_width: r(0.35, 0.4, 0.45),
            lead_length: None,
            lead_thickness: None,
            exposed_length: None,
            exposed_width: None,
        };
        let pattern = land_pattern(&d, Density::Nominal).unwrap();
        assert_eq!(pattern.pads.len(), 16);
        // Ball 0.4 → land 0.325 (between 0.3 → 0.25 and 0.5 → 0.4) → 0.33.
        assert_eq!(pattern.pads[0].size.x, nm(0.33));
        assert_eq!(
            pattern
                .body
                .iter()
                .filter(|b| b.shape == Some(BodyShape::Ball))
                .count(),
            16
        );
    }

    #[test]
    fn a_sot23_lies_with_its_leads_up_and_down() {
        let d = PackageDimensions {
            family: PackageFamily::Sot,
            pins: 3,
            rows: 0,
            columns: 0,
            pitch: nm(0.95),
            body_length: r(2.8, 2.9, 3.04),
            body_width: r(1.2, 1.3, 1.4),
            span: Some(r(2.1, 2.4, 2.64)),
            height: r(0.89, 1.0, 1.12),
            standoff: Some(r(0.01, 0.05, 0.1)),
            lead_width: r(0.3, 0.4, 0.5),
            lead_length: Some(r(0.2, 0.4, 0.6)),
            lead_thickness: Some(r(0.08, 0.12, 0.2)),
            exposed_length: None,
            exposed_width: None,
        };
        let pattern = land_pattern(&d, Density::Nominal).unwrap();
        assert_eq!(pattern.body_size, Point::new(nm(2.9), nm(1.3)));
        let pad = |n: &str| pattern.pads.iter().find(|p| p.number == n).unwrap();
        assert!(pad("1").at.y > 0 && pad("3").at.y < 0);
        // Pads are longer along the lead (Y) than across.
        assert!(pad("1").size.y > pad("1").size.x);
    }

    fn row(symbol: &str, min: Option<f64>, nom: Option<f64>, max: Option<f64>) -> DimensionRow {
        DimensionRow {
            symbol: symbol.to_owned(),
            min: min.map(nm),
            nom: nom.map(nm),
            max: max.map(nm),
        }
    }

    #[test]
    fn a_table_gives_the_dimensions_by_family() {
        let table = vec![
            row("A", None, None, Some(1.75)),
            row("A1", Some(0.1), None, Some(0.25)),
            row("b", Some(0.31), None, Some(0.51)),
            row("c", Some(0.17), None, Some(0.25)),
            row("D", Some(4.8), Some(4.9), Some(5.0)),
            row("E", Some(5.8), Some(6.0), Some(6.2)),
            row("E1", Some(3.8), Some(3.9), Some(4.0)),
            row("e", None, Some(1.27), None),
            row("L", Some(0.4), None, Some(1.27)),
        ];
        let d = dimensions_from_rows(PackageFamily::GullWingDual, 8, 0, 0, &table).unwrap();
        assert_eq!(d.span, Some(r(5.8, 6.0, 6.2)));
        assert_eq!(d.body_width, r(3.8, 3.9, 4.0));
        assert_eq!(d.height, Range::exact(nm(1.75)));
        assert_eq!(d.standoff, Some(r(0.1, 0.175, 0.25)));
        assert_eq!(d.pitch, nm(1.27));
        assert!(land_pattern(&d, Density::Nominal).is_ok());
        // An older table: HE over the leads, E the body.
        let older: Vec<_> = table
            .iter()
            .filter(|r| r.symbol != "E1")
            .map(|r| match r.symbol.as_str() {
                "E" => DimensionRow {
                    symbol: "HE".into(),
                    ..r.clone()
                },
                _ => r.clone(),
            })
            .chain([row("E", Some(3.8), Some(3.9), Some(4.0))])
            .collect();
        let d = dimensions_from_rows(PackageFamily::GullWingDual, 8, 0, 0, &older).unwrap();
        assert_eq!(
            (d.span, d.body_width),
            (Some(r(5.8, 6.0, 6.2)), r(3.8, 3.9, 4.0))
        );
        // For a QFN, E is the body.
        let d = dimensions_from_rows(PackageFamily::NoLeadQuad, 16, 0, 0, &table).unwrap();
        assert_eq!((d.span, d.body_width), (None, r(5.8, 6.0, 6.2)));
        let without_pitch: Vec<_> = table.iter().filter(|r| r.symbol != "e").cloned().collect();
        assert_eq!(
            dimensions_from_rows(PackageFamily::GullWingDual, 8, 0, 0, &without_pitch),
            Err(PackageError::Missing { symbol: "e".into() })
        );
    }

    #[test]
    fn wrong_tables_are_named() {
        let mut d = soic8();
        d.span = None;
        assert_eq!(
            land_pattern(&d, Density::Nominal),
            Err(PackageError::Missing { symbol: "E".into() })
        );
        let mut d = soic8();
        d.body_length = r(5.0, 4.9, 4.8);
        assert_eq!(
            land_pattern(&d, Density::Nominal),
            Err(PackageError::Inconsistent { symbol: "D".into() })
        );
        let mut d = soic8();
        d.span = Some(r(3.5, 3.6, 3.7));
        assert_eq!(
            land_pattern(&d, Density::Nominal),
            Err(PackageError::SpanTooSmall)
        );
        let mut d = soic8();
        d.pins = 7;
        assert_eq!(
            land_pattern(&d, Density::Nominal),
            Err(PackageError::PinCount { pins: 7 })
        );
        let mut d = soic8();
        d.pitch = nm(2.54);
        assert_eq!(
            land_pattern(&d, Density::Nominal),
            Err(PackageError::PitchTooLarge)
        );
        let mut d = soic8();
        d.lead_width = r(1.3, 1.4, 1.5);
        assert_eq!(
            land_pattern(&d, Density::Nominal),
            Err(PackageError::LeadTooWide)
        );
    }
}
