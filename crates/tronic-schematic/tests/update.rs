//! Library symbols that changed since a project took its copy.
#![allow(clippy::unwrap_used, clippy::panic)]

use serde_json::{json, Value};
use tronic_schematic::update::{
    symbol_changes, symbol_fit, update_symbols, SymbolChange, SymbolFit,
};
use tronic_schematic::*;

const SHEET: ElementId = 1;

fn pin(number: &str, name: &str, x: i64, y: i64) -> Value {
    json!({"number": number, "name": name, "kind": "passive", "at": Point::grid(x, y),
        "direction": if x < 0 { "right" } else { "left" }, "length": GRID})
}

fn symbol(pins: Vec<Value>) -> SymbolDef {
    serde_json::from_value(json!({
        "id": "own:D", "name": "D", "category": "custom", "reference_prefix": "D",
        "graphics": [], "pins": pins,
        "provenance": {"source": "", "author": "", "license": "", "reviewed": false}
    }))
    .unwrap()
}

fn diode() -> SymbolDef {
    symbol(vec![pin("1", "A", -2, 0), pin("2", "K", 2, 0)])
}

/// Two diodes in a row: K of D1 wired to A of D2.
fn project() -> Editor {
    let mut editor = Editor::default();
    editor.add_symbols([diode()]);
    for x in [0, 10] {
        editor
            .apply(EditCommand::PlaceComponent {
                sheet: SHEET,
                symbol: "own:D".to_owned(),
                at: Point::grid(x, 0),
                rotation: Rotation::R0,
                mirror: false,
                footprint: Some("own:SOD".to_owned()),
                slot: None,
            })
            .unwrap();
    }
    editor
        .apply(EditCommand::AddWires {
            sheet: SHEET,
            points: vec![Point::grid(2, 0), Point::grid(8, 0)],
        })
        .unwrap();
    editor
}

/// The nets as sets of "reference pin name".
fn nets(doc: &Schematic) -> Vec<Vec<String>> {
    let mut list: Vec<Vec<String>> = Connectivity::analyze(doc)
        .nets
        .iter()
        .map(|net| {
            let mut pins: Vec<String> = net
                .pins
                .iter()
                .map(|pin| {
                    let part = doc.sheets[0]
                        .components
                        .iter()
                        .find(|c| c.id == pin.component)
                        .unwrap();
                    let name = doc.symbols[&part.symbol]
                        .pins
                        .iter()
                        .find(|p| p.number == pin.number)
                        .unwrap()
                        .name
                        .clone();
                    format!("{} {name}", part.reference)
                })
                .collect();
            pins.sort();
            pins
        })
        .collect();
    list.sort();
    list
}

#[test]
fn an_unchanged_symbol_shows_no_difference() {
    let mut other = diode();
    other.category = "lib:Diode".to_owned();
    other.part.footprint = Some("own:SOD".to_owned());
    other.provenance.source = "elsewhere".to_owned();
    other.pins.reverse();
    assert!(symbol_changes(&diode(), &other).is_empty());
}

#[test]
fn each_kind_of_difference_is_named() {
    use SymbolChange::*;
    let longer = symbol(vec![pin("1", "A", -3, 0), pin("2", "K", 3, 0)]);
    assert_eq!(symbol_changes(&diode(), &longer), vec![Drawing]);
    let renamed = symbol(vec![pin("1", "K", -2, 0), pin("2", "A", 2, 0)]);
    assert_eq!(symbol_changes(&diode(), &renamed), vec![Pins]);
    let mut described = diode();
    described.description = "Diode".to_owned();
    assert_eq!(symbol_changes(&diode(), &described), vec![Details]);
    let mut in_units = diode();
    in_units.units = vec![SymbolUnit {
        name: "A".to_owned(),
        swap_group: None,
        graphics: Vec::new(),
        pins: diode().pins,
        alternate: None,
    }];
    assert_eq!(symbol_changes(&diode(), &in_units), vec![Units]);
}

#[test]
fn moved_pins_stay_connected_and_the_part_stays_as_it_is() {
    let editor = project();
    let before = editor.doc().clone();
    let longer = symbol(vec![pin("1", "A", -3, 0), pin("2", "K", 3, 0)]);
    assert_eq!(symbol_fit(&before, &longer), SymbolFit::Fits);
    let (after, kept) = update_symbols(&before, std::slice::from_ref(&longer));
    assert!(kept.is_empty());
    assert_eq!(nets(&after), nets(&before));
    assert_eq!(*after.symbols["own:D"], longer);
    assert_eq!(after.symbols.len(), 1);
    for (was, now) in before.sheets[0]
        .components
        .iter()
        .zip(&after.sheets[0].components)
    {
        assert_eq!(was, now);
    }
}

#[test]
fn moved_labels_stay() {
    let mut doc = project().doc().clone();
    let sheet = std::sync::Arc::make_mut(&mut doc.sheets[0]);
    sheet.components[0].reference_at = Some(Point::grid(0, -4));
    let longer = symbol(vec![pin("1", "A", -3, 0), pin("2", "K", 3, 0)]);
    let (after, _) = update_symbols(&doc, &[longer]);
    assert_eq!(
        after.sheets[0].components[0].reference_at,
        Some(Point::grid(0, -4))
    );
}

#[test]
fn corrected_numbers_follow_the_pin_names() {
    let before = project().doc().clone();
    let corrected = symbol(vec![pin("2", "A", -2, 0), pin("1", "K", 2, 0)]);
    assert_eq!(symbol_fit(&before, &corrected), SymbolFit::Renumbered);
    let (after, kept) = update_symbols(&before, &[corrected]);
    assert!(kept.is_empty());
    assert_eq!(nets(&after), nets(&before));
}

#[test]
fn a_symbol_that_would_lose_a_connection_stays_whole() {
    let before = project().doc().clone();
    let without = symbol(vec![pin("1", "A", -2, 0)]);
    assert_eq!(symbol_fit(&before, &without), SymbolFit::Pins);
    // A new pin on the wire between the two would join that net.
    let crossing = symbol(vec![
        pin("1", "A", -2, 0),
        pin("2", "K", 2, 0),
        pin("3", "G", 5, 0),
    ]);
    assert_eq!(symbol_fit(&before, &crossing), SymbolFit::Connections);
    for changed in [without, crossing] {
        let (after, kept) = update_symbols(&before, &[changed]);
        assert_eq!(kept.len(), 1);
        assert_eq!(after, before);
    }
}
