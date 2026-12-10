//! Example projects to start from. They are built with the same edit commands
//! a user gives, so they are valid schematics like any drawn by hand.

use tronic_schematic::{
    EditCommand, EditError, Editor, ElementId, LabelKind, Point, Rotation, Schematic, GRID,
};

use crate::builtin;

/// The examples there are, by id.
pub const EXAMPLES: [&str; 1] = ["ne555_blinker"];

/// The schematic of an example, or None for an unknown id.
pub fn example(id: &str) -> Option<Result<Schematic, EditError>> {
    match id {
        "ne555_blinker" => Some(build(NE555_BLINKER)),
        _ => None,
    }
}

/// A part of an example: where it goes, in grid units, and the net of each pin.
struct Part {
    symbol: &'static str,
    at: (i64, i64),
    reference: &'static str,
    value: &'static str,
    nets: &'static [(&'static str, &'static str)],
}

/// An NE555 as astable multivibrator that lets an LED blink at about 1.5 Hz:
/// f = 1.44 / ((R1 + 2·R2)·C1) = 1.44 / ((1 kΩ + 94 kΩ)·10 µF).
const NE555_BLINKER: &[Part] = &[
    Part {
        symbol: "timer:ne555",
        at: (0, 0),
        reference: "U1",
        value: "NE555",
        nets: &[
            ("1", "GND"),
            ("2", "THR"),
            ("3", "OUT"),
            ("4", "+5V"),
            ("5", "CTRL"),
            ("6", "THR"),
            ("7", "DIS"),
            ("8", "+5V"),
        ],
    },
    Part {
        symbol: "device:resistor",
        at: (-24, -12),
        reference: "R1",
        value: "1k",
        nets: &[("1", "+5V"), ("2", "DIS")],
    },
    Part {
        symbol: "device:resistor",
        at: (-24, 4),
        reference: "R2",
        value: "47k",
        nets: &[("1", "DIS"), ("2", "THR")],
    },
    Part {
        symbol: "device:capacitor_polarized",
        at: (-24, 20),
        reference: "C1",
        value: "10µ",
        nets: &[("1", "THR"), ("2", "GND")],
    },
    Part {
        symbol: "device:capacitor",
        at: (-8, 24),
        reference: "C2",
        value: "10n",
        nets: &[("1", "CTRL"), ("2", "GND")],
    },
    Part {
        symbol: "device:resistor",
        at: (24, -4),
        reference: "R3",
        value: "470",
        nets: &[("1", "OUT"), ("2", "LED")],
    },
    Part {
        symbol: "device:led",
        at: (24, 14),
        reference: "D1",
        value: "rot",
        // Anode 1, cathode 2.
        nets: &[("1", "LED"), ("2", "GND")],
    },
    Part {
        symbol: "supply:5v",
        at: (8, -24),
        reference: "#PWR01",
        value: "+5V",
        nets: &[("1", "+5V")],
    },
    Part {
        symbol: "supply:gnd",
        at: (8, 32),
        reference: "#PWR02",
        value: "GND",
        nets: &[("1", "GND")],
    },
];

pub(crate) const SHEET: ElementId = 1;
/// How far a pin's wire reaches out to its net label, in grid units.
const STUB: i64 = 2;

fn build(parts: &[Part]) -> Result<Schematic, EditError> {
    let mut editor = Editor::new(Schematic::default());
    editor.add_symbols(
        builtin()
            .into_iter()
            .filter(|symbol| parts.iter().any(|part| part.symbol == symbol.id)),
    );
    // Nets named by a supply symbol are global; a local label of the same name
    // would give the net a second name.
    let supplies: Vec<&str> = parts
        .iter()
        .filter(|part| part.symbol.starts_with("supply:"))
        .flat_map(|part| part.nets.iter().map(|(_, net)| *net))
        .collect();
    for part in parts {
        let nets: Vec<(String, String)> = part
            .nets
            .iter()
            .map(|(pin, net)| ((*pin).to_owned(), (*net).to_owned()))
            .collect();
        place_part(
            &mut editor,
            part.symbol,
            part.at,
            part.reference,
            part.value,
            &nets,
            &|net| supplies.contains(&net),
        )?;
    }
    Ok(editor.doc().clone())
}

/// Places a part from the built-in library at `at` (grid units) and gives each
/// listed pin a short wire with a label naming its net. Nets for which
/// `global` says so get global labels, the others local ones.
pub(crate) fn place_part(
    editor: &mut Editor,
    symbol_id: &str,
    at: (i64, i64),
    reference: &str,
    value: &str,
    nets: &[(String, String)],
    global: &dyn Fn(&str) -> bool,
) -> Result<(), EditError> {
    let at = Point {
        x: at.0 * GRID,
        y: at.1 * GRID,
    };
    let created = editor.apply(EditCommand::PlaceComponent {
        sheet: SHEET,
        symbol: symbol_id.to_owned(),
        at,
        rotation: Rotation::default(),
        mirror: false,
        footprint: None,
    })?;
    let Some(&id) = created.created.first() else {
        return Ok(());
    };
    editor.apply(EditCommand::SetComponent {
        sheet: SHEET,
        id,
        reference: reference.to_owned(),
        value: value.to_owned(),
    })?;
    let doc = editor.doc();
    let Some(component) = doc
        .sheet(SHEET)
        .and_then(|sheet| sheet.components.iter().find(|c| c.id == id))
    else {
        return Ok(());
    };
    let Some(symbol) = doc.symbols.get(symbol_id) else {
        return Ok(());
    };
    let ends: Vec<(String, Point)> = symbol
        .pins
        .iter()
        .map(|pin| pin.number.clone())
        .zip(doc.pin_points(component))
        .collect();
    let centre = component.at;
    for (pin, net) in nets {
        let Some((_, end)) = ends.iter().find(|(number, _)| number == pin) else {
            continue;
        };
        let (dx, dy) = (end.x - centre.x, end.y - centre.y);
        let step = if dx.abs() >= dy.abs() {
            Point {
                x: dx.signum() * STUB * GRID,
                y: 0,
            }
        } else {
            Point {
                x: 0,
                y: dy.signum() * STUB * GRID,
            }
        };
        let label = Point {
            x: end.x + step.x,
            y: end.y + step.y,
        };
        editor.apply(EditCommand::AddWires {
            sheet: SHEET,
            points: vec![*end, label],
        })?;
        editor.apply(EditCommand::AddLabel {
            sheet: SHEET,
            at: label,
            name: net.clone(),
            kind: if global(net) {
                LabelKind::Global
            } else {
                LabelKind::Local
            },
        })?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use tronic_schematic::{Connectivity, Netlist};

    #[test]
    fn the_ne555_blinker_is_wired_as_an_astable_multivibrator() {
        let doc = example("ne555_blinker").unwrap().unwrap();
        doc.validate().unwrap();
        let netlist = Netlist::build(&doc, &Connectivity::analyze(&doc));
        assert_eq!(
            netlist.components.len(),
            7,
            "supply symbols are no components"
        );
        let nets: BTreeMap<String, BTreeSet<String>> = netlist
            .nets
            .iter()
            .map(|net| {
                (
                    net.name.clone(),
                    net.nodes
                        .iter()
                        .map(|node| format!("{}.{}", node.reference, node.pin))
                        .collect(),
                )
            })
            .collect();
        let expect = |name: &str, nodes: &[&str]| {
            let found = nets
                .get(name)
                .unwrap_or_else(|| panic!("no net {name} in {nets:?}"));
            let wanted: BTreeSet<String> = nodes.iter().map(|n| (*n).to_owned()).collect();
            assert_eq!(found, &wanted, "net {name}");
        };
        // Supply nets are global; the others are local to the sheet.
        expect("+5V", &["U1.4", "U1.8", "R1.1"]);
        expect("GND", &["U1.1", "C1.2", "C2.2", "D1.2"]);
        expect("/1/DIS", &["U1.7", "R1.2", "R2.1"]);
        expect("/1/THR", &["U1.2", "U1.6", "R2.2", "C1.1"]);
        expect("/1/CTRL", &["U1.5", "C2.1"]);
        expect("/1/OUT", &["U1.3", "R3.1"]);
        expect("/1/LED", &["R3.2", "D1.1"]);
        assert_eq!(nets.len(), 7, "{nets:?}");
    }

    #[test]
    fn an_unknown_example_is_none() {
        assert!(example("nothing").is_none());
        assert!(EXAMPLES.iter().all(|id| example(id).is_some()));
    }
}
