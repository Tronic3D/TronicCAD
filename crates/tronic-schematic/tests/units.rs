//! Parts drawn in several units: placing, numbering, copying, nets.
#![allow(clippy::unwrap_used, clippy::panic)]

use serde_json::{json, Value};
use tronic_schematic::units::{parts_in_units, split, SplitRefusal};
use tronic_schematic::*;

const SHEET: ElementId = 1;

fn pin(number: &str, kind: &str, x: i64, y: i64) -> Value {
    json!({"number": number, "name": number, "kind": kind, "at": Point::grid(x, y),
        "direction": if x < 0 { "right" } else { "left" }, "length": GRID})
}

/// Two amplifiers and a supply, side by side in the wide drawing, the first
/// with a second form whose output lies lower.
fn dual() -> SymbolDef {
    let amp = |out: &str, minus: &str, plus: &str, x: i64| {
        vec![
            pin(plus, "input", x - 4, -2),
            pin(minus, "input", x - 4, 2),
            pin(out, "output", x + 4, 0),
        ]
    };
    let supply = |x: i64| vec![pin("8", "power_in", x, -6), pin("4", "power_in", x, 6)];
    let wide: Vec<Value> = [amp("1", "2", "3", 0), amp("7", "6", "5", 12), supply(20)].concat();
    let mut other = amp("1", "2", "3", 0);
    other[2] = pin("1", "output", 4, 2);
    serde_json::from_value(json!({
        "id": "t:dual", "name": "Dual", "category": "t", "reference_prefix": "U",
        "default_value": "LM358", "graphics": [], "pins": wide,
        "provenance": {"source": "t", "author": "", "license": "", "reviewed": false},
        "units": [
            {"name": "A", "swap_group": 1, "graphics": [], "pins": amp("1", "2", "3", 0),
             "alternate": {"graphics": [], "pins": other}},
            {"name": "B", "swap_group": 1, "graphics": [], "pins": amp("7", "6", "5", 0)},
            {"name": "C", "graphics": [], "pins": supply(0)},
        ]
    }))
    .unwrap()
}

/// Two gates that both show the supply pin 9.
fn shared() -> SymbolDef {
    let gate = |number: &str| vec![pin(number, "input", -4, 0), pin("9", "power_in", 0, -4)];
    serde_json::from_value(json!({
        "id": "t:shared", "name": "Shared", "category": "t", "reference_prefix": "U",
        "graphics": [],
        "pins": [pin("1", "input", -4, 0), pin("9", "power_in", 0, -4), pin("2", "input", 6, 0)],
        "provenance": {"source": "t", "author": "", "license": "", "reviewed": false},
        "units": [{"name": "A", "graphics": [], "pins": gate("1")},
                  {"name": "B", "graphics": [], "pins": gate("2")}]
    }))
    .unwrap()
}

fn editor() -> Editor {
    let mut editor = Editor::default();
    editor.add_symbols([dual(), shared()]);
    editor
}

fn place(editor: &mut Editor, symbol: &str, x: i64, slot: Option<(&str, &str)>) -> ElementId {
    editor
        .apply(EditCommand::PlaceComponent {
            sheet: SHEET,
            symbol: symbol.to_owned(),
            at: Point::grid(x, 0),
            rotation: Rotation::R0,
            mirror: false,
            footprint: None,
            slot: slot.map(|(reference, unit)| UnitSlot {
                reference: reference.to_owned(),
                unit: unit.to_owned(),
            }),
        })
        .unwrap()
        .created[0]
}

fn names(editor: &Editor) -> Vec<String> {
    let sheets = &editor.doc().sheets;
    sheets
        .iter()
        .flat_map(|s| &s.components)
        .map(Component::shown_reference)
        .collect()
}

fn get(editor: &Editor, id: ElementId) -> Component {
    let sheets = &editor.doc().sheets;
    let mut all = sheets.iter().flat_map(|s| &s.components);
    all.find(|c| c.id == id).unwrap().clone()
}

fn netlist(editor: &Editor) -> Netlist {
    Netlist::build(editor.doc(), &Connectivity::analyze(editor.doc()))
}

fn net_of<'a>(netlist: &'a Netlist, pin: &str) -> &'a NetlistNetAlias {
    let mut nets = netlist.nets.iter();
    nets.find(|net| net.nodes.iter().any(|n| n.pin == pin))
        .unwrap()
}
type NetlistNetAlias = tronic_schematic::netlist::NetlistNet;

#[test]
fn units_are_placed_one_after_the_other_and_fill_a_part_first() {
    let mut editor = editor();
    for x in 0..4 {
        place(&mut editor, "t:dual", x * 20, None);
    }
    assert_eq!(names(&editor), ["U1A", "U1B", "U1C", "U2A"]);
    // A gap is filled before a new part begins.
    let second = editor.doc().sheets[0].components[1].id;
    editor
        .apply(EditCommand::Delete {
            sheet: SHEET,
            ids: vec![second],
        })
        .unwrap();
    place(&mut editor, "t:dual", 100, None);
    assert_eq!(names(&editor).last().unwrap(), "U1B");
}

#[test]
fn a_chosen_unit_is_placed_and_a_taken_one_gives_way() {
    let mut editor = editor();
    place(&mut editor, "t:dual", 0, Some(("U1", "C")));
    place(&mut editor, "t:dual", 20, Some(("U1", "C")));
    place(&mut editor, "t:dual", 40, Some(("U7", "B")));
    assert_eq!(names(&editor), ["U1C", "U1A", "U7B"]);
    let unknown = editor.apply(EditCommand::PlaceComponent {
        sheet: SHEET,
        symbol: "t:dual".to_owned(),
        at: Point::default(),
        rotation: Rotation::R0,
        mirror: false,
        footprint: None,
        slot: Some(UnitSlot {
            reference: "U1".to_owned(),
            unit: "Z".to_owned(),
        }),
    });
    assert_eq!(unknown, Err(EditError::UnknownUnit));
}

#[test]
fn a_new_part_can_begin_with_any_unit() {
    let mut editor = editor();
    let a = place(&mut editor, "t:dual", 0, None);
    place(&mut editor, "t:dual", 20, Some(("", "B")));
    assert_eq!(names(&editor), ["U1A", "U2B"]);
    // A placed unit leaves its part.
    place(&mut editor, "t:dual", 40, Some(("U1", "B")));
    editor
        .apply(EditCommand::SetUnit {
            sheet: SHEET,
            id: a,
            slot: UnitSlot {
                reference: String::new(),
                unit: "A".to_owned(),
            },
        })
        .unwrap();
    assert_eq!(names(&editor), ["U3A", "U2B", "U1B"]);
}

#[test]
fn the_netlist_holds_one_part() {
    let mut editor = editor();
    for x in 0..3 {
        place(&mut editor, "t:dual", x * 20, None);
    }
    let netlist = netlist(&editor);
    assert_eq!(netlist.components.len(), 1);
    let mut pins: Vec<&str> = netlist
        .nets
        .iter()
        .flat_map(|net| &net.nodes)
        .map(|node| node.pin.as_str())
        .collect();
    pins.sort_unstable();
    assert_eq!(pins, ["1", "2", "3", "4", "5", "6", "7", "8"]);
}

#[test]
fn a_pin_two_units_show_is_one_pin() {
    let mut editor = editor();
    place(&mut editor, "t:shared", 0, None);
    place(&mut editor, "t:shared", 20, None);
    // Only the first unit's supply pin is connected.
    editor
        .apply(EditCommand::AddLabel {
            sheet: SHEET,
            at: Point::grid(0, -4),
            name: "VCC".to_owned(),
            kind: LabelKind::Global,
        })
        .unwrap();
    let netlist = netlist(&editor);
    let with_nine: Vec<_> = netlist
        .nets
        .iter()
        .filter(|net| net.nodes.iter().any(|node| node.pin == "9"))
        .collect();
    assert_eq!(with_nine.len(), 1);
    assert_eq!(with_nine[0].name, "VCC");
    assert_eq!(with_nine[0].nodes.len(), 1);
}

#[test]
fn what_belongs_to_the_part_changes_on_all_units() {
    let mut editor = editor();
    let a = place(&mut editor, "t:dual", 0, None);
    let b = place(&mut editor, "t:dual", 20, None);
    let commands = [
        EditCommand::SetComponent {
            sheet: SHEET,
            id: b,
            reference: "U5".to_owned(),
            value: "NE5532".to_owned(),
        },
        EditCommand::SetFootprint {
            sheet: SHEET,
            id: b,
            footprint: Some("x:SOIC-8".to_owned()),
        },
        EditCommand::SetPartNumber {
            sheet: SHEET,
            id: b,
            manufacturer: Some("TI".to_owned()),
            part_number: Some("NE5532DR".to_owned()),
        },
        EditCommand::SetDatasheet {
            sheet: SHEET,
            id: b,
            datasheet: Some("https://example.com/a.pdf".to_owned()),
        },
    ];
    for command in commands {
        editor.apply(command).unwrap();
    }
    let part = get(&editor, a);
    assert_eq!(part.shown_reference(), "U5A");
    assert_eq!(part.value, "NE5532");
    assert_eq!(part.footprint.as_deref(), Some("x:SOIC-8"));
    assert_eq!(part.part_number.as_deref(), Some("NE5532DR"));
    assert_eq!(part.datasheet.as_deref(), Some("https://example.com/a.pdf"));
    // A further unit takes them over.
    let c = place(&mut editor, "t:dual", 40, None);
    assert_eq!(get(&editor, c).shown_reference(), "U5C");
    assert_eq!(get(&editor, c).value, "NE5532");
    assert_eq!(get(&editor, c).footprint.as_deref(), Some("x:SOIC-8"));
}

#[test]
fn swapping_units_keeps_the_wires_and_changes_the_pins() {
    let mut editor = editor();
    let a = place(&mut editor, "t:dual", 0, None);
    let b = place(&mut editor, "t:dual", 20, None);
    for (x, name) in [(4, "OUT1"), (24, "OUT2")] {
        editor
            .apply(EditCommand::AddLabel {
                sheet: SHEET,
                at: Point::grid(x, 0),
                name: name.to_owned(),
                kind: LabelKind::Global,
            })
            .unwrap();
    }
    assert_eq!(net_of(&netlist(&editor), "1").name, "OUT1");
    let set = |id, unit: &str| EditCommand::SetUnit {
        sheet: SHEET,
        id,
        slot: UnitSlot {
            reference: "U1".to_owned(),
            unit: unit.to_owned(),
        },
    };
    editor.apply(set(a, "B")).unwrap();
    assert_eq!(get(&editor, a).shown_reference(), "U1B");
    assert_eq!(get(&editor, b).shown_reference(), "U1A");
    assert_eq!(net_of(&netlist(&editor), "1").name, "OUT2");
    assert_eq!(net_of(&netlist(&editor), "7").name, "OUT1");
    // An amplifier cannot become the supply.
    assert_eq!(editor.apply(set(a, "C")), Err(EditError::UnitsDiffer));
}

#[test]
fn a_unit_moves_to_another_part_and_takes_its_value() {
    let mut editor = editor();
    let a = place(&mut editor, "t:dual", 0, Some(("U1", "A")));
    let other = place(&mut editor, "t:dual", 20, Some(("U2", "A")));
    editor
        .apply(EditCommand::SetComponent {
            sheet: SHEET,
            id: a,
            reference: "U1".to_owned(),
            value: "TL072".to_owned(),
        })
        .unwrap();
    editor
        .apply(EditCommand::SetUnit {
            sheet: SHEET,
            id: other,
            slot: UnitSlot {
                reference: "U1".to_owned(),
                unit: "B".to_owned(),
            },
        })
        .unwrap();
    assert_eq!(get(&editor, other).shown_reference(), "U1B");
    assert_eq!(get(&editor, other).value, "TL072");
    assert_eq!(netlist(&editor).components.len(), 1);
}

#[test]
fn copied_units_stay_together_and_cut_units_return() {
    let mut editor = editor();
    let ids: Vec<ElementId> = (0..2)
        .map(|x| place(&mut editor, "t:dual", x * 20, None))
        .collect();
    let clip = Clip {
        components: editor.doc().sheets[0].components.clone(),
        ..Clip::default()
    };
    let paste = |clip: &Clip| EditCommand::Paste {
        sheet: SHEET,
        clip: clip.clone(),
        delta: Point::grid(0, 40),
    };
    editor.apply(paste(&clip)).unwrap();
    assert_eq!(names(&editor), ["U1A", "U1B", "U2A", "U2B"]);
    // Cut U1B and paste it: it is U1B again, not a part of its own.
    let cut = Clip {
        components: vec![get(&editor, ids[1])],
        ..Clip::default()
    };
    editor
        .apply(EditCommand::Delete {
            sheet: SHEET,
            ids: vec![ids[1]],
        })
        .unwrap();
    editor.apply(paste(&cut)).unwrap();
    assert_eq!(names(&editor), ["U1A", "U2A", "U2B", "U1B"]);
}

#[test]
fn numbering_keeps_the_units_of_a_part_together() {
    let mut editor = editor();
    place(&mut editor, "t:dual", 40, Some(("U9", "A")));
    place(&mut editor, "t:dual", 0, Some(("U4", "A")));
    place(&mut editor, "t:dual", 60, Some(("U4", "B")));
    editor.apply(EditCommand::Annotate).unwrap();
    assert_eq!(names(&editor), ["U2A", "U1A", "U1B"]);
}

#[test]
fn the_second_form_keeps_its_connections() {
    let mut editor = editor();
    let a = place(&mut editor, "t:dual", 0, None);
    editor
        .apply(EditCommand::AddWires {
            sheet: SHEET,
            points: vec![Point::grid(4, 0), Point::grid(10, 0)],
        })
        .unwrap();
    editor
        .apply(EditCommand::AddLabel {
            sheet: SHEET,
            at: Point::grid(10, 0),
            name: "OUT".to_owned(),
            kind: LabelKind::Global,
        })
        .unwrap();
    let alternate = |id, alternate| EditCommand::SetAlternate {
        sheet: SHEET,
        id,
        alternate,
    };
    editor.apply(alternate(a, true)).unwrap();
    assert!(get(&editor, a).alternate);
    assert_eq!(net_of(&netlist(&editor), "1").name, "OUT");
    let points = editor.doc().pin_points(&get(&editor, a));
    assert!(points.contains(&Point::grid(4, 2)));
    let b = place(&mut editor, "t:dual", 40, None);
    assert_eq!(
        editor.apply(alternate(b, true)),
        Err(EditError::UnknownUnit)
    );
}

/// A part of an older project, drawn whole.
fn whole(editor: &mut Editor, symbol: &str, rotation: Rotation, mirror: bool) -> Schematic {
    let id = place(editor, symbol, 8, None);
    let mut doc = editor.doc().clone();
    let sheet = std::sync::Arc::make_mut(&mut doc.sheets[0]);
    let component = sheet.components.iter_mut().find(|c| c.id == id).unwrap();
    component.unit = None;
    component.rotation = rotation;
    component.mirror = mirror;
    doc
}

#[test]
fn a_wide_symbol_splits_with_every_pin_in_place() {
    for (rotation, mirror) in [(Rotation::R0, false), (Rotation::R90, true)] {
        let mut doc = whole(&mut editor(), "t:dual", rotation, mirror);
        let before: std::collections::BTreeSet<Point> = doc
            .pin_points(&doc.sheets[0].components[0])
            .into_iter()
            .collect();
        let id = doc.sheets[0].components[0].id;
        assert_eq!(split(&mut doc, SHEET, id), Ok(()));
        doc.validate().unwrap();
        let after: std::collections::BTreeSet<Point> = doc.sheets[0]
            .components
            .iter()
            .flat_map(|c| doc.pin_points(c))
            .collect();
        assert_eq!(before, after);
        assert_eq!(parts_in_units(&doc)[0].placed.len(), 3);
        assert_eq!(split(&mut doc, SHEET, id), Err(SplitRefusal::NoUnits));
    }
}

#[test]
fn a_split_that_would_touch_another_net_is_refused() {
    // The second gate shows the supply pin again, where a foreign label sits.
    let mut base = editor();
    let mut doc = whole(&mut base, "t:shared", Rotation::R0, false);
    let id = doc.sheets[0].components[0].id;
    let mut free = doc.clone();
    assert_eq!(split(&mut free, SHEET, id), Ok(()));
    let units = &free.sheets[0].components;
    let touched = free.pin_points(&units[1])[1];
    let mut other = Editor::new(doc.clone());
    let wire = vec![touched, touched.offset(Point::grid(0, -4))];
    other
        .apply(EditCommand::AddWires {
            sheet: SHEET,
            points: wire.clone(),
        })
        .unwrap();
    // The foreign net holds the part's own input 1.
    let input = other.doc().pin_points(&other.doc().sheets[0].components[0])[0];
    for at in [wire[1], input] {
        other
            .apply(EditCommand::AddLabel {
                sheet: SHEET,
                at,
                name: "X".to_owned(),
                kind: LabelKind::Global,
            })
            .unwrap();
    }
    doc = other.doc().clone();
    let before = doc.clone();
    assert_eq!(split(&mut doc, SHEET, id), Err(SplitRefusal::Connections));
    assert_eq!(doc, before);
}

#[test]
fn a_part_without_units_is_written_as_before() {
    let mut editor = editor();
    let doc = whole(&mut editor, "t:dual", Rotation::R0, false);
    let text = serde_json::to_string(&doc.sheets[0].components[0]).unwrap();
    assert!(!text.contains("unit") && !text.contains("alternate"));
    let unit = place(&mut editor, "t:dual", 40, None);
    let component = get(&editor, unit);
    let text = serde_json::to_string(&component).unwrap();
    assert_eq!(serde_json::from_str::<Component>(&text).unwrap(), component);
}
