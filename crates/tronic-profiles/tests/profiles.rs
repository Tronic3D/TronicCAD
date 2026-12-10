//! Acceptance tests of N2 (docs/specs/next-version.md).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tronic_pcb::{Board, DesignRules, PcbCommand, PcbEditor};
use tronic_profiles::{builtin, parse, plan, status, Origin, Profile, ProfileError};
use tronic_schematic::Point;

const MM: i64 = 1_000_000;

fn profile(json: &str) -> Result<Profile, ProfileError> {
    parse(json.as_bytes())
}

const STRICT: &str = r#"{
  "format": 1, "id": "strict", "revision": 1, "name": "Strict", "manufacturer": "Test",
  "source": "https://example.org/limits", "retrieved": "2026-11-20",
  "rules": {
    "min_hole_spacing": { "mm": 1.0 },
    "edge_clearance": { "mm": 0.4 },
    "min_via_annular_ring": { "mm": 0.2, "quote": "via ring 0.2 mm" }
  }
}"#;

fn with(field: &str, value: &str) -> String {
    let mut json: serde_json::Value = serde_json::from_str(STRICT).unwrap_or_default();
    if let Some(object) = json.as_object_mut() {
        object.insert(
            field.to_owned(),
            serde_json::from_str(value).unwrap_or(serde_json::Value::Null),
        );
    }
    json.to_string()
}

fn without(field: &str) -> String {
    let mut json: serde_json::Value = serde_json::from_str(STRICT).unwrap_or_default();
    if let Some(object) = json.as_object_mut() {
        object.remove(field);
    }
    json.to_string()
}

#[test]
fn shipped_profiles_are_valid_and_name_their_source() {
    let profiles = builtin();
    assert_eq!(profiles.len(), 5);
    for profile in &profiles {
        assert!(profile.source.starts_with("https://"), "{}", profile.id);
        // Nobody has checked them against the source yet.
        assert!(!profile.reviewed, "{}", profile.id);
        for (key, value) in profile.rules.entries() {
            if let Some(value) = value {
                let quote = value.quote.as_deref().unwrap_or_default();
                assert!(!quote.is_empty(), "{} {key} has no quote", profile.id);
            }
        }
        // Each applies cleanly to a default board.
        let plan = plan(&Board::default(), profile, true);
        let mut editor = PcbEditor::new(Board::default());
        assert!(editor.apply(plan.command()).is_ok(), "{}", profile.id);
    }
}

#[test]
fn applying_changes_exactly_the_stated_rules_and_undo_restores() {
    let strict = profile(STRICT).unwrap();
    let board = Board::default();
    let plan = plan(&board, &strict, false);
    let mut editor = PcbEditor::new(board.clone());
    editor.apply(plan.command()).unwrap();
    let after = editor.board().clone();
    let expected = DesignRules {
        min_hole_spacing: MM,
        edge_clearance: 400_000,
        min_via_annular_ring: Some(200_000),
        // A default, raised so new vias meet the ring: 0.3 + 2 × 0.2 mm.
        via_diameter: 700_000,
        ..DesignRules::default()
    };
    assert_eq!(after.rules, expected);
    assert_eq!(after.copper_layers, board.copper_layers);
    assert_eq!(after.mechanics, board.mechanics);
    assert_eq!(
        after.profile.as_ref().map(|p| p.id.as_str()),
        Some("strict")
    );
    let changed: Vec<_> = plan
        .changes
        .iter()
        .filter(|c| c.origin != Origin::NotStated)
        .map(|c| (c.key, c.origin))
        .collect();
    assert_eq!(
        changed,
        [
            ("via_diameter", Origin::Adjusted),
            ("min_via_annular_ring", Origin::Profile),
            ("min_hole_spacing", Origin::Profile),
            ("edge_clearance", Origin::Profile),
        ]
    );
    // What the manufacturer does not state is listed, and stays.
    assert!(plan
        .changes
        .iter()
        .any(|c| c.key == "min_clearance" && c.origin == Origin::NotStated && c.old == c.new));
    editor.undo().unwrap();
    assert_eq!(editor.board(), &board);
}

#[test]
fn layers_and_thickness_come_with_the_profile() {
    let jlc4 = builtin()
        .into_iter()
        .find(|p| p.id == "jlcpcb-4l")
        .unwrap_or_else(|| panic!("missing"));
    let mut board = Board::default();
    board.mechanics.thickness = 800_000;
    let plan = plan(&board, &jlc4, true);
    let mut editor = PcbEditor::new(board);
    editor.apply(plan.command()).unwrap();
    let after = editor.board();
    assert_eq!(after.copper_layers, 4);
    assert_eq!(after.mechanics.thickness, 1_600_000);
    assert_eq!(after.rules.min_clearance, 90_000);
    assert_eq!(after.rules.via_drill_minimum(), 150_000);
    assert_eq!(after.rules.via_ring_minimum(), 50_000);
}

#[test]
fn a_profile_without_via_values_drops_those_of_an_earlier_one() {
    let all = builtin();
    let find = |id: &str| {
        all.iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    let mut editor = PcbEditor::new(Board::default());
    let first = plan(editor.board(), find("aisler-2l-35um-enig"), true);
    editor.apply(first.command()).unwrap();
    assert_eq!(editor.board().rules.min_via_annular_ring, Some(100_000));
    let second = plan(editor.board(), find("pcbway-standard"), true);
    editor.apply(second.command()).unwrap();
    assert_eq!(editor.board().rules.min_via_annular_ring, None);
    assert_eq!(editor.board().rules.via_ring_minimum(), 150_000);
}

#[test]
fn broken_profile_files_are_refused() {
    let cases: Vec<(String, &str)> = vec![
        (without("source"), "profile.invalidFile"),
        (with("source", r#""  ""#), "profile.missingSource"),
        (with("colour", r#""green""#), "profile.invalidFile"),
        (with("retrieved", r#""20.11.2026""#), "profile.invalidDate"),
        (with("format", "2"), "profile.unsupportedFormat"),
        (with("id", r#""Has Space""#), "profile.invalidId"),
        (with("layers", "3"), "profile.invalidLayers"),
        (
            with("rules", r#"{ "min_clearance": { "mm": -0.1 } }"#),
            "profile.invalidValue",
        ),
        (
            with(
                "rules",
                r#"{ "min_clearance": { "mm": 0.1, "note": "x" } }"#,
            ),
            "profile.invalidFile",
        ),
        (
            with(
                "rules",
                r#"{ "via_drill": { "mm": 0.6 }, "via_diameter": { "mm": 0.5 } }"#,
            ),
            "profile.holeLargerThanPad",
        ),
        (
            with(
                "rules",
                r#"{ "min_drill": { "mm": 7 }, "max_drill": { "mm": 6 } }"#,
            ),
            "profile.drillRange",
        ),
        (
            with(
                "rules",
                r#"{ "min_track_width": { "mm": 0.2 }, "track_width": { "mm": 0.15 } }"#,
            ),
            "profile.belowMinimum",
        ),
        (
            with("thicknesses", "[1.6]")
                .replace(r#""rules""#, r#""thickness": {"mm": 1.0}, "rules""#),
            "profile.invalidThickness",
        ),
        ("not json".to_owned(), "profile.invalidFile"),
    ];
    for (json, code) in cases {
        match profile(&json) {
            Err(error) => assert_eq!(error.code(), code, "{json}"),
            Ok(_) => panic!("accepted: {json}"),
        }
    }
}

fn board_with_vias() -> Board {
    let mut editor = PcbEditor::new(Board::default());
    let p = |x: i64, y: i64| Point { x, y };
    let commands = [
        PcbCommand::SetOutline {
            points: vec![p(0, 0), p(20 * MM, 0), p(20 * MM, 20 * MM), p(0, 20 * MM)],
        },
        // 0.6 mm apart from hole edge to hole edge.
        PcbCommand::AddVia {
            net: "A".to_owned(),
            at: p(5 * MM, 5 * MM),
        },
        PcbCommand::AddVia {
            net: "A".to_owned(),
            at: p(5 * MM + 900_000, 5 * MM),
        },
        // Its copper ends 0.35 mm from the edge.
        PcbCommand::AddVia {
            net: "B".to_owned(),
            at: p(650_000, 15 * MM),
        },
    ];
    for command in commands {
        editor.apply(command).unwrap();
    }
    editor.board().clone()
}

#[test]
fn a_stricter_profile_reports_exactly_the_expected_violations() {
    let board = board_with_vias();
    let codes = |board: &Board| {
        let mut codes: Vec<String> = tronic_drc_codes(board);
        codes.sort();
        codes
    };
    // The vias have no schematic behind them; that stays as it is.
    let before = codes(&board);
    assert!(before
        .iter()
        .all(|c| c == "unconnected" || c == "unknown_net"));
    let strict = profile(STRICT).unwrap();
    let mut editor = PcbEditor::new(board);
    editor
        .apply(plan(editor.board(), &strict, false).command())
        .unwrap();
    // Existing vias keep their 0.15 mm ring; the profile asks for 0.2 mm.
    let mut added = codes(editor.board());
    for code in &before {
        if let Some(index) = added.iter().position(|c| c == code) {
            added.remove(index);
        }
    }
    assert_eq!(
        added,
        [
            "annular_ring",
            "annular_ring",
            "annular_ring",
            "board_edge",
            "hole_spacing"
        ]
    );
}

fn tronic_drc_codes(board: &Board) -> Vec<String> {
    tronic_drc::check(board)
        .into_iter()
        .map(|violation| violation.code.to_string())
        .collect()
}

#[test]
fn status_reports_changes_by_hand_and_newer_revisions() {
    let strict = profile(STRICT).unwrap();
    let mut editor = PcbEditor::new(Board::default());
    editor
        .apply(plan(editor.board(), &strict, false).command())
        .unwrap();
    let available = vec![(strict.clone(), false)];
    let now = status(editor.board(), &available).unwrap_or_else(|| panic!("no status"));
    assert!(!now.changed && now.update.is_none() && !now.missing);

    let mut rules = editor.board().rules.clone();
    rules.min_clearance = 300_000;
    editor.apply(PcbCommand::SetRules { rules }).unwrap();
    let newer = Profile {
        revision: 2,
        ..strict
    };
    let later = status(editor.board(), &[(newer, false)]).unwrap_or_else(|| panic!("no status"));
    assert!(later.changed);
    assert_eq!(later.update, Some(2));
    // A shipped profile of the same id is a different one.
    let other = status(editor.board(), &[]).unwrap_or_else(|| panic!("no status"));
    assert!(other.missing);
    assert!(status(&Board::default(), &available).is_none());
}

#[test]
fn an_own_profile_from_the_board_reads_back_the_same() {
    let board = Board {
        copper_layers: 4,
        rules: DesignRules {
            min_via_drill: Some(200_000),
            ..DesignRules::default()
        },
        ..Board::default()
    };
    let own = tronic_profiles::from_board(
        &board,
        tronic_profiles::own_id("Meine Werkstatt", &|id| id == "own-meine-werkstatt"),
        1,
        tronic_profiles::OwnDetails {
            name: "Meine Werkstatt".to_owned(),
            manufacturer: "Eigen".to_owned(),
            source: "Eigene Festlegung".to_owned(),
            retrieved: "2026-11-20".to_owned(),
        },
    );
    assert_eq!(own.id, "own-meine-werkstatt-2");
    let read = parse(&tronic_profiles::to_json(&own)).unwrap();
    assert_eq!(read, own);
    let plan = plan(&board, &read, false);
    assert!(plan.changes.iter().all(|c| c.origin == Origin::NotStated));
    assert_eq!(plan.rules, board.rules);
}
