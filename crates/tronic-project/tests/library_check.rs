//! The check of a library folder: one finding of each kind, and none for a
//! complete library.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;

use serde_json::json;
use tronic_pcb::FootprintDef;
use tronic_project::library_check::{check, Finding, FindingKind, Subject};
use tronic_project::library_folder::{Contents, FileProblem, Manifest, ModelRef, StoredFootprint};
use tronic_schematic::SymbolDef;

fn symbol(name: &str, kind: &str, pins: &[&str], footprint: Option<&str>) -> SymbolDef {
    let pins: Vec<_> = pins
        .iter()
        .map(|number| {
            json!({"number": number, "name": "", "kind": "passive", "at": {"x": 0, "y": 0},
                "direction": "left", "length": 2_540_000})
        })
        .collect();
    serde_json::from_value(json!({
        "id": format!("own:{name}"), "name": name, "category": "custom", "kind": kind,
        "reference_prefix": "U", "graphics": [], "pins": pins,
        "part": {"footprint": footprint},
        "provenance": {"source": "", "author": "", "license": "", "reviewed": false}
    }))
    .unwrap()
}

fn footprint(id: &str, pads: &[&str], body: bool) -> FootprintDef {
    let pads: Vec<_> = pads
        .iter()
        .enumerate()
        .map(|(index, number)| {
            json!({"number": number, "at": {"x": index as i64 * 2_000_000, "y": 0},
                "size": {"x": 1_000_000, "y": 1_000_000}, "shape": "rect", "drill": null})
        })
        .collect();
    let body = if body {
        json!([{"kind": "box", "center": {"x": 0, "y": 0}, "size": {"x": 1_000_000, "y": 1_000_000},
            "z": 0, "height": 500_000, "color": [0, 0, 0]}])
    } else {
        json!([])
    };
    serde_json::from_value(json!({
        "id": id, "name": id.trim_start_matches("own:"), "pads": pads, "silk": [],
        "courtyard": [{"x": 0, "y": 0}, {"x": 1, "y": 1}], "body": body,
        "provenance": {"source": "", "author": "", "license": "", "reviewed": false}
    }))
    .unwrap()
}

fn stored(footprint: FootprintDef, model: Option<&str>) -> StoredFootprint {
    StoredFootprint {
        file: format!("{}.tronicfp", footprint.name),
        footprint,
        model: model.map(|file| ModelRef {
            file: file.to_owned(),
            scale: 1.0,
            z_offset: 0.0,
            offset: [0.0; 3],
            rotate: [0.0; 3],
        }),
    }
}

fn library(license: &str, symbols: Vec<SymbolDef>, footprints: Vec<StoredFootprint>) -> Contents {
    Contents {
        manifest: Manifest {
            name: "Meine".to_owned(),
            description: String::new(),
            license: license.to_owned(),
        },
        symbols,
        symbol_files: std::collections::BTreeMap::new(),
        footprints,
        problems: Vec::new(),
    }
}

fn run(contents: &Contents) -> Vec<Finding> {
    let elsewhere = |id: &str| (id == "chip:0805").then(|| footprint(id, &["1", "2"], true));
    check(Path::new("lib"), contents, &elsewhere, &|path| {
        path.ends_with("da.step")
    })
}

#[test]
fn a_complete_library_has_no_findings() {
    let contents = library(
        "CC BY 4.0",
        vec![
            symbol("IC", "part", &["1", "2"], Some("own:SOT")),
            symbol("R", "part", &["1", "2"], Some("chip:0805")),
            // A single pin on a single pad needs no equal numbers.
            symbol("Loch", "part", &["MP"], Some("own:Pad")),
            // A supply symbol has no footprint.
            symbol("VCC", "supply_port", &["1"], None),
        ],
        vec![
            stored(footprint("own:SOT", &["1", "2"], false), Some("da.step")),
            stored(footprint("own:Pad", &["1"], true), None),
            // A bare hole needs no 3D model.
            stored(footprint("own:Bohrung", &[""], false), None),
        ],
    );
    assert_eq!(run(&contents), Vec::new());
}

#[test]
fn every_gap_is_found_errors_first() {
    let mut contents = library(
        " ",
        vec![
            symbol("Ohne", "part", &["1"], None),
            symbol("Falsch", "part", &["1"], Some("own:Fehlt")),
            symbol("Pins", "part", &["1", "2", "7", "8", "8"], Some("own:SOT")),
        ],
        vec![
            stored(footprint("own:SOT", &["1", "2"], false), Some("weg.step")),
            stored(footprint("own:Flach", &["1", "2"], false), None),
        ],
    );
    contents.problems.push(FileProblem {
        file: "symbols/kaputt.tronicsym".to_owned(),
        detail: "bad".to_owned(),
    });
    let found: Vec<_> = run(&contents)
        .into_iter()
        .map(|f| (f.kind, f.error, f.subject, f.name, f.detail))
        .collect();
    let row = |kind, error, subject, name: &str, detail: &str| {
        (kind, error, subject, name.to_owned(), detail.to_owned())
    };
    use FindingKind::*;
    assert_eq!(
        found,
        vec![
            row(
                Unreadable,
                true,
                Subject::Library,
                "symbols/kaputt.tronicsym",
                "bad"
            ),
            row(
                UnknownFootprint,
                true,
                Subject::Symbol,
                "Falsch",
                "own:Fehlt"
            ),
            row(PinWithoutPad, true, Subject::Symbol, "Pins", "7, 8"),
            row(ModelMissing, true, Subject::Footprint, "SOT", "weg.step"),
            row(NoFootprint, false, Subject::Symbol, "Ohne", ""),
            row(NoModel, false, Subject::Footprint, "Flach", ""),
            row(NoLicense, false, Subject::Library, "Meine", ""),
        ]
    );
}
