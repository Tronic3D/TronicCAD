//! The test library in KiCad format, and, where KiCad is installed, its own.
#![allow(clippy::unwrap_used, clippy::panic, clippy::print_stdout)]

use std::path::{Path, PathBuf};
use tronic_kicad::{
    build_index, default_footprint, footprint_candidates, load_footprint, load_symbol,
    KICAD_LICENSE,
};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("library")
}

#[test]
fn the_test_library_is_read_with_its_changes_noted() {
    let index = build_index(&fixture(), None, "Test", "Apache-2.0");
    let r = index.symbols().find(|s| s.name == "R_Test").unwrap();
    assert_eq!(
        r.footprint.as_deref(),
        Some("kicad:TestFootprints:R_0805_Test")
    );
    assert_eq!(
        index
            .symbols()
            .find(|s| s.name == "VCC_Test")
            .unwrap()
            .skipped,
        None
    );
    // KiCad's capacitors name no footprint, only those that fit.
    let c = index.symbols().find(|s| s.name == "C_Test").unwrap();
    assert_eq!(c.footprint, None);
    assert_eq!(c.footprint_filters, ["C_*", "R_0805*"]);
    assert_eq!(
        default_footprint(&[&index], c).as_deref(),
        Some("kicad:TestFootprints:R_0805_Test")
    );
    let vcc = load_symbol(
        &index.symbol_file("TestParts").unwrap(),
        "TestParts",
        "VCC_Test",
        "Test",
        "Apache-2.0",
    )
    .unwrap();
    assert_eq!(vcc.symbol.kind, tronic_schematic::SymbolKind::SupplyPort);
    assert_eq!(vcc.symbol.default_value, "VCC_Test");
    assert!(index
        .symbols()
        .find(|s| s.name == "DualGate_Test")
        .unwrap()
        .skipped
        .is_none());

    let file = index.symbol_file("TestParts").unwrap();
    let symbol = load_symbol(&file, "TestParts", "R_Test", "Test", "Apache-2.0").unwrap();
    assert_eq!(symbol.symbol.id, "kicad:TestParts:R_Test");
    assert_eq!(symbol.symbol.reference_prefix, "R");
    assert_eq!(
        symbol.symbol.part.datasheet.as_deref(),
        Some("https://example.com/r.pdf")
    );
    // Y turned round: pin 1 at KiCad's top is at negative y.
    let pin1 = symbol.symbol.pins.iter().find(|p| p.number == "1").unwrap();
    assert_eq!(pin1.at.y, -3_810_000);
    assert_eq!(symbol.symbol.provenance.changes, ["coordinates"]);

    let gates = load_symbol(&file, "TestParts", "DualGate_Test", "Test", "Apache-2.0").unwrap();
    assert_eq!(gates.symbol.pins.len(), 4);
    assert!(gates
        .symbol
        .provenance
        .changes
        .contains(&"unitsSideBySide".to_owned()));

    let footprint_file = index
        .footprint_file("TestFootprints", "R_0805_Test")
        .unwrap();
    let footprint =
        load_footprint(&footprint_file, "TestFootprints", "Test", "Apache-2.0").unwrap();
    assert_eq!(footprint.footprint.id, "kicad:TestFootprints:R_0805_Test");
    assert_eq!(footprint.footprint.pads.len(), 2);
    assert_eq!(footprint.footprint.pads[0].at.x, -912_500);
    assert_eq!(footprint.footprint.silk.len(), 2);
    assert_eq!(footprint.changes, ["model"]);
    assert!(footprint.footprint.pads.iter().all(|p| p.form.corner > 0));
    // The model it names, as a WRL file that only exists as STEP.
    let model = footprint.model.unwrap();
    assert_eq!(model.rotate, [0.0, 0.0, 90.0]);
    let found = model
        .candidates(&footprint_file)
        .into_iter()
        .find(|path| path.is_file())
        .unwrap();
    assert!(
        found.ends_with("3dmodels/TestFootprints.3dshapes/R_0805_Test.step"),
        "{found:?}"
    );
}

/// Reads all of KiCad's libraries where KiCad is installed; elsewhere it says so.
#[test]
fn kicads_own_libraries_where_installed() {
    let root = std::env::var_os("TRONICCAD_KICAD_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Program Files/KiCad/10.0/share/kicad"));
    if !root.join("symbols").join("Device.kicad_sym").is_file() {
        println!("skipped: no KiCad installation at {}", root.display());
        return;
    }
    let index = build_index(&root, None, "KiCad", KICAD_LICENSE);
    let total = index.symbols().count();
    let usable = index.symbols().filter(|s| s.skipped.is_none()).count();
    assert!(total > 10_000, "{total}");
    assert!(usable * 100 / total >= 95, "{usable} of {total}");
    assert_eq!(index.search("resistor", 1)[0].name, "R");
    let device = index.symbol_file("Device").unwrap();
    for name in ["R", "C", "LED", "Q_NPN", "Crystal"] {
        let symbol = load_symbol(&device, "Device", name, "KiCad", KICAD_LICENSE)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        tronic_schematic::validate_symbol(&symbol.symbol).unwrap();
    }
    let amp = index.symbol_file("Amplifier_Operational").unwrap();
    let lm358 = load_symbol(
        &amp,
        "Amplifier_Operational",
        "LM358",
        "KiCad",
        KICAD_LICENSE,
    )
    .unwrap();
    assert_eq!(lm358.symbol.pins.len(), 8, "both op amps and the supply");
    tronic_schematic::validate_symbol(&lm358.symbol).unwrap();
    assert_eq!(lm358.symbol.units.len(), 3, "and each by itself");
    let gates = index.symbol_file("74xx").unwrap();
    let nand = load_symbol(&gates, "74xx", "74HC00", "KiCad", KICAD_LICENSE).unwrap();
    tronic_schematic::validate_symbol(&nand.symbol).unwrap();
    assert_eq!(nand.symbol.units.len(), 5);
    assert!(nand.symbol.units[0].alternate.is_some(), "De Morgan");
    let file = index
        .footprint_file("Resistor_SMD", "R_0805_2012Metric")
        .unwrap();
    let footprint = load_footprint(&file, "Resistor_SMD", "KiCad", KICAD_LICENSE).unwrap();
    assert_eq!(footprint.footprint.pads.len(), 2);

    // Parts that name a footprint, or fit one pad for pad, get one. In
    // KiCad 10.0: 20,660 of 22,704.
    let indexes = [&index];
    let usable: Vec<_> = index.symbols().filter(|s| s.skipped.is_none()).collect();
    let open = |s: &&&tronic_kicad::SymbolEntry| default_footprint(&indexes, s).is_none();
    let without = usable.iter().filter(open).count();
    let fitting_but_open = usable
        .iter()
        .filter(open)
        .filter(|s| !footprint_candidates(&indexes, s).is_empty())
        .count();
    println!(
        "{} of {} usable symbols get a footprint; {without} without, \
         {fitting_but_open} of them with footprints to choose from",
        usable.len() - without,
        usable.len()
    );
    assert!(usable.len() - without >= 20_000, "{without} without");
    assert!(fitting_but_open < 1_000, "{fitting_but_open}");
    for (name, expected) in [
        ("R", "kicad:Resistor_SMD:R_0805_2012Metric"),
        ("C", "kicad:Capacitor_SMD:C_0805_2012Metric"),
        ("LED", "kicad:LED_SMD:LED_0805_2012Metric"),
    ] {
        let symbol = usable
            .iter()
            .find(|s| s.library == "Device" && s.name == name)
            .unwrap();
        assert_eq!(
            default_footprint(&indexes, symbol).as_deref(),
            Some(expected),
            "{name}"
        );
    }
}

/// KiCad 10 with its command line tool, where installed.
fn kicad_demos() -> Option<(PathBuf, PathBuf)> {
    let base = std::env::var_os("TRONICCAD_KICAD_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Program Files/KiCad/10.0/share/kicad"));
    let cli = base.join("../../bin/kicad-cli.exe");
    let demos = base.join("demos");
    if cli.is_file() && demos.is_dir() {
        Some((cli, demos))
    } else {
        println!("skipped: no kicad-cli next to {}", base.display());
        None
    }
}

/// The imported schematic connects the pins KiCad's own netlist connects.
fn check_schematic(cli: &Path, demos: &Path, name: &str) {
    use std::collections::BTreeSet;
    use tronic_schematic::{Connectivity, Netlist};
    let path = demos.join(format!("{name}.kicad_sch"));
    let out = std::env::temp_dir().join(format!("tronic-test-{}.net", name.replace('/', "-")));
    let status = std::process::Command::new(cli)
        .args(["sch", "export", "netlist", "--format", "kicadsexpr", "-o"])
        .arg(&out)
        .arg(&path)
        .output()
        .unwrap();
    assert!(status.status.success(), "{name}");
    let tree = tronic_kicad::sexpr::parse(&std::fs::read_to_string(&out).unwrap()).unwrap();
    // Parts not on the board are left out of KiCad's netlist.
    let known: BTreeSet<String> = tree
        .child("components")
        .unwrap()
        .children("comp")
        .filter_map(|comp| comp.child("ref")?.arg(0).map(str::to_owned))
        .collect();
    let expected: BTreeSet<BTreeSet<String>> = tree
        .child("nets")
        .unwrap()
        .children("net")
        .map(|net| {
            net.children("node")
                .filter_map(|node| {
                    let reference = node.child("ref")?.arg(0)?;
                    let pin = node.child("pin")?.arg(0)?;
                    (!reference.starts_with('#')).then(|| format!("{reference}.{pin}"))
                })
                .collect::<BTreeSet<_>>()
        })
        .filter(|group| group.len() > 1)
        .collect();
    let import = tronic_kicad::import_schematic(&path).unwrap();
    let doc = &import.schematic;
    let actual: BTreeSet<BTreeSet<String>> = Netlist::build(doc, &Connectivity::analyze(doc))
        .nets
        .iter()
        .map(|net| {
            net.nodes
                .iter()
                .filter(|node| known.contains(&node.reference))
                .map(|node| format!("{}.{}", node.reference, node.pin))
                .collect::<BTreeSet<_>>()
        })
        .filter(|group| group.len() > 1)
        .collect();
    let differing = expected.difference(&actual).count();
    assert!(
        actual == expected,
        "{name}: {differing} of {} nets differ",
        expected.len()
    );
}

/// The imported board has every pad where KiCad's own IPC-D-356 export has
/// it, and, with the schematic's nets taken over, the same pads together.
fn check_board(cli: &Path, demos: &Path, name: &str) {
    let schematic = demos.join(format!("{name}.kicad_sch"));
    let out = std::env::temp_dir().join(format!("tronic-test-{}.d356", name.replace('/', "-")));
    let status = std::process::Command::new(cli)
        .args(["pcb", "export", "ipcd356", "-o"])
        .arg(&out)
        .arg(schematic.with_extension("kicad_pcb"))
        .output()
        .unwrap();
    assert!(status.status.success(), "{name}");
    let report = tronic_kicad::ipc::compare_project(&schematic, &out).unwrap();
    assert!(report.pads_checked > 0, "{name}");
    assert!(report.pads_off.is_empty(), "{name}: {report}");
    assert_eq!(report.groups_read, report.groups_kicad, "{name}: {report}");
    // In these two the schematic gives pins the footprint has no pad for,
    // such as fastening pins; the update reports them.
    if !["cm5_minima/CM5_MINIMA_3", "vme-wren/vme-wren"].contains(&name) {
        assert_eq!(report.deviations, 0, "{name}: {report}");
    }
    assert_eq!(report.differing_pads, 0, "{name}: {report}");
    // KiCad's board of One-Air-Max leaves pad 6 of I2C3 unconnected, its
    // schematic puts it on GND; the import follows the schematic.
    let expected = report.groups_kicad - usize::from(name == "openair-max/One-Air-Max");
    assert_eq!(report.groups_equal, expected, "{name}: {report}");
}

/// The demo projects of KiCad 10 with a schematic and a board. The two
/// largest are checked apart.
const DEMOS: [&str; 14] = [
    "ecc83/ecc83-pp",
    "ecc83/ecc83-pp_v2",
    "pic_programmer/pic_programmer",
    "complex_hierarchy/complex_hierarchy",
    "interf_u/interf_u",
    "video/video",
    "stickhub/StickHub",
    "tiny_tapeout/tinytapeout-demo",
    "multichannel/multichannel_mixer",
    "cm5_minima/CM5_MINIMA_3",
    "openair-max/One-Air-Max",
    "sonde xilinx/sonde xilinx",
    "kit-dev-coldfire-xilinx_5213/kit-dev-coldfire-xilinx_5213",
    "royalblue54L_feather/RoyalBlue54L-Feather",
];
const LARGEST: [&str; 2] = [
    "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard",
    "vme-wren/vme-wren",
];

/// KiCad's demo schematics, imported, have the connections of KiCad's own
/// netlist. Runs where KiCad and its command line tool are installed.
#[test]
fn imported_demo_schematics_connect_as_in_kicad() {
    let Some((cli, demos)) = kicad_demos() else {
        return;
    };
    for name in DEMOS {
        check_schematic(&cli, &demos, name);
    }
}

/// The two largest demo projects, schematic and board. Ten minutes in a
/// debug build, so left out there; the quality check runs it optimised:
/// `cargo test --profile fast-test -p tronic-kicad --test fixtures_and_real -- --ignored`.
#[test]
#[ignore = "slow without optimisation; run with --profile fast-test"]
fn the_largest_demo_projects_match_kicad() {
    let Some((cli, demos)) = kicad_demos() else {
        return;
    };
    for name in LARGEST {
        check_schematic(&cli, &demos, name);
        check_board(&cli, &demos, name);
    }
}

/// A small schematic written for this test in KiCad's format: turned and
/// mirrored parts, a label in the middle of a wire, a power symbol.
#[test]
fn a_test_schematic_connects_as_drawn() {
    use std::collections::BTreeSet;
    use tronic_schematic::{Connectivity, Netlist};
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project/Test.kicad_sch");
    let import = tronic_kicad::import_schematic(&path).unwrap();
    let doc = &import.schematic;
    let netlist = Netlist::build(doc, &Connectivity::analyze(doc));
    let group = |pins: &[&str]| {
        pins.iter()
            .map(|p| (*p).to_owned())
            .collect::<BTreeSet<_>>()
    };
    let groups: Vec<(String, BTreeSet<String>)> = netlist
        .nets
        .iter()
        .map(|net| {
            (
                net.name.clone(),
                net.nodes
                    .iter()
                    .map(|n| format!("{}.{}", n.reference, n.pin))
                    .collect(),
            )
        })
        .collect();
    let find = |pins: &[&str]| {
        groups
            .iter()
            .find(|(_, nodes)| *nodes == group(pins))
            .map(|(name, _)| name.clone())
    };
    // R1.1 to R2.1 through the wire with the label in its middle.
    assert!(
        find(&["R1.1", "R2.1"]).is_some_and(|name| name.ends_with("OUT")),
        "{groups:?}"
    );
    // R3 is turned and mirrored: its pin 2 faces R2.
    assert!(find(&["R2.2", "R3.2"]).is_some(), "{groups:?}");
    // The power symbol names its net and is no part.
    assert!(
        groups
            .iter()
            .any(|(name, nodes)| name.contains("GND") && nodes.contains("R1.2")),
        "{groups:?}"
    );
    assert!(!netlist
        .components
        .iter()
        .any(|c| c.reference.starts_with('#')));
    let r1 = doc.sheets[0]
        .components
        .iter()
        .find(|c| c.reference == "R1")
        .unwrap();
    assert_eq!(
        r1.footprint.as_deref(),
        Some("kicad:Resistor_SMD:R_0805_2012Metric")
    );
    assert_eq!(import.notes.0.get("drawing"), Some(&1));
    assert_eq!(import.notes.0.get("wireSplit"), Some(&1));
}

/// The units of a part stay where they are, one of them in its second
/// drawing; only a part whose units do not fit together, here one placed
/// twice, is drawn as a whole beside the sheet.
#[test]
fn units_of_a_part_stay_where_they_are() {
    use tronic_schematic::{Connectivity, Netlist, Point};
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/units/Units.kicad_sch");
    let import = tronic_kicad::import_schematic(&path).unwrap();
    let doc = &import.schematic;
    let mut shown: Vec<(String, bool, Point)> = doc.sheets[0]
        .components
        .iter()
        .filter(|c| c.reference == "U1")
        .map(|c| (c.shown_reference(), c.alternate, c.at))
        .collect();
    shown.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        shown,
        [
            ("U1A".to_owned(), false, Point::new(50_800_000, 50_800_000)),
            ("U1B".to_owned(), true, Point::new(81_280_000, 50_800_000)),
            ("U1C".to_owned(), false, Point::new(50_800_000, 76_200_000)),
        ]
    );
    let netlist = Netlist::build(doc, &Connectivity::analyze(doc));
    let nodes = |name: &str| -> Vec<String> {
        let net = netlist.nets.iter().find(|net| net.name.contains(name));
        let mut all: Vec<String> = net
            .unwrap()
            .nodes
            .iter()
            .map(|n| format!("{}.{}", n.reference, n.pin))
            .collect();
        all.sort();
        all
    };
    assert_eq!(nodes("MID"), ["U1.2", "U1.3"]);
    assert!(
        nodes("VCC").contains(&"U1.8".to_owned()),
        "the invisible supply"
    );
    let whole: Vec<_> = doc.sheets[0]
        .components
        .iter()
        .filter(|c| c.reference == "U2")
        .collect();
    assert_eq!((whole.len(), whole[0].unit.is_none()), (1, true));
    assert_eq!(import.notes.0.get("unitsParked"), Some(&1));
}

/// A schematic written for this test with what large KiCad projects use:
/// a group bus with an alias and text markup through a sheet used twice,
/// vector buses joined by place, a power symbol set to another value, a
/// local label on a power net, a part not on the board, crossing slanted
/// wires, a changed copy of a symbol and a pin number used twice. The
/// expected groups are those of KiCad 10's own netlist of this file, except
/// J1.1: KiCad keeps its two places in two nets although they are one pad;
/// the import joins them, as the copper will.
#[test]
fn a_bus_schematic_connects_as_in_kicad() {
    use std::collections::BTreeSet;
    use tronic_schematic::{Connectivity, Netlist};
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/buses/Buses.kicad_sch");
    let import = tronic_kicad::import_schematic(&path).unwrap();
    let doc = &import.schematic;
    let actual: BTreeSet<BTreeSet<String>> = Netlist::build(doc, &Connectivity::analyze(doc))
        .nets
        .iter()
        .map(|net| {
            net.nodes
                .iter()
                .filter(|node| !node.reference.starts_with('#'))
                .map(|node| format!("{}.{}", node.reference, node.pin))
                .collect::<BTreeSet<_>>()
        })
        .filter(|group| group.len() > 1)
        .collect();
    let expected: BTreeSet<BTreeSet<String>> = [
        // R5 is not on the board: KiCad leaves it out of its netlist.
        &["R1.1", "R4.1", "R5.1"][..],
        &["R30.1", "R40.1"],
        &["R30.2", "R40.2"],
        &["R31.1", "R41.1"],
        &["R31.2", "R41.2"],
        &["R10.1", "R20.1"],
        &["R10.2", "R20.2"],
        &["J1.1", "R13.2", "R14.1"],
        &["R7.2", "R8.1"],
        &["R12.2", "R9.1"],
        &["R15.2", "R6.1"],
    ]
    .iter()
    .map(|group| group.iter().map(|pin| (*pin).to_owned()).collect())
    .collect();
    assert_eq!(actual, expected);
    let r5 = doc
        .sheets
        .iter()
        .flat_map(|sheet| sheet.components.iter())
        .find(|c| c.reference == "R5")
        .unwrap();
    assert_eq!(r5.footprint, None, "not on the board, so no footprint");
    for key in [
        "labelOnPowerNet",
        "notOnBoard",
        "stackedPin",
        "busMemberJoined",
        "slantedWire",
    ] {
        assert!(
            import.notes.0.contains_key(key),
            "{key}: {:?}",
            import.notes.0
        );
    }
}

/// A small board written for this test in KiCad's format, with the
/// schematic above: parts turned and on the bottom, a card edge with a
/// contact on the back, an arc in a track and in the outline, a cutout.
#[test]
fn a_test_board_lands_as_drawn() {
    use tronic_pcb::{compare_with_netlist, Deviation};
    use tronic_schematic::{Connectivity, Netlist, Point, Rotation};
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project");
    let import = tronic_kicad::import_board(&dir.join("Test.kicad_pcb")).unwrap();
    let notes = &import.notes.0;
    let mut board = import.board;
    assert_eq!(board.copper_layers, 2);
    assert_eq!(board.mechanics.thickness, 1_200_000);
    for (key, count) in [
        ("boardNoPads", 1),
        ("boardTeardrop", 1),
        ("boardRuleArea", 1),
        ("boardArcTrack", 1),
        ("boardCutout", 1),
        ("boardDrawing", 1),
        ("boardRules", 1),
    ] {
        assert_eq!(notes.get(key), Some(&count), "{key}: {notes:?}");
    }
    // One footprint for three resistors: turned and flipped, they are the same.
    assert_eq!(
        board.footprint_defs.len(),
        2,
        "{:?}",
        board.footprint_defs.keys()
    );
    let part = |reference: &str| {
        board
            .footprints
            .iter()
            .find(|f| f.reference == reference)
            .unwrap()
            .clone()
    };
    assert_eq!(part("R2").rotation, Rotation::R270);
    assert!(part("R3").bottom && part("R3").rotation == Rotation::R180);
    let pads = board.resolved_pads();
    let pad = |reference: &str, number: &str| {
        pads.iter()
            .find(|p| p.reference == reference && p.number == number)
            .unwrap()
            .clone()
    };
    assert_eq!(pad("R2", "1").at, Point::new(30_000_000, 20_900_000));
    assert_eq!(pad("R2", "1").size, Point::new(1_400_000, 1_000_000));
    assert_eq!(pad("R3", "2").at, Point::new(40_900_000, 20_000_000));
    assert_eq!(pad("R3", "2").layer, Some(1));
    let back = pad("J1", "2");
    assert!(back.layer == Some(1) && back.bottom && !back.paste);
    assert_eq!(pad("J1", "1").layer, Some(0));
    assert!(board.outline.len() > 6 && board.outline.contains(&Point::new(50_000_000, 0)));
    assert_eq!(board.vias.len(), 1);
    assert_eq!(board.zones.len(), 2, "one area on each side");
    assert!(board.tracks.len() > 3);
    assert_eq!(board.rules.min_clearance, 150_000);
    assert_eq!(board.rules.min_track_width, 150_000);
    assert_eq!(board.rules.via_drill, 400_000);

    // With the schematic: its nets and values, and nothing left to update.
    let mut schematic = tronic_kicad::import_schematic(&dir.join("Test.kicad_sch"))
        .unwrap()
        .schematic;
    tronic_kicad::adopt_board_footprints(&mut schematic, &board);
    let netlist = Netlist::build(&schematic, &Connectivity::analyze(&schematic));
    let adoption = tronic_kicad::adopt_schematic_nets(&mut board, &netlist);
    assert_eq!(adoption.board_only, 1, "J1");
    assert_eq!(adoption.differing_pads, 0);
    let deviations: Vec<Deviation> = compare_with_netlist(&board, &netlist)
        .into_iter()
        .filter(|d| !matches!(d, Deviation::ExtraFootprint { .. }))
        .collect();
    assert!(deviations.is_empty(), "{deviations:?}");
    let out = pad("R1", "1");
    let out_net = board
        .resolved_pads()
        .into_iter()
        .find(|p| p.at == out.at)
        .unwrap()
        .net
        .unwrap();
    assert!(out_net.ends_with("OUT"), "{out_net}");
    assert_eq!(
        board.tracks[0].net, out_net,
        "the track takes the schematic's name"
    );
    let r2 = board
        .footprints
        .iter()
        .find(|f| f.reference == "R2")
        .unwrap();
    assert_eq!(r2.footprint, "kicad:Resistor_SMD:R_0805_2012Metric");
    board.validate().unwrap();
}

/// KiCad's demo boards, imported, have every pad where KiCad's own
/// IPC-D-356 export has it, on the net it gives. Runs where KiCad is installed.
#[test]
fn imported_demo_boards_match_kicads_export() {
    let Some((cli, demos)) = kicad_demos() else {
        return;
    };
    for name in DEMOS {
        check_board(&cli, &demos, name);
    }
}
