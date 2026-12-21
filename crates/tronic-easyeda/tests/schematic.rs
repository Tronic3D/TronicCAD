//! A small schematic of two sheets written for these tests in the format of
//! EasyEDA Standard, matching `board.json`; it copies no real project.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use tronic_easyeda::schematic::placed_pin;
use tronic_easyeda::{
    document_kind, import_board, import_project, import_schematic, source_pins, DocumentKind,
    EasyedaError,
};
use tronic_pcb::compare_with_netlist;
use tronic_schematic::{Component, Connectivity, Netlist, Rotation, Schematic, SymbolKind};

const SCHEMATIC: &str = include_str!("fixtures/schematic.json");
const BOARD: &str = include_str!("fixtures/board.json");
const FOOTPRINT: &str = include_str!("fixtures/footprint.json");

fn component<'a>(doc: &'a Schematic, reference: &str) -> &'a Component {
    doc.sheets
        .iter()
        .flat_map(|sheet| sheet.components.iter())
        .find(|c| c.reference == reference)
        .unwrap()
}

/// Each net as its pins, `R1.1`, without the supply symbols.
fn nets(doc: &Schematic) -> BTreeSet<(String, BTreeSet<String>)> {
    let netlist = Netlist::build(doc, &Connectivity::analyze(doc));
    netlist
        .nets
        .iter()
        .map(|net| {
            let pins = net
                .nodes
                .iter()
                .filter(|node| !node.reference.starts_with('#'))
                .map(|node| format!("{}.{}", node.reference, node.pin))
                .collect();
            (net.name.clone(), pins)
        })
        .collect()
}

#[test]
fn sheets_parts_and_their_orientation_come_over() {
    let import = import_schematic(SCHEMATIC, "schematic.json").unwrap();
    let doc = &import.schematic;
    doc.validate().unwrap();
    let names: Vec<&str> = doc.sheets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Eingang", "Widerstaende"]);
    assert!(doc.sheets.iter().all(|sheet| sheet.parent.is_none()));
    // The same resistor at 0 degrees, turned and flipped: one symbol.
    let (r1, r2, r3) = (
        component(doc, "R1"),
        component(doc, "R2"),
        component(doc, "R3"),
    );
    assert_eq!(r1.symbol, "easyeda:Resistor");
    assert_eq!(
        (r2.symbol.as_str(), r3.symbol.as_str()),
        (r1.symbol.as_str(), r1.symbol.as_str())
    );
    assert_eq!((r1.rotation, r1.mirror), (Rotation::R0, false));
    assert_eq!((r2.rotation, r2.mirror), (Rotation::R270, false));
    // A flipped resistor is the same as one turned by half a turn.
    assert!(r3.mirror || r3.rotation == Rotation::R180, "{r3:?}");
    assert_eq!(
        (r1.value.as_str(), component(doc, "J1").value.as_str()),
        ("10k", "HDR-2")
    );
    let resistor = &doc.symbols["easyeda:Resistor"];
    assert_eq!(resistor.reference_prefix, "R");
    assert_eq!(resistor.pins.len(), 2);
    // Two GND flags became supply ports of one symbol, with the net as value.
    let supplies: Vec<&Component> = doc
        .sheets
        .iter()
        .flat_map(|s| s.components.iter())
        .filter(|c| doc.symbols[&c.symbol].kind == SymbolKind::SupplyPort)
        .collect();
    assert_eq!(supplies.len(), 2);
    assert!(supplies
        .iter()
        .all(|c| c.value == "GND" && c.symbol == "easyeda:flag:gnD"));
    assert_eq!(
        doc.symbols.len(),
        3,
        "the drawing frame has no pins and is left out"
    );
    let sheet = &doc.sheets[0];
    assert_eq!((sheet.junctions.len(), sheet.no_connects.len()), (1, 1));
    // The slanted wire became two straight pieces.
    assert_eq!(sheet.wires.len(), 1 + 2 + 2);
    let notes = &import.notes.0;
    assert_eq!(notes.get("slantedWire"), Some(&1));
    assert_eq!(notes.get("powerSymbol"), Some(&2));
    assert_eq!(notes.get("schematicNoPins"), Some(&1));
    assert_eq!(notes.get("drawing"), Some(&1));
    assert_eq!(notes.get("schematicSymbolVariant"), None);
}

#[test]
fn every_pin_lies_where_easyeda_has_it() {
    let doc = import_schematic(SCHEMATIC, "s").unwrap().schematic;
    let pins = source_pins(SCHEMATIC).unwrap();
    assert_eq!(pins.len(), 8);
    for pin in pins {
        let part = component(&doc, &pin.reference);
        assert_eq!(
            placed_pin(&doc, part, &pin.number),
            Some(pin.at),
            "{}.{}",
            pin.reference,
            pin.number
        );
    }
}

#[test]
fn labels_and_flags_join_across_sheets() {
    let doc = import_schematic(SCHEMATIC, "s").unwrap().schematic;
    let nets = nets(&doc);
    let pins = |list: &[&str]| {
        list.iter()
            .map(|p| (*p).to_owned())
            .collect::<BTreeSet<_>>()
    };
    assert!(nets.contains(&("A".to_owned(), pins(&["J1.1", "R1.1", "R2.1", "R3.1"]))));
    assert!(nets.contains(&("GND".to_owned(), pins(&["J1.2", "R3.2"]))));
}

#[test]
fn schematic_and_board_become_one_project_in_step() {
    // In either order.
    for files in [
        [("schematic.json", SCHEMATIC), ("board.json", BOARD)],
        [("board.json", BOARD), ("schematic.json", SCHEMATIC)],
    ] {
        let project = import_project(&files).unwrap();
        let (doc, board) = (project.schematic.unwrap(), project.board.unwrap());
        // The parts have the board's footprints, so updating keeps them.
        assert_eq!(
            component(&doc, "R3").footprint.as_deref(),
            Some("easyeda:0603")
        );
        let netlist = Netlist::build(&doc, &Connectivity::analyze(&doc));
        let deviations = compare_with_netlist(&board, &netlist);
        // The mounting hole is on the board alone, which is no deviation.
        assert!(deviations.is_empty(), "{deviations:?}");
        assert_eq!(project.notes.0.get("boardOnly"), Some(&1));
        assert_eq!(project.notes.0.get("boardNetDiffers"), None);
        assert_eq!(project.notes.0.get("boardWithoutSchematic"), None);
    }
}

#[test]
fn one_file_alone_and_wrong_files() {
    let board = import_project(&[("b", BOARD)]).unwrap();
    assert!(board.schematic.is_none());
    assert_eq!(board.notes.0.get("boardWithoutSchematic"), Some(&5));
    let schematic = import_project(&[("s", SCHEMATIC)]).unwrap();
    assert!(schematic.board.is_none());
    assert_eq!(schematic.parts(), 4);
    assert_eq!(
        import_project(&[("a", BOARD), ("b", BOARD)]).unwrap_err(),
        EasyedaError::Twice
    );
    assert_eq!(
        import_project(&[("f", FOOTPRINT)]).unwrap_err(),
        EasyedaError::Unsupported("4".to_owned())
    );
    assert_eq!(
        import_schematic(BOARD, "b").unwrap_err(),
        EasyedaError::NotSchematic("3".to_owned())
    );
    assert!(matches!(
        import_board(SCHEMATIC, "s"),
        Err(EasyedaError::NotBoard(_))
    ));
    assert_eq!(document_kind(SCHEMATIC).unwrap(), DocumentKind::Schematic);
    assert_eq!(document_kind(BOARD).unwrap(), DocumentKind::Board);
    assert!(matches!(
        import_project(&[("x", "{\"docType\": \"5\"}")]),
        Err(EasyedaError::NotEasyeda(_))
    ));
}

#[test]
fn an_open_pin_without_a_net_on_the_board_is_no_difference() {
    // EasyEDA leaves the net of an unconnected pad empty; KiCad names it.
    let board = BOARD.replace("~1~C~2~", "~1~~2~");
    assert_ne!(board, BOARD);
    let project = import_project(&[("s", SCHEMATIC), ("b", &board)]).unwrap();
    assert_eq!(project.notes.0.get("boardNetDiffers"), None);
}

#[test]
fn units_become_one_part_again() {
    // R1 and R2 of the test schematic as the two units of one part.
    let text = SCHEMATIC
        .replace("~R1~", "~RN1.1~")
        .replace("~R2~", "~RN1.2~");
    let import = import_schematic(&text, "schematic.json").unwrap();
    let doc = &import.schematic;
    let mut units: Vec<String> = doc
        .sheets
        .iter()
        .flat_map(|sheet| &sheet.components)
        .filter(|c| c.reference == "RN1")
        .map(|c| c.shown_reference())
        .collect();
    units.sort();
    assert_eq!(units, ["RN1.1", "RN1.2"]);
    let part = component(doc, "RN1");
    assert_eq!(doc.symbols[&part.symbol].units.len(), 2);
    assert!(!import.notes.0.contains_key("schematicSubPart"));
    // Every pin still lies where the original has it.
    for pin in source_pins(&text).unwrap() {
        if pin.reference == "RN1" {
            assert!(doc
                .sheets
                .iter()
                .flat_map(|sheet| &sheet.components)
                .filter(|c| c.reference == "RN1")
                .any(|c| placed_pin(doc, c, &pin.number) == Some(pin.at)));
        }
    }

    // The same unit twice: they stay apart, and the import says so.
    let text = SCHEMATIC
        .replace("~R1~", "~RN1.1~")
        .replace("~R2~", "~RN1.1~");
    let import = import_schematic(&text, "schematic.json").unwrap();
    assert_eq!(import.notes.0.get("schematicSubPart"), Some(&1));
}
