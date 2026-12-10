//! Shows which board nets were renamed to the same schematic net when the
//! schematic's nets are taken over: `adoptdiff <file.kicad_sch>`.
#![allow(clippy::print_stdout, clippy::unwrap_used)]
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use tronic_kicad::{adopt_board_footprints, adopt_schematic_nets, import_board, import_schematic};
use tronic_schematic::{Connectivity, Netlist};
fn main() {
    let file = std::env::args().nth(1).unwrap();
    let path = Path::new(&file);
    let mut import = import_schematic(path).unwrap();
    let mut board = import_board(&path.with_extension("kicad_pcb"))
        .unwrap()
        .board;
    let before: BTreeMap<String, String> = board
        .resolved_pads()
        .iter()
        .filter_map(|p| Some((format!("{}.{}", p.reference, p.number), p.net.clone()?)))
        .collect();
    adopt_board_footprints(&mut import.schematic, &board);
    let doc = &import.schematic;
    let netlist = Netlist::build(doc, &Connectivity::analyze(doc));
    adopt_schematic_nets(&mut board, &netlist);
    let mut sources: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for pad in board.resolved_pads() {
        let key = format!("{}.{}", pad.reference, pad.number);
        if let (Some(after), Some(old)) = (pad.net.clone(), before.get(&key)) {
            sources.entry(after).or_default().insert(old.clone());
        }
    }
    for deviation in tronic_pcb::compare_with_netlist(&board, &netlist) {
        if !matches!(
            deviation,
            tronic_pcb::Deviation::MissingFootprint { .. }
                | tronic_pcb::Deviation::ExtraFootprint { .. }
        ) {
            println!("{deviation:?}");
        }
    }
    for (after, old) in sources.iter().filter(|(_, old)| old.len() > 1) {
        println!("{after} <- {old:?}");
    }
}
