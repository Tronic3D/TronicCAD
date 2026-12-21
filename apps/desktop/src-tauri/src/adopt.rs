//! "Edit as own part": after a symbol or footprint of a library was saved as
//! a copy in one of the user's libraries, the open project moves onto the
//! copy. Every part that used the original then uses the copy, in one step
//! to undo; connections are kept as when older projects move onto the
//! library (see `migration`).

use serde::Serialize;
use tauri::State;
use tronic_schematic::replace::{pin_map, unit_fits, SymbolReplacement};
use tronic_schematic::{EditCommand, FootprintAssignment};

use crate::error::CommandError;
use crate::migration::{keeping_connections, MigrationKept};
use crate::AppState;

/// Which parts of the project now use the copy, and which kept the original.
#[derive(Debug, Serialize)]
pub struct AdoptReport {
    pub replaced: Vec<String>,
    pub kept: Vec<MigrationKept>,
}

/// A copy must be one of the user's own parts, not the original again.
fn check_pair(from: &str, to: &str) -> Result<(), CommandError> {
    if from.trim().is_empty() || from == to || !to.starts_with("own:") {
        return Err(CommandError::new("adopt.notOwn").with("id", to));
    }
    Ok(())
}

pub(crate) fn adopt_symbol_in(
    state: &AppState,
    from: &str,
    to: &str,
) -> Result<AdoptReport, CommandError> {
    check_pair(from, to)?;
    let new = crate::editors::symbol_editor_load_in(state, to)?
        .filter(|edited| edited.is_own())
        .map(crate::editors::EditedSymbol::into_symbol)
        .ok_or_else(|| CommandError::new("schematic.unknownSymbol").with("symbol", to))?;
    let doc = state.with_session(|session| Ok(session.schematic().clone()))?;
    let Some(old) = doc.symbols.get(from).cloned() else {
        return Ok(AdoptReport {
            replaced: Vec::new(),
            kept: Vec::new(),
        });
    };

    let mut report = AdoptReport {
        replaced: Vec::new(),
        kept: Vec::new(),
    };
    let mut replacements = Vec::new();
    let mut references = std::collections::BTreeMap::new();
    for sheet in &doc.sheets {
        for component in sheet.components.iter().filter(|c| c.symbol == from) {
            let Some(pins) = pin_map(&old, &new) else {
                report.kept.push(MigrationKept {
                    reference: component.reference.clone(),
                    reason: "pins",
                });
                continue;
            };
            if !unit_fits(component, &old, &new, &pins) {
                report.kept.push(MigrationKept {
                    reference: component.shown_reference(),
                    reason: "units",
                });
                continue;
            }
            // The part keeps the footprint it has now, chosen or the symbol's own.
            let footprint = component
                .footprint
                .clone()
                .or_else(|| old.part.footprint.clone());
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

    let mut trial = doc.clone();
    trial
        .symbols
        .insert(new.id.clone(), std::sync::Arc::new(new.clone()));
    let (replacements, refused) = keeping_connections(&trial, replacements)?;
    for id in refused {
        if let Some(reference) = references.get(&id) {
            report.kept.push(MigrationKept {
                reference: reference.clone(),
                reason: "connections",
            });
        }
    }
    if replacements.is_empty() {
        return Ok(report);
    }
    report.replaced = replacements
        .iter()
        .filter_map(|replacement| references.get(&replacement.id).cloned())
        .collect();
    report.replaced.sort();
    report.replaced.dedup();
    state.with_session(|session| {
        session.add_symbols([new]);
        session.apply(EditCommand::ReplaceSymbols { replacements })?;
        Ok(())
    })?;
    Ok(report)
}

/// Moves every part of the open project that uses symbol `from` onto the
/// user's copy `to`, as one undo step.
#[tauri::command(async)]
pub fn adopt_symbol(
    state: State<'_, AppState>,
    from: String,
    to: String,
) -> Result<AdoptReport, CommandError> {
    adopt_symbol_in(&state, &from, &to)
}

pub(crate) fn adopt_footprint_in(
    state: &AppState,
    from: &str,
    to: &str,
) -> Result<AdoptReport, CommandError> {
    check_pair(from, to)?;
    let find = crate::sources::finder_with(state, false)?;
    if find(to).is_none() {
        return Err(CommandError::new("designer.unknownFootprint").with("id", to));
    }
    let doc = state.with_session(|session| Ok(session.schematic().clone()))?;
    let mut assignments = Vec::new();
    let mut replaced = Vec::new();
    for sheet in &doc.sheets {
        for component in &sheet.components {
            let effective = component.footprint.as_deref().or_else(|| {
                doc.symbols
                    .get(&component.symbol)
                    .and_then(|symbol| symbol.part.footprint.as_deref())
            });
            if effective == Some(from) {
                assignments.push(FootprintAssignment {
                    sheet: sheet.id,
                    id: component.id,
                    footprint: Some(to.to_owned()),
                });
                replaced.push(component.reference.clone());
            }
        }
    }
    if !assignments.is_empty() {
        state.with_session(|session| {
            session.apply(EditCommand::AssignFootprints { assignments })?;
            Ok(())
        })?;
    }
    replaced.sort();
    replaced.dedup();
    Ok(AdoptReport {
        replaced,
        kept: Vec::new(),
    })
}

/// Moves every part of the open project whose footprint is `from` onto the
/// user's copy `to`, as one undo step. The board follows at the next
/// comparison with the schematic, as after the assignment.
#[tauri::command(async)]
pub fn adopt_footprint(
    state: State<'_, AppState>,
    from: String,
    to: String,
) -> Result<AdoptReport, CommandError> {
    adopt_footprint_in(&state, &from, &to)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::editors::{
        footprint_editor_save_in, symbol_editor_load_in, symbol_editor_save_in, FootprintSpec,
        SymbolSpec,
    };
    use crate::locked;
    use tronic_project::ProjectSession;
    use tronic_schematic::{Point, Rotation};

    struct Setup {
        state: AppState,
        _dir: tempfile::TempDir,
    }

    /// A project with two resistors, R1 with footprint `chip:0805`, R2 with `chip:0603`.
    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let mut state = AppState::for_tests().unwrap();
        state.data_directory = Some(dir.path().join("data"));
        state.library_home = Some(dir.path().join("Bibliotheken").join("Eigene"));
        let session =
            ProjectSession::create(&dir.path().join("Projekt.tronic"), "Projekt", "").unwrap();
        *locked(&state.session).unwrap() = Some(session);
        let resistor = symbol_editor_load_in(&state, "device:resistor")
            .unwrap()
            .unwrap()
            .into_symbol();
        state
            .with_session(|session| {
                let sheet = session.schematic().sheets[0].id;
                session.add_symbols([resistor]);
                for (x, footprint) in [(0, Some("chip:0805")), (10, Some("chip:0603"))] {
                    session.apply(EditCommand::PlaceComponent {
                        sheet,
                        symbol: "device:resistor".to_owned(),
                        at: Point::grid(x, 0),
                        rotation: Rotation::R0,
                        mirror: false,
                        footprint: footprint.map(str::to_owned),
                        slot: None,
                    })?;
                }
                Ok(())
            })
            .unwrap();
        Setup { state, _dir: dir }
    }

    /// The resistor saved as one's own under `name`; `renumber` gives its
    /// pins other numbers and names, so that they no longer fit.
    fn own_resistor(state: &AppState, name: &str, renumber: bool) -> String {
        let resistor = symbol_editor_load_in(state, "device:resistor")
            .unwrap()
            .unwrap()
            .into_symbol();
        let mut pins = serde_json::to_value(&resistor.pins).unwrap();
        if renumber {
            for (index, pin) in pins.as_array_mut().unwrap().iter_mut().enumerate() {
                pin["number"] = serde_json::json!(format!("{}", index + 5));
                pin["name"] = serde_json::json!("");
            }
        }
        let spec: SymbolSpec = serde_json::from_value(serde_json::json!({
            "name": name,
            "referencePrefix": "R",
            "symbol": { "graphics": serde_json::to_value(&resistor.graphics).unwrap(), "pins": pins }
        }))
        .unwrap();
        symbol_editor_save_in(state, spec, None, false).unwrap();
        format!("own:{name}")
    }

    fn symbols_of(state: &AppState) -> Vec<(String, String, Option<String>)> {
        state
            .with_session(|session| {
                Ok(session.schematic().sheets[0]
                    .components
                    .iter()
                    .map(|c| (c.reference.clone(), c.symbol.clone(), c.footprint.clone()))
                    .collect())
            })
            .unwrap()
    }

    #[test]
    fn the_project_moves_onto_the_saved_symbol_in_one_undo_step() {
        let s = setup();
        let own = own_resistor(&s.state, "Mein Widerstand", false);
        let report = adopt_symbol_in(&s.state, "device:resistor", &own).unwrap();
        assert_eq!(report.replaced, vec!["R1", "R2"]);
        assert!(report.kept.is_empty());
        let parts = symbols_of(&s.state);
        assert!(parts.iter().all(|(_, symbol, _)| symbol == &own));
        // R1 keeps the footprint it had.
        assert_eq!(parts[0].2.as_deref(), Some("chip:0805"));
        s.state.with_session(|session| Ok(session.undo()?)).unwrap();
        assert!(symbols_of(&s.state)
            .iter()
            .all(|(_, symbol, _)| symbol == "device:resistor"));
        // Nothing uses another symbol: nothing changes.
        let report = adopt_symbol_in(&s.state, "device:capacitor", &own).unwrap();
        assert!(report.replaced.is_empty() && report.kept.is_empty());
    }

    #[test]
    fn parts_whose_pins_do_not_fit_keep_the_original() {
        let s = setup();
        let own = own_resistor(&s.state, "Anders nummeriert", true);
        let report = adopt_symbol_in(&s.state, "device:resistor", &own).unwrap();
        assert!(report.replaced.is_empty());
        assert_eq!(
            report
                .kept
                .iter()
                .map(|k| (k.reference.as_str(), k.reason))
                .collect::<Vec<_>>(),
            vec![("R1", "pins"), ("R2", "pins")]
        );
        assert!(symbols_of(&s.state)
            .iter()
            .all(|(_, symbol, _)| symbol == "device:resistor"));
    }

    #[test]
    fn only_a_copy_in_an_own_library_is_taken() {
        let s = setup();
        for (from, to) in [
            ("device:resistor", "device:capacitor"),
            ("own:X", "own:X"),
            ("", "own:X"),
        ] {
            let error = adopt_symbol_in(&s.state, from, to).unwrap_err();
            assert_eq!(error.code, "adopt.notOwn");
            let error = adopt_footprint_in(&s.state, from, to).unwrap_err();
            assert_eq!(error.code, "adopt.notOwn");
        }
        // An own id that no library holds.
        let error = adopt_symbol_in(&s.state, "device:resistor", "own:Fehlt").unwrap_err();
        assert_eq!(error.code, "schematic.unknownSymbol");
        let error = adopt_footprint_in(&s.state, "chip:0805", "own:Fehlt").unwrap_err();
        assert_eq!(error.code, "designer.unknownFootprint");
    }

    #[test]
    fn parts_with_the_footprint_move_onto_the_saved_copy() {
        let s = setup();
        let find = crate::sources::finder_with(&s.state, false).unwrap();
        let original = find("chip:0805").unwrap();
        let spec: FootprintSpec = serde_json::from_value(serde_json::json!({
            "name": "Mein 0805",
            "pads": serde_json::to_value(&original.pads).unwrap(),
            "graphics": [],
            "body": { "width": 2_000_000, "length": 1_250_000, "height": 600_000, "color": [20, 20, 20] }
        }))
        .unwrap();
        footprint_editor_save_in(&s.state, spec, None, false).unwrap();
        let report = adopt_footprint_in(&s.state, "chip:0805", "own:Mein 0805").unwrap();
        assert_eq!(report.replaced, vec!["R1"]);
        let parts = symbols_of(&s.state);
        assert_eq!(parts[0].2.as_deref(), Some("own:Mein 0805"));
        assert_eq!(parts[1].2.as_deref(), Some("chip:0603"));
        s.state.with_session(|session| Ok(session.undo()?)).unwrap();
        assert_eq!(symbols_of(&s.state)[0].2.as_deref(), Some("chip:0805"));
    }
}
