//! Reads a schematic export and, if given, its board: prints what came over
//! and compares the schematic's nets with the board's. For development.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, BTreeSet};

use tronic_easyeda::schematic::placed_pin;
use tronic_easyeda::{import_board, import_schematic, source_pins};
use tronic_schematic::{Connectivity, Netlist};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&args[1]).expect("schematic");
    let import = import_schematic(&text, "probe.json").expect("import");
    let doc = &import.schematic;
    println!("notes {:?}", import.notes.0);
    println!(
        "sheets {} symbols {} components {}",
        doc.sheets.len(),
        doc.symbols.len(),
        doc.sheets.iter().map(|s| s.components.len()).sum::<usize>()
    );
    for (id, s) in &doc.symbols {
        println!("  {id}: {} pins", s.pins.len());
    }
    let mut worst = 0;
    for pin in source_pins(&text).unwrap() {
        let c = doc
            .sheets
            .iter()
            .flat_map(|s| s.components.iter())
            .find(|c| c.reference == pin.reference)
            .unwrap();
        let at = placed_pin(doc, c, &pin.number).unwrap();
        worst = worst.max((at.x - pin.at.x).abs().max((at.y - pin.at.y).abs()));
    }
    println!("worst pin offset {worst} nm");
    let netlist = Netlist::build(doc, &Connectivity::analyze(doc));
    let mut sch: BTreeMap<(String, String), String> = BTreeMap::new();
    for net in &netlist.nets {
        for node in &net.nodes {
            sch.insert((node.reference.clone(), node.pin.clone()), net.name.clone());
        }
    }
    println!("schematic nets {}", netlist.nets.len());
    if std::env::var("DEBUG").is_ok() {
        debug(doc, &netlist);
    }
    if let Some(board) = args.get(2) {
        let board = import_board(&std::fs::read_to_string(board).unwrap(), "b")
            .unwrap()
            .board;
        let mut by_board: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut missing = 0;
        for fp in board.footprints.iter() {
            for (pad, net) in &fp.pad_nets {
                match sch.get(&(fp.reference.clone(), pad.clone())) {
                    Some(name) => {
                        by_board
                            .entry(net.clone())
                            .or_default()
                            .insert(name.clone());
                    }
                    None => {
                        missing += 1;
                        println!("  pad {}.{pad} ({net}) not in schematic", fp.reference);
                    }
                }
            }
        }
        for (net, names) in &by_board {
            if names.len() > 1 {
                println!("  board net {net} is split in schematic: {names:?}");
            }
        }
        let mut seen: BTreeMap<&String, &String> = BTreeMap::new();
        for (net, names) in &by_board {
            for name in names {
                if let Some(other) = seen.insert(name, net) {
                    println!("  schematic net {name} joins board nets {other} and {net}");
                }
            }
        }
        println!("pads missing {missing}");
    }
}

#[allow(dead_code)]
fn debug(doc: &tronic_schematic::Schematic, netlist: &Netlist) {
    for id in [
        "easyeda:flag:VCC",
        "easyeda:flag:VCC#2",
        "easyeda:WJ301V-5.0-2P",
        "easyeda:WJ301V-5.0-2P#2",
        "easyeda:Capacitor",
        "easyeda:Capacitor#2",
    ] {
        println!(
            "{id} {:?} {:?}",
            doc.symbols[id].graphics, doc.symbols[id].pins
        );
    }
    for net in &netlist.nets {
        if net.name == "Net-C14-2" || net.name == "Net-R3-1" || net.name == "VCC" {
            let nodes: Vec<String> = net
                .nodes
                .iter()
                .map(|n| format!("{}.{}", n.reference, n.pin))
                .collect();
            println!("{} {:?}", net.name, nodes);
        }
    }
}
