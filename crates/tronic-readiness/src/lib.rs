//! The check list before ordering a board ("bestellbereit"). It brings the
//! existing checks together and adds two of its own: silkscreen over pads and
//! parts without a value. Nothing here changes the project.
//! Specification: `docs/specs/next-version.md`, section N1.

use serde::Serialize;
use std::collections::BTreeMap;
use tronic_pcb::copper::pad_shapes;
use tronic_pcb::{compare_with_netlist, place_on_board, Board, Deviation, Shape};
use tronic_schematic::{ElementId, Netlist, Point, Schematic};

/// The result of one line of the check list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    Warning,
    Error,
}

/// The lines of the check list, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckId {
    Erc,
    Sync,
    Footprints,
    Outline,
    Unrouted,
    Drc,
    Drills,
    Silkscreen,
    Values,
}

/// Where a finding is: a place in the schematic or on the board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "view", rename_all = "snake_case")]
pub enum Target {
    Schematic {
        sheet: ElementId,
        at: Point,
        elements: Vec<ElementId>,
    },
    Board {
        at: Point,
        layer: Option<u8>,
        elements: Vec<ElementId>,
    },
}

/// What was found. The interface translates each kind with the texts it
/// already has for ERC, DRC and deviations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "source", content = "detail", rename_all = "snake_case")]
pub enum Detail {
    Erc(tronic_erc::Violation),
    Drc(tronic_drc::Violation),
    Deviation(Deviation),
    /// A silkscreen stroke of `reference` lies on the pad `pad` of `pad_of`,
    /// where the fab would cut it away or print onto the solder.
    SilkOnPad {
        reference: String,
        pad_of: String,
        pad: String,
    },
    /// A part without a value, so the bill of materials cannot say what to buy.
    MissingValue {
        reference: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub severity: Status,
    #[serde(flatten)]
    pub detail: Detail,
    pub target: Option<Target>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    pub id: CheckId,
    pub status: Status,
    pub findings: Vec<Finding>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub checks: Vec<Check>,
    /// The manufacturer profile the rules come from, if any.
    pub profile: Option<ProfileNote>,
}

/// The board's manufacturer profile, as the check list names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfileNote {
    pub applied: tronic_pcb::AppliedProfile,
    /// Rules, layers or thickness were changed by hand afterwards.
    pub changed: bool,
}

impl Report {
    /// The worst status of all lines.
    pub fn status(&self) -> Status {
        self.checks
            .iter()
            .map(|check| check.status)
            .max()
            .unwrap_or(Status::Ok)
    }

    /// The lines that are not green, as (line, status), for the note in the
    /// manufacturing package.
    pub fn open(&self) -> Vec<(CheckId, Status)> {
        self.checks
            .iter()
            .filter(|check| check.status != Status::Ok)
            .map(|check| (check.id, check.status))
            .collect()
    }
}

const OUTLINE_CODES: &[&str] = &["outline_missing", "outline_invalid"];
const UNROUTED_CODES: &[&str] = &["unconnected"];
const DRILL_CODES: &[&str] = &[
    "via_drill",
    "pad_drill",
    "drill_too_large",
    "annular_ring",
    "hole_spacing",
];

/// Runs the whole check list. The result is deterministic.
pub fn check(schematic: &Schematic, board: &Board, netlist: &Netlist) -> Report {
    let mut erc = Vec::new();
    for violation in tronic_erc::check(schematic) {
        let target = Some(Target::Schematic {
            sheet: violation.sheet,
            at: violation.at,
            elements: violation.elements.clone(),
        });
        erc.push(Finding {
            severity: erc_severity(violation.severity),
            detail: Detail::Erc(violation),
            target,
        });
    }

    let (mut sync, mut footprints) = (Vec::new(), Vec::new());
    for deviation in compare_with_netlist(board, netlist) {
        let reference = match &deviation {
            Deviation::MissingFootprint { reference, .. }
            | Deviation::ExtraFootprint { reference }
            | Deviation::ValueDiffers { reference }
            | Deviation::PinNetDiffers { reference, .. }
            | Deviation::ExtraPadNet { reference, .. } => reference.clone(),
        };
        // No footprint, or an empty name, which the netlist passes on as given.
        let unassigned = matches!(
            &deviation,
            Deviation::MissingFootprint { footprint, .. }
                if footprint.as_deref().is_none_or(|name| name.trim().is_empty())
        );
        let target =
            board_target(board, &reference).or_else(|| schematic_target(schematic, &reference));
        let finding = Finding {
            severity: Status::Error,
            detail: Detail::Deviation(deviation),
            target,
        };
        if unassigned {
            footprints.push(finding);
        } else {
            sync.push(finding);
        }
    }

    let (mut outline, mut unrouted, mut drills, mut drc) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for violation in tronic_drc::check(board) {
        let target = Some(Target::Board {
            at: violation.at,
            layer: violation.layer,
            elements: violation.elements.clone(),
        });
        let line = if OUTLINE_CODES.contains(&violation.code) {
            &mut outline
        } else if UNROUTED_CODES.contains(&violation.code) {
            &mut unrouted
        } else if DRILL_CODES.contains(&violation.code) {
            &mut drills
        } else {
            &mut drc
        };
        line.push(Finding {
            severity: drc_severity(violation.severity),
            detail: Detail::Drc(violation),
            target,
        });
    }

    let lines = [
        (CheckId::Erc, erc),
        (CheckId::Sync, sync),
        (CheckId::Footprints, footprints),
        (CheckId::Outline, outline),
        (CheckId::Unrouted, unrouted),
        (CheckId::Drc, drc),
        (CheckId::Drills, drills),
        (CheckId::Silkscreen, silk_on_pads(board)),
        (CheckId::Values, missing_values(board)),
    ];
    Report {
        profile: board.profile.clone().map(|applied| ProfileNote {
            changed: applied.changed_on(board),
            applied,
        }),
        checks: lines
            .into_iter()
            .map(|(id, findings)| Check {
                id,
                status: findings
                    .iter()
                    .map(|finding| finding.severity)
                    .max()
                    .unwrap_or(Status::Ok),
                findings,
            })
            .collect(),
    }
}

fn erc_severity(severity: tronic_erc::Severity) -> Status {
    match severity {
        tronic_erc::Severity::Error => Status::Error,
        tronic_erc::Severity::Warning => Status::Warning,
        tronic_erc::Severity::Note => Status::Ok,
    }
}

fn drc_severity(severity: tronic_drc::Severity) -> Status {
    match severity {
        tronic_drc::Severity::Error => Status::Error,
        tronic_drc::Severity::Warning => Status::Warning,
    }
}

fn board_target(board: &Board, reference: &str) -> Option<Target> {
    let instance = board
        .footprints
        .iter()
        .find(|instance| instance.reference == reference)?;
    Some(Target::Board {
        at: instance.at,
        layer: None,
        elements: vec![instance.id],
    })
}

fn schematic_target(schematic: &Schematic, reference: &str) -> Option<Target> {
    schematic.sheets.iter().find_map(|sheet| {
        let component = sheet
            .components
            .iter()
            .find(|component| component.reference == reference)?;
        Some(Target::Schematic {
            sheet: sheet.id,
            at: component.at,
            elements: vec![component.id],
        })
    })
}

/// Silkscreen strokes of the parts that touch an exposed pad on the same side,
/// including the opening in the solder mask around it.
fn silk_on_pads(board: &Board) -> Vec<Finding> {
    let pads = board.resolved_pads();
    let margin = board.rules.mask_margin.max(0) as f64;
    let half_width = tronic_fab::SILK_WIDTH as f64 / 2.0;
    let mut findings = Vec::new();
    for instance in board.footprints.iter() {
        let Some(definition) = board.footprint_defs.get(&instance.footprint) else {
            continue;
        };
        // One finding for each pad that a part's silkscreen touches.
        let mut hit: BTreeMap<(String, String), Point> = BTreeMap::new();
        for stroke in &definition.silk_strokes() {
            let a = place_on_board(stroke[0], instance.at, instance.rotation, instance.bottom);
            let b = place_on_board(stroke[1], instance.at, instance.rotation, instance.bottom);
            let line = Shape::track(a, b, 0);
            for pad in &pads {
                // A through-hole pad is open on both sides, a surface pad on its own.
                let exposed = pad.layer.is_none() || pad.bottom == instance.bottom;
                if !exposed {
                    continue;
                }
                if pad_shapes(pad)
                    .iter()
                    .any(|shape| line.gap(shape) < margin + half_width)
                {
                    hit.entry((pad.reference.clone(), pad.number.clone()))
                        .or_insert(pad.at);
                }
            }
        }
        for ((pad_of, pad), at) in hit {
            let layer = if instance.bottom {
                Some(board.bottom_layer())
            } else {
                Some(0)
            };
            findings.push(Finding {
                severity: Status::Warning,
                detail: Detail::SilkOnPad {
                    reference: instance.reference.clone(),
                    pad_of,
                    pad,
                },
                target: Some(Target::Board {
                    at,
                    layer,
                    elements: vec![instance.id],
                }),
            });
        }
    }
    findings
}

fn missing_values(board: &Board) -> Vec<Finding> {
    board
        .footprints
        .iter()
        .filter(|instance| instance.value.trim().is_empty())
        .map(|instance| Finding {
            severity: Status::Warning,
            detail: Detail::MissingValue {
                reference: instance.reference.clone(),
            },
            target: board_target(board, &instance.reference),
        })
        .collect()
}
