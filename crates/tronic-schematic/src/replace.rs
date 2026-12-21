//! Swapping the symbol of placed parts for another one, as older projects
//! move from TronicCAD's built-in symbols to those of its library. The part
//! keeps its place, reference and value; its wires stay connected: pins that
//! now lie elsewhere get a short wire to where the old pin was.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::connectivity::Connectivity;
use crate::geometry::{place, Point, Rotation};
use crate::model::*;

/// One part whose symbol is swapped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolReplacement {
    pub sheet: ElementId,
    pub id: ElementId,
    /// The new symbol; it must be in the schematic's symbols already.
    pub symbol: String,
    /// Old pin number → new pin number, for every pin of the old symbol.
    pub pins: Vec<(String, String)>,
    /// The new footprint, or None for the new symbol's own.
    pub footprint: Option<String>,
    /// Takes the turn that puts the pins nearest to the old ones even where
    /// it leaves a chip upside down, for when no upright one fits.
    #[serde(default)]
    pub any_turn: bool,
}

/// Why a swap could not be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplaceError {
    UnknownSheet,
    UnknownElement,
    UnknownSymbol(String),
    /// The pin map names a pin that neither symbol has, or leaves one out.
    PinMap,
    /// The new symbol has no such unit, or its unit has other pins.
    Unit,
}

/// Which pins of the old symbol become which of the new one: by name where
/// every pin of the old symbol has a telling name found once in the new one
/// (A and K of a diode), else by number where the new symbol has all the old
/// numbers. None where neither works.
pub fn pin_map(old: &SymbolDef, new: &SymbolDef) -> Option<Vec<(String, String)>> {
    let telling = |pin: &PinDef| {
        let name = pin.name.trim().trim_matches('~').to_ascii_lowercase();
        (!name.is_empty() && name != pin.number.to_ascii_lowercase()).then_some(name)
    };
    let by_name: Option<Vec<(String, String)>> = old
        .pins
        .iter()
        .map(|pin| {
            let name = telling(pin)?;
            let mut found = new
                .pins
                .iter()
                .filter(|other| telling(other).as_deref() == Some(&name));
            let first = found.next()?;
            found
                .next()
                .is_none()
                .then(|| (pin.number.clone(), first.number.clone()))
        })
        .collect();
    if let Some(map) = by_name.filter(|map| !map.is_empty() && distinct(map)) {
        return Some(map);
    }
    let numbers: BTreeSet<&str> = new.pins.iter().map(|pin| pin.number.as_str()).collect();
    let by_number: Vec<(String, String)> = old
        .pins
        .iter()
        .map(|pin| (pin.number.clone(), pin.number.clone()))
        .collect();
    (!by_number.is_empty()
        && by_number
            .iter()
            .all(|(number, _)| numbers.contains(number.as_str()))
        && distinct(&by_number))
    .then_some(by_number)
}

/// No two old pins on one new pin.
fn distinct(map: &[(String, String)]) -> bool {
    let targets: BTreeSet<&str> = map.iter().map(|(_, new)| new.as_str()).collect();
    targets.len() == map.len()
}

const ORIENTATIONS: [(Rotation, bool); 8] = [
    (Rotation::R0, false),
    (Rotation::R90, false),
    (Rotation::R180, false),
    (Rotation::R270, false),
    (Rotation::R0, true),
    (Rotation::R90, true),
    (Rotation::R180, true),
    (Rotation::R270, true),
];

fn pin_at(pins: &[PinDef], number: &str) -> Option<Point> {
    pins.iter()
        .find(|pin| pin.number == number)
        .map(|pin| pin.at)
}

fn distance(a: Point, b: Point) -> i128 {
    let (dx, dy) = (i128::from(a.x - b.x), i128::from(a.y - b.y));
    dx * dx + dy * dy
}

/// Whether a symbol is read by its pin names, so that it should not be turned:
/// chips and everything else with more than three pins.
fn reads_upright(symbol: &SymbolDef, pins: &[PinDef]) -> bool {
    pins.len() > 3 || matches!(symbol.reference_prefix.as_str(), "U" | "IC")
}

/// The turn and mirroring of the new symbol that puts its pins nearest to
/// the old ones; on a tie the part's own. `upright` keeps the part's turn.
fn best_orientation(
    component: &Component,
    old: &[PinDef],
    new: &[PinDef],
    map: &[(String, String)],
    upright: bool,
) -> (Rotation, bool) {
    let cost = |rotation: Rotation, mirror: bool| -> i128 {
        map.iter()
            .filter_map(|(from, to)| {
                let was = place(
                    pin_at(old, from)?,
                    component.at,
                    component.rotation,
                    component.mirror,
                );
                let now = place(pin_at(new, to)?, component.at, rotation, mirror);
                Some(distance(was, now))
            })
            .sum()
    };
    let own = (component.rotation, component.mirror);
    ORIENTATIONS
        .iter()
        .copied()
        .filter(|(rotation, _)| !upright || *rotation == component.rotation)
        .fold((own, cost(own.0, own.1)), |best, (rotation, mirror)| {
            let value = cost(rotation, mirror);
            if value < best.1 {
                ((rotation, mirror), value)
            } else {
                best
            }
        })
        .0
}

/// Whether a part drawn whole or in a unit can take the new symbol: a unit
/// becomes the unit of the same name, with the same pins.
pub fn unit_fits(
    component: &Component,
    old: &SymbolDef,
    new: &SymbolDef,
    map: &[(String, String)],
) -> bool {
    let Some(name) = component.unit.as_deref() else {
        return true;
    };
    let (Some(old), Some(new)) = (old.unit(name), new.unit(name)) else {
        return false;
    };
    let wanted: BTreeSet<&str> = old
        .pins
        .iter()
        .filter_map(|pin| map.iter().find(|(from, _)| *from == pin.number))
        .map(|(_, to)| to.as_str())
        .collect();
    let have: BTreeSet<&str> = new.pins.iter().map(|pin| pin.number.as_str()).collect();
    wanted.len() == old.pins.len() && wanted == have
}

/// Swaps the symbols, with wires from the new pins to where the old ones were.
pub fn replace_symbols(
    doc: &mut Schematic,
    replacements: &[SymbolReplacement],
) -> Result<(), ReplaceError> {
    let before = Connectivity::analyze(doc);
    for replacement in replacements {
        let new = doc
            .symbols
            .get(&replacement.symbol)
            .cloned()
            .ok_or_else(|| ReplaceError::UnknownSymbol(replacement.symbol.clone()))?;
        let sheet_index = doc
            .sheets
            .iter()
            .position(|sheet| sheet.id == replacement.sheet)
            .ok_or(ReplaceError::UnknownSheet)?;
        let component = doc.sheets[sheet_index]
            .components
            .iter()
            .find(|component| component.id == replacement.id)
            .cloned()
            .ok_or(ReplaceError::UnknownElement)?;
        let old = doc
            .symbols
            .get(&component.symbol)
            .cloned()
            .ok_or_else(|| ReplaceError::UnknownSymbol(component.symbol.clone()))?;
        let map: BTreeMap<&str, &str> = replacement
            .pins
            .iter()
            .map(|(from, to)| (from.as_str(), to.as_str()))
            .collect();
        if map.len() != old.pins.len()
            || old
                .pins
                .iter()
                .any(|pin| !map.contains_key(pin.number.as_str()))
            || map.values().any(|to| pin_at(&new.pins, to).is_none())
        {
            return Err(ReplaceError::PinMap);
        }
        if !unit_fits(&component, &old, &new, &replacement.pins) {
            return Err(ReplaceError::Unit);
        }
        let upright = !replacement.any_turn && reads_upright(&new, new.pins_of(&component));
        let (old, new) = (old.pins_of(&component), new.pins_of(&component));
        let (rotation, mirror) = best_orientation(&component, old, new, &replacement.pins, upright);

        let mut wires: Vec<(Point, Point)> = Vec::new();
        let mut moved_marks: Vec<(Point, Point)> = Vec::new();
        for (index, pin) in old.iter().enumerate() {
            let was = place(pin.at, component.at, component.rotation, component.mirror);
            let Some(now) = map
                .get(pin.number.as_str())
                .and_then(|to| pin_at(new, to))
                .map(|at| place(at, component.at, rotation, mirror))
            else {
                continue;
            };
            if was == now {
                continue;
            }
            let Some(net) = before.net_of_pin(component.id, index) else {
                continue;
            };
            let marked = net.no_connects.iter().any(|mark| mark.at == was);
            if marked {
                moved_marks.push((was, now));
            } else if net.pins.len() > 1 || !net.wires.is_empty() || !net.labels.is_empty() {
                wires.push((now, was));
            }
        }

        let sheet = std::sync::Arc::make_mut(&mut doc.sheets[sheet_index]);
        if let Some(target) = sheet
            .components
            .iter_mut()
            .find(|component| component.id == replacement.id)
        {
            target.symbol = replacement.symbol.clone();
            target.rotation = rotation;
            target.mirror = mirror;
            target.footprint = replacement.footprint.clone();
            target.reference_at = None;
            target.value_at = None;
        }
        for (was, now) in moved_marks {
            if let Some(mark) = sheet.no_connects.iter_mut().find(|mark| mark.at == was) {
                mark.at = now;
            }
        }
        for (from, to) in wires {
            // Along the new pin's line first, then across to the old point.
            let corner = Point::new(from.x, to.y);
            for (a, b) in [(from, corner), (corner, to)] {
                if a != b {
                    let id = doc.next_id;
                    doc.next_id += 1;
                    std::sync::Arc::make_mut(&mut doc.sheets[sheet_index])
                        .wires
                        .push(Segment { id, a, b });
                }
            }
        }
    }
    Ok(())
}

/// The parts among `replacements` whose pins are no longer connected as
/// before (`before` is the schematic ahead of the swap): their nets, read
/// through the pin maps, differ. Empty when every connection was kept.
pub fn changed_connections(
    before: &Schematic,
    after: &Schematic,
    replacements: &[SymbolReplacement],
) -> BTreeSet<ElementId> {
    let maps: BTreeMap<ElementId, BTreeMap<&str, &str>> = replacements
        .iter()
        .map(|replacement| {
            (
                replacement.id,
                replacement
                    .pins
                    .iter()
                    .map(|(from, to)| (from.as_str(), to.as_str()))
                    .collect(),
            )
        })
        .collect();
    // Every pin as (part, number), and the pins it shares a net with.
    let groups = |doc: &Schematic,
                  translate: bool|
     -> BTreeMap<(ElementId, String), BTreeSet<(ElementId, String)>> {
        let connectivity = Connectivity::analyze(doc);
        let mut out = BTreeMap::new();
        for net in &connectivity.nets {
            let members: BTreeSet<(ElementId, String)> = net
                .pins
                .iter()
                .map(|pin| {
                    let number = if translate {
                        maps.get(&pin.component)
                            .and_then(|map| map.get(pin.number.as_str()))
                            .map_or(pin.number.clone(), |to| (*to).to_owned())
                    } else {
                        pin.number.clone()
                    };
                    (pin.component, number)
                })
                .collect();
            for member in &members {
                out.insert(member.clone(), members.clone());
            }
        }
        out
    };
    let was = groups(before, true);
    let now = groups(after, false);
    let mut changed = BTreeSet::new();
    for (pin, members) in &was {
        if now.get(pin) != Some(members) {
            for (component, _) in members.iter().chain(now.get(pin).into_iter().flatten()) {
                if maps.contains_key(component) {
                    changed.insert(*component);
                }
            }
            if maps.contains_key(&pin.0) {
                changed.insert(pin.0);
            }
        }
    }
    // Pins of the new symbols that join a net they had no part in before.
    for (pin, members) in &now {
        if !was.contains_key(pin) && members.len() > 1 && maps.contains_key(&pin.0) {
            changed.insert(pin.0);
        }
    }
    changed
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::editor::{EditCommand, Editor};
    use std::sync::Arc;

    /// A symbol from (number, name, x, y) in grid steps.
    fn symbol(id: &str, prefix: &str, pins: &[(&str, &str, i64, i64)]) -> SymbolDef {
        let pins: Vec<serde_json::Value> = pins
            .iter()
            .map(|(number, name, x, y)| {
                serde_json::json!({"number": number, "name": name, "kind": "passive",
                    "at": Point::grid(*x, *y), "direction": "left", "length": 2_540_000})
            })
            .collect();
        serde_json::from_value(serde_json::json!({
            "id": id, "name": id, "category": "test", "reference_prefix": prefix,
            "graphics": [], "pins": pins,
            "provenance": {"source": "test", "author": "", "license": "", "reviewed": false}
        }))
        .unwrap()
    }

    fn component(id: ElementId, symbol: &str, reference: &str, at: Point) -> Component {
        Component {
            id,
            symbol: symbol.into(),
            reference: reference.into(),
            value: "x".into(),
            at,
            rotation: Rotation::R0,
            mirror: false,
            footprint: Some("chip:0805".into()),
            datasheet: None,
            manufacturer: None,
            part_number: None,
            reference_at: None,
            value_at: None,
            unit: None,
            alternate: false,
        }
    }

    /// An old diode standing upright (anode 1 above, cathode 2 below) between
    /// two resistors; the library's diode lies (cathode 1 left, anode 2 right).
    fn circuit() -> Schematic {
        let old = symbol("device:diode", "D", &[("1", "A", 0, -4), ("2", "K", 0, 4)]);
        let new = symbol("lib:D", "D", &[("1", "K", -3, 0), ("2", "A", 3, 0)]);
        let r = symbol("device:resistor", "R", &[("1", "", 0, -4), ("2", "", 0, 4)]);
        let mut doc = Schematic::default();
        for s in [old, new, r] {
            doc.symbols.insert(s.id.clone(), Arc::new(s));
        }
        let sheet = Arc::make_mut(&mut doc.sheets[0]);
        sheet.components = vec![
            component(10, "device:diode", "D1", Point::grid(20, 20)),
            component(11, "device:resistor", "R1", Point::grid(20, 8)),
            component(12, "device:resistor", "R2", Point::grid(20, 32)),
        ];
        // R1 pin 2 (20,12) to the anode (20,16); cathode (20,24) to R2 pin 1 (20,28).
        sheet.wires = vec![
            Segment {
                id: 20,
                a: Point::grid(20, 12),
                b: Point::grid(20, 16),
            },
            Segment {
                id: 21,
                a: Point::grid(20, 24),
                b: Point::grid(20, 28),
            },
        ];
        doc.next_id = 30;
        doc
    }

    fn net_of(doc: &Schematic, reference: &str, number: &str) -> Vec<String> {
        let netlist = crate::netlist::Netlist::build(doc, &Connectivity::analyze(doc));
        let net = netlist
            .nets
            .iter()
            .find(|net| {
                net.nodes
                    .iter()
                    .any(|n| n.reference == reference && n.pin == number)
            })
            .unwrap();
        let mut nodes: Vec<String> = net
            .nodes
            .iter()
            .map(|n| format!("{}.{}", n.reference, n.pin))
            .collect();
        nodes.sort();
        nodes
    }

    #[test]
    fn pins_map_by_telling_names_else_by_number() {
        let doc = circuit();
        let old = &doc.symbols["device:diode"];
        let new = &doc.symbols["lib:D"];
        assert_eq!(
            pin_map(old, new).unwrap(),
            vec![
                ("1".to_owned(), "2".to_owned()),
                ("2".to_owned(), "1".to_owned())
            ]
        );
        let r = &doc.symbols["device:resistor"];
        let lib_r = symbol("lib:R", "R", &[("1", "~", 0, -3), ("2", "~", 0, 3)]);
        assert_eq!(
            pin_map(r, &lib_r).unwrap(),
            vec![
                ("1".to_owned(), "1".to_owned()),
                ("2".to_owned(), "2".to_owned())
            ]
        );
        // A three-pin regulator: IN/GND/OUT against VI/GND/VO falls back to numbers.
        let old_reg = symbol(
            "power:7805",
            "U",
            &[("1", "IN", -6, 0), ("2", "GND", 0, 5), ("3", "OUT", 6, 0)],
        );
        let new_reg = symbol(
            "lib:L7805",
            "U",
            &[("1", "VI", -6, 0), ("2", "GND", 0, 6), ("3", "VO", 6, 0)],
        );
        assert_eq!(pin_map(&old_reg, &new_reg).unwrap().len(), 3);
        // Nothing fits: a two-pin symbol for a three-pin one.
        assert!(pin_map(&old_reg, &lib_r).is_none());
    }

    #[test]
    fn a_diode_turns_to_the_old_pins_and_keeps_its_polarity_and_connections() {
        let before = circuit();
        let map = pin_map(&before.symbols["device:diode"], &before.symbols["lib:D"]).unwrap();
        let replacements = vec![SymbolReplacement {
            sheet: 1,
            id: 10,
            symbol: "lib:D".into(),
            pins: map,
            footprint: Some("lib:D_0805_2012Metric".into()),
            any_turn: false,
        }];
        let mut editor = Editor::new(before.clone());
        editor
            .apply(EditCommand::ReplaceSymbols {
                replacements: replacements.clone(),
            })
            .unwrap();
        let after = editor.doc().clone();
        let diode = &after.sheets[0].components[0];
        assert_eq!(diode.symbol, "lib:D");
        assert_eq!(diode.footprint.as_deref(), Some("lib:D_0805_2012Metric"));
        // Turned upright with the anode on top, as before.
        let points = after.pin_points(diode);
        assert_eq!(
            points[1].y,
            Point::grid(20, 17).y,
            "anode above: {points:?}"
        );
        // The anode (now pin 2) is still on R1, the cathode (now pin 1) on R2.
        assert_eq!(net_of(&after, "D1", "2"), vec!["D1.2", "R1.2"]);
        assert_eq!(net_of(&after, "D1", "1"), vec!["D1.1", "R2.1"]);
        assert!(changed_connections(&before, &after, &replacements).is_empty());
        // One step back.
        editor.undo().unwrap();
        assert_eq!(editor.doc(), &before);
    }

    #[test]
    fn a_pin_that_would_land_on_another_wire_is_reported() {
        let mut before = circuit();
        // A wire of R3 ends where the new anode would end up (a pin in the
        // middle of a wire connects nothing, an end does).
        let sheet = Arc::make_mut(&mut before.sheets[0]);
        sheet
            .components
            .push(component(13, "device:resistor", "R3", Point::grid(10, 21)));
        sheet.wires.push(Segment {
            id: 25,
            a: Point::grid(10, 17),
            b: Point::grid(20, 17),
        });
        before.next_id = 31;
        let map = pin_map(&before.symbols["device:diode"], &before.symbols["lib:D"]).unwrap();
        let replacements = vec![SymbolReplacement {
            sheet: 1,
            id: 10,
            symbol: "lib:D".into(),
            pins: map,
            footprint: None,
            any_turn: false,
        }];
        let mut after = before.clone();
        replace_symbols(&mut after, &replacements).unwrap();
        assert_eq!(
            changed_connections(&before, &after, &replacements),
            BTreeSet::from([10])
        );
    }

    #[test]
    fn a_chip_stays_upright_even_if_its_pins_would_lie_nearer_turned() {
        // The new symbol has the supply on the other side: turned by 180
        // degrees every pin would lie on its old place.
        let old = symbol(
            "ic:old",
            "U",
            &[
                ("1", "", -4, -2),
                ("2", "", -4, 2),
                ("3", "", 4, -2),
                ("4", "", 4, 2),
            ],
        );
        let new = symbol(
            "lib:ic",
            "U",
            &[
                ("1", "", 4, 2),
                ("2", "", 4, -2),
                ("3", "", -4, 2),
                ("4", "", -4, -2),
            ],
        );
        let mut doc = Schematic::default();
        doc.symbols.insert(old.id.clone(), Arc::new(old));
        doc.symbols.insert(new.id.clone(), Arc::new(new));
        Arc::make_mut(&mut doc.sheets[0]).components =
            vec![component(10, "ic:old", "U1", Point::grid(20, 20))];
        doc.next_id = 30;
        let swap = SymbolReplacement {
            sheet: 1,
            id: 10,
            symbol: "lib:ic".into(),
            pins: (1..=4).map(|n| (n.to_string(), n.to_string())).collect(),
            footprint: None,
            any_turn: false,
        };
        let mut upright = doc.clone();
        replace_symbols(&mut upright, std::slice::from_ref(&swap)).unwrap();
        let chip = &upright.sheets[0].components[0];
        // Mirrored is fine, upside down is not.
        assert_eq!((chip.rotation, chip.mirror), (Rotation::R0, true));
    }

    #[test]
    fn an_incomplete_pin_map_is_refused() {
        let mut doc = circuit();
        let replacements = vec![SymbolReplacement {
            sheet: 1,
            id: 10,
            symbol: "lib:D".into(),
            pins: vec![("1".into(), "2".into())],
            footprint: None,
            any_turn: false,
        }];
        assert_eq!(
            replace_symbols(&mut doc, &replacements),
            Err(ReplaceError::PinMap)
        );
        let unknown = vec![SymbolReplacement {
            symbol: "lib:Nichts".into(),
            ..replacements[0].clone()
        }];
        assert!(matches!(
            replace_symbols(&mut doc, &unknown),
            Err(ReplaceError::UnknownSymbol(_))
        ));
    }
}
