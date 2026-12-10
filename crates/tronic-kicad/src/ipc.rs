//! Checks an imported KiCad project against KiCad's own IPC-D-356 netlist
//! export, which lists every pad with its position and net. Used by the
//! tests and to measure imports.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use tronic_pcb::{analyze, compare_with_netlist, Board, Deviation};
use tronic_schematic::{Connectivity, Netlist};

use crate::{
    adopt_board_footprints, adopt_schematic_nets, import_board, import_schematic, KicadError,
};

/// One pad of the export.
#[derive(Debug, Clone)]
pub struct IpcPad {
    pub net: String,
    pub reference: String,
    pub pin: String,
    /// In the file's units.
    pub x: i64,
    pub y: i64,
}

/// The pads of an IPC-D-356 file and the size of its unit in nanometres.
pub fn read_ipc(text: &str) -> (Vec<IpcPad>, i64) {
    let mut unit = 2_540;
    let mut pads = Vec::new();
    for line in text.lines() {
        if line.starts_with("P  UNITS CUST 1") {
            unit = 1_000;
        }
        if !line.starts_with('3') || line.len() < 60 || !line.is_char_boundary(31) {
            continue;
        }
        let reference = line[20..26].trim();
        if reference == "VIA" {
            continue;
        }
        let pin = if &line[26..27] == "-" {
            line[27..31].trim()
        } else {
            ""
        };
        let coordinate = |axis: char| -> Option<i64> {
            let start = line
                .find(&format!("{axis}+"))
                .or_else(|| line.find(&format!("{axis}-")))?;
            line.get(start + 1..start + 8)?.parse().ok()
        };
        let (Some(x), Some(y)) = (coordinate('X'), coordinate('Y')) else {
            continue;
        };
        pads.push(IpcPad {
            net: line[3..17].trim().to_owned(),
            reference: reference.to_owned(),
            pin: pin.to_owned(),
            x,
            y,
        });
    }
    (pads, unit)
}

#[derive(Debug, Default)]
pub struct Report {
    pub parts: usize,
    pub tracks: usize,
    pub vias: usize,
    pub zones: usize,
    pub outline_corners: usize,
    pub pads_checked: usize,
    /// Pads of the export without a pad of TronicCAD's at the same place.
    pub pads_off: Vec<String>,
    /// Groups of pads sharing a net, in KiCad's export and in TronicCAD.
    pub groups_kicad: usize,
    /// As read from the board, with KiCad's own names.
    pub groups_read: usize,
    /// After taking over the schematic's nets.
    pub groups_equal: usize,
    pub groups_differing: Vec<String>,
    /// Differences between board and schematic, other than parts not placed.
    pub deviations: usize,
    pub not_placed: usize,
    pub board_only: usize,
    pub differing_pads: usize,
    pub airwires: usize,
    pub notes: BTreeMap<String, usize>,
    pub import_time: std::time::Duration,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "parts {} tracks {} vias {} zones {} outline corners {}",
            self.parts, self.tracks, self.vias, self.zones, self.outline_corners
        )?;
        writeln!(
            f,
            "pads at KiCad's place: {} of {}{}",
            self.pads_checked - self.pads_off.len(),
            self.pads_checked,
            if self.pads_off.is_empty() {
                String::new()
            } else {
                format!(" (off: {:?})", &self.pads_off[..self.pads_off.len().min(5)])
            }
        )?;
        writeln!(f, "import took {:?}", self.import_time)?;
        writeln!(
            f,
            "nets read from the board: {} of {}",
            self.groups_read, self.groups_kicad
        )?;
        writeln!(
            f,
            "nets after the schematic's: {} of {}{}",
            self.groups_equal,
            self.groups_kicad,
            if self.groups_differing.is_empty() {
                String::new()
            } else {
                format!(
                    " (e.g. {:?})",
                    &self.groups_differing[..self.groups_differing.len().min(3)]
                )
            }
        )?;
        writeln!(
            f,
            "board against schematic: {} differences, {} parts not placed, {} only on the board, {} pads with another net in KiCad's board",
            self.deviations, self.not_placed, self.board_only, self.differing_pads
        )?;
        writeln!(f, "unrouted connections: {}", self.airwires)?;
        write!(f, "notes: {:?}", self.notes)
    }
}

/// A pad as the export names it: references cut to six characters, pins to four.
fn ipc_name(reference: &str, pin: &str) -> String {
    let cut = |text: &str, n: usize| text.chars().take(n).collect::<String>();
    format!("{}.{}", cut(reference, 6), cut(pin, 4))
}

fn groups(pads: impl Iterator<Item = (String, String)>) -> BTreeSet<BTreeSet<String>> {
    let mut by_net: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (net, pad) in pads {
        by_net.entry(net).or_default().insert(pad);
    }
    by_net
        .into_values()
        .filter(|group| group.len() > 1)
        .collect()
}

/// Imports the project of a schematic with its board, as TronicCAD does,
/// and compares the result with an IPC-D-356 export of the board.
pub fn compare_project(schematic: &Path, d356: &Path) -> Result<Report, KicadError> {
    let started = std::time::Instant::now();
    let mut import = import_schematic(schematic)?;
    let board_import = import_board(&schematic.with_extension("kicad_pcb"))?;
    let mut board: Board = board_import.board;
    let read = groups(
        board
            .resolved_pads()
            .iter()
            .filter_map(|pad| Some((pad.net.clone()?, ipc_name(&pad.reference, &pad.number)))),
    );
    adopt_board_footprints(&mut import.schematic, &board);
    let doc = &import.schematic;
    let netlist = Netlist::build(doc, &Connectivity::analyze(doc));
    let adoption = adopt_schematic_nets(&mut board, &netlist);
    let mut report = Report {
        board_only: adoption.board_only,
        differing_pads: adoption.differing_pads,
        notes: board_import.notes.0,
        parts: board.footprints.len(),
        tracks: board.tracks.len(),
        vias: board.vias.len(),
        zones: board.zones.len(),
        outline_corners: board.outline.len(),
        ..Report::default()
    };
    report.import_time = started.elapsed();
    for deviation in compare_with_netlist(&board, &netlist) {
        match deviation {
            Deviation::MissingFootprint { .. } => report.not_placed += 1,
            Deviation::ExtraFootprint { .. } => {}
            _ => report.deviations += 1,
        }
    }
    let text = std::fs::read_to_string(d356).map_err(|e| KicadError::Io(e.to_string()))?;
    let (expected, unit) = read_ipc(&text);
    let pads = board.resolved_pads();
    let mut by_pin: BTreeMap<String, Vec<(i64, i64)>> = BTreeMap::new();
    for pad in &pads {
        by_pin
            .entry(ipc_name(&pad.reference, &pad.number))
            .or_default()
            .push((pad.at.x, pad.at.y));
    }
    let numbered: Vec<&IpcPad> = expected.iter().filter(|p| !p.pin.is_empty()).collect();
    report.pads_checked = numbered.len();
    // The export has its own origin and turns Y upwards: both are found
    // from the first pad and must then fit every other.
    let mut best: Option<Vec<String>> = None;
    for sign in [-1, 1] {
        let Some(offset) = numbered.iter().find_map(|p| {
            let at = by_pin.get(&format!("{}.{}", p.reference, p.pin))?.first()?;
            Some((p.x * unit - at.0, p.y * unit - sign * at.1))
        }) else {
            continue;
        };
        let off: Vec<String> = numbered
            .iter()
            .filter(|p| {
                !by_pin
                    .get(&format!("{}.{}", p.reference, p.pin))
                    .is_some_and(|places| {
                        places.iter().any(|(x, y)| {
                            (p.x * unit - offset.0 - x).abs() <= 2 * unit
                                && (p.y * unit - offset.1 - sign * y).abs() <= 2 * unit
                        })
                    })
            })
            .map(|p| format!("{}.{}", p.reference, p.pin))
            .collect();
        if best.as_ref().is_none_or(|b| off.len() < b.len()) {
            best = Some(off);
        }
    }
    report.pads_off =
        best.unwrap_or_else(|| numbered.iter().map(|p| p.reference.clone()).collect());

    let kicad = groups(
        numbered
            .iter()
            .filter(|p| !p.net.is_empty() && p.net != "N/C")
            .map(|p| (p.net.clone(), format!("{}.{}", p.reference, p.pin))),
    );
    let ours = groups(
        pads.iter()
            .filter_map(|pad| Some((pad.net.clone()?, ipc_name(&pad.reference, &pad.number)))),
    );
    report.groups_kicad = kicad.len();
    report.groups_read = kicad.intersection(&read).count();
    report.groups_equal = kicad.intersection(&ours).count();
    report.groups_differing = kicad
        .difference(&ours)
        .map(|group| group.iter().take(4).cloned().collect::<Vec<_>>().join(" "))
        .collect();
    report.airwires = analyze(&board).airwires.len();
    Ok(report)
}
