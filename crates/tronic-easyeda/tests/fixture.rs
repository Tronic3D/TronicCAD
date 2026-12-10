//! A small board written for these tests in the format of EasyEDA Standard;
//! it copies no real project.

#![allow(clippy::unwrap_used)]

use tronic_easyeda::board::placed_pad;
use tronic_easyeda::{import_board, source_pads, EasyedaError};
use tronic_schematic::{Point, Rotation};

const BOARD: &str = include_str!("fixtures/board.json");
const UNIT: i64 = 254_000;

fn at(x: f64, y: f64) -> Point {
    Point::new(
        (x * UNIT as f64).round() as i64,
        (y * UNIT as f64).round() as i64,
    )
}

#[test]
fn parts_keep_their_place_side_and_share_one_footprint() {
    let import = import_board(BOARD, "board.json").unwrap();
    let board = &import.board;
    board.validate().unwrap();
    assert_eq!(board.copper_layers, 2);
    let part = |reference: &str| {
        board
            .footprints
            .iter()
            .find(|p| p.reference == reference)
            .unwrap()
    };
    // The same resistor at 0 degrees, turned and on the bottom: one footprint.
    let (r1, r2, r3) = (part("R1"), part("R2"), part("R3"));
    assert_eq!(r1.footprint, "easyeda:0603");
    assert_eq!(r2.footprint, r1.footprint);
    assert_eq!(r3.footprint, r1.footprint);
    assert_eq!((r1.rotation, r1.bottom), (Rotation::R0, false));
    assert_eq!((r2.rotation, r2.bottom), (Rotation::R270, false));
    assert!(r3.bottom);
    assert_eq!(r1.at, at(10.0, 10.0));
    assert_eq!(r1.value, "10k");
    let definition = &board.footprint_defs["easyeda:0603"];
    assert_eq!(definition.pads[0].size, at(3.0, 4.0));
    assert!(definition
        .pads
        .iter()
        .all(|pad| pad.drill.is_none() && !pad.back));
    assert_eq!(definition.silk.len(), 1);
    assert!(!definition.provenance.reviewed);
    assert!(definition.provenance.source.contains("board.json"));
    // Through-hole pins with their drill, a mounting hole without plating.
    let j1 = &board.footprint_defs[&part("J1").footprint];
    assert_eq!(j1.pads[0].drill, Some(762_000));
    assert_eq!(j1.pads[1].shape, tronic_pcb::PadShape::Round);
    let hole = &board.footprint_defs[&part("H1").footprint];
    assert_eq!(
        (hole.pads[0].drill, hole.pads[0].plated),
        (Some(762_000), false)
    );
    assert_eq!(board.footprint_defs.len(), 3);
}

#[test]
fn every_pad_lies_where_easyeda_has_it() {
    let import = import_board(BOARD, "board.json").unwrap();
    let board = &import.board;
    let expected = source_pads(BOARD).unwrap();
    assert_eq!(expected.len(), 8);
    for pad in &expected {
        let part = board
            .footprints
            .iter()
            .find(|p| p.reference == pad.reference)
            .unwrap();
        assert_eq!(
            placed_pad(board, part, &pad.number),
            Some(pad.at),
            "{}.{}",
            pad.reference,
            pad.number
        );
        assert_eq!(part.pad_nets.get(&pad.number), Some(&pad.net));
    }
    // The bottom part is mirrored: its pad 1 lies right of its centre.
    let r3 = expected
        .iter()
        .find(|p| p.reference == "R3" && p.number == "1")
        .unwrap();
    assert_eq!(r3.at, at(33.0, 20.0));
}

#[test]
fn copper_outline_and_rules_are_taken_over() {
    let import = import_board(BOARD, "board.json").unwrap();
    let board = &import.board;
    assert_eq!(board.tracks.len(), 2);
    assert_eq!(board.tracks[1].layer, 1);
    assert_eq!(board.tracks[0].width, UNIT);
    assert_eq!(board.vias.len(), 1);
    assert_eq!(
        (board.vias[0].diameter, board.vias[0].drill),
        (609_600, 304_800)
    );
    // The copper area of GND and the copper without a net that touches pad 2 of R1.
    let nets: Vec<(&str, u8)> = board
        .zones
        .iter()
        .map(|z| (z.net.as_str(), z.layer))
        .collect();
    assert_eq!(nets, [("GND", 1), ("B", 0)]);
    // Three sides and a rounded corner, from the origin of the file.
    let xs: Vec<i64> = board.outline.iter().map(|p| p.x).collect();
    assert_eq!(xs.iter().min(), Some(&0));
    assert_eq!(xs.iter().max(), Some(&(40 * UNIT)));
    assert!(board.outline.len() > 6, "the corner is rounded");
    assert_eq!(board.rules.track_width, UNIT);
    assert_eq!(board.rules.via_drill, 304_800);
    // R1 pin 1 reaches R3 on the bottom through the via; R2 pin 1, J1 and
    // the GND pins are not routed in this small board and stay open.
    let mut open: Vec<String> = tronic_pcb::analyze(board)
        .airwires
        .into_iter()
        .map(|a| a.net)
        .collect();
    open.sort();
    assert_eq!(open, ["A", "A", "GND"]);
}

#[test]
fn what_is_left_out_is_counted() {
    let import = import_board(BOARD, "board.json").unwrap();
    let notes = &import.notes.0;
    assert_eq!(notes.get("boardCopperNetFound"), Some(&1));
    assert_eq!(notes.get("boardCopperWithoutNet"), Some(&1));
    assert_eq!(notes.get("boardDrawing"), Some(&1));
    assert_eq!(notes.get("boardMaskOpening"), Some(&1));
    assert_eq!(notes.get("boardSolidRegion"), Some(&2));
    assert_eq!(notes.get("boardOpenOutline"), None);
}

#[test]
fn other_documents_and_other_files_are_refused() {
    let schematic = include_str!("fixtures/schematic.json");
    assert_eq!(
        import_board(schematic, "s.json").unwrap_err(),
        EasyedaError::NotBoard("5".to_owned())
    );
    assert!(matches!(
        import_board("not json", "x"),
        Err(EasyedaError::NotEasyeda(_))
    ));
    assert!(matches!(
        import_board("{\"editorVersion\": \"2.1\"}", "x"),
        Err(EasyedaError::NotEasyeda(_))
    ));
}
