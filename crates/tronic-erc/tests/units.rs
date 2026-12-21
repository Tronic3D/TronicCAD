//! The rules for parts drawn in several units.
#![allow(clippy::unwrap_used, clippy::panic)]

use serde_json::{json, Value};
use tronic_erc::{check, Severity, Violation};
use tronic_schematic::*;

const SHEET: ElementId = 1;

fn pin(number: &str, kind: &str, x: i64, y: i64) -> Value {
    json!({"number": number, "name": "", "kind": kind, "at": Point::grid(x, y),
        "direction": "left", "length": GRID})
}

/// Two buffers and a supply.
fn dual() -> SymbolDef {
    let gate = |a: &str, y: &str, x: i64| vec![pin(a, "input", x, 0), pin(y, "output", x + 4, 0)];
    let supply = |x: i64| vec![pin("5", "power_in", x, -4), pin("6", "power_in", x, 4)];
    let wide = [gate("1", "2", 0), gate("3", "4", 10), supply(20)].concat();
    serde_json::from_value(json!({
        "id": "t:dual", "name": "Dual", "category": "t", "reference_prefix": "U", "graphics": [],
        "pins": wide,
        "provenance": {"source": "t", "author": "", "license": "", "reviewed": false},
        "units": [{"name": "A", "graphics": [], "pins": gate("1", "2", 0)},
                  {"name": "B", "graphics": [], "pins": gate("3", "4", 0)},
                  {"name": "C", "graphics": [], "pins": supply(0)}]
    }))
    .unwrap()
}

/// Two gates whose units both show supply and output.
fn shared() -> SymbolDef {
    let gate = |a: &str| {
        vec![
            pin(a, "input", 0, 0),
            pin("9", "power_in", 2, -4),
            pin("8", "output", 4, 0),
        ]
    };
    let mut symbol = serde_json::to_value(dual()).unwrap();
    symbol["id"] = json!("t:shared");
    symbol["pins"] = json!([
        pin("1", "input", 0, 0),
        pin("2", "input", 9, 0),
        pin("9", "power_in", 2, -4),
        pin("8", "output", 4, 0)
    ]);
    symbol["units"] = json!([{"name": "A", "graphics": [], "pins": gate("1")},
                             {"name": "B", "graphics": [], "pins": gate("2")}]);
    serde_json::from_value(symbol).unwrap()
}

fn editor() -> Editor {
    let mut editor = Editor::default();
    editor.add_symbols([dual(), shared()]);
    editor
}

fn place(editor: &mut Editor, symbol: &str, x: i64, unit: &str) -> ElementId {
    editor
        .apply(EditCommand::PlaceComponent {
            sheet: SHEET,
            symbol: symbol.to_owned(),
            at: Point::grid(x, 0),
            rotation: Rotation::R0,
            mirror: false,
            footprint: None,
            slot: Some(UnitSlot {
                reference: "U1".to_owned(),
                unit: unit.to_owned(),
            }),
        })
        .unwrap()
        .created[0]
}

fn label(editor: &mut Editor, x: i64, y: i64, name: &str) {
    editor
        .apply(EditCommand::AddLabel {
            sheet: SHEET,
            at: Point::grid(x, y),
            name: name.to_owned(),
            kind: LabelKind::Global,
        })
        .unwrap();
}

fn found(editor: &Editor, code: &str) -> Vec<Violation> {
    let mut all = check(editor.doc());
    all.retain(|violation| violation.code == code);
    all
}

#[test]
fn a_missing_supply_is_an_error_and_other_units_a_note() {
    let mut editor = editor();
    place(&mut editor, "t:dual", 0, "A");
    let supply = found(&editor, "unit_supply_missing");
    assert_eq!(supply.len(), 1);
    assert_eq!(supply[0].severity, Severity::Error);
    assert_eq!(supply[0].params["units"], "U1C");
    let others = found(&editor, "units_unplaced");
    assert_eq!(others.len(), 1);
    assert_eq!(others[0].severity, Severity::Note);
    assert_eq!(others[0].params["units"], "U1B");
    place(&mut editor, "t:dual", 20, "B");
    place(&mut editor, "t:dual", 40, "C");
    assert!(found(&editor, "unit_supply_missing").is_empty());
    assert!(found(&editor, "units_unplaced").is_empty());
}

#[test]
fn a_supply_another_unit_shows_is_not_missing() {
    let mut editor = editor();
    place(&mut editor, "t:shared", 0, "A");
    assert!(found(&editor, "unit_supply_missing").is_empty());
    assert_eq!(found(&editor, "units_unplaced").len(), 1);
}

#[test]
fn units_of_one_part_are_no_duplicates_but_the_same_unit_twice_is() {
    let mut editor = editor();
    place(&mut editor, "t:dual", 0, "A");
    let second = place(&mut editor, "t:dual", 20, "B");
    assert!(found(&editor, "duplicate_reference").is_empty());
    let mut doc = editor.doc().clone();
    let sheet = std::sync::Arc::make_mut(&mut doc.sheets[0]);
    let twin = sheet
        .components
        .iter_mut()
        .find(|c| c.id == second)
        .unwrap();
    twin.unit = Some("A".to_owned());
    let editor = Editor::new(doc);
    let double = found(&editor, "duplicate_reference");
    assert_eq!(double.len(), 2);
    assert_eq!(double[0].params["reference"], "U1A");
}

#[test]
fn a_unit_the_symbol_does_not_have_is_reported() {
    let mut editor = editor();
    let id = place(&mut editor, "t:dual", 0, "A");
    let mut doc = editor.doc().clone();
    let sheet = std::sync::Arc::make_mut(&mut doc.sheets[0]);
    sheet
        .components
        .iter_mut()
        .find(|c| c.id == id)
        .unwrap()
        .unit = Some("Q".to_owned());
    doc.validate().unwrap();
    assert_eq!(found(&Editor::new(doc), "unit_unknown").len(), 1);
}

#[test]
fn a_pin_shown_twice_counts_once() {
    let mut editor = editor();
    place(&mut editor, "t:shared", 0, "A");
    place(&mut editor, "t:shared", 20, "B");
    // The common output is open on both units: one pin, not two outputs.
    assert!(found(&editor, "multiple_outputs").is_empty());
    let open = found(&editor, "pin_not_connected");
    let eight = |v: &&Violation| v.params["pin"] == "U1.8";
    assert_eq!(open.iter().filter(eight).count(), 1);
    // Two supplies on the one supply pin are a short circuit.
    let mut vcc = dual();
    vcc.id = "t:vcc".to_owned();
    vcc.kind = SymbolKind::SupplyPort;
    vcc.units.clear();
    vcc.pins.truncate(1);
    vcc.pins[0].at = Point::default();
    let mut other = vcc.clone();
    vcc.default_value = "+5V".to_owned();
    other.id = "t:other".to_owned();
    other.default_value = "+3V3".to_owned();
    editor.add_symbols([vcc, other]);
    for (symbol, x) in [("t:vcc", 2), ("t:other", 22)] {
        editor
            .apply(EditCommand::PlaceComponent {
                sheet: SHEET,
                symbol: symbol.to_owned(),
                at: Point::grid(x, -4),
                rotation: Rotation::R0,
                mirror: false,
                footprint: None,
                slot: None,
            })
            .unwrap();
    }
    assert!(!found(&editor, "supply_short").is_empty());
}

#[test]
fn a_shorted_supply_unit_is_reported() {
    let mut editor = editor();
    place(&mut editor, "t:dual", 0, "C");
    label(&mut editor, 0, -4, "X");
    label(&mut editor, 0, 4, "X");
    let shorted = found(&editor, "component_shorted");
    assert_eq!(shorted.len(), 1);
    assert_eq!(shorted[0].params["reference"], "U1C");
}
