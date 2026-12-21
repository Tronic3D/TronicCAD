//! Moving an older project onto the TronicCAD library: its built-in and
//! project symbols are swapped for symbols of the library, with their
//! connections kept (`tronic_schematic::replace`). The interface shows the
//! plan first; nothing changes before "Umstellen".

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use tauri::State;
use tronic_schematic::replace::{changed_connections, pin_map, unit_fits, SymbolReplacement};
use tronic_schematic::units::{split, SplitRefusal};
use tronic_schematic::{EditCommand, Editor, ElementId, Schematic, SymbolDef, SymbolKind};

use crate::error::CommandError;
use crate::AppState;

/// The symbol of the TronicCAD library that stands for a built-in one.
fn library_name(builtin: &str) -> Option<&'static str> {
    Some(match builtin {
        "device:resistor" => "R",
        "device:capacitor" => "C",
        "device:capacitor_polarized" => "C_Polarized",
        "device:inductor" => "L",
        "device:diode" => "D",
        "device:diode_zener" => "D_Zener",
        "device:diode_schottky" => "D_Schottky",
        "device:diode_tvs" => "D_TVS",
        "device:led" => "LED",
        "device:photodiode" => "D_Photo",
        "device:npn" => "Q_NPN_BEC",
        "device:pnp" => "Q_PNP_BEC",
        "device:nmos" => "Q_NMOS_GSD",
        "device:pmos" => "Q_PMOS_GSD",
        "device:phototransistor" => "Q_Photo_NPN",
        "device:potentiometer" => "R_Potentiometer",
        "device:trimmer" => "R_Potentiometer_Trim",
        "device:shunt" => "R_Shunt",
        "device:fuse" => "Fuse",
        "device:varistor" => "Varistor",
        "device:thermistor_ntc" => "Thermistor_NTC",
        "device:thermistor_ptc" => "Thermistor_PTC",
        "device:ferrite_bead" => "FerriteBead",
        "device:crystal" => "Crystal",
        "device:battery" => "Battery",
        "device:cell" => "Battery_Cell",
        "device:buzzer" => "Buzzer",
        "device:speaker" => "Speaker",
        "device:microphone" => "Microphone",
        "device:motor_dc" => "Motor_DC",
        "device:lamp" => "Lamp",
        "device:diac" => "DIAC",
        "device:antenna" => "Antenna",
        "device:transformer" => "Transformer_1P_1S",
        "switch:push" => "SW_Push",
        "switch:spst" => "SW_SPST",
        "switch:spdt" => "SW_SPDT",
        "timer:ne555" => "NE555P",
        "power:7805" => "L7805",
        "analog:lm358" => "LM358",
        "analog:lm324" => "LM324",
        "analog:lm393" => "LM393",
        "analog:lm386" => "LM386",
        "logic:74hc595" => "74HC595",
        _ => return None,
    })
}

/// Symbols that stay as they are: those of a library, supply symbols and
/// the sources of the simulation.
fn stays(symbol: &SymbolDef) -> bool {
    symbol.kind == SymbolKind::SupplyPort
        || ["lib:", "own:", "kicad:", "sim:", "supply:"]
            .iter()
            .any(|prefix| symbol.id.starts_with(prefix))
}

/// A library symbol proposed or chosen for an old one, and how its pins fit.
#[derive(Debug, Serialize)]
pub struct MigrationTarget {
    pub symbol: String,
    pub name: String,
    pub description: String,
    /// Old pin number → new pin number; empty when the pins do not fit.
    pub pins: Vec<(String, String)>,
    /// The pins are numbered differently: the footprint changes with it.
    pub renumbered: bool,
    /// For the preview.
    pub definition: SymbolDef,
}

/// One symbol of the project that can move to the library.
#[derive(Debug, Serialize)]
pub struct MigrationGroup {
    pub symbol: String,
    pub name: String,
    pub references: Vec<String>,
    pub target: Option<MigrationTarget>,
    /// The proposal only follows the name of a project symbol: shown, but
    /// not ticked from the start.
    pub guessed: bool,
    /// The old symbol, for the preview.
    pub definition: SymbolDef,
    /// The symbol stays, but its units are drawn one by one: U1A, U1B. Only
    /// on the user's wish, so never ticked from the start.
    pub split: bool,
}

fn target(old: &SymbolDef, new: &SymbolDef) -> MigrationTarget {
    let pins = pin_map(old, new).unwrap_or_default();
    MigrationTarget {
        symbol: new.id.clone(),
        name: new.name.clone(),
        description: new.description.clone(),
        renumbered: pins.iter().any(|(from, to)| from != to),
        pins,
        definition: new.clone(),
    }
}

fn plan_of(state: &AppState, doc: &Schematic) -> Result<Vec<MigrationGroup>, CommandError> {
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for sheet in &doc.sheets {
        for component in &sheet.components {
            if doc
                .symbols
                .get(&component.symbol)
                .is_some_and(|symbol| !stays(symbol))
            {
                groups
                    .entry(component.symbol.clone())
                    .or_default()
                    .push(component.reference.clone());
            }
        }
    }
    let mut out = Vec::new();
    for (id, mut references) in groups {
        let Some(old) = doc.symbols.get(&id) else {
            continue;
        };
        references.sort_by_key(|reference| crate::editors::reference_key(reference));
        // A project symbol named like a built-in one ("lfs:diode") gets the
        // same proposal; whether its pins fit is checked as for any other.
        let named = id
            .split_once(':')
            .and_then(|(_, name)| library_name(&format!("device:{name}")));
        let guessed = library_name(&id).is_none() && named.is_some();
        let proposal = match library_name(&id).or(named) {
            Some(name) => crate::base_library::symbol(state, &crate::base_library::id(name))?,
            None => None,
        };
        out.push(MigrationGroup {
            symbol: id.clone(),
            name: old.name.clone(),
            references,
            target: proposal.map(|new| target(old, &new)),
            guessed,
            definition: (**old).clone(),
            split: false,
        });
    }
    out.extend(split_groups(state, doc)?);
    Ok(out)
}

/// The symbol of a part drawn whole, with the units of the library. The
/// project's copy may be from before the library knew them.
fn symbol_with_units(
    state: &AppState,
    symbol: &SymbolDef,
) -> Result<Option<SymbolDef>, CommandError> {
    if !symbol.units.is_empty() {
        return Ok(Some(symbol.clone()));
    }
    if symbol.pins.len() < 2 || !symbol.id.starts_with(crate::base_library::PREFIX) {
        return Ok(None);
    }
    let found = crate::base_library::symbol(state, &symbol.id)?;
    Ok(found.and_then(|found| crate::schematic::with_units(symbol, &found)))
}

/// Parts that stand as one wide symbol and could be drawn in their units.
fn split_groups(state: &AppState, doc: &Schematic) -> Result<Vec<MigrationGroup>, CommandError> {
    let mut whole: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for component in doc.sheets.iter().flat_map(|sheet| &sheet.components) {
        if component.unit.is_none() {
            whole
                .entry(&component.symbol)
                .or_default()
                .push(component.reference.clone());
        }
    }
    let mut out = Vec::new();
    for (id, mut references) in whole {
        let Some(old) = doc.symbols.get(id).filter(|symbol| stays(symbol)) else {
            continue;
        };
        let Some(new) = symbol_with_units(state, old)? else {
            continue;
        };
        references.sort_by_key(|reference| crate::editors::reference_key(reference));
        out.push(MigrationGroup {
            symbol: id.to_owned(),
            name: old.name.clone(),
            references,
            target: Some(target(old, &new)),
            guessed: false,
            definition: (**old).clone(),
            split: true,
        });
    }
    Ok(out)
}

/// How many parts of the open project use a symbol that is not from a
/// library: the hint on opening. Needs no library.
#[tauri::command(async)]
pub fn migration_count(state: State<'_, AppState>) -> Result<usize, CommandError> {
    state.with_session(|session| {
        let doc = session.schematic();
        Ok(doc
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.components)
            .filter(|component| {
                doc.symbols
                    .get(&component.symbol)
                    .is_some_and(|symbol| !stays(symbol))
            })
            .count())
    })
}

/// The symbols of the open project that can move to the TronicCAD library,
/// with a proposal where there is one. Empty for a project that uses only
/// library parts.
#[tauri::command(async)]
pub fn migration_plan(state: State<'_, AppState>) -> Result<Vec<MigrationGroup>, CommandError> {
    if crate::base_library::index(&state).is_none() {
        return Err(CommandError::new("library.notReady"));
    }
    let doc = state.with_session(|session| Ok(session.schematic().clone()))?;
    plan_of(&state, &doc)
}

/// How a symbol of the library chosen by hand fits an old one.
#[tauri::command(async)]
pub fn migration_check(
    state: State<'_, AppState>,
    old: String,
    new: String,
) -> Result<MigrationTarget, CommandError> {
    let doc = state.with_session(|session| Ok(session.schematic().clone()))?;
    let old_symbol = doc
        .symbols
        .get(&old)
        .ok_or_else(|| CommandError::new("schematic.unknownSymbol").with("symbol", &old))?;
    let new_symbol = crate::base_library::symbol(&state, &new)?
        .ok_or_else(|| CommandError::new("schematic.unknownSymbol").with("symbol", &new))?;
    Ok(target(old_symbol, &new_symbol))
}

/// An old symbol and the library symbol it becomes.
#[derive(Debug, Deserialize)]
pub struct MigrationChoice {
    pub old: String,
    pub new: String,
}

/// A part that kept its old symbol, and why.
#[derive(Debug, Serialize)]
pub struct MigrationKept {
    pub reference: String,
    /// "pins": the pins do not fit; "connections": the new pins would touch
    /// other nets; "units": the new symbol has no such unit; "drawing": the
    /// wide symbol does not show its units as they are.
    pub reason: &'static str,
}

#[derive(Debug, Serialize)]
pub struct MigrationReport {
    pub replaced: Vec<String>,
    pub kept: Vec<MigrationKept>,
    /// Parts whose footprint no longer fits the new pin numbers and must be
    /// assigned again.
    pub footprint_cleared: Vec<String>,
    /// Parts now drawn in their units.
    pub split: Vec<String>,
}

/// Reference and symbol of a part drawn in units; none for a part in one piece.
type PartName<'a> = Option<(&'a str, &'a str)>;

/// The footprint of a part after its pins were renumbered: the same package
/// of the library where one is known (a diode's chip:0805 becomes
/// D_0805_2012Metric, whose pad 1 is the cathode as in the new symbol).
fn renumbered_footprint(
    old: Option<&str>,
    new_symbol: &str,
    has: impl Fn(&str) -> bool,
) -> Option<String> {
    let old = old?;
    let led = new_symbol.starts_with("LED");
    let candidates: Vec<String> = if let Some(size) = old.strip_prefix("chip:") {
        let metric = match size {
            "0201" => "0603",
            "0402" => "1005",
            "0603" => "1608",
            "0805" => "2012",
            "1206" => "3216",
            _ => return None,
        };
        vec![format!(
            "{}_{size}_{metric}Metric",
            if led { "LED" } else { "D" }
        )]
    } else {
        match old {
            "led:3mm" => vec!["LED_D3.0mm".to_owned()],
            "led:5mm" => vec!["LED_D5.0mm".to_owned()],
            "axial:do41" if !led => vec!["D_DO-41_SOD81_P10.16mm_Horizontal".to_owned()],
            _ => Vec::new(),
        }
    };
    candidates
        .into_iter()
        .map(|name| crate::base_library::id(&name))
        .find(|id| has(id))
}

/// The swaps that keep every connection, and the parts left out. One part
/// after the other: a part is taken only if, together with those taken
/// before, all nets stay as they were (the same command as the real swap,
/// wires merged as they will be). So a part whose new pins would touch a
/// foreign wire does not hold back the parts it shares a net with.
pub(crate) fn keeping_connections(
    doc: &Schematic,
    replacements: Vec<SymbolReplacement>,
) -> Result<(Vec<SymbolReplacement>, Vec<u64>), CommandError> {
    let mut accepted: Vec<SymbolReplacement> = Vec::new();
    let mut refused = Vec::new();
    // The units of one part change together or not at all.
    let part_of: BTreeMap<ElementId, (&str, &str)> = doc
        .sheets
        .iter()
        .flat_map(|sheet| &sheet.components)
        .filter(|component| component.unit.is_some())
        .map(|c| (c.id, (c.reference.as_str(), c.symbol.as_str())))
        .collect();
    let mut groups: Vec<(PartName, Vec<SymbolReplacement>)> = Vec::new();
    for replacement in replacements {
        let part = part_of.get(&replacement.id).copied();
        match groups
            .iter_mut()
            .find(|(p, _)| part.is_some() && *p == part)
        {
            Some((_, group)) => group.push(replacement),
            None => groups.push((part, vec![replacement])),
        }
    }
    for (_, group) in groups {
        // Upright first; turned to the old pins only where that is the one
        // way to keep the connections.
        let mut fits = false;
        for any_turn in [false, true] {
            let mut candidate = accepted.clone();
            candidate.extend(group.iter().cloned().map(|replacement| SymbolReplacement {
                any_turn,
                ..replacement
            }));
            let mut editor = Editor::new(doc.clone());
            editor.apply(EditCommand::ReplaceSymbols {
                replacements: candidate.clone(),
            })?;
            if changed_connections(doc, editor.doc(), &candidate).is_empty() {
                accepted = candidate;
                fits = true;
                break;
            }
        }
        if !fits {
            refused.extend(group.iter().map(|replacement| replacement.id));
        }
    }
    Ok((accepted, refused))
}

/// Swaps the symbols as chosen, in one step to undo. Parts whose pins do not
/// fit, or whose new pins would touch other nets, keep their old symbol.
#[tauri::command(async)]
pub fn migration_apply(
    state: State<'_, AppState>,
    choices: Vec<MigrationChoice>,
) -> Result<MigrationReport, CommandError> {
    migration_apply_in(&state, choices)
}

fn migration_apply_in(
    state: &AppState,
    choices: Vec<MigrationChoice>,
) -> Result<MigrationReport, CommandError> {
    // The same symbol again: its parts are drawn in their units.
    let (splits, choices): (Vec<_>, Vec<_>) = choices.into_iter().partition(|c| c.old == c.new);
    let doc = state.with_session(|session| Ok(session.schematic().clone()))?;
    let base = crate::base_library::index(state);
    let has = |id: &str| base.as_ref().is_some_and(|base| base.has_footprint(id));
    let mut symbols: BTreeMap<String, SymbolDef> = BTreeMap::new();
    for choice in &choices {
        if let Some(symbol) = crate::base_library::symbol(state, &choice.new)? {
            symbols.insert(choice.old.clone(), symbol);
        }
    }

    let mut report = MigrationReport {
        replaced: Vec::new(),
        kept: Vec::new(),
        footprint_cleared: Vec::new(),
        split: Vec::new(),
    };
    let mut replacements = Vec::new();
    let mut references: BTreeMap<u64, String> = BTreeMap::new();
    for sheet in &doc.sheets {
        for component in &sheet.components {
            let (Some(new), Some(old)) = (
                symbols.get(&component.symbol),
                doc.symbols.get(&component.symbol),
            ) else {
                continue;
            };
            let Some(pins) = pin_map(old, new) else {
                report.kept.push(MigrationKept {
                    reference: component.reference.clone(),
                    reason: "pins",
                });
                continue;
            };
            if !unit_fits(component, old, new, &pins) {
                report.kept.push(MigrationKept {
                    reference: component.shown_reference(),
                    reason: "units",
                });
                continue;
            }
            let effective = component
                .footprint
                .clone()
                .or_else(|| old.part.footprint.clone());
            let footprint = if pins.iter().all(|(from, to)| from == to) {
                effective
            } else {
                let found = renumbered_footprint(effective.as_deref(), &new.name, has);
                if found.is_none() {
                    report.footprint_cleared.push(component.reference.clone());
                }
                found
            };
            references.insert(component.id, component.reference.clone());
            replacements.push(SymbolReplacement {
                sheet: sheet.id,
                id: component.id,
                symbol: new.id.clone(),
                pins,
                footprint,
                any_turn: false,
            });
        }
    }

    // Try the swap on a copy; parts whose connections would change stay out.
    let mut trial = doc.clone();
    for symbol in symbols.values() {
        trial
            .symbols
            .insert(symbol.id.clone(), std::sync::Arc::new(symbol.clone()));
    }
    let (replacements, refused) = keeping_connections(&trial, replacements)?;
    for id in refused {
        if let Some(reference) = references.get(&id) {
            report.kept.push(MigrationKept {
                reference: reference.clone(),
                reason: "connections",
            });
        }
    }
    let kept: BTreeSet<&str> = report.kept.iter().map(|k| k.reference.as_str()).collect();
    report
        .footprint_cleared
        .retain(|reference| !kept.contains(reference.as_str()));
    report.replaced = replacements
        .iter()
        .filter_map(|replacement| references.get(&replacement.id).cloned())
        .collect();
    let used: BTreeSet<String> = replacements.iter().map(|r| r.symbol.clone()).collect();
    let mut whole: Vec<SymbolDef> = Vec::new();
    for choice in &splits {
        if let Some(symbol) = doc.symbols.get(&choice.old) {
            whole.extend(symbol_with_units(state, symbol)?);
        }
    }
    if replacements.is_empty() && whole.is_empty() {
        return Ok(report);
    }
    state.with_session(|session| {
        // Worked out on a copy, so that swap and split are one undo step.
        let mut editor = Editor::new(session.schematic().clone());
        editor.add_symbols(
            symbols
                .values()
                .filter(|symbol| used.contains(&symbol.id))
                .cloned()
                .chain(whole.iter().cloned()),
        );
        if !replacements.is_empty() {
            editor.apply(EditCommand::ReplaceSymbols { replacements })?;
        }
        let mut changed = editor.doc().clone();
        let parts: Vec<(ElementId, ElementId, String)> = changed
            .sheets
            .iter()
            .flat_map(|sheet| sheet.components.iter().map(move |c| (sheet.id, c)))
            .filter(|(_, c)| c.unit.is_none() && whole.iter().any(|symbol| symbol.id == c.symbol))
            .map(|(sheet, c)| (sheet, c.id, c.reference.clone()))
            .collect();
        for (sheet, id, reference) in parts {
            match split(&mut changed, sheet, id) {
                Ok(()) => report.split.push(reference),
                Err(refusal) => report.kept.push(MigrationKept {
                    reference,
                    reason: match refusal {
                        SplitRefusal::Connections => "connections",
                        SplitRefusal::NoUnits | SplitRefusal::Drawing => "drawing",
                    },
                }),
            }
        }
        if report.replaced.is_empty() && report.split.is_empty() {
            return Ok(());
        }
        session.commit_schematic(changed);
        Ok(())
    })?;
    Ok(report)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_renumbered_diode_gets_the_same_package_of_the_library() {
        let has = |id: &str| ["lib:D_0805_2012Metric", "lib:LED_D5.0mm"].contains(&id);
        assert_eq!(
            renumbered_footprint(Some("chip:0805"), "D", has).as_deref(),
            Some("lib:D_0805_2012Metric")
        );
        assert_eq!(
            renumbered_footprint(Some("led:5mm"), "LED", has).as_deref(),
            Some("lib:LED_D5.0mm")
        );
        // Not in the library, or a footprint kept in the project: none.
        assert_eq!(renumbered_footprint(Some("chip:0805"), "LED", has), None);
        assert_eq!(renumbered_footprint(Some("lfs:sma"), "D", has), None);
        assert_eq!(renumbered_footprint(None, "D", has), None);
    }

    /// A symbol from (number, name, x, y) in grid steps.
    fn symbol(id: &str, pins: &[(&str, &str, i64, i64)]) -> SymbolDef {
        let pins: Vec<serde_json::Value> = pins
            .iter()
            .map(|(number, name, x, y)| {
                serde_json::json!({"number": number, "name": name, "kind": "passive",
                    "at": tronic_schematic::Point::grid(*x, *y), "direction": "left", "length": 2_540_000})
            })
            .collect();
        serde_json::from_value(serde_json::json!({
            "id": id, "name": id, "category": "test", "reference_prefix": "X",
            "graphics": [], "pins": pins,
            "provenance": {"source": "test", "author": "", "license": "", "reviewed": false}
        }))
        .unwrap()
    }

    #[test]
    fn a_part_that_would_touch_a_foreign_wire_does_not_hold_back_its_neighbour() {
        use tronic_schematic::{Component, Point, Rotation, Segment};
        let old = symbol("device:resistor", &[("1", "", 0, -4), ("2", "", 0, 4)]);
        let new = symbol("lib:R", &[("1", "", 0, -3), ("2", "", 0, 3)]);
        // U1's new pin 2 lies 4 steps further out, on the end of R2's wire;
        // R1 shares a net with U1's pin 1.
        let old_u = symbol("timer:x", &[("1", "", -4, 0), ("2", "", 4, 0)]);
        let new_u = symbol("lib:X", &[("1", "", 0, 0), ("2", "", 8, 0)]);
        let mut doc = Schematic::default();
        for s in [old, new, old_u, new_u] {
            doc.symbols.insert(s.id.clone(), std::sync::Arc::new(s));
        }
        let part = |id, symbol: &str, reference: &str, at| Component {
            id,
            symbol: symbol.into(),
            reference: reference.into(),
            value: "x".into(),
            at,
            rotation: Rotation::R0,
            mirror: false,
            footprint: None,
            datasheet: None,
            manufacturer: None,
            part_number: None,
            reference_at: None,
            value_at: None,
            unit: None,
            alternate: false,
        };
        let sheet = std::sync::Arc::make_mut(&mut doc.sheets[0]);
        sheet.components = vec![
            part(10, "device:resistor", "R1", Point::grid(0, -20)),
            part(11, "timer:x", "U1", Point::grid(0, 0)),
            part(12, "device:resistor", "R2", Point::grid(12, 4)),
        ];
        let wire = |id, a: (i64, i64), b: (i64, i64)| Segment {
            id,
            a: Point::grid(a.0, a.1),
            b: Point::grid(b.0, b.1),
        };
        sheet.wires = vec![
            // R1 pin 2 to U1 pin 1.
            wire(20, (0, -16), (0, -10)),
            wire(21, (0, -10), (-4, -10)),
            wire(22, (-4, -10), (-4, 0)),
            // U1 pin 2 to a wire end, R2 pin 1 to a wire ending at (8, 0).
            wire(23, (4, 0), (4, 4)),
            wire(24, (8, 0), (12, 0)),
        ];
        doc.next_id = 30;
        let swap = |id, symbol: &str| SymbolReplacement {
            sheet: 1,
            id,
            symbol: symbol.into(),
            pins: vec![("1".into(), "1".into()), ("2".into(), "2".into())],
            footprint: None,
            any_turn: false,
        };
        let (taken, refused) =
            keeping_connections(&doc, vec![swap(11, "lib:X"), swap(10, "lib:R")]).unwrap();
        assert_eq!(refused, vec![11]);
        assert_eq!(taken.iter().map(|r| r.id).collect::<Vec<_>>(), vec![10]);
    }

    #[test]
    fn a_wide_part_is_split_only_when_chosen_and_in_one_step() {
        use tronic_schematic::{EditCommand, Point, Rotation};
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::for_tests().unwrap();
        let session = tronic_project::ProjectSession::create(
            &dir.path().join("Projekt.tronic"),
            "Projekt",
            "",
        )
        .unwrap();
        *crate::locked(&state.session).unwrap() = Some(session);
        let mut dual = symbol("own:dual", &[("1", "", 0, 0), ("2", "", 20, 0)]);
        let units = [("A", "1"), ("B", "2")].map(|(name, number)| {
            let pins: Vec<_> = dual
                .pins
                .iter()
                .filter(|pin| pin.number == number)
                .cloned()
                .map(|mut pin| {
                    pin.at = Point::grid(0, 0);
                    pin
                })
                .collect();
            tronic_schematic::SymbolUnit {
                name: name.to_owned(),
                swap_group: None,
                graphics: Vec::new(),
                pins,
                alternate: None,
            }
        });
        dual.units = units.to_vec();
        state
            .with_session(|session| {
                session.add_symbols([dual]);
                session.apply(EditCommand::PlaceComponent {
                    sheet: 1,
                    symbol: "own:dual".to_owned(),
                    at: Point::grid(0, 0),
                    rotation: Rotation::R0,
                    mirror: false,
                    footprint: None,
                    slot: None,
                })?;
                // As an older version drew it: the whole symbol in one place.
                let mut doc = session.schematic().clone();
                std::sync::Arc::make_mut(&mut doc.sheets[0]).components[0].unit = None;
                session.commit_schematic(doc);
                Ok(())
            })
            .unwrap();
        let drawn = || {
            state
                .with_session(|session| {
                    let doc = session.schematic();
                    Ok(doc.sheets[0]
                        .components
                        .iter()
                        .map(|c| (c.shown_reference(), doc.pins_of(c)[0].number.clone()))
                        .collect::<Vec<_>>())
                })
                .unwrap()
        };
        let before = drawn();
        let groups = state
            .with_session(|session| Ok(session.schematic().clone()))
            .and_then(|doc| plan_of(&state, &doc))
            .unwrap();
        assert_eq!(groups.len(), 1);
        assert!(groups[0].split);
        assert_eq!(groups[0].references, ["X1"]);

        let choice = MigrationChoice {
            old: "own:dual".to_owned(),
            new: "own:dual".to_owned(),
        };
        let report = migration_apply_in(&state, vec![choice]).unwrap();
        assert_eq!(report.split, ["X1"]);
        assert!(report.kept.is_empty());
        assert_eq!(
            drawn(),
            [
                ("X1A".to_owned(), "1".to_owned()),
                ("X1B".to_owned(), "2".to_owned())
            ]
        );
        state
            .with_session(|session| {
                session.undo()?;
                Ok(())
            })
            .unwrap();
        assert_eq!(drawn(), before);
    }

    #[test]
    fn built_in_symbols_have_a_library_counterpart() {
        assert_eq!(library_name("device:led"), Some("LED"));
        assert_eq!(library_name("lfs:nmos"), None);
    }
}
