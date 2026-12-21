//! Care of the libraries (docs/specs/library-care.md): the check of the
//! user's own libraries, and bringing the parts a project has copied up to
//! date with the library. Both show a list first; nothing changes by itself.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use tauri::State;
use tronic_library::builtin;
use tronic_pcb::update::{footprint_changes, footprint_fit, update_footprints, FootprintChange};
use tronic_pcb::{graphics_or_legacy, Board, FootprintDef, FootprintGraphic, PadDef};
use tronic_project::library_check::{check, Finding};
use tronic_project::library_folder::{self, Contents};
use tronic_schematic::update::{symbol_changes, symbol_fit, update_symbols, SymbolChange};
use tronic_schematic::{Schematic, SymbolDef};

use crate::error::CommandError;
use crate::own_library::{model_file, writable};
use crate::AppState;

/// The findings of one of the user's libraries.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckedLibrary {
    key: String,
    name: String,
    own: bool,
    symbols: usize,
    footprints: usize,
    findings: Vec<Finding>,
}

#[tauri::command(async)]
pub fn library_check(state: State<'_, AppState>) -> Result<Vec<CheckedLibrary>, CommandError> {
    library_check_in(&state)
}

fn library_check_in(state: &AppState) -> Result<Vec<CheckedLibrary>, CommandError> {
    // While the TronicCAD library is being read, its footprints would count
    // as unknown.
    let base_reading = crate::base_library::is_reading(state);
    let find = crate::sources::finder_with(state, false)?;
    let mut checked = Vec::new();
    for library in writable(state)? {
        if !library.present {
            continue;
        }
        let contents = library_folder::read(&library.path)?;
        if base_reading && contents.symbols.iter().any(uses_base) {
            return Err(CommandError::new("library.notReady"));
        }
        let findings = check(&library.path, &contents, &find, &|path| {
            model_file(path.to_path_buf()).is_some()
        });
        checked.push(CheckedLibrary {
            key: library.key,
            name: library.name,
            own: library.own,
            symbols: contents.symbols.len(),
            footprints: contents.footprints.len(),
            findings,
        });
    }
    Ok(checked)
}

fn is_base(id: &str) -> bool {
    id.starts_with(crate::base_library::PREFIX)
}

fn uses_base(symbol: &SymbolDef) -> bool {
    symbol.part.footprint.as_deref().is_some_and(is_base)
}

/// A symbol or footprint is told by its kind and id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PartKind {
    Symbol,
    Footprint,
}

/// What the preview of a footprint needs.
#[derive(Debug, Serialize)]
pub struct FootprintLook {
    pads: Vec<PadDef>,
    graphics: Vec<FootprintGraphic>,
}

impl FootprintLook {
    fn of(footprint: &FootprintDef) -> Self {
        Self {
            pads: footprint.pads.clone(),
            graphics: graphics_or_legacy(footprint),
        }
    }
}

/// A copy in the project that differs from the library.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ChangedPart {
    #[serde(rename_all = "camelCase")]
    Symbol {
        id: String,
        name: String,
        references: Vec<String>,
        changes: Vec<SymbolChange>,
        fit: tronic_schematic::update::SymbolFit,
        old: Box<SymbolDef>,
        new: Box<SymbolDef>,
    },
    #[serde(rename_all = "camelCase")]
    Footprint {
        id: String,
        name: String,
        references: Vec<String>,
        changes: Vec<FootprintChange>,
        fit: tronic_pcb::update::FootprintFit,
        old: FootprintLook,
        new: FootprintLook,
    },
}

/// A part whose library no longer has it, or is not there.
#[derive(Debug, Serialize)]
pub struct MissingPart {
    kind: PartKind,
    id: String,
    references: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct LibraryChanges {
    parts: Vec<ChangedPart>,
    missing: Vec<MissingPart>,
    /// How many symbols and footprints were compared.
    compared: usize,
}

/// The symbols the schematic uses, with the parts that use them.
fn used_symbols(doc: &Schematic) -> BTreeMap<String, Vec<String>> {
    collect(
        doc.sheets
            .iter()
            .flat_map(|sheet| &sheet.components)
            .map(|component| (component.symbol.as_str(), component.reference.as_str())),
    )
}

fn used_footprints(board: &Board) -> BTreeMap<String, Vec<String>> {
    collect(
        board
            .footprints
            .iter()
            .map(|instance| (instance.footprint.as_str(), instance.reference.as_str())),
    )
}

/// The references by id, each once and in their natural order.
fn collect<'a>(pairs: impl Iterator<Item = (&'a str, &'a str)>) -> BTreeMap<String, Vec<String>> {
    let mut used: BTreeMap<String, BTreeMap<_, String>> = BTreeMap::new();
    for (id, reference) in pairs {
        used.entry(id.to_owned()).or_default().insert(
            crate::editors::reference_key(reference),
            reference.to_owned(),
        );
    }
    used.into_iter()
        .map(|(id, references)| (id, references.into_values().collect()))
        .collect()
}

/// Ids that belong to a library, so that a missing part is worth naming.
/// Others, such as those of an import, exist only in the project.
fn from_library(id: &str) -> bool {
    ["own:", "kicad:", crate::base_library::PREFIX]
        .iter()
        .any(|prefix| id.starts_with(prefix))
}

/// Today's version of the parts the project may have copied.
struct Current<'a> {
    state: &'a AppState,
    symbols: HashMap<String, SymbolDef>,
    /// Own footprints that are kept without a 3D model.
    bare: HashSet<String>,
}

impl<'a> Current<'a> {
    fn read(state: &'a AppState) -> Result<Self, CommandError> {
        let mut symbols: HashMap<String, SymbolDef> = builtin()
            .into_iter()
            .map(|symbol| (symbol.id.clone(), symbol))
            .collect();
        let mut bare = HashSet::new();
        let mut known = HashSet::new();
        for library in writable(state)? {
            let Ok(contents) = library_folder::read(&library.path) else {
                continue;
            };
            let Contents {
                symbols: own,
                footprints,
                ..
            } = contents;
            // Of two parts with the same name the first library counts.
            for symbol in own {
                symbols.entry(symbol.id.clone()).or_insert(symbol);
            }
            for stored in footprints {
                let id = stored.footprint.id;
                if known.insert(id.clone()) && stored.model.is_none() {
                    bare.insert(id);
                }
            }
        }
        Ok(Self {
            state,
            symbols,
            bare,
        })
    }

    fn symbol(&self, id: &str) -> Option<SymbolDef> {
        self.symbols.get(id).cloned().or_else(|| {
            // A part of a source that cannot be read now is as good as missing.
            crate::sources::kicad_symbol(self.state, id).ok().flatten()
        })
    }

    /// The footprint as the library has it. A model that should be there but
    /// cannot be read now is no change: the project's stays.
    fn footprint(
        &self,
        id: &str,
        old: &FootprintDef,
        find: &dyn Fn(&str) -> Option<FootprintDef>,
    ) -> Option<FootprintDef> {
        let mut found = find(id)?;
        if found.model.is_none() && old.model.is_some() {
            let without_model = self.bare.contains(id)
                || (is_base(id)
                    && crate::base_library::index(self.state)
                        .is_some_and(|base| crate::base_library::model_ref(&base, id).is_none()));
            if !without_model {
                found.model.clone_from(&old.model);
            }
        }
        Some(found)
    }
}

/// The project's parts as they are now.
fn project_parts(state: &AppState) -> Result<(Schematic, Board), CommandError> {
    let (doc, board) =
        state.with_session(|session| Ok((session.schematic().clone(), session.board().clone())))?;
    let needs_base = used_symbols(&doc)
        .keys()
        .chain(used_footprints(&board).keys())
        .any(|id| is_base(id));
    if needs_base && crate::base_library::is_reading(state) {
        return Err(CommandError::new("library.notReady"));
    }
    Ok((doc, board))
}

#[tauri::command(async)]
pub fn library_changes(state: State<'_, AppState>) -> Result<LibraryChanges, CommandError> {
    library_changes_in(&state)
}

pub(crate) fn library_changes_in(state: &AppState) -> Result<LibraryChanges, CommandError> {
    let (doc, board) = project_parts(state)?;
    let current = Current::read(state)?;
    let mut parts = Vec::new();
    let mut missing = Vec::new();
    let mut compared = 0;
    for (id, references) in used_symbols(&doc) {
        let Some(old) = doc.symbols.get(&id) else {
            continue;
        };
        let Some(new) = current.symbol(&id) else {
            if from_library(&id) {
                missing.push(MissingPart {
                    kind: PartKind::Symbol,
                    id,
                    references,
                });
            }
            continue;
        };
        compared += 1;
        let changes = symbol_changes(old, &new);
        if changes.is_empty() {
            continue;
        }
        parts.push(ChangedPart::Symbol {
            fit: symbol_fit(&doc, &new),
            id,
            name: new.name.clone(),
            references,
            changes,
            old: Box::new(old.as_ref().clone()),
            new: Box::new(new),
        });
    }
    let find = crate::sources::finder(state)?;
    for (id, references) in used_footprints(&board) {
        let Some(old) = board.footprint_defs.get(&id) else {
            continue;
        };
        let Some(new) = current.footprint(&id, old, &find) else {
            if from_library(&id) {
                missing.push(MissingPart {
                    kind: PartKind::Footprint,
                    id,
                    references,
                });
            }
            continue;
        };
        compared += 1;
        let changes = footprint_changes(old, &new);
        if changes.is_empty() {
            continue;
        }
        parts.push(ChangedPart::Footprint {
            fit: footprint_fit(&board, &new),
            id,
            name: new.name.clone(),
            references,
            changes,
            old: FootprintLook::of(old),
            new: FootprintLook::of(&new),
        });
    }
    Ok(LibraryChanges {
        parts,
        missing,
        compared,
    })
}

/// A part the user ticked.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PartChoice {
    kind: PartKind,
    id: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct UpdateReport {
    /// References of the parts with a new symbol, and of those with a new footprint.
    symbols: Vec<String>,
    footprints: Vec<String>,
    /// Names of the symbols and footprints that stayed as they were.
    kept: Vec<String>,
}

#[tauri::command(async)]
pub fn library_changes_apply(
    state: State<'_, AppState>,
    choices: Vec<PartChoice>,
) -> Result<UpdateReport, CommandError> {
    library_changes_apply_in(&state, &choices)
}

/// Takes the ticked parts over: the symbols as one step of the schematic,
/// the footprints as one step of the board.
pub(crate) fn library_changes_apply_in(
    state: &AppState,
    choices: &[PartChoice],
) -> Result<UpdateReport, CommandError> {
    let (_, board) = project_parts(state)?;
    let current = Current::read(state)?;
    let find = crate::sources::finder(state)?;
    let mut kept = Vec::new();
    let mut symbols = Vec::new();
    let mut footprints = Vec::new();
    for choice in choices {
        let found = match choice.kind {
            PartKind::Symbol => current.symbol(&choice.id).map(|new| symbols.push(new)),
            PartKind::Footprint => board
                .footprint_defs
                .get(&choice.id)
                .and_then(|old| current.footprint(&choice.id, old, &find))
                .map(|new| footprints.push(new)),
        };
        if found.is_none() {
            kept.push(choice.id.clone());
        }
    }
    state.with_session(|session| {
        // Reading the libraries took a moment; what the project is now counts.
        let (doc_now, board_now) = (session.schematic(), session.board());
        let (new_doc, refused) = update_symbols(doc_now, &symbols);
        let refused_symbols: HashSet<String> = refused.into_iter().map(|(id, _)| id).collect();
        let (new_board, refused_footprints) = update_footprints(board_now, footprints.clone());
        let references = |used: &BTreeMap<String, Vec<String>>, ids: Vec<&String>| {
            let mut list: Vec<String> = ids
                .into_iter()
                .filter_map(|id| used.get(id))
                .flatten()
                .cloned()
                .collect();
            list.sort_by_key(|reference| crate::editors::reference_key(reference));
            list.dedup();
            list
        };
        let report = UpdateReport {
            symbols: references(
                &used_symbols(doc_now),
                symbols
                    .iter()
                    .map(|symbol| &symbol.id)
                    .filter(|id| !refused_symbols.contains(*id))
                    .collect(),
            ),
            footprints: references(
                &used_footprints(board_now),
                footprints
                    .iter()
                    .map(|footprint| &footprint.id)
                    .filter(|id| !refused_footprints.contains(*id))
                    .collect(),
            ),
            kept: kept
                .into_iter()
                .chain(refused_symbols)
                .chain(refused_footprints)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        };
        if new_doc != *doc_now {
            session.commit_schematic(new_doc);
        }
        if new_board != *session.board() {
            session.commit_board(new_board);
        }
        Ok(report)
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]

    use std::path::PathBuf;

    use super::*;
    use crate::locked;
    use serde_json::json;
    use tronic_project::library_check::FindingKind;
    use tronic_project::library_folder::ModelSource;
    use tronic_project::ProjectSession;
    use tronic_schematic::{EditCommand, Point, Rotation};

    struct Setup {
        state: AppState,
        library: PathBuf,
        project: PathBuf,
        dir: tempfile::TempDir,
    }

    fn symbol(name: &str, reach: i64, footprint: &str) -> SymbolDef {
        let pin = |number: &str, x: i64| {
            json!({"number": number, "name": "", "kind": "passive", "at": Point::grid(x, 0),
                "direction": if x < 0 { "right" } else { "left" }, "length": 2_540_000})
        };
        serde_json::from_value(json!({
            "id": format!("own:{name}"), "name": name, "category": "custom",
            "reference_prefix": "R", "graphics": [], "pins": [pin("1", -reach), pin("2", reach)],
            "part": {"footprint": footprint},
            "provenance": {"source": "Own library", "author": "User", "license": "", "reviewed": false}
        }))
        .unwrap()
    }

    fn footprint(name: &str, numbers: [&str; 2], x: i64) -> FootprintDef {
        let pad = |number: &str, x: i64| {
            json!({"number": number, "at": {"x": x, "y": 0}, "size": {"x": 900_000, "y": 900_000},
                "shape": "rect", "drill": null})
        };
        serde_json::from_value(json!({
            "id": format!("own:{name}"), "name": name,
            "pads": [pad(numbers[0], -x), pad(numbers[1], x)], "silk": [],
            "courtyard": [{"x": -2_000_000, "y": -1_000_000}, {"x": 2_000_000, "y": 1_000_000}],
            "provenance": {"source": "Own library", "author": "User", "license": "", "reviewed": false}
        }))
        .unwrap()
    }

    const TRIANGLE: [f32; 9] = [0.1, 0.2, 0.3, 1.7, 0.0, 0.0, 0.0, 1.3, 0.7];

    fn save_footprint(setup: &Setup, footprint: &FootprintDef, scale: f32) {
        library_folder::save_footprint(
            &setup.library,
            footprint,
            ModelSource::Mesh {
                positions: &TRIANGLE,
                scale,
                z_offset: 0.0,
            },
        )
        .unwrap();
    }

    /// Two own resistors and a built-in one, on the board too.
    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let mut state = AppState::for_tests().unwrap();
        let library = dir.path().join("Bibliotheken").join("Eigene");
        state.data_directory = Some(dir.path().join("data"));
        state.library_home = Some(library.clone());
        library_folder::create(&library, "Eigene").unwrap();
        let project = dir.path().join("Projekt.tronic");
        let setup = Setup {
            state,
            library,
            project,
            dir,
        };
        let own = symbol("Wid", 4, "own:Gehaeuse");
        library_folder::save_symbol(&setup.library, &own).unwrap();
        save_footprint(&setup, &footprint("Gehaeuse", ["1", "2"], 1_000_000), 1.0);
        let mut session = ProjectSession::create(&setup.project, "Projekt", "").unwrap();
        let resistor = builtin()
            .into_iter()
            .find(|symbol| symbol.id == "device:resistor")
            .unwrap();
        session.add_symbols([own, resistor]);
        let sheet = session.schematic().sheets[0].id;
        for (x, id, footprint) in [
            (0, "own:Wid", "own:Gehaeuse"),
            (20, "own:Wid", "own:Gehaeuse"),
            (40, "device:resistor", "chip:0805"),
        ] {
            session
                .apply(EditCommand::PlaceComponent {
                    sheet,
                    symbol: id.to_owned(),
                    at: Point::grid(x, 0),
                    rotation: Rotation::R0,
                    mirror: false,
                    footprint: Some(footprint.to_owned()),
                    slot: None,
                })
                .unwrap();
        }
        session
            .apply(EditCommand::AddWires {
                sheet,
                points: vec![Point::grid(4, 0), Point::grid(16, 0)],
            })
            .unwrap();
        let find = crate::sources::finder(&setup.state).unwrap();
        let report = session.sync_board(&find);
        assert_eq!(report.added.len(), 3);
        *locked(&setup.state.session).unwrap() = Some(session);
        setup
    }

    fn choices(changes: &LibraryChanges) -> Vec<PartChoice> {
        changes
            .parts
            .iter()
            .map(|part| match part {
                ChangedPart::Symbol { id, .. } => PartChoice {
                    kind: PartKind::Symbol,
                    id: id.clone(),
                },
                ChangedPart::Footprint { id, .. } => PartChoice {
                    kind: PartKind::Footprint,
                    id: id.clone(),
                },
            })
            .collect()
    }

    #[test]
    fn an_up_to_date_project_shows_nothing_also_after_reopening() {
        let s = setup();
        let changes = library_changes_in(&s.state).unwrap();
        assert!(changes.parts.is_empty(), "{:?}", changes.parts);
        assert!(changes.missing.is_empty());
        assert_eq!(changes.compared, 4);
        s.state
            .with_session(|session| {
                session.save(tronic_project::SaveMode::IfUnchanged)?;
                Ok(())
            })
            .unwrap();
        *locked(&s.state.session).unwrap() = Some(ProjectSession::open(&s.project).unwrap());
        let changes = library_changes_in(&s.state).unwrap();
        assert!(changes.parts.is_empty(), "{:?}", changes.parts);
    }

    #[test]
    fn changed_parts_are_taken_over_in_one_step_each() {
        let s = setup();
        library_folder::save_symbol(&s.library, &symbol("Wid", 5, "own:Gehaeuse")).unwrap();
        save_footprint(&s, &footprint("Gehaeuse", ["1", "2"], 1_200_000), 2.0);
        let changes = library_changes_in(&s.state).unwrap();
        let shown = serde_json::to_value(&changes).unwrap();
        assert_eq!(shown["parts"].as_array().unwrap().len(), 2);
        assert_eq!(shown["parts"][0]["kind"], "symbol");
        assert_eq!(shown["parts"][0]["references"], json!(["R1", "R2"]));
        assert_eq!(shown["parts"][0]["changes"], json!(["drawing"]));
        assert_eq!(shown["parts"][0]["fit"], "fits");
        assert_eq!(shown["parts"][1]["kind"], "footprint");
        assert_eq!(shown["parts"][1]["changes"], json!(["pads", "model"]));
        assert_eq!(shown["parts"][1]["fit"], "moved");

        let copy = |state: &AppState| {
            state
                .with_session(|session| Ok((session.schematic().clone(), session.board().clone())))
                .unwrap()
        };
        let before = copy(&s.state);
        let report = library_changes_apply_in(&s.state, &choices(&changes)).unwrap();
        assert_eq!(report.symbols, vec!["R1", "R2"]);
        assert_eq!(report.footprints, vec!["R1", "R2"]);
        assert!(report.kept.is_empty());
        assert!(library_changes_in(&s.state).unwrap().parts.is_empty());
        assert_ne!(copy(&s.state), before);
        s.state
            .with_session(|session| {
                session.undo()?;
                session.undo_pcb()?;
                Ok(())
            })
            .unwrap();
        assert_eq!(copy(&s.state), before);
    }

    #[test]
    fn a_footprint_without_a_used_pad_stays() {
        let s = setup();
        save_footprint(&s, &footprint("Gehaeuse", ["1", "9"], 1_000_000), 1.0);
        let changes = library_changes_in(&s.state).unwrap();
        assert_eq!(
            serde_json::to_value(&changes).unwrap()["parts"][0]["fit"],
            "pads"
        );
        let report = library_changes_apply_in(&s.state, &choices(&changes)).unwrap();
        assert_eq!(report.kept, vec!["own:Gehaeuse"]);
        assert!(report.footprints.is_empty());
    }

    #[test]
    fn an_unreadable_model_is_no_change_and_missing_parts_are_named() {
        let s = setup();
        for file in std::fs::read_dir(s.library.join("3dmodels")).unwrap() {
            std::fs::remove_file(file.unwrap().path()).unwrap();
        }
        assert!(library_changes_in(&s.state).unwrap().parts.is_empty());
        let moved = s.dir.path().join("weg");
        std::fs::rename(&s.library, moved).unwrap();
        let changes = library_changes_in(&s.state).unwrap();
        assert!(changes.parts.is_empty());
        let named: Vec<_> = changes
            .missing
            .iter()
            .map(|part| (part.kind, part.id.as_str(), part.references.len()))
            .collect();
        assert_eq!(
            named,
            vec![
                (PartKind::Symbol, "own:Wid", 2),
                (PartKind::Footprint, "own:Gehaeuse", 2)
            ]
        );
    }

    #[test]
    fn the_check_covers_the_own_library_and_needs_no_project() {
        let s = setup();
        *locked(&s.state.session).unwrap() = None;
        library_folder::save_symbol(&s.library, &symbol("Falsch", 4, "own:Fehlt")).unwrap();
        library_folder::save_symbol(&s.library, &symbol("Chip", 4, "chip:0805")).unwrap();
        let checked = library_check_in(&s.state).unwrap();
        assert_eq!(checked.len(), 1);
        assert_eq!((checked[0].symbols, checked[0].footprints), (3, 1));
        let kinds: Vec<_> = checked[0].findings.iter().map(|f| f.kind).collect();
        assert_eq!(
            kinds,
            vec![FindingKind::UnknownFootprint, FindingKind::NoLicense]
        );
    }
}
