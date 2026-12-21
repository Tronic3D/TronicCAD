//! Behaviour of commands, the netlist sync, connectivity and zones.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeMap;
use std::sync::Arc;
use tronic_pcb::*;
use tronic_schematic::netlist::{NetlistComponent, NetlistNet, NetlistNode};
use tronic_schematic::{Netlist, Point, Provenance};

fn p(x: i64, y: i64) -> Point {
    Point::new(x * MM, y * MM)
}

/// Two surface pads, numbered 1 and 2, 2 mm apart.
fn two_pad() -> FootprintDef {
    let pad = |number: &str, x: i64| PadDef {
        slot: None,
        number: number.to_owned(),
        at: p(x, 0),
        size: p(1, 1),
        shape: PadShape::Rect,
        drill: None,
        plated: true,
        back: false,
        paste: true,
        form: Default::default(),
        extra: Vec::new(),
    };
    FootprintDef {
        openings: Vec::new(),
        id: "t:chip".to_owned(),
        name: "Chip".to_owned(),
        pads: vec![pad("1", -1), pad("2", 1)],
        silk: Vec::new(),
        courtyard: [p(-2, -1), p(2, 1)],
        provenance: Provenance {
            source: "test".to_owned(),
            author: "test".to_owned(),
            license: "test".to_owned(),
            reviewed: false,
            changes: Vec::new(),
        },
        body: Vec::new(),
        model: None,
        graphics: Vec::new(),
    }
}

fn library(id: &str) -> Option<FootprintDef> {
    (id == "t:chip").then(two_pad)
}

fn netlist(entries: &[(&str, &str, Option<&str>)], nets: &[(&str, &[(&str, &str)])]) -> Netlist {
    Netlist {
        components: entries
            .iter()
            .zip(1..)
            .map(|((reference, value, footprint), id)| NetlistComponent {
                id,
                reference: (*reference).to_owned(),
                value: (*value).to_owned(),
                symbol: "s".to_owned(),
                sheet: "1".to_owned(),
                footprint: footprint.map(str::to_owned),
            })
            .collect(),
        nets: nets
            .iter()
            .map(|(name, nodes)| NetlistNet {
                name: (*name).to_owned(),
                nodes: nodes
                    .iter()
                    .map(|(reference, pin)| NetlistNode {
                        reference: (*reference).to_owned(),
                        pin: (*pin).to_owned(),
                        pin_name: String::new(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

fn basic_netlist() -> Netlist {
    netlist(
        &[("R1", "1k", Some("t:chip")), ("R2", "2k", Some("t:chip"))],
        &[
            ("A", &[("R1", "1")]),
            ("B", &[("R1", "2"), ("R2", "1")]),
            ("C", &[("R2", "2")]),
        ],
    )
}

fn editor() -> PcbEditor {
    let mut editor = PcbEditor::default();
    editor.sync(&basic_netlist(), &library);
    editor
}

fn place(e: &mut PcbEditor, reference: &str, at: Point) {
    let instance = e
        .board()
        .footprints
        .iter()
        .find(|f| f.reference == reference)
        .unwrap();
    let (id, delta) = (
        instance.id,
        Point::new(at.x - instance.at.x, at.y - instance.at.y),
    );
    e.apply(PcbCommand::Move {
        ids: vec![id],
        delta,
    })
    .unwrap();
}

fn track(e: &mut PcbEditor, net: &str, layer: u8, points: &[Point]) -> Vec<u64> {
    e.apply(PcbCommand::AddTracks {
        net: net.to_owned(),
        layer,
        points: points.to_vec(),
        width: 250_000,
    })
    .unwrap()
    .0
    .created
}

fn square() -> Vec<Point> {
    vec![p(-20, -20), p(40, -20), p(40, 20), p(-20, 20)]
}

/// A mounting hole: one pad without number.
fn hole() -> FootprintDef {
    let mut definition = two_pad();
    definition.id = "t:hole".to_owned();
    definition.pads = vec![PadDef {
        slot: None,
        number: String::new(),
        at: p(0, 0),
        size: p(3, 3),
        shape: PadShape::Round,
        drill: Some(3 * MM),
        plated: false,
        back: false,
        paste: false,
        form: Default::default(),
        extra: Vec::new(),
    }];
    definition
}

/// The board of `editor()` with a mounting hole H1 that is in no schematic.
fn with_hole() -> PcbEditor {
    let mut board = editor().board().clone();
    board
        .footprint_defs
        .insert("t:hole".to_owned(), Arc::new(hole()));
    let id = board.next_id;
    board.next_id += 1;
    Arc::make_mut(&mut board.footprints).push(FootprintInstance {
        source: None,
        reference_at: None,
        id,
        reference: "H1".to_owned(),
        value: String::new(),
        footprint: "t:hole".to_owned(),
        at: p(10, 10),
        rotation: tronic_schematic::Rotation::R0,
        bottom: false,
        pad_nets: BTreeMap::new(),
        locked: false,
    });
    PcbEditor::new(board)
}

fn id_of(e: &PcbEditor, reference: &str) -> u64 {
    e.board()
        .footprints
        .iter()
        .find(|f| f.reference == reference)
        .unwrap()
        .id
}

mod locking_and_holes {
    use super::*;

    #[test]
    fn a_locked_part_cannot_be_moved_turned_or_flipped() {
        let mut e = editor();
        let r1 = id_of(&e, "R1");
        let before = e.board().clone();
        e.apply(PcbCommand::SetLocked {
            ids: vec![r1],
            locked: true,
        })
        .unwrap();
        assert!(
            e.board()
                .footprints
                .iter()
                .find(|f| f.id == r1)
                .unwrap()
                .locked
        );
        for command in [
            PcbCommand::Move {
                ids: vec![r1],
                delta: p(1, 0),
            },
            PcbCommand::Rotate { ids: vec![r1] },
            PcbCommand::Flip { ids: vec![r1] },
        ] {
            assert!(matches!(e.apply(command), Err(PcbError::Locked(ref r)) if r == "R1"));
        }
        // Unlocked it moves again, and undo brings back the lock.
        e.apply(PcbCommand::SetLocked {
            ids: vec![r1],
            locked: false,
        })
        .unwrap();
        place(&mut e, "R1", p(5, 5));
        e.undo().unwrap();
        e.undo().unwrap();
        assert!(
            e.board()
                .footprints
                .iter()
                .find(|f| f.id == r1)
                .unwrap()
                .locked
        );
        e.undo().unwrap();
        assert_eq!(e.board(), &before);
    }

    #[test]
    fn locking_something_that_is_no_part_is_refused() {
        let mut e = editor();
        assert!(matches!(
            e.apply(PcbCommand::SetLocked {
                ids: vec![9999],
                locked: true
            }),
            Err(PcbError::UnknownFootprint)
        ));
    }

    #[test]
    fn the_lock_is_saved_only_when_set() {
        let mut e = editor();
        let r1 = id_of(&e, "R1");
        let json = serde_json::to_string(&e.board().footprints[0]).unwrap();
        assert!(!json.contains("locked"), "{json}");
        e.apply(PcbCommand::SetLocked {
            ids: vec![r1],
            locked: true,
        })
        .unwrap();
        let locked = e.board().footprints.iter().find(|f| f.id == r1).unwrap();
        let json = serde_json::to_string(locked).unwrap();
        assert!(json.contains("\"locked\":true"), "{json}");
        let back: FootprintInstance = serde_json::from_str(&json).unwrap();
        assert!(back.locked);
    }

    #[test]
    fn a_mounting_hole_belongs_to_the_board_alone() {
        let mut e = with_hole();
        assert!(e.board().footprint_defs["t:hole"].is_mechanical());
        assert!(!two_pad().is_mechanical());
        assert!(compare_with_netlist(e.board(), &basic_netlist()).is_empty());
        let (report, _) = e.sync(&basic_netlist(), &library);
        assert!(report.removed.is_empty(), "{report:?}");
        assert!(e.board().footprints.iter().any(|f| f.reference == "H1"));
    }

    #[test]
    fn a_hole_can_be_deleted_but_a_part_or_a_locked_hole_cannot() {
        let mut e = with_hole();
        let (h1, r1) = (id_of(&e, "H1"), id_of(&e, "R1"));
        e.apply(PcbCommand::SetLocked {
            ids: vec![h1],
            locked: true,
        })
        .unwrap();
        assert!(matches!(
            e.apply(PcbCommand::Delete { ids: vec![h1] }),
            Err(PcbError::Locked(_))
        ));
        e.apply(PcbCommand::SetLocked {
            ids: vec![h1],
            locked: false,
        })
        .unwrap();
        e.apply(PcbCommand::Delete { ids: vec![h1, r1] }).unwrap();
        let left: Vec<&str> = e
            .board()
            .footprints
            .iter()
            .map(|f| f.reference.as_str())
            .collect();
        assert_eq!(left, ["R1", "R2"]);
    }
}

mod sync {
    use super::*;

    #[test]
    fn an_old_grey_model_gets_its_colours_from_the_library() {
        let netlist = netlist(&[("R1", "1k", Some("t:chip"))], &[]);
        let model = |colors: Vec<ModelColor>| {
            Some(Arc::new(ImportedModel {
                name: "chip.step".into(),
                positions: vec![0.0; 18],
                scale: 1.0,
                z_offset: 0.0,
                colors,
            }))
        };
        let mut board = Board::default();
        let mut old = two_pad();
        old.model = model(Vec::new());
        board.footprint_defs.insert("t:chip".into(), Arc::new(old));
        let colored = vec![
            ModelColor {
                first: 0,
                color: [38, 37, 37],
            },
            ModelColor {
                first: 1,
                color: [210, 209, 199],
            },
        ];
        let library = |id: &str| {
            library(id).map(|mut found| {
                found.model = model(colored.clone());
                found
            })
        };
        let report = sync_board(&mut board, &netlist, &library);
        assert_eq!(report.refreshed, vec!["t:chip".to_owned()]);
        let now = board.footprint_defs["t:chip"].model.clone().unwrap();
        assert_eq!(now.colors, colored);
        assert!(sync_board(&mut board, &netlist, &library)
            .refreshed
            .is_empty());

        // Another model in the library: the one on the board stays.
        let mut other = Board::default();
        let mut old = two_pad();
        old.model = model(Vec::new());
        other.footprint_defs.insert("t:chip".into(), Arc::new(old));
        let renamed = |id: &str| {
            library(id).map(|mut found| {
                if let Some(model) = &mut found.model {
                    Arc::make_mut(model).name = "andere.step".into();
                }
                found
            })
        };
        assert!(sync_board(&mut other, &netlist, &renamed)
            .refreshed
            .is_empty());
    }

    #[test]
    fn an_old_copy_without_body_gets_it_from_the_library_if_the_pads_match() {
        let netlist = netlist(&[("R1", "1k", Some("t:chip"))], &[]);
        let mut board = Board::default();
        // An older project: the copy on the board has no 3D body.
        board
            .footprint_defs
            .insert("t:chip".into(), Arc::new(two_pad()));
        let with_body = |id: &str| {
            library(id).map(|mut found| {
                found.body = vec![BodyPart {
                    kind: BodyKind::Box,
                    center: p(0, 0),
                    size: p(2, 1),
                    z: 0,
                    height: 500_000,
                    color: [40, 40, 40],
                    shape: None,
                }];
                found
            })
        };
        let report = sync_board(&mut board, &netlist, &with_body);
        assert_eq!(report.refreshed, vec!["t:chip".to_owned()]);
        assert_eq!(board.footprint_defs["t:chip"].body.len(), 1);
        // Once refreshed, nothing more to do.
        assert!(sync_board(&mut board, &netlist, &with_body)
            .refreshed
            .is_empty());

        // Other pads in the library: the copy on the board stays as it is.
        let mut other = Board::default();
        other
            .footprint_defs
            .insert("t:chip".into(), Arc::new(two_pad()));
        let moved = |id: &str| {
            with_body(id).map(|mut found| {
                found.pads[1].at = p(2, 0);
                found
            })
        };
        assert!(sync_board(&mut other, &netlist, &moved)
            .refreshed
            .is_empty());
        assert!(other.footprint_defs["t:chip"].body.is_empty());
    }

    #[test]
    fn adds_parts_with_nets_on_their_pads() {
        let e = editor();
        let board = e.board();
        assert_eq!(board.footprints.len(), 2);
        let r1 = &board.footprints[0];
        assert_eq!(r1.reference, "R1");
        assert_eq!(r1.pad_nets["1"], "A");
        assert_eq!(r1.pad_nets["2"], "B");
        assert!(compare_with_netlist(board, &basic_netlist()).is_empty());
    }

    #[test]
    fn new_parts_do_not_overlap_and_land_outside_the_board() {
        let mut e = editor();
        let board = e.board();
        let (a, b) = (&board.footprints[0], &board.footprints[1]);
        let (a_min, a_max) = board.courtyard(a).unwrap();
        let (b_min, _) = board.courtyard(b).unwrap();
        assert!(a_max.y < b_min.y || a_max.x < b_min.x, "{a_min:?}");

        e.apply(PcbCommand::SetOutline { points: square() })
            .unwrap();
        e.sync(
            &netlist(
                &[
                    ("R1", "1k", Some("t:chip")),
                    ("R2", "2k", Some("t:chip")),
                    ("R3", "3k", Some("t:chip")),
                ],
                &[],
            ),
            &library,
        );
        let r3 = e
            .board()
            .footprints
            .iter()
            .find(|f| f.reference == "R3")
            .unwrap();
        assert!(r3.at.x > 40 * MM);
    }

    #[test]
    fn is_idempotent_and_keeps_placement() {
        let mut e = editor();
        place(&mut e, "R1", p(5, 5));
        let before = e.board().clone();
        let (report, changed) = e.sync(&basic_netlist(), &library);
        assert_eq!(report, SyncReport::default());
        assert!(!changed);
        assert_eq!(e.board(), &before);
    }

    #[test]
    fn updates_values_and_nets_without_moving() {
        let mut e = editor();
        place(&mut e, "R1", p(5, 5));
        let changed = netlist(
            &[("R1", "47k", Some("t:chip")), ("R2", "2k", Some("t:chip"))],
            &[
                ("NEU", &[("R1", "1"), ("R2", "2")]),
                ("B", &[("R1", "2"), ("R2", "1")]),
            ],
        );
        let (report, _) = e.sync(&changed, &library);
        assert!(report.updated.contains(&"R1".to_owned()));
        let r1 = &e.board().footprints[0];
        assert_eq!(r1.at, p(5, 5));
        assert_eq!(r1.value, "47k");
        assert_eq!(r1.pad_nets["1"], "NEU");
        assert!(compare_with_netlist(e.board(), &changed).is_empty());
    }

    #[test]
    fn removes_dropped_parts_and_keeps_their_tracks() {
        let mut e = editor();
        track(&mut e, "C", 0, &[p(0, 0), p(5, 0)]);
        let reduced = netlist(&[("R1", "1k", Some("t:chip"))], &[("A", &[("R1", "1")])]);
        let (report, _) = e.sync(&reduced, &library);
        assert_eq!(report.removed, ["R2"]);
        assert_eq!(e.board().footprints.len(), 1);
        assert_eq!(e.board().tracks.len(), 1);
        assert!(compare_with_netlist(e.board(), &reduced).is_empty());
    }

    #[test]
    fn reports_what_it_cannot_do() {
        let mut e = PcbEditor::default();
        let list = netlist(
            &[
                ("U1", "x", None),
                ("U2", "y", Some("unbekannt")),
                ("R1", "1k", Some("t:chip")),
            ],
            &[("A", &[("R1", "1"), ("R1", "9")])],
        );
        let (report, _) = e.sync(&list, &library);
        assert_eq!(report.no_footprint, ["U1"]);
        assert_eq!(
            report.unknown_footprint,
            [("U2".to_owned(), "unbekannt".to_owned())]
        );
        assert_eq!(report.missing_pads, [("R1".to_owned(), "9".to_owned())]);
        let deviations = compare_with_netlist(e.board(), &list);
        // It says why: no footprint chosen, or one the library does not have.
        assert!(deviations.contains(&Deviation::MissingFootprint {
            reference: "U1".to_owned(),
            footprint: None,
        }));
        assert!(deviations.contains(&Deviation::MissingFootprint {
            reference: "U2".to_owned(),
            footprint: Some("unbekannt".to_owned()),
        }));
        assert!(deviations
            .iter()
            .any(|d| matches!(d, Deviation::PinNetDiffers { pin, .. } if pin == "9")));
    }

    #[test]
    fn compare_finds_changes_made_behind_its_back() {
        let e = editor();
        let other = netlist(
            &[("R1", "9k", Some("t:chip")), ("R9", "1k", Some("t:chip"))],
            &[("A", &[("R1", "2")])],
        );
        let deviations = compare_with_netlist(e.board(), &other);
        assert!(deviations.contains(&Deviation::ValueDiffers {
            reference: "R1".to_owned()
        }));
        assert!(deviations.contains(&Deviation::MissingFootprint {
            reference: "R9".to_owned(),
            footprint: Some("t:chip".to_owned()),
        }));
        assert!(deviations.contains(&Deviation::ExtraFootprint {
            reference: "R2".to_owned()
        }));
    }

    #[test]
    fn sync_is_one_undo_step() {
        let mut e = PcbEditor::default();
        e.sync(&basic_netlist(), &library);
        assert!(e.can_undo());
        e.undo().unwrap();
        assert!(e.board().footprints.is_empty());
    }
}

mod commands {
    use super::*;

    #[test]
    fn pads_follow_rotation_and_side() {
        let mut e = editor();
        place(&mut e, "R1", p(10, 10));
        let id = e.board().footprints[0].id;
        let pad = |e: &PcbEditor| e.board().resolved_pads()[0].clone();
        assert_eq!(pad(&e).at, p(9, 10));
        assert_eq!(pad(&e).layer, Some(0));

        e.apply(PcbCommand::Rotate { ids: vec![id] }).unwrap();
        assert_eq!(pad(&e).at, p(10, 9));

        e.apply(PcbCommand::Rotate { ids: vec![id] }).unwrap();
        e.apply(PcbCommand::Rotate { ids: vec![id] }).unwrap();
        e.apply(PcbCommand::Rotate { ids: vec![id] }).unwrap();
        e.apply(PcbCommand::Flip { ids: vec![id] }).unwrap();
        assert_eq!(pad(&e).at, p(11, 10), "mirrored on the bottom side");
        assert_eq!(pad(&e).layer, Some(1));
    }

    #[test]
    fn rotation_swaps_rectangular_pad_sizes() {
        let mut e = PcbEditor::default();
        let mut def = two_pad();
        def.pads[0].size = p(3, 1);
        let list = basic_netlist();
        e.sync(&list, &move |_| Some(def.clone()));
        let id = e.board().footprints[0].id;
        e.apply(PcbCommand::Rotate { ids: vec![id] }).unwrap();
        assert_eq!(e.board().resolved_pads()[0].size, p(1, 3));
    }

    #[test]
    fn bad_commands_change_nothing() {
        let mut e = editor();
        let before = e.board().clone();
        for command in [
            PcbCommand::AddTracks {
                net: String::new(),
                layer: 0,
                points: vec![p(0, 0), p(1, 0)],
                width: 1,
            },
            PcbCommand::AddTracks {
                net: "A".to_owned(),
                layer: 9,
                points: vec![p(0, 0), p(1, 0)],
                width: 1,
            },
            PcbCommand::AddTracks {
                net: "A".to_owned(),
                layer: 0,
                points: vec![p(0, 0), p(1, 0)],
                width: 0,
            },
            PcbCommand::SetOutline {
                points: vec![p(0, 0), p(1, 1)],
            },
            PcbCommand::SetOutline {
                points: vec![p(0, 0), p(10, 10), p(10, 0), p(0, 10)],
            },
            PcbCommand::AddZone {
                net: "A".to_owned(),
                layer: 0,
                outline: vec![p(0, 0)],
            },
            PcbCommand::SetLayerCount { layers: 3 },
        ] {
            assert!(e.apply(command).is_err());
            assert_eq!(e.board(), &before);
        }
    }

    #[test]
    fn undo_and_redo_restore_exact_states() {
        let mut e = editor();
        let start = e.board().clone();
        track(&mut e, "A", 0, &[p(0, 0), p(1, 0), p(1, 1)]);
        let after = e.board().clone();
        assert_eq!(after.tracks.len(), 2);
        e.undo().unwrap();
        assert_eq!(e.board(), &start);
        e.redo().unwrap();
        assert_eq!(e.board(), &after);
    }

    #[test]
    fn deleting_does_not_remove_parts() {
        let mut e = editor();
        let part = e.board().footprints[0].id;
        let ids = track(&mut e, "A", 0, &[p(0, 0), p(1, 0)]);
        e.apply(PcbCommand::Delete {
            ids: vec![part, ids[0]],
        })
        .unwrap();
        assert_eq!(e.board().footprints.len(), 2);
        assert!(e.board().tracks.is_empty());
    }

    #[test]
    fn all_required_layer_counts_work_and_keep_the_bottom() {
        let mut e = editor();
        track(&mut e, "A", 1, &[p(0, 0), p(1, 0)]);
        for layers in [4u8, 6, 8] {
            e.apply(PcbCommand::SetLayerCount { layers }).unwrap();
            assert_eq!(e.board().tracks[0].layer, layers - 1, "bottom stays bottom");
            track(&mut e, "A", layers - 2, &[p(2, 2), p(3, 3)]);
            let last = *e
                .board()
                .tracks
                .last()
                .unwrap()
                .id
                .to_string()
                .as_bytes()
                .first()
                .unwrap();
            let _ = last;
            e.undo().unwrap();
        }
        e.apply(PcbCommand::SetLayerCount { layers: 2 }).unwrap();
        assert_eq!(e.board().tracks[0].layer, 1);
        assert_eq!(
            e.apply(PcbCommand::SetLayerCount { layers: 1 })
                .unwrap_err(),
            PcbError::LayerInUse(1)
        );
    }

    #[test]
    fn inner_layers_cannot_be_dropped_while_in_use() {
        let mut e = editor();
        e.apply(PcbCommand::SetLayerCount { layers: 4 }).unwrap();
        track(&mut e, "A", 2, &[p(0, 0), p(1, 0)]);
        assert_eq!(
            e.apply(PcbCommand::SetLayerCount { layers: 2 })
                .unwrap_err(),
            PcbError::LayerInUse(2)
        );
    }

    #[test]
    fn single_layer_boards_have_no_bottom_side() {
        let mut e = editor();
        e.apply(PcbCommand::SetLayerCount { layers: 1 }).unwrap();
        let id = e.board().footprints[0].id;
        assert_eq!(
            e.apply(PcbCommand::Flip { ids: vec![id] })
                .unwrap_err()
                .to_string(),
            PcbError::SingleLayerBoard.to_string()
        );
        assert_eq!(e.board().bottom_layer(), 0);
    }

    #[test]
    fn validation_rejects_broken_files() {
        let good = editor().board().clone();
        good.validate().unwrap();

        let mut layers = good.clone();
        layers.copper_layers = 3;
        assert!(layers.validate().is_err());

        let mut defs = good.clone();
        defs.footprint_defs = BTreeMap::new();
        assert!(defs.validate().is_err());

        let mut ids = good.clone();
        ids.next_id = 1;
        assert!(ids.validate().is_err());

        let mut width = good;
        Arc::make_mut(&mut width.tracks).push(Track {
            id: 0,
            net: "A".to_owned(),
            layer: 0,
            a: p(0, 0),
            b: p(1, 0),
            width: 0,
        });
        assert!(width.validate().is_err());
    }
}

mod connectivity {
    use super::*;

    fn routed() -> PcbEditor {
        let mut e = editor();
        place(&mut e, "R1", p(0, 0));
        place(&mut e, "R2", p(10, 0));
        e
    }

    #[test]
    fn missing_connections_appear_as_airwires() {
        let e = routed();
        let wires = analyze(e.board()).airwires;
        assert_eq!(wires.len(), 1);
        assert_eq!(wires[0].net, "B");
        assert_eq!(wires[0].a, p(1, 0));
        assert_eq!(wires[0].b, p(9, 0));
    }

    /// The base library stores surface pads with `plated: false`. Without a
    /// drill that flag means nothing: the pad is copper and gets airwires.
    #[test]
    fn surface_pads_marked_unplated_are_still_copper() {
        let bare = |id: &str| {
            (id == "t:chip").then(|| {
                let mut definition = two_pad();
                for pad in &mut definition.pads {
                    pad.plated = false;
                }
                definition
            })
        };
        let mut e = PcbEditor::default();
        e.sync(&basic_netlist(), &bare);
        place(&mut e, "R1", p(0, 0));
        place(&mut e, "R2", p(10, 0));
        assert!(e.board().resolved_pads().iter().all(|pad| pad.plated));
        let wires = analyze(e.board()).airwires;
        assert_eq!(wires.len(), 1);
        assert_eq!(wires[0].net, "B");
    }

    #[test]
    fn a_track_closes_the_connection() {
        let mut e = routed();
        track(&mut e, "B", 0, &[p(1, 0), p(9, 0)]);
        assert!(analyze(e.board()).airwires.is_empty());
        assert_eq!(analyze(e.board()).net_lengths["B"], 8 * MM);
    }

    #[test]
    fn a_track_of_another_net_does_not_connect() {
        let mut e = routed();
        track(&mut e, "X", 0, &[p(1, 0), p(9, 0)]);
        let wires: Vec<_> = analyze(e.board()).airwires;
        assert!(wires.iter().any(|w| w.net == "B"));
    }

    #[test]
    fn a_track_on_another_layer_needs_vias() {
        let mut e = routed();
        track(&mut e, "B", 1, &[p(1, 0), p(9, 0)]);
        assert!(!analyze(e.board()).airwires.is_empty());

        for at in [p(1, 0), p(9, 0)] {
            e.apply(PcbCommand::AddVia {
                net: "B".to_owned(),
                at,
            })
            .unwrap();
        }
        assert!(analyze(e.board()).airwires.is_empty());
    }

    #[test]
    fn a_zone_connects_what_lies_on_it() {
        let mut e = routed();
        e.apply(PcbCommand::SetOutline { points: square() })
            .unwrap();
        e.apply(PcbCommand::AddZone {
            net: "B".to_owned(),
            layer: 0,
            outline: square(),
        })
        .unwrap();
        let analysis = analyze(e.board());
        assert!(analysis.airwires.is_empty(), "{:?}", analysis.airwires);
        assert_eq!(analysis.fills[0].shapes.len(), 1);
    }

    /// Found with an EasyEDA board: a track that ends inside a small zone,
    /// with its middle outside, touches the zone's copper and is joined.
    #[test]
    fn a_track_ending_in_a_zone_is_joined_even_if_its_middle_is_outside() {
        let mut board = Board {
            outline: square(),
            ..Board::default()
        };
        let patch = vec![p(0, 0), p(2, 0), p(2, 2), p(0, 2)];
        board.zones = Arc::new(vec![Zone {
            id: 1,
            net: "N".to_owned(),
            layer: 0,
            outline: patch,
        }]);
        let track = |id, a: Point, b: Point| Track {
            id,
            net: "N".to_owned(),
            layer: 0,
            a,
            b,
            width: 200_000,
        };
        // Both start inside the patch and run far out to opposite sides.
        board.tracks = Arc::new(vec![
            track(2, p(1, 1), p(-15, 1)),
            track(3, Point::new(1_500_000, 1_500_000), p(15, 15)),
        ]);
        board.next_id = 4;
        let analysis = analyze(&board);
        assert!(analysis.airwires.is_empty(), "{:?}", analysis.airwires);
        // A track of the net that stays clear of the patch is still open.
        Arc::make_mut(&mut board.tracks).push(track(4, p(10, -10), p(15, -10)));
        assert_eq!(analyze(&board).airwires.len(), 1);
    }
}

mod zones {
    use super::*;
    use tronic_pcb::geom::in_polygons;

    fn contours(shape: &[Vec<Point>]) -> Vec<Vec<[f64; 2]>> {
        shape
            .iter()
            .map(|c| c.iter().map(|p| [p.x as f64, p.y as f64]).collect())
            .collect()
    }

    fn inside(fill: &ZoneFill, at: Point) -> bool {
        fill.shapes
            .iter()
            .any(|shape| in_polygons((at.x as f64, at.y as f64), &contours(shape)))
    }

    fn board() -> PcbEditor {
        let mut e = editor();
        place(&mut e, "R1", p(0, 0));
        place(&mut e, "R2", p(10, 0));
        e.apply(PcbCommand::SetOutline { points: square() })
            .unwrap();
        e.apply(PcbCommand::AddZone {
            net: "B".to_owned(),
            layer: 0,
            outline: square(),
        })
        .unwrap();
        e
    }

    #[test]
    fn keeps_clear_of_other_nets_with_the_clearance() {
        let e = board();
        let fill = &fill_zones(e.board())[0];
        // R1 pad 1 (net A) at (-1, 0), 1 mm wide: its centre stays free.
        assert!(!inside(fill, p(-1, 0)));
        // Just outside pad plus clearance is filled again.
        let clearance = e.board().rules.min_clearance;
        let free = Point::new(-MM - MM / 2 - clearance - 50_000, 0);
        assert!(inside(fill, free));
        let forbidden = Point::new(-MM - MM / 2 - clearance + 50_000, 0);
        assert!(!inside(fill, forbidden));
        // Own net is covered.
        assert!(inside(fill, p(1, 0)));
    }

    #[test]
    fn keeps_the_edge_clearance_and_stays_on_the_board() {
        let mut e = board();
        e.apply(PcbCommand::AddZone {
            net: "C".to_owned(),
            layer: 1,
            outline: vec![p(-50, -50), p(90, -50), p(90, 50), p(-50, 50)],
        })
        .unwrap();
        track(&mut e, "C", 1, &[p(0, 5), p(1, 5)]);
        let fill = &fill_zones(e.board())[1];
        assert!(!fill.shapes.is_empty());
        assert!(!inside(fill, p(-30, 0)), "outside the board");
        let edge = e.board().rules.edge_clearance;
        assert!(!inside(fill, Point::new(-20 * MM + edge - 10_000, 0)));
        assert!(inside(fill, Point::new(-20 * MM + edge + 100_000, 0)));
    }

    #[test]
    fn drops_islands_without_own_copper() {
        let mut e = board();
        // A wall of another net cuts the zone in two; only one side has B.
        track(&mut e, "X", 0, &[p(20, -30), p(20, 30)]);
        let fill = &fill_zones(e.board())[0];
        assert!(inside(fill, p(5, 10)));
        assert!(!inside(fill, p(30, 0)), "island removed");
    }

    #[test]
    fn deleting_tracks_fills_their_place_again_and_undo_takes_it_back() {
        // Reported 14.12.2026: after tracks are deleted the zone must flow back.
        let mut e = board();
        let wall = track(&mut e, "X", 0, &[p(20, -30), p(20, 30)]);
        let crossing = track(&mut e, "X", 0, &[p(0, 10), p(10, 10)]);
        assert!(
            !inside(&fill_zones(e.board())[0], p(5, 10)),
            "kept clear of the track"
        );
        assert!(
            !inside(&fill_zones(e.board())[0], p(30, 0)),
            "island cut off"
        );

        let mut ids = wall;
        ids.extend(crossing);
        e.apply(PcbCommand::Delete { ids }).unwrap();
        let view = tronic_pcb::view::board_view(e.board());
        let fill = &view.fills[0];
        assert!(inside(fill, p(5, 10)), "the track's place is filled");
        assert!(inside(fill, p(30, 0)), "the island is back");

        e.undo().unwrap();
        assert!(!inside(&fill_zones(e.board())[0], p(5, 10)));
    }

    #[test]
    fn a_zone_without_own_copper_stays_empty() {
        let mut e = PcbEditor::default();
        e.apply(PcbCommand::SetOutline { points: square() })
            .unwrap();
        e.apply(PcbCommand::AddZone {
            net: "GND".to_owned(),
            layer: 0,
            outline: square(),
        })
        .unwrap();
        assert!(fill_zones(e.board())[0].shapes.is_empty());
    }

    #[test]
    fn a_later_zone_keeps_clear_of_an_earlier_one() {
        let mut e = board();
        track(&mut e, "C", 0, &[p(30, 0), p(31, 0)]);
        e.apply(PcbCommand::AddZone {
            net: "C".to_owned(),
            layer: 0,
            outline: vec![p(25, -10), p(35, -10), p(35, 10), p(25, 10)],
        })
        .unwrap();
        let fills = fill_zones(e.board());
        // The first zone covers this area, so the second has nothing left.
        assert!(fills[1].shapes.is_empty());
    }

    #[test]
    fn needs_a_board_outline() {
        let mut e = editor();
        e.apply(PcbCommand::AddZone {
            net: "B".to_owned(),
            layer: 0,
            outline: square(),
        })
        .unwrap();
        assert!(fill_zones(e.board())[0].shapes.is_empty());
    }
}

fn draw(
    e: &mut PcbEditor,
    layer: DrawLayer,
    shape: DrawShape,
    filled: bool,
) -> Result<u64, PcbError> {
    e.apply(PcbCommand::AddDrawing {
        layer,
        shape,
        width: 150_000,
        filled,
        mask_open: false,
    })
    .map(|(applied, _)| applied.created[0])
}

#[test]
fn a_graphic_lies_filled_on_silkscreen_and_moves_as_a_whole() {
    let mut e = editor();
    let square = vec![vec![p(0, 0), p(2, 0), p(2, 2), p(0, 2)]];
    let graphic = |shapes: Vec<Vec<Vec<Point>>>| DrawShape::Graphic { shapes };
    // Not on copper-free layers other than silkscreen, not as an outline, not empty or degenerate.
    assert_eq!(
        draw(
            &mut e,
            DrawLayer::Mechanical,
            graphic(vec![square.clone()]),
            true
        ),
        Err(PcbError::InvalidGraphic)
    );
    assert_eq!(
        draw(
            &mut e,
            DrawLayer::SilkTop,
            graphic(vec![square.clone()]),
            false
        ),
        Err(PcbError::InvalidGraphic)
    );
    assert_eq!(
        draw(&mut e, DrawLayer::SilkTop, graphic(vec![]), true),
        Err(PcbError::InvalidGraphic)
    );
    assert_eq!(
        draw(
            &mut e,
            DrawLayer::SilkTop,
            graphic(vec![vec![vec![p(0, 0), p(1, 1)]]]),
            true
        ),
        Err(PcbError::InvalidGraphic)
    );
    let id = draw(&mut e, DrawLayer::SilkTop, graphic(vec![square]), true).unwrap();
    e.apply(PcbCommand::Move {
        ids: vec![id],
        delta: p(10, 0),
    })
    .unwrap();
    let moved = e.board().drawings.iter().find(|d| d.id == id).unwrap();
    let DrawShape::Graphic { shapes } = &moved.shape else {
        panic!("still a graphic")
    };
    assert!(shapes[0][0].contains(&p(10, 0)) && shapes[0][0].contains(&p(12, 2)));
    e.undo().unwrap();
    e.undo().unwrap();
    assert!(e.board().drawings.iter().all(|d| d.id != id));
}

#[test]
fn drawings_are_checked_before_they_are_stored() {
    let mut e = editor();
    let text = |text: &str| DrawShape::Text {
        at: p(0, 0),
        text: text.to_owned(),
        height: MM,
    };
    assert_eq!(
        draw(&mut e, DrawLayer::SilkTop, text("  "), false),
        Err(PcbError::InvalidText)
    );
    assert_eq!(
        draw(&mut e, DrawLayer::SilkTop, text("a\nb"), false),
        Err(PcbError::InvalidText)
    );
    assert_eq!(
        draw(&mut e, DrawLayer::SilkTop, text(&"x".repeat(201)), false),
        Err(PcbError::InvalidText)
    );
    // A mask opening, paste or keepout must be an area.
    let line = DrawShape::Line {
        points: vec![p(0, 0), p(5, 0)],
    };
    for layer in [
        DrawLayer::MaskTop,
        DrawLayer::PasteBottom,
        DrawLayer::Keepout,
    ] {
        assert_eq!(
            draw(&mut e, layer, line.clone(), false),
            Err(PcbError::NeedsArea)
        );
    }
    assert_eq!(
        draw(
            &mut e,
            DrawLayer::Documentation,
            DrawShape::Line {
                points: vec![p(1, 1)]
            },
            false
        ),
        Err(PcbError::InvalidSize)
    );
    assert_eq!(
        draw(
            &mut e,
            DrawLayer::Mechanical,
            DrawShape::Circle {
                center: p(0, 0),
                radius: 0
            },
            false
        ),
        Err(PcbError::InvalidSize)
    );
    // Nothing was stored by the refused commands.
    assert!(e.board().drawings.is_empty());
}

#[test]
fn a_bottom_layer_needs_a_bottom_side() {
    let mut e = editor();
    e.apply(PcbCommand::SetLayerCount { layers: 1 }).unwrap();
    let rect = DrawShape::Rect {
        a: p(0, 0),
        b: p(2, 2),
    };
    assert_eq!(
        draw(&mut e, DrawLayer::SilkBottom, rect.clone(), false),
        Err(PcbError::NoBottomSide)
    );
    assert!(draw(&mut e, DrawLayer::SilkTop, rect, false).is_ok());
}

#[test]
fn drawings_move_delete_and_undo_like_other_elements() {
    let mut e = editor();
    let id = draw(
        &mut e,
        DrawLayer::SilkTop,
        DrawShape::Rect {
            a: p(4, 3),
            b: p(1, 1),
        },
        false,
    )
    .unwrap();
    // The corners are stored ordered.
    assert_eq!(
        e.board().drawings[0].shape,
        DrawShape::Rect {
            a: p(1, 1),
            b: p(4, 3)
        }
    );
    e.apply(PcbCommand::Move {
        ids: vec![id],
        delta: p(1, 0),
    })
    .unwrap();
    assert_eq!(
        e.board().drawings[0].shape,
        DrawShape::Rect {
            a: p(2, 1),
            b: p(5, 3)
        }
    );
    e.apply(PcbCommand::Delete { ids: vec![id] }).unwrap();
    assert!(e.board().drawings.is_empty());
    e.undo().unwrap();
    assert_eq!(e.board().drawings.len(), 1);
}

#[test]
fn a_keepout_is_always_filled() {
    let mut e = editor();
    draw(
        &mut e,
        DrawLayer::Keepout,
        DrawShape::Rect {
            a: p(0, 0),
            b: p(2, 2),
        },
        false,
    )
    .unwrap();
    assert!(e.board().drawings[0].filled);
}

#[test]
fn drawings_are_optional_in_the_file_and_survive_a_round_trip() {
    let mut e = editor();
    let plain = serde_json::to_string(e.board()).unwrap();
    assert!(!plain.contains("drawings"), "an empty list is not written");
    let back: Board = serde_json::from_str(&plain).unwrap();
    assert!(back.drawings.is_empty());
    draw(
        &mut e,
        DrawLayer::Documentation,
        DrawShape::Text {
            at: p(3, 4),
            text: "Rev. A".to_owned(),
            height: MM,
        },
        false,
    )
    .unwrap();
    let text = serde_json::to_string(e.board()).unwrap();
    let back: Board = serde_json::from_str(&text).unwrap();
    assert_eq!(back.drawings, e.board().drawings);
    back.validate().unwrap();
    // A drawing with an id that is used twice is caught.
    let mut broken = back.clone();
    let mut twice = broken.drawings[0].clone();
    twice.id = broken
        .tracks
        .first()
        .map(|t| t.id)
        .unwrap_or(broken.footprints[0].id);
    Arc::make_mut(&mut broken.drawings).push(twice);
    assert!(broken.validate().is_err());
}

#[test]
fn a_zone_fills_around_a_keepout() {
    let mut e = editor();
    e.apply(PcbCommand::SetOutline { points: square() })
        .unwrap();
    e.apply(PcbCommand::AddZone {
        net: "A".to_owned(),
        layer: 0,
        outline: square(),
    })
    .unwrap();
    let before = copper_area(e.board());
    draw(
        &mut e,
        DrawLayer::Keepout,
        DrawShape::Rect {
            a: p(25, 0),
            b: p(35, 10),
        },
        false,
    )
    .unwrap();
    let after = copper_area(e.board());
    // 10 mm × 10 mm less copper.
    assert!(
        (before - after - 100.0 * (MM as f64).powi(2)).abs() < 1.0 * (MM as f64).powi(2),
        "{before} {after}"
    );
}

fn copper_area(board: &Board) -> f64 {
    fill_zones(board)
        .iter()
        .flat_map(|fill| fill.shapes.iter())
        .map(|shape| {
            let outer = area_of(&shape[0]).abs();
            outer
                - shape[1..]
                    .iter()
                    .map(|hole| area_of(hole).abs())
                    .sum::<f64>()
        })
        .sum()
}

fn area_of(contour: &[Point]) -> f64 {
    let n = contour.len();
    let doubled: f64 = (0..n)
        .map(|i| {
            let (a, b) = (contour[i], contour[(i + 1) % n]);
            a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64
        })
        .sum();
    doubled / 2.0
}

mod moved_reference {
    use super::*;

    fn reference_at(e: &PcbEditor, id: u64) -> Option<Point> {
        e.board()
            .footprints
            .iter()
            .find(|f| f.id == id)
            .unwrap()
            .reference_at
    }

    #[test]
    fn is_kept_through_a_move_and_a_sync_and_undone_as_one_step() {
        let mut e = editor();
        let r1 = id_of(&e, "R1");
        let json = serde_json::to_string(&e.board().footprints[0]).unwrap();
        assert!(
            !json.contains("reference_at"),
            "saved only when set: {json}"
        );
        e.apply(PcbCommand::MoveReference {
            id: r1,
            offset: Some(p(0, 4)),
        })
        .unwrap();
        assert_eq!(reference_at(&e, r1), Some(p(0, 4)));
        // The part takes its text along, and the schematic does not reset it.
        place(&mut e, "R1", p(10, 10));
        e.sync(&basic_netlist(), &library);
        assert_eq!(reference_at(&e, r1), Some(p(0, 4)));
        let saved =
            serde_json::to_string(e.board().footprints.iter().find(|f| f.id == r1).unwrap())
                .unwrap();
        let back: FootprintInstance = serde_json::from_str(&saved).unwrap();
        assert_eq!(back.reference_at, Some(p(0, 4)));
        // Back above the part on request.
        e.apply(PcbCommand::MoveReference {
            id: r1,
            offset: None,
        })
        .unwrap();
        assert_eq!(reference_at(&e, r1), None);
        e.undo().unwrap();
        assert_eq!(reference_at(&e, r1), Some(p(0, 4)));
    }

    #[test]
    fn goes_back_above_the_part_when_it_is_turned_or_flipped() {
        let mut e = editor();
        let r1 = id_of(&e, "R1");
        e.apply(PcbCommand::MoveReference {
            id: r1,
            offset: Some(p(3, 0)),
        })
        .unwrap();
        e.apply(PcbCommand::Rotate { ids: vec![r1] }).unwrap();
        assert_eq!(reference_at(&e, r1), None);
        e.apply(PcbCommand::MoveReference {
            id: r1,
            offset: Some(p(3, 0)),
        })
        .unwrap();
        e.apply(PcbCommand::Flip { ids: vec![r1] }).unwrap();
        assert_eq!(reference_at(&e, r1), None);
    }

    #[test]
    fn stays_near_its_part_and_needs_a_part() {
        let mut e = editor();
        let r1 = id_of(&e, "R1");
        assert_eq!(
            e.apply(PcbCommand::MoveReference {
                id: r1,
                offset: Some(p(51, 0))
            }),
            Err(PcbError::TextTooFar)
        );
        assert_eq!(
            e.apply(PcbCommand::MoveReference {
                id: 999_999,
                offset: None
            }),
            Err(PcbError::UnknownFootprint)
        );
    }
}

#[test]
fn copper_takes_text_and_graphics_with_an_optional_open_mask() {
    let mut e = editor();
    let square = DrawShape::Graphic {
        shapes: vec![vec![vec![p(0, 0), p(2, 0), p(2, 2), p(0, 2)]]],
    };
    let add = |e: &mut PcbEditor, layer, shape, mask_open| {
        e.apply(PcbCommand::AddDrawing {
            layer,
            shape,
            width: 150_000,
            filled: true,
            mask_open,
        })
        .map(|(applied, _)| applied.created[0])
    };
    // Lines and areas in copper would be tracks and zones.
    assert_eq!(
        add(
            &mut e,
            DrawLayer::CopperTop,
            DrawShape::Rect {
                a: p(0, 0),
                b: p(1, 1)
            },
            false
        ),
        Err(PcbError::NotOnCopper)
    );
    assert_eq!(
        add(
            &mut e,
            DrawLayer::CopperTop,
            DrawShape::Line {
                points: vec![p(0, 0), p(1, 1)]
            },
            false
        ),
        Err(PcbError::NotOnCopper)
    );
    let logo = add(&mut e, DrawLayer::CopperTop, square.clone(), true).unwrap();
    let text = add(
        &mut e,
        DrawLayer::CopperBottom,
        DrawShape::Text {
            at: p(5, 5),
            text: "V1".to_owned(),
            height: MM,
        },
        false,
    )
    .unwrap();
    // The mask opening belongs to copper only.
    let silk = add(&mut e, DrawLayer::SilkTop, square, true).unwrap();
    let mask_open = |id| {
        e.board()
            .drawings
            .iter()
            .find(|d| d.id == id)
            .unwrap()
            .mask_open
    };
    assert!(mask_open(logo));
    assert!(!mask_open(text));
    assert!(!mask_open(silk));
    // Copper text below keeps the board from losing its bottom side.
    assert!(matches!(
        e.apply(PcbCommand::SetLayerCount { layers: 1 }),
        Err(PcbError::LayerInUse(_))
    ));
    // Without a second copper layer there is no copper below.
    let mut one = editor();
    one.apply(PcbCommand::SetLayerCount { layers: 1 }).unwrap();
    assert_eq!(
        add(
            &mut one,
            DrawLayer::CopperBottom,
            DrawShape::Text {
                at: p(5, 5),
                text: "V1".to_owned(),
                height: MM
            },
            false
        ),
        Err(PcbError::NoBottomSide)
    );
}

#[test]
fn a_zone_keeps_clear_of_a_copper_graphic_and_its_holes() {
    let mut e = editor();
    e.apply(PcbCommand::SetOutline { points: square() })
        .unwrap();
    e.apply(PcbCommand::AddZone {
        net: "A".to_owned(),
        layer: 0,
        outline: square(),
    })
    .unwrap();
    let before = copper_area(e.board());
    // A 10 × 10 mm frame with a 4 × 4 mm hole.
    e.apply(PcbCommand::AddDrawing {
        layer: DrawLayer::CopperTop,
        shape: DrawShape::Graphic {
            shapes: vec![vec![
                vec![p(25, 0), p(35, 0), p(35, 10), p(25, 10)],
                vec![p(28, 3), p(32, 3), p(32, 7), p(28, 7)],
            ]],
        },
        width: 0,
        filled: true,
        mask_open: false,
    })
    .unwrap();
    let after = copper_area(e.board());
    // At least the whole 10 × 10 mm square, hole included, plus the clearance ring.
    let removed = (before - after) / (MM as f64).powi(2);
    assert!((100.0..110.0).contains(&removed), "{removed}");
    // The bottom layer is untouched by a graphic on top.
    let fill = &fill_zones(e.board())[0];
    assert_eq!(fill.layer, 0);
}

#[test]
fn a_placed_text_can_be_edited_in_one_undo_step() {
    let mut e = editor();
    let text = DrawShape::Text {
        at: p(3, 4),
        text: "Alt".to_owned(),
        height: MM,
    };
    let id = draw(&mut e, DrawLayer::SilkTop, text, false).unwrap();
    let before_width = e
        .board()
        .drawings
        .iter()
        .find(|d| d.id == id)
        .unwrap()
        .width;
    e.apply(PcbCommand::EditText {
        id,
        text: "Neu".to_owned(),
        height: 2 * MM,
        mask_open: true,
    })
    .unwrap();
    let edited = e.board().drawings.iter().find(|d| d.id == id).unwrap();
    assert_eq!(
        edited.shape,
        DrawShape::Text {
            at: p(3, 4),
            text: "Neu".to_owned(),
            height: 2 * MM,
        }
    );
    // The mask opens only over copper; the stroke follows the height.
    assert!(!edited.mask_open);
    assert_eq!(edited.width, 2 * before_width);
    // The same checks as when placing.
    let edit = |text: &str, height: i64| PcbCommand::EditText {
        id,
        text: text.to_owned(),
        height,
        mask_open: false,
    };
    assert_eq!(e.apply(edit(" ", MM)), Err(PcbError::InvalidText));
    assert_eq!(e.apply(edit("x", 0)), Err(PcbError::InvalidSize));
    e.undo().unwrap();
    let back = e.board().drawings.iter().find(|d| d.id == id).unwrap();
    assert!(matches!(&back.shape, DrawShape::Text { text, .. } if text == "Alt"));
}

#[test]
fn only_a_text_on_the_board_can_be_edited() {
    let mut e = editor();
    let line = DrawShape::Line {
        points: vec![p(0, 0), p(5, 0)],
    };
    let id = draw(&mut e, DrawLayer::SilkTop, line, false).unwrap();
    for id in [id, 9_999] {
        assert_eq!(
            e.apply(PcbCommand::EditText {
                id,
                text: "x".to_owned(),
                height: MM,
                mask_open: false,
            }),
            Err(PcbError::UnknownText)
        );
    }
}

/// Surface pads of the TronicCAD library are stored as not plated, a flag
/// that only means something for a hole. They are copper all the same: they
/// get airwires, the router connects them and they go into the Gerber data.
#[test]
fn surface_pads_stored_as_not_plated_are_copper() {
    let unplated = |id: &str| {
        (id == "t:chip").then(|| {
            let mut footprint = two_pad();
            for pad in &mut footprint.pads {
                pad.plated = false;
            }
            footprint
        })
    };
    let mut e = PcbEditor::default();
    e.sync(&basic_netlist(), &unplated);
    place(&mut e, "R1", p(0, 0));
    place(&mut e, "R2", p(10, 0));
    assert!(e.board().resolved_pads().iter().all(|pad| pad.plated));
    let view = board_view(e.board());
    assert_eq!(view.airwires.iter().filter(|w| w.net == "B").count(), 1);
}

/// A mounting hole: one pad, numbered 1.
fn one_pad_hole() -> FootprintDef {
    let mut footprint = two_pad();
    footprint.pads.truncate(1);
    footprint.pads[0].at = p(0, 0);
    footprint.pads[0].size = p(6, 6);
    footprint.pads[0].drill = Some(3 * MM);
    footprint
}

/// The library's mounting hole symbol calls its only pin MP, the footprints
/// call their only pad 1. There is nothing to mix up: the pad gets the net.
#[test]
fn the_only_pin_of_a_part_goes_to_the_only_pad_whatever_their_numbers() {
    let holes = |id: &str| (id == "t:hole").then(one_pad_hole);
    let list = netlist(&[("H1", "M3", Some("t:hole"))], &[("GND", &[("H1", "MP")])]);
    let mut board = Board::default();
    let report = sync_board(&mut board, &list, &holes);
    assert_eq!(report.missing_pads, []);
    assert_eq!(board.footprints[0].pad_nets["1"], "GND");
    assert!(compare_with_netlist(&board, &list).is_empty());
    assert!(sync_board(&mut board, &list, &holes).updated.is_empty());

    // With two pins or two pads it would be a guess: still reported.
    let two_pins = netlist(
        &[("H1", "M3", Some("t:hole"))],
        &[("GND", &[("H1", "MP")]), ("A", &[("H1", "X")])],
    );
    let report = sync_board(&mut Board::default(), &two_pins, &holes);
    assert_eq!(report.missing_pads.len(), 2);
    let two_pads = netlist(&[("R1", "1k", Some("t:chip"))], &[("A", &[("R1", "MP")])]);
    let report = sync_board(&mut Board::default(), &two_pads, &library);
    assert_eq!(report.missing_pads, [("R1".to_owned(), "MP".to_owned())]);
}

/// Earlier versions stored a body guessed from the name with footprints of
/// the library and of imports. Without a 3D model nothing stands in for it.
#[test]
fn a_body_guessed_by_earlier_versions_is_not_shown() {
    let guessed = vec![BodyPart {
        kind: BodyKind::Box,
        center: p(0, 0),
        size: p(2, 1),
        z: 0,
        height: MM,
        color: [96, 96, 104],
        shape: None,
    }];
    for (id, shown) in [
        ("lib:MountingHole_3.2mm_M3", 0),
        ("kicad:MountingHole:MountingHole_3.2mm_M3", 0),
        ("easyeda:HOLE", 0),
        ("own:mein-teil", 1),
    ] {
        let mut board = Board::default();
        let mut footprint = two_pad();
        footprint.id = id.to_owned();
        footprint.body = guessed.clone();
        let find = |wanted: &str| (wanted == id).then(|| footprint.clone());
        sync_board(&mut board, &netlist(&[("H1", "", Some(id))], &[]), &find);
        assert_eq!(board_view(&board).footprints[0].bodies.len(), shown, "{id}");
    }
}

#[test]
fn a_pad_with_a_form_is_placed_like_its_corners() {
    use tronic_pcb::geom::Shape;
    use tronic_schematic::Rotation;
    let form = PadForm {
        corner: 100_000,
        taper_x: 600_000,
        taper_y: 200_000,
        angle: 25_000,
    };
    let mut definition = two_pad();
    definition.pads.truncate(1);
    definition.pads[0].size = p(3, 2);
    definition.pads[0].form = form;
    let Shape::Hull { corners, r } = definition.pads[0].area() else {
        panic!("a hull");
    };
    for bottom in [false, true] {
        for rotation in [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270] {
            let mut board = Board::default();
            board
                .footprint_defs
                .insert("t:chip".to_owned(), Arc::new(definition.clone()));
            let at = p(20, 10);
            let instance = FootprintInstance {
                source: None,
                at,
                rotation,
                bottom,
                id: 1,
                reference: "R1".to_owned(),
                value: String::new(),
                footprint: "t:chip".to_owned(),
                pad_nets: BTreeMap::new(),
                locked: false,
                reference_at: None,
            };
            board.footprints = Arc::new(vec![instance]);
            let pads = board.resolved_pads();
            let Shape::Hull {
                corners: placed,
                r: placed_r,
            } = pads[0].area()
            else {
                panic!("a hull");
            };
            assert_eq!(r, placed_r);
            for corner in corners {
                // Placed in steps of a nanometre, so compare with some room.
                let local = Point::new(corner.0.round() as i64, corner.1.round() as i64);
                let there = place_on_board(local, at, rotation, bottom);
                assert!(
                    placed.iter().any(|q| (q.0 - there.x as f64).abs() < 3.0
                        && (q.1 - there.y as f64).abs() < 3.0),
                    "{rotation:?} {bottom}: {there:?} not in {placed:?}"
                );
            }
        }
    }
}

#[test]
fn a_form_is_stored_only_where_there_is_one() {
    let mut pad = two_pad().pads.remove(0);
    let plain = serde_json::to_value(&pad).unwrap();
    for key in ["corner", "taper_x", "taper_y", "angle", "form"] {
        assert!(plain.get(key).is_none(), "{key}");
    }
    assert_eq!(serde_json::from_value::<PadDef>(plain).unwrap(), pad);
    pad.form.corner = 250_000;
    pad.form.angle = -30_500;
    let stored = serde_json::to_value(&pad).unwrap();
    assert_eq!(
        (&stored["shape"], &stored["corner"]),
        (&"rect".into(), &250_000.into())
    );
    assert_eq!(serde_json::from_value::<PadDef>(stored).unwrap(), pad);
}

/// A board with one part "t:chip" of these pads at (20, 10), all on net A.
fn one_part(pads: Vec<PadDef>) -> Board {
    let mut definition = two_pad();
    let pad_nets = pads
        .iter()
        .map(|pad| (pad.number.clone(), "A".to_owned()))
        .collect();
    definition.pads = pads;
    let mut board = Board::default();
    board
        .footprint_defs
        .insert("t:chip".to_owned(), Arc::new(definition));
    board.footprints = Arc::new(vec![FootprintInstance {
        source: None,
        id: 1,
        reference: "U1".to_owned(),
        value: String::new(),
        footprint: "t:chip".to_owned(),
        at: p(20, 10),
        rotation: tronic_schematic::Rotation::R90,
        bottom: false,
        pad_nets,
        locked: false,
        reference_at: None,
    }]);
    board
}

#[test]
fn pads_of_one_number_are_one_pin_but_need_copper_between_them() {
    let mut pads = two_pad().pads;
    pads[1].number = "1".to_owned();
    assert_eq!(analyze(&one_part(pads.clone())).airwires.len(), 1);
    // Further copper of the first pad reaches the second one.
    pads[0].extra = vec![vec![
        Point::new(0, -100_000),
        Point::new(2 * MM, -100_000),
        Point::new(2 * MM, 100_000),
        Point::new(0, 100_000),
    ]];
    assert_eq!(analyze(&one_part(pads.clone())).airwires.len(), 0);

    let board = one_part(pads);
    let resolved = board.resolved_pads();
    // Turned by a quarter with the part: to the right becomes down.
    assert_eq!(resolved[0].extra[0][1], Point::new(100_000, 2 * MM));
    let (_, top, _, bottom) = resolved[0].bounds();
    assert!(bottom - top > 2.4 * MM as f64);
}

#[test]
fn a_thermal_pad_with_holes_stays_a_surface_part() {
    let mut definition = two_pad();
    let mut hole = definition.pads[0].clone();
    hole.drill = Some(200_000);
    hole.size = Point::new(400_000, 400_000);
    definition.pads.push(hole.clone());
    assert!(!definition.is_through_hole());
    assert_eq!(definition.main_pads().len(), 2);
    assert!(definition.main_pads()[0].drill.is_none());
    hole.number = "3".to_owned();
    definition.pads.push(hole);
    assert!(definition.is_through_hole());
}

#[test]
fn an_unusable_extra_area_is_named() {
    let mut pad = two_pad().pads.remove(0);
    assert_eq!(pad.problem(), None);
    pad.extra = vec![vec![p(0, 0), p(2, 2), p(2, 0), p(0, 2)]];
    assert!(pad.problem().is_some());
    pad.extra = vec![vec![p(0, 0), p(2, 0)]];
    assert!(pad.problem().is_some());
}

#[test]
fn a_part_renamed_in_the_schematic_keeps_its_place() {
    let mut list = basic_netlist();
    list.components[0].id = 10;
    list.components[1].id = 11;
    let mut e = PcbEditor::default();
    e.sync(&list, &library);
    place(&mut e, "R1", p(5, 5));
    place(&mut e, "R2", p(9, 9));
    let at = |e: &PcbEditor, reference: &str| {
        e.board()
            .footprints
            .iter()
            .find(|f| f.reference == reference)
            .map(|f| f.at)
    };

    // Renamed: same part, same place, nothing removed or added.
    let rename = |list: &mut Netlist, from: &str, to: &str| {
        for component in &mut list.components {
            if component.reference == from {
                component.reference = to.to_owned();
            }
        }
        for net in &mut list.nets {
            for node in &mut net.nodes {
                if node.reference == from {
                    node.reference = to.to_owned();
                }
            }
        }
    };
    rename(&mut list, "R1", "R7");
    let (report, _) = e.sync(&list, &library);
    assert_eq!(at(&e, "R7"), Some(p(5, 5)));
    assert_eq!(report.updated, ["R7"]);
    assert!(report.added.is_empty() && report.removed.is_empty());

    // Swapped names follow the parts, too.
    rename(&mut list, "R7", "X");
    rename(&mut list, "R2", "R7");
    rename(&mut list, "X", "R2");
    e.sync(&list, &library);
    assert_eq!(at(&e, "R2"), Some(p(5, 5)));
    assert_eq!(at(&e, "R7"), Some(p(9, 9)));

    // A part drawn anew under the old name takes the place of the old one.
    list.components[0].id = 99;
    let (report, _) = e.sync(&list, &library);
    assert_eq!(at(&e, "R2"), Some(p(5, 5)));
    assert!(report.added.is_empty() && report.removed.is_empty());

    // A board from before this knows no ids: it goes by reference.
    let mut old = e.board().clone();
    for instance in Arc::make_mut(&mut old.footprints) {
        instance.source = None;
    }
    let report = sync_board(&mut old, &list, &library);
    assert!(report.added.is_empty() && report.removed.is_empty());
    assert!(old.footprints.iter().all(|f| f.source.is_some()));
}

/// A slot lies on the board as its ends do, on both sides and at every turn.
#[test]
fn a_slot_is_placed_like_its_ends() {
    use tronic_schematic::Rotation;
    const ROTATIONS: [Rotation; 4] = [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270];
    let slot = Slot {
        size: Point::new(1_000_000, 3_000_000),
        angle: 20_000,
    };
    let mut definition = hole();
    definition.pads[0].drill = Some(1_000_000);
    definition.pads[0].slot = Some(slot);
    let (a, b) = slot.ends(p(0, 0), 1_000_000);
    // Upright and a bit clockwise: the lower end lies to the left.
    assert!(b.y > 900_000 && b.x < -300_000, "{a:?} {b:?}");
    for bottom in [false, true] {
        for rotation in ROTATIONS {
            let instance = FootprintInstance {
                source: None,
                id: 1,
                reference: "H1".into(),
                value: String::new(),
                footprint: "t:hole".into(),
                at: p(7, 3),
                rotation,
                bottom,
                pad_nets: Default::default(),
                locked: false,
                reference_at: None,
            };
            let place = |q| place_on_board(q, instance.at, rotation, bottom);
            let (a, b) = (place(a), place(b));
            let mut board = Board::default();
            board
                .footprint_defs
                .insert("t:hole".into(), Arc::new(definition.clone()));
            board.footprints = Arc::new(vec![instance]);
            let (c, d) = board.resolved_pads()[0].hole_ends().unwrap();
            let near = |p: Point, q: Point| (p.x - q.x).abs() <= 2 && (p.y - q.y).abs() <= 2;
            assert!(
                (near(a, c) && near(b, d)) || (near(a, d) && near(b, c)),
                "{rotation:?} {bottom}: {a:?} {b:?} / {c:?} {d:?}"
            );
        }
    }
}
