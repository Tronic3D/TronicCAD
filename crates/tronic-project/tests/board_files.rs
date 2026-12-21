//! The way from schematic to board, with the real library, through a file.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;
use tempfile::tempdir;
use tronic_library::{builtin, find_footprint};
use tronic_pcb::{compare_with_netlist, PcbCommand, PcbError, MM};
use tronic_project::format::sha256_hex;
use tronic_project::{PartEdit, PartEditError, ProjectSession, SaveMode};
use tronic_schematic::{EditCommand, Point};

const SHEET: u64 = 1;

fn place(session: &mut ProjectSession, symbol: &str, x: i64, y: i64) {
    session
        .apply(EditCommand::PlaceComponent {
            sheet: SHEET,
            symbol: symbol.to_owned(),
            at: Point::grid(x, y),
            rotation: Default::default(),
            mirror: false,
            footprint: None,
            slot: None,
        })
        .unwrap();
}

fn led_circuit(path: &std::path::Path) -> ProjectSession {
    let mut session = ProjectSession::create(path, "LED", "").unwrap();
    session.add_symbols(builtin());
    place(&mut session, "device:resistor", 0, 0);
    place(&mut session, "device:led", 0, 10);
    place(&mut session, "supply:5v", 0, -8);
    place(&mut session, "supply:gnd", 0, 18);
    for points in [
        [Point::grid(0, -8), Point::grid(0, -4)],
        [Point::grid(0, 4), Point::grid(0, 6)],
        [Point::grid(0, 14), Point::grid(0, 18)],
    ] {
        session
            .apply(EditCommand::AddWires {
                sheet: SHEET,
                points: points.to_vec(),
            })
            .unwrap();
    }
    session
}

#[test]
fn the_board_matches_the_netlist_of_the_schematic_without_deviation() {
    let dir = tempdir().unwrap();
    let mut session = led_circuit(&dir.path().join("a.tronic"));
    let report = session.sync_board(&find_footprint);
    assert_eq!(report.added, ["D1", "R1"]);
    assert!(report.no_footprint.is_empty());
    assert!(report.missing_pads.is_empty());
    assert_eq!(
        compare_with_netlist(session.board(), &session.netlist()),
        []
    );

    let pads = session.board().resolved_pads();
    let net = |reference: &str, number: &str| {
        pads.iter()
            .find(|pad| pad.reference == reference && pad.number == number)
            .and_then(|pad| pad.net.clone())
            .unwrap()
    };
    assert_eq!(net("R1", "1"), "+5V");
    assert_eq!(net("R1", "2"), net("D1", "1"));
    assert_eq!(net("D1", "2"), "GND");
}

#[test]
fn a_changed_schematic_shows_up_until_synced() {
    let dir = tempdir().unwrap();
    let mut session = led_circuit(&dir.path().join("a.tronic"));
    session.sync_board(&find_footprint);
    place(&mut session, "device:capacitor", 20, 0);
    assert!(!compare_with_netlist(session.board(), &session.netlist()).is_empty());
    let report = session.sync_board(&find_footprint);
    assert_eq!(report.added, ["C1"]);
    assert_eq!(
        compare_with_netlist(session.board(), &session.netlist()),
        []
    );
}

#[test]
fn a_footprint_chosen_in_the_schematic_reaches_the_board() {
    let dir = tempdir().unwrap();
    let mut session = led_circuit(&dir.path().join("a.tronic"));
    let id = session.schematic().sheets[0]
        .components
        .iter()
        .find(|c| c.reference == "R1")
        .unwrap()
        .id;
    session
        .apply(EditCommand::SetFootprint {
            sheet: SHEET,
            id,
            footprint: Some("chip:1206".to_owned()),
        })
        .unwrap();
    session.sync_board(&find_footprint);
    let r1 = session
        .board()
        .footprints
        .iter()
        .find(|f| f.reference == "R1")
        .unwrap();
    assert_eq!(r1.footprint, "chip:1206");
}

#[test]
fn the_board_survives_save_and_reopen_exactly() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("a.tronic");
    let mut session = led_circuit(&path);
    session.sync_board(&find_footprint);
    session
        .apply_pcb(PcbCommand::SetOutline {
            points: vec![
                Point::new(0, 0),
                Point::new(30 * MM, 0),
                Point::new(30 * MM, 20 * MM),
                Point::new(0, 20 * MM),
            ],
        })
        .unwrap();
    session
        .apply_pcb(PcbCommand::AddTracks {
            net: "GND".to_owned(),
            layer: 1,
            points: vec![Point::new(MM, MM), Point::new(5 * MM, MM)],
            width: 300_000,
        })
        .unwrap();
    session.save(SaveMode::IfUnchanged).unwrap();
    let reopened = ProjectSession::open(&path).unwrap();
    assert_eq!(reopened.board(), session.board());
    assert_eq!(reopened.schematic(), session.schematic());
}

#[test]
fn a_version_2_file_opens_with_an_empty_board() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("alt.tronic");
    let body = r#"{
  "id": "952f1c74-8ec6-4e37-8b62-462a9d4b0b7e",
  "name": "Format 2",
  "description": "",
  "created_at": "2026-11-04T10:00:00Z",
  "modified_at": "2026-11-04T10:00:00Z",
  "schematic": { "next_id": 2, "sheets": [{ "id": 1, "name": "1", "parent": null, "components": [], "wires": [], "buses": [], "labels": [], "no_connects": [], "junctions": [], "instances": [] }], "symbols": {} }
}"#;
    let file = format!(
        "{{\n  \"format\": \"tronicproject\",\n  \"format_version\": 2,\n  \"checksum\": {{ \"algorithm\": \"sha-256\", \"value\": \"{}\" }},\n  \"project\": {body}\n}}\n",
        sha256_hex(body.as_bytes())
    );
    fs::write(&path, file).unwrap();
    let session = ProjectSession::open(&path).unwrap();
    assert_eq!(session.project().name, "Format 2");
    assert!(session.board().footprints.is_empty());
    assert!(!session.is_dirty());
}

#[test]
fn a_board_edit_counts_as_an_unsaved_change_and_can_be_undone() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("a.tronic");
    let mut session = ProjectSession::create(&path, "A", "").unwrap();
    session
        .apply_pcb(PcbCommand::SetLayerCount { layers: 4 })
        .unwrap();
    assert!(session.is_dirty());
    assert!(session.needs_autosave());
    session.undo_pcb().unwrap();
    assert_eq!(session.board().copper_layers, 2);
}

#[test]
fn a_part_changes_its_footprint_and_keeps_its_place() {
    let dir = tempdir().unwrap();
    let mut session = led_circuit(&dir.path().join("swap.tronic"));
    session.sync_board(&find_footprint);
    let r1 = session
        .board()
        .footprints
        .iter()
        .find(|f| f.reference == "R1")
        .unwrap()
        .clone();
    assert_eq!(r1.footprint, "chip:0805");
    session
        .apply_pcb(PcbCommand::Move {
            ids: vec![r1.id],
            delta: Point::new(3 * MM, 2 * MM),
        })
        .unwrap();

    let report = session
        .swap_footprint("R1", "axial:p10.16", &find_footprint)
        .unwrap();
    assert_eq!(report.updated, ["R1"]);
    let swapped = session
        .board()
        .footprints
        .iter()
        .find(|f| f.reference == "R1")
        .unwrap()
        .clone();
    assert_eq!(swapped.footprint, "axial:p10.16");
    assert_eq!(
        swapped.at,
        Point::new(r1.at.x + 3 * MM, r1.at.y + 2 * MM),
        "kept its place"
    );
    assert_eq!(swapped.pad_nets, r1.pad_nets, "kept its nets");
    assert!(compare_with_netlist(session.board(), &session.netlist()).is_empty());
    // The choice is stored in the schematic, so a later sync keeps it.
    session.sync_board(&find_footprint);
    let again = session
        .board()
        .footprints
        .iter()
        .find(|f| f.reference == "R1")
        .unwrap()
        .clone();
    assert_eq!(again.footprint, "axial:p10.16");
    assert!(session
        .swap_footprint("R99", "chip:0402", &find_footprint)
        .is_err());
}

fn on_board(session: &ProjectSession, reference: &str) -> Option<tronic_pcb::FootprintInstance> {
    session
        .board()
        .footprints
        .iter()
        .find(|f| f.reference == reference)
        .cloned()
}

#[test]
fn a_part_renamed_on_the_board_keeps_its_place_and_its_nets() {
    let dir = tempdir().unwrap();
    let mut session = led_circuit(&dir.path().join("rename.tronic"));
    session.sync_board(&find_footprint);
    let r1 = on_board(&session, "R1").unwrap();
    session
        .apply_pcb(PcbCommand::Move {
            ids: vec![r1.id],
            delta: Point::new(5 * MM, 0),
        })
        .unwrap();

    session
        .edit_part(
            "R1",
            PartEdit::Component {
                reference: "R10".to_owned(),
                value: "4k7".to_owned(),
            },
            &find_footprint,
        )
        .unwrap();
    assert!(on_board(&session, "R1").is_none());
    let renamed = on_board(&session, "R10").unwrap();
    assert_eq!(renamed.id, r1.id, "the same part, not a new one");
    assert_eq!(renamed.at, Point::new(r1.at.x + 5 * MM, r1.at.y));
    assert_eq!(renamed.value, "4k7");
    assert_eq!(renamed.pad_nets, r1.pad_nets);
    // The schematic holds the change, so the next sync keeps it.
    assert!(session.component_by_reference("R10").is_some());
    assert!(compare_with_netlist(session.board(), &session.netlist()).is_empty());
}

#[test]
fn the_board_editor_changes_footprint_and_datasheet_in_the_schematic() {
    let dir = tempdir().unwrap();
    let mut session = led_circuit(&dir.path().join("edit.tronic"));
    session.sync_board(&find_footprint);
    let report = session
        .edit_part(
            "D1",
            PartEdit::Footprint {
                footprint: Some("chip:1206".to_owned()),
            },
            &find_footprint,
        )
        .unwrap();
    assert_eq!(report.updated, ["D1"]);
    assert_eq!(on_board(&session, "D1").unwrap().footprint, "chip:1206");
    session
        .edit_part(
            "D1",
            PartEdit::Datasheet {
                datasheet: Some("https://example.com/led.pdf".to_owned()),
            },
            &find_footprint,
        )
        .unwrap();
    let (sheet, id, _) = session.component_by_reference("D1").unwrap();
    let datasheet = session
        .schematic()
        .sheets
        .iter()
        .find(|s| s.id == sheet)
        .and_then(|s| s.components.iter().find(|c| c.id == id))
        .and_then(|c| c.datasheet.clone());
    assert_eq!(datasheet.as_deref(), Some("https://example.com/led.pdf"));
}

#[test]
fn a_reference_taken_on_the_board_is_refused_and_nothing_changes() {
    let dir = tempdir().unwrap();
    let mut session = led_circuit(&dir.path().join("taken.tronic"));
    session.sync_board(&find_footprint);
    let before = session.schematic().clone();
    let taken = session.edit_part(
        "R1",
        PartEdit::Component {
            reference: "D1".to_owned(),
            value: String::new(),
        },
        &find_footprint,
    );
    assert_eq!(
        taken,
        Err(PartEditError::Board(PcbError::ReferenceTaken(
            "D1".to_owned()
        )))
    );
    assert_eq!(session.schematic(), &before);
    assert!(session
        .edit_part(
            "R99",
            PartEdit::Datasheet { datasheet: None },
            &find_footprint
        )
        .is_err());
    // Invalid text is refused by the schematic as when typed there.
    assert!(session
        .edit_part(
            "R1",
            PartEdit::Component {
                reference: " ".to_owned(),
                value: String::new(),
            },
            &find_footprint
        )
        .is_err());
    assert!(on_board(&session, "R1").is_some());
}
