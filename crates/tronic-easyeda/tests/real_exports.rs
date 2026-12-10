//! Real boards exported from EasyEDA, read from a folder outside the
//! repository: their rights are not ours to pass on. The folder is named by
//! `TRONICCAD_EASYEDA_DIR`, or is `EasyEDA` in the repository root, which Git
//! ignores. Run with `cargo test -p tronic-easyeda --test real_exports -- --ignored`.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::PathBuf;

use tronic_easyeda::board::placed_pad;
use tronic_easyeda::{import_board, source_pads};

/// Where a pad may lie apart from EasyEDA's position: the file rounds.
const TOLERANCE: i64 = 3_000;

fn exports() -> Vec<PathBuf> {
    let folder = std::env::var_os("TRONICCAD_EASYEDA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../EasyEDA"));
    let mut files: Vec<PathBuf> = std::fs::read_dir(&folder)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok().map(|e| e.path()))
                .filter(|path| {
                    path.extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

#[test]
#[ignore = "needs EasyEDA exports outside the repository"]
fn every_pad_lies_where_easyeda_has_it_and_keeps_its_net() {
    let files = exports();
    assert!(
        !files.is_empty(),
        "no EasyEDA exports found; set TRONICCAD_EASYEDA_DIR"
    );
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let import = match import_board(&text, &name) {
            Ok(import) => import,
            Err(tronic_easyeda::EasyedaError::NotBoard(kind)) => {
                println!("{name}: document type {kind}, not a board");
                continue;
            }
            Err(error) => panic!("{name}: {error}"),
        };
        let board = &import.board;
        let expected = source_pads(&text).unwrap();
        let mut misplaced = Vec::new();
        let mut wrong_net = Vec::new();
        for pad in &expected {
            let Some(part) = board
                .footprints
                .iter()
                .find(|p| p.reference == pad.reference)
            else {
                misplaced.push(format!("{} missing", pad.reference));
                continue;
            };
            let definition = &board.footprint_defs[&part.footprint];
            let found = definition.pads.iter().any(|candidate| {
                candidate.number == pad.number
                    && placed_pad(board, part, &candidate.number).is_some()
                    && {
                        let at = tronic_pcb::model::place_on_board(
                            candidate.at,
                            part.at,
                            part.rotation,
                            part.bottom,
                        );
                        (at.x - pad.at.x).abs() <= TOLERANCE && (at.y - pad.at.y).abs() <= TOLERANCE
                    }
            });
            if !found {
                misplaced.push(format!("{}.{}", pad.reference, pad.number));
            }
            if !pad.net.is_empty() && part.pad_nets.get(&pad.number) != Some(&pad.net) {
                wrong_net.push(format!("{}.{} {}", pad.reference, pad.number, pad.net));
            }
        }
        let analysis = tronic_pcb::analyze(board);
        println!(
            "{name}: {} parts, {} pads, {} tracks, {} vias, {} zones, {} airwires, notes {:?}",
            board.footprints.len(),
            expected.len(),
            board.tracks.len(),
            board.vias.len(),
            board.zones.len(),
            analysis.airwires.len(),
            import.notes.0
        );
        assert!(
            misplaced.is_empty(),
            "{name}: pads not in place: {misplaced:?}"
        );
        assert!(
            wrong_net.is_empty(),
            "{name}: pads with another net: {wrong_net:?}"
        );
        assert!(!board.outline.is_empty(), "{name}: no outline");
        board.validate().unwrap();
        // A routed board leaves no connection open, except where the design
        // itself leaves one: two pads of one pin, joined inside the part
        // (the tab of a SOT-223), and nets without any pad, such as a field
        // of vias named only for a note. The pads of one pin are joined here
        // as the part joins them, and the check runs again.
        let pads = board.resolved_pads();
        let mut joined = board.clone();
        for (i, a) in pads.iter().enumerate() {
            for b in &pads[i + 1..] {
                if a.instance == b.instance && a.number == b.number && !a.number.is_empty() {
                    let layer = a.layer.or(b.layer).unwrap_or(0);
                    let id = joined.next_id;
                    joined.next_id += 1;
                    std::sync::Arc::make_mut(&mut joined.tracks).push(tronic_pcb::Track {
                        id,
                        net: a.net.clone().unwrap_or_default(),
                        layer,
                        a: a.at,
                        b: b.at,
                        width: 1_000,
                    });
                }
            }
        }
        let mut open = Vec::new();
        for wire in tronic_pcb::analyze(&joined).airwires {
            if pads
                .iter()
                .any(|pad| pad.net.as_deref() == Some(wire.net.as_str()))
            {
                open.push(wire.net.clone());
            } else {
                println!(
                    "  open in the design itself, a net without pads: {}",
                    wire.net
                );
            }
        }
        assert!(open.is_empty(), "{name}: open connections: {open:?}");
    }
}

#[test]
#[ignore = "needs EasyEDA exports outside the repository"]
fn every_pin_lies_where_easyeda_has_it_and_the_board_agrees() {
    let files = exports();
    let texts: Vec<(String, String)> = files
        .iter()
        .map(|path| {
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read_to_string(path).unwrap(),
            )
        })
        .collect();
    let schematics: Vec<&(String, String)> = texts
        .iter()
        .filter(|(_, text)| {
            tronic_easyeda::document_kind(text).ok()
                == Some(tronic_easyeda::DocumentKind::Schematic)
        })
        .collect();
    let boards: Vec<&(String, String)> = texts
        .iter()
        .filter(|(_, text)| {
            tronic_easyeda::document_kind(text).ok() == Some(tronic_easyeda::DocumentKind::Board)
        })
        .collect();
    assert!(!schematics.is_empty(), "no EasyEDA schematic export found");
    for (name, text) in &schematics {
        let import = tronic_easyeda::import_schematic(text, name).unwrap();
        let doc = &import.schematic;
        doc.validate().unwrap();
        let mut misplaced = Vec::new();
        let pins = tronic_easyeda::source_pins(text).unwrap();
        for pin in &pins {
            let part = doc
                .sheets
                .iter()
                .flat_map(|sheet| sheet.components.iter())
                .find(|c| c.reference == pin.reference)
                .unwrap();
            // Pins must meet their wires exactly, so there is no tolerance.
            if tronic_easyeda::schematic::placed_pin(doc, part, &pin.number) != Some(pin.at) {
                misplaced.push(format!("{}.{}", pin.reference, pin.number));
            }
        }
        println!(
            "{name}: {} sheets, {} symbols, {} pins, notes {:?}",
            doc.sheets.len(),
            doc.symbols.len(),
            pins.len(),
            import.notes.0
        );
        assert!(
            misplaced.is_empty(),
            "{name}: pins not in place: {misplaced:?}"
        );
    }
    // With one schematic and one board, as from one project, they must agree.
    let ([(sch_name, sch), ..], [(board_name, board)]) = (&schematics[..], &boards[..]) else {
        println!("not one schematic and one board: no comparison");
        return;
    };
    let project =
        tronic_easyeda::import_project(&[(sch_name.as_str(), sch.as_str()), (board_name, board)])
            .unwrap();
    let (doc, board) = (project.schematic.unwrap(), project.board.unwrap());
    let netlist =
        tronic_schematic::Netlist::build(&doc, &tronic_schematic::Connectivity::analyze(&doc));
    let deviations = tronic_pcb::compare_with_netlist(&board, &netlist);
    println!(
        "joined: notes {:?}, deviations {deviations:?}",
        project.notes.0
    );
    // Parts on the board alone, such as a logo, are allowed; nothing else.
    assert!(
        deviations
            .iter()
            .all(|d| matches!(d, tronic_pcb::Deviation::ExtraFootprint { .. })),
        "{deviations:?}"
    );
    assert_eq!(project.notes.0.get("boardNetDiffers"), None);
}
