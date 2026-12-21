//! Parts drawn in several units, such as the four amplifiers and the supply
//! of an LM324. Every unit is a component of its own in the drawing; those
//! with the same reference and symbol are one part. See
//! `docs/specs/multi-part-symbols.md`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::connectivity::Connectivity;
use crate::geometry::{place, Point};
use crate::model::*;
use crate::netlist::Netlist;

/// One place of a part: unit "B" of "U1".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitSlot {
    pub reference: String,
    pub unit: String,
}

/// A unit in the drawing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlacedUnit {
    pub unit: String,
    pub sheet: ElementId,
    pub id: ElementId,
}

/// A part of which units are placed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PartUnits {
    pub reference: String,
    pub symbol: String,
    pub footprint: Option<String>,
    pub placed: Vec<PlacedUnit>,
}

/// "U1" and "A" as shown: U1A, or U1.1 for a unit named by a number.
pub fn unit_reference(reference: &str, unit: Option<&str>) -> String {
    match unit {
        Some(unit) if unit.starts_with(|c: char| c.is_ascii_digit()) => {
            format!("{reference}.{unit}")
        }
        Some(unit) => format!("{reference}{unit}"),
        None => reference.to_owned(),
    }
}

/// Orders R2 before R10.
fn natural(reference: &str) -> (String, u64, String) {
    let letters = reference.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = reference[letters.len()..].parse().unwrap_or(u64::MAX);
    (letters.to_owned(), number, reference.to_owned())
}

/// The parts drawn in units, over all sheets.
pub fn parts_in_units(doc: &Schematic) -> Vec<PartUnits> {
    let mut parts: BTreeMap<(&str, &str), PartUnits> = BTreeMap::new();
    for sheet in &doc.sheets {
        for component in &sheet.components {
            let Some(unit) = &component.unit else {
                continue;
            };
            parts
                .entry((&component.reference, &component.symbol))
                .or_insert_with(|| PartUnits {
                    reference: component.reference.clone(),
                    symbol: component.symbol.clone(),
                    footprint: component.footprint.clone(),
                    placed: Vec::new(),
                })
                .placed
                .push(PlacedUnit {
                    unit: unit.clone(),
                    sheet: sheet.id,
                    id: component.id,
                });
        }
    }
    let mut out: Vec<PartUnits> = parts.into_values().collect();
    for part in &mut out {
        part.placed
            .sort_by(|a, b| (&a.unit, a.sheet, a.id).cmp(&(&b.unit, b.sheet, b.id)));
    }
    out.sort_by_key(|part| natural(&part.reference));
    out
}

/// The next free unit of the parts with this symbol, the lowest reference
/// first; None if all are complete. With a chosen footprint only parts that
/// have the same one count.
pub fn free_slot(doc: &Schematic, symbol: &SymbolDef, footprint: Option<&str>) -> Option<UnitSlot> {
    parts_in_units(doc)
        .into_iter()
        .filter(|part| part.symbol == symbol.id && !part.reference.contains('?'))
        .filter(|part| footprint.is_none() || part.footprint.as_deref() == footprint)
        .find_map(|part| {
            let free = symbol
                .units
                .iter()
                .find(|unit| part.placed.iter().all(|placed| placed.unit != unit.name))?;
            Some(UnitSlot {
                reference: part.reference,
                unit: free.name.clone(),
            })
        })
}

/// Whether two units can stand in for each other: the same group, or the same
/// kinds of pins at the same places.
pub fn alike(a: &SymbolUnit, b: &SymbolUnit) -> bool {
    if a.swap_group.is_some() && a.swap_group == b.swap_group {
        return true;
    }
    let shape = |unit: &SymbolUnit| -> Option<HashMap<Point, PinKind>> {
        let pins: HashMap<Point, PinKind> =
            unit.pins.iter().map(|pin| (pin.at, pin.kind)).collect();
        // Pins on top of each other cannot be told apart by their place.
        (pins.len() == unit.pins.len()).then_some(pins)
    };
    shape(a).is_some() && shape(a) == shape(b)
}

/// Groups units that belong to one part, also in a clip or while references
/// are handed out anew: the second "U1A" starts a part of its own.
#[derive(Default)]
pub(crate) struct PartGroups(HashMap<(String, String, String), usize>);

/// Reference, symbol and how many parts of that name came before.
pub(crate) type PartKey = (String, String, usize);

impl PartGroups {
    /// The part a component belongs to; None for a part drawn whole.
    pub(crate) fn key(&mut self, component: &Component) -> Option<PartKey> {
        let unit = component.unit.clone()?;
        let (reference, symbol) = (component.reference.clone(), component.symbol.clone());
        let count = self
            .0
            .entry((reference.clone(), symbol.clone(), unit))
            .or_default();
        let index = *count;
        *count += 1;
        Some((reference, symbol, index))
    }
}

/// Copies what belongs to the whole part from one unit to the others.
pub(crate) fn share_fields(doc: &mut Schematic, source: ElementId) {
    let Some(source) = find(doc, source).cloned() else {
        return;
    };
    if source.unit.is_none() {
        return;
    }
    for sheet in &mut doc.sheets {
        let same = |c: &Component| {
            c.unit.is_some()
                && c.id != source.id
                && c.reference == source.reference
                && c.symbol == source.symbol
        };
        if !sheet.components.iter().any(same) {
            continue;
        }
        for component in &mut Arc::make_mut(sheet).components {
            if same(component) {
                component.value.clone_from(&source.value);
                component.footprint.clone_from(&source.footprint);
                component.datasheet.clone_from(&source.datasheet);
                component.manufacturer.clone_from(&source.manufacturer);
                component.part_number.clone_from(&source.part_number);
            }
        }
    }
}

pub(crate) fn find(doc: &Schematic, id: ElementId) -> Option<&Component> {
    doc.sheets
        .iter()
        .flat_map(|sheet| &sheet.components)
        .find(|component| component.id == id)
}

/// The places (in the wide symbol) of the units: how far each one lies from
/// its own origin. None where the symbol's own drawing does not hold the
/// units as they are.
fn offsets(symbol: &SymbolDef) -> Option<Vec<Point>> {
    let wide: HashMap<&str, Point> = symbol
        .pins
        .iter()
        .map(|pin| (pin.number.as_str(), pin.at))
        .collect();
    let mut uses: HashMap<&str, usize> = HashMap::new();
    for pin in symbol.units.iter().flat_map(|unit| &unit.pins) {
        *uses.entry(pin.number.as_str()).or_default() += 1;
    }
    symbol
        .units
        .iter()
        .map(|unit| {
            // Pins that several units show are drawn once in the wide symbol.
            let own: Vec<&PinDef> = unit
                .pins
                .iter()
                .filter(|pin| uses.get(pin.number.as_str()) == Some(&1))
                .collect();
            let pins: Vec<&PinDef> = if own.is_empty() {
                unit.pins.iter().collect()
            } else {
                own
            };
            let mut found: Option<Point> = None;
            for pin in pins {
                let at = wide.get(pin.number.as_str())?;
                let offset = Point::new(at.x - pin.at.x, at.y - pin.at.y);
                if found.is_some_and(|other| other != offset) {
                    return None;
                }
                found = Some(offset);
            }
            found
        })
        .collect()
}

/// Why a part drawn whole stays as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitRefusal {
    /// The symbol has no units, or the part is in units already.
    NoUnits,
    /// The whole drawing does not hold the units as they are.
    Drawing,
    /// The connections would not stay the same.
    Connections,
}

/// Draws a part that stands as one wide symbol in its units instead. Every
/// pin stays where it is, so that the wires fit. The document is unchanged
/// when the part is refused.
pub fn split(doc: &mut Schematic, sheet: ElementId, id: ElementId) -> Result<(), SplitRefusal> {
    let component = doc
        .sheet(sheet)
        .and_then(|sheet| sheet.components.iter().find(|c| c.id == id))
        .filter(|component| component.unit.is_none())
        .cloned()
        .ok_or(SplitRefusal::NoUnits)?;
    let symbol = doc
        .symbols
        .get(&component.symbol)
        .filter(|symbol| !symbol.units.is_empty())
        .cloned()
        .ok_or(SplitRefusal::NoUnits)?;
    let offsets = offsets(&symbol).ok_or(SplitRefusal::Drawing)?;

    let mut trial = doc.clone();
    let mut units = Vec::with_capacity(symbol.units.len());
    for (index, (unit, offset)) in symbol.units.iter().zip(offsets).enumerate() {
        let mut one = component.clone();
        // The first unit keeps the id, and with it what refers to the part.
        if index > 0 {
            one.id = trial.next_id;
            trial.next_id += 1;
        }
        one.unit = Some(unit.name.clone());
        one.at = place(offset, component.at, component.rotation, component.mirror);
        one.reference_at = None;
        one.value_at = None;
        units.push(one);
    }
    if let Some(target) = trial.sheets.iter_mut().find(|s| s.id == sheet) {
        let target = Arc::make_mut(target);
        if let Some(position) = target.components.iter().position(|c| c.id == id) {
            target.components.splice(position..=position, units);
        }
    }
    let nets = |doc: &Schematic| -> HashSet<Vec<(String, String)>> {
        Netlist::build(doc, &Connectivity::analyze(doc))
            .nets
            .into_iter()
            .map(|net| {
                let mut nodes: Vec<(String, String)> = net
                    .nodes
                    .into_iter()
                    .map(|node| (node.reference, node.pin))
                    .collect();
                nodes.sort();
                nodes
            })
            .collect()
    };
    if nets(doc) != nets(&trial) {
        return Err(SplitRefusal::Connections);
    }
    *doc = trial;
    Ok(())
}
