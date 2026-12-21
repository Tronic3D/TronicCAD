//! One case for each line of the check list, and the shipped NE555 example,
//! which is ready to order as it is.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;
use tronic_pcb::{Board, Via};
use tronic_readiness::{check, CheckId, Detail, Report, Status, Target};
use tronic_schematic::{Connectivity, Netlist, Point, Schematic};

const MM: i64 = 1_000_000;

struct Project {
    schematic: Schematic,
    board: Board,
}

impl Project {
    fn netlist(&self) -> Netlist {
        Netlist::build(&self.schematic, &Connectivity::analyze(&self.schematic))
    }

    fn report(&self) -> Report {
        check(&self.schematic, &self.board, &self.netlist())
    }
}

fn status(report: &Report, id: CheckId) -> Status {
    report
        .checks
        .iter()
        .find(|check| check.id == id)
        .unwrap()
        .status
}

fn findings(report: &Report, id: CheckId) -> &[tronic_readiness::Finding] {
    &report
        .checks
        .iter()
        .find(|check| check.id == id)
        .unwrap()
        .findings
}

/// The NE555 example as the setup ships it: placed, routed, with GND areas.
fn routed() -> Project {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/beispiele/ne555_wechselblinker.tronic");
    let session = tronic_project::session::ProjectSession::open(&file).unwrap();
    Project {
        schematic: session.schematic().clone(),
        board: session.board().clone(),
    }
}

/// The same with its tracks, vias and areas taken away.
fn placed() -> Project {
    let mut project = routed();
    let board = &mut project.board;
    Arc::make_mut(&mut board.tracks).clear();
    Arc::make_mut(&mut board.vias).clear();
    Arc::make_mut(&mut board.zones).clear();
    project
}

#[test]
fn the_shipped_ne555_example_is_ready_to_order() {
    let report = routed().report();
    for line in &report.checks {
        assert_eq!(
            line.status,
            Status::Ok,
            "{:?}: {:?}",
            line.id,
            line.findings
        );
    }
    assert_eq!(report.status(), Status::Ok);
    assert!(report.open().is_empty());
}

#[test]
fn the_lines_come_in_a_fixed_order() {
    let ids: Vec<CheckId> = routed().report().checks.iter().map(|c| c.id).collect();
    assert_eq!(
        ids,
        [
            CheckId::Erc,
            CheckId::Sync,
            CheckId::Footprints,
            CheckId::Outline,
            CheckId::Unrouted,
            CheckId::Drc,
            CheckId::Drills,
            CheckId::Silkscreen,
            CheckId::Values,
        ]
    );
}

#[test]
fn open_connections_are_an_error_with_a_place_on_the_board() {
    let report = placed().report();
    assert_eq!(status(&report, CheckId::Unrouted), Status::Error);
    let first = &findings(&report, CheckId::Unrouted)[0];
    assert!(matches!(first.detail, Detail::Drc(ref v) if v.code == "unconnected"));
    assert!(matches!(first.target, Some(Target::Board { .. })));
    // Nothing else is wrong with the unrouted board.
    assert_eq!(status(&report, CheckId::Drc), Status::Ok);
    assert_eq!(report.open(), [(CheckId::Unrouted, Status::Error)]);
}

#[test]
fn a_missing_outline_is_its_own_line() {
    let mut project = routed();
    project.board.outline.clear();
    let report = project.report();
    assert_eq!(status(&report, CheckId::Outline), Status::Error);
    assert!(findings(&report, CheckId::Outline)
        .iter()
        .all(|f| matches!(f.detail, Detail::Drc(ref v) if v.code == "outline_missing")));
}

#[test]
fn a_part_without_footprint_points_to_the_schematic() {
    let mut project = routed();
    // R3 loses its footprint in the schematic and is taken off the board.
    let sheet = Arc::make_mut(&mut project.schematic.sheets[0]);
    let r3 = sheet
        .components
        .iter_mut()
        .find(|c| c.reference == "R3")
        .unwrap();
    r3.footprint = Some(String::new());
    let r3_id = r3.id;
    Arc::make_mut(&mut project.board.footprints).retain(|f| f.reference != "R3");
    let report = project.report();
    let line = findings(&report, CheckId::Footprints);
    assert_eq!(
        status(&report, CheckId::Footprints),
        Status::Error,
        "{line:?}"
    );
    assert_eq!(line.len(), 1);
    match &line[0].target {
        Some(Target::Schematic { elements, .. }) => assert_eq!(elements, &[r3_id]),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_part_missing_on_the_board_is_a_deviation() {
    let mut project = routed();
    Arc::make_mut(&mut project.board.footprints).retain(|f| f.reference != "R3");
    let report = project.report();
    assert_eq!(status(&report, CheckId::Sync), Status::Error);
    assert_eq!(status(&report, CheckId::Footprints), Status::Ok);
    assert!(matches!(
        findings(&report, CheckId::Sync)[0].target,
        Some(Target::Schematic { .. })
    ));
}

#[test]
fn a_changed_value_is_a_deviation_and_points_to_the_board() {
    let mut project = routed();
    let r1 = Arc::make_mut(&mut project.board.footprints)
        .iter_mut()
        .find(|f| f.reference == "R1")
        .unwrap();
    r1.value = "2k2".to_owned();
    let id = r1.id;
    let report = project.report();
    assert_eq!(status(&report, CheckId::Sync), Status::Error);
    match &findings(&report, CheckId::Sync)[0].target {
        Some(Target::Board { elements, .. }) => assert_eq!(elements, &[id]),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_erc_warning_is_a_warning() {
    let mut project = routed();
    // Local labels on the supply net give it a second name, as the example
    // had it before the check list found it.
    let sheet = Arc::make_mut(&mut project.schematic.sheets[0]);
    for label in sheet.labels.iter_mut().filter(|l| l.name == "GND") {
        label.kind = tronic_schematic::LabelKind::Local;
    }
    let report = project.report();
    assert_eq!(status(&report, CheckId::Erc), Status::Warning);
    assert!(matches!(
        findings(&report, CheckId::Erc)[0].target,
        Some(Target::Schematic { .. })
    ));
}

#[test]
fn a_drill_below_the_rules_is_in_the_drill_line() {
    let mut project = routed();
    let min = project.board.rules.min_drill;
    let next = project.board.next_id;
    project.board.next_id += 1;
    Arc::make_mut(&mut project.board.vias).push(Via {
        id: next,
        net: "GND".to_owned(),
        at: Point::new(3 * MM, 37 * MM),
        drill: min / 2,
        diameter: project.board.rules.via_diameter,
    });
    let report = project.report();
    assert_eq!(
        status(&report, CheckId::Drills),
        Status::Error,
        "{report:?}"
    );
}

#[test]
fn silkscreen_over_a_pad_is_a_warning() {
    let mut project = routed();
    // Move C2 so that the middle of its first silkscreen line lies on pad 1
    // of R1.
    let c2_footprint = project
        .board
        .footprints
        .iter()
        .find(|f| f.reference == "C2")
        .unwrap()
        .footprint
        .clone();
    let [from, to] = project.board.footprint_defs[&c2_footprint].silk_strokes()[0];
    let middle = Point::new((from.x + to.x) / 2, (from.y + to.y) / 2);
    let pad = project
        .board
        .resolved_pads()
        .into_iter()
        .find(|p| p.reference == "R1" && p.number == "1")
        .unwrap();
    let c2 = Arc::make_mut(&mut project.board.footprints)
        .iter_mut()
        .find(|f| f.reference == "C2")
        .unwrap();
    c2.at = Point::new(pad.at.x - middle.x, pad.at.y - middle.y);
    c2.rotation = Default::default();
    c2.bottom = false;
    let report = project.report();
    assert_eq!(status(&report, CheckId::Silkscreen), Status::Warning);
    assert!(findings(&report, CheckId::Silkscreen).iter().any(|f| matches!(
        f.detail,
        Detail::SilkOnPad { ref reference, ref pad_of, .. } if reference == "C2" && pad_of == "R1"
    )));
}

#[test]
fn silkscreen_on_the_other_side_does_not_count() {
    let mut project = routed();
    let r1 = project
        .board
        .footprints
        .iter()
        .find(|f| f.reference == "R1")
        .unwrap()
        .at;
    let c2 = Arc::make_mut(&mut project.board.footprints)
        .iter_mut()
        .find(|f| f.reference == "C2")
        .unwrap();
    c2.at = Point::new(r1.x, r1.y + 600_000);
    c2.bottom = true;
    let report = project.report();
    assert!(!findings(&report, CheckId::Silkscreen)
        .iter()
        .any(|f| matches!(f.detail, Detail::SilkOnPad { ref pad_of, .. } if pad_of == "R1")));
}

#[test]
fn a_part_without_value_is_a_warning() {
    let mut project = routed();
    for footprint in Arc::make_mut(&mut project.board.footprints).iter_mut() {
        if footprint.reference == "C1" {
            footprint.value = " ".to_owned();
        }
    }
    let report = project.report();
    assert_eq!(status(&report, CheckId::Values), Status::Warning);
    assert!(matches!(
        findings(&report, CheckId::Values)[0].detail,
        Detail::MissingValue { ref reference } if reference == "C1"
    ));
}

#[test]
fn the_report_serializes_for_the_interface() {
    let json = serde_json::to_value(placed().report()).unwrap();
    let line = &json["checks"][4];
    assert_eq!(line["id"], "unrouted");
    assert_eq!(line["status"], "error");
    let finding = &line["findings"][0];
    assert_eq!(finding["source"], "drc");
    assert_eq!(finding["detail"]["code"], "unconnected");
    assert_eq!(finding["target"]["view"], "board");
}

#[test]
fn every_board_template_starts_without_design_rule_errors() {
    for id in tronic_library::TEMPLATES {
        let template = tronic_library::template(id).unwrap().unwrap();
        let project = Project {
            schematic: template.schematic,
            board: template.board,
        };
        let report = project.report();
        for line in [
            CheckId::Sync,
            CheckId::Footprints,
            CheckId::Outline,
            CheckId::Drc,
            CheckId::Drills,
            CheckId::Silkscreen,
        ] {
            assert_eq!(
                status(&report, line),
                Status::Ok,
                "{id} {line:?}: {:?}",
                findings(&report, line)
            );
        }
    }
}
