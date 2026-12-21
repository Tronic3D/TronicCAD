//! The PDFs in the `datasheets` folders of the user's libraries
//! (docs/specs/datasheets.md): which part they may belong to. The program
//! only suggests; a link is stored when the user has ticked it.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use tauri::State;
use tronic_ai::datasheet::{first_page_text, DatasheetError, MAX_PDF_BYTES};
use tronic_library::datasheet_match::{best_match, designations, words, Evidence, Match};
use tronic_project::library_folder::{self, Contents};
use tronic_schematic::{SymbolDef, SymbolKind};

use crate::error::CommandError;
use crate::own_library::{writable, Writable};
use crate::AppState;

/// Reading a damaged file must not hold the list up.
const READ_TIMEOUT: Duration = Duration::from_secs(20);
/// Suggestions shown for one part at most.
const MAX_SUGGESTIONS: usize = 5;

/// What reading the first page gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PageText {
    Read,
    /// Scanned: only the file name can tell the part.
    None,
    Unreadable,
}

type PageKey = (PathBuf, Option<SystemTime>, u64);
type Page = (PageText, BTreeSet<String>);

/// First pages read in this session, as long as their file stays the same.
fn pages() -> &'static Mutex<HashMap<PageKey, Page>> {
    static PAGES: OnceLock<Mutex<HashMap<PageKey, Page>>> = OnceLock::new();
    PAGES.get_or_init(Mutex::default)
}

fn read_first_page(path: &Path) -> Page {
    let Ok(meta) = std::fs::metadata(path) else {
        return (PageText::Unreadable, BTreeSet::new());
    };
    let key = (path.to_owned(), meta.modified().ok(), meta.len());
    if let Some(known) = pages().lock().ok().and_then(|p| p.get(&key).cloned()) {
        return known;
    }
    let text = if meta.len() > MAX_PDF_BYTES as u64 {
        Err(DatasheetError::TooLarge)
    } else {
        let (sender, receiver) = std::sync::mpsc::channel();
        let file = path.to_owned();
        std::thread::spawn(move || {
            let text = std::fs::read(&file)
                .map_err(|_| DatasheetError::Unreadable)
                .and_then(|bytes| first_page_text(&bytes));
            let _ = sender.send(text);
        });
        receiver
            .recv_timeout(READ_TIMEOUT)
            .unwrap_or(Err(DatasheetError::Unreadable))
    };
    let page = match text {
        Ok(text) => (PageText::Read, words(&text)),
        Err(DatasheetError::NoText) => (PageText::None, BTreeSet::new()),
        Err(_) => (PageText::Unreadable, BTreeSet::new()),
    };
    if let Ok(mut pages) = pages().lock() {
        pages.insert(key, page.clone());
    }
    page
}

/// A PDF with what it can be told by.
struct Sheet {
    path: PathBuf,
    name: String,
    library: String,
    text: PageText,
    file_words: BTreeSet<String>,
    page_words: BTreeSet<String>,
}

fn sheets(libraries: &[Writable]) -> Vec<Sheet> {
    libraries
        .iter()
        .filter(|library| library.present)
        .flat_map(|library| {
            library_folder::datasheets(&library.path)
                .into_iter()
                .map(|path| {
                    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                    let file_words = words(&stem);
                    let (text, page_words) = read_first_page(&path);
                    Sheet {
                        name: path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        library: library.key.clone(),
                        text,
                        file_words,
                        page_words,
                        path,
                    }
                })
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub struct SheetSuggestion {
    path: PathBuf,
    name: String,
    evidence: Evidence,
    /// The same type designation, not a variant of it.
    exact: bool,
}

/// The sheets that fit, best first; at equal fit those of the part's own library.
fn suggest(sheets: &[Sheet], names: &[&str], library: Option<&str>) -> Vec<SheetSuggestion> {
    let designations = designations(names);
    if designations.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(Match, bool, &Sheet)> = sheets
        .iter()
        .filter_map(|sheet| {
            let fit = best_match(&designations, &sheet.file_words, &sheet.page_words)?;
            Some((fit, Some(sheet.library.as_str()) == library, sheet))
        })
        .collect();
    found.sort_by(|a, b| {
        (&b.0, b.1)
            .cmp(&(&a.0, a.1))
            .then_with(|| a.2.name.cmp(&b.2.name))
    });
    found
        .into_iter()
        .take(MAX_SUGGESTIONS)
        .map(|(fit, _, sheet)| SheetSuggestion {
            path: sheet.path.clone(),
            name: sheet.name.clone(),
            evidence: fit.evidence,
            exact: fit.exact,
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub struct SheetFile {
    path: PathBuf,
    name: String,
    library: String,
    text: PageText,
    /// How many symbols of the user's libraries name it.
    used: usize,
}

/// A symbol without a datasheet, or whose file is gone.
#[derive(Debug, Serialize)]
pub struct PartWithoutSheet {
    library: String,
    id: String,
    name: String,
    /// The link whose file is gone.
    missing: Option<String>,
    suggestions: Vec<SheetSuggestion>,
}

#[derive(Debug, Serialize)]
pub struct SheetLibrary {
    key: String,
    name: String,
}

#[derive(Debug, Serialize)]
pub struct DatasheetOverview {
    libraries: Vec<SheetLibrary>,
    files: Vec<SheetFile>,
    parts: Vec<PartWithoutSheet>,
}

fn is_web(link: &str) -> bool {
    link.contains("://")
}

fn names_of(symbol: &SymbolDef) -> [&str; 3] {
    [
        &symbol.name,
        &symbol.default_value,
        symbol.part.part_number.as_deref().unwrap_or_default(),
    ]
}

#[tauri::command(async)]
pub fn datasheet_overview(state: State<'_, AppState>) -> Result<DatasheetOverview, CommandError> {
    datasheet_overview_in(&state)
}

fn datasheet_overview_in(state: &AppState) -> Result<DatasheetOverview, CommandError> {
    let libraries: Vec<Writable> = writable(state)?
        .into_iter()
        .filter(|library| library.present)
        .collect();
    let sheets = sheets(&libraries);
    let mut used: HashMap<PathBuf, usize> = HashMap::new();
    let mut parts = Vec::new();
    for library in &libraries {
        let Contents { symbols, .. } = library_folder::read(&library.path)?;
        for symbol in symbols {
            if symbol.kind == SymbolKind::SupplyPort {
                continue;
            }
            let link = symbol
                .part
                .datasheet
                .as_deref()
                .map(str::trim)
                .filter(|link| !link.is_empty());
            if let Some(link) = link {
                if is_web(link) {
                    continue;
                }
                if Path::new(link).is_file() {
                    *used.entry(PathBuf::from(link)).or_default() += 1;
                    continue;
                }
            }
            parts.push(PartWithoutSheet {
                library: library.key.clone(),
                suggestions: suggest(&sheets, &names_of(&symbol), Some(&library.key)),
                missing: link.map(str::to_owned),
                id: symbol.id.clone(),
                name: symbol.name,
            });
        }
    }
    Ok(DatasheetOverview {
        files: sheets
            .into_iter()
            .map(|sheet| SheetFile {
                used: used.get(&sheet.path).copied().unwrap_or(0),
                path: sheet.path,
                name: sheet.name,
                library: sheet.library,
                text: sheet.text,
            })
            .collect(),
        parts,
        libraries: libraries
            .into_iter()
            .map(|library| SheetLibrary {
                key: library.key,
                name: library.name,
            })
            .collect(),
    })
}

/// A datasheet the user ticked for a symbol.
#[derive(Debug, Clone, Deserialize)]
pub struct SheetChoice {
    library: String,
    id: String,
    path: PathBuf,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct SheetReport {
    /// Names of the symbols that now have a datasheet.
    assigned: Vec<String>,
    /// Ids of those that stayed as they were.
    kept: Vec<String>,
}

#[tauri::command(async)]
pub fn datasheet_assign(
    state: State<'_, AppState>,
    choices: Vec<SheetChoice>,
) -> Result<SheetReport, CommandError> {
    datasheet_assign_in(&state, &choices)
}

/// Stores the ticked links in the symbols of the libraries. A PDF of another
/// library is copied, so that each library stays complete on its own.
fn datasheet_assign_in(
    state: &AppState,
    choices: &[SheetChoice],
) -> Result<SheetReport, CommandError> {
    let libraries = writable(state)?;
    let offered: HashSet<PathBuf> = libraries
        .iter()
        .filter(|library| library.present)
        .flat_map(|library| library_folder::datasheets(&library.path))
        .collect();
    let mut open: Vec<&SheetChoice> = choices.iter().collect();
    let mut report = SheetReport {
        assigned: Vec::new(),
        kept: Vec::new(),
    };
    for library in libraries.iter().filter(|library| library.present) {
        let wanted: Vec<&SheetChoice> = choices
            .iter()
            .filter(|choice| choice.library == library.key && offered.contains(&choice.path))
            .collect();
        if wanted.is_empty() {
            continue;
        }
        let mut symbols: HashMap<String, SymbolDef> = library_folder::read(&library.path)?
            .symbols
            .into_iter()
            .map(|symbol| (symbol.id.clone(), symbol))
            .collect();
        for choice in wanted {
            let Some(mut symbol) = symbols.remove(&choice.id) else {
                continue;
            };
            let saved =
                library_folder::store_datasheet(&library.path, &choice.path).and_then(|stored| {
                    symbol.part.datasheet = Some(stored.path.display().to_string());
                    library_folder::save_symbol(&library.path, &symbol)
                });
            match saved {
                Ok(()) => {
                    report.assigned.push(symbol.name);
                    open.retain(|other| !std::ptr::eq(*other, choice));
                }
                Err(error) if report.assigned.is_empty() => return Err(error.into()),
                // What is stored already stays; the rest is reported.
                Err(_) => {}
            }
        }
    }
    report.kept = open.into_iter().map(|choice| choice.id.clone()).collect();
    if report.assigned.is_empty() && !choices.is_empty() {
        return Err(CommandError::new("library.datasheetGone"));
    }
    Ok(report)
}

/// The PDFs that fit a part in the project, by its value and the names of its
/// symbol. Also for parts of the TronicCAD library, which itself stays as it is.
#[tauri::command(async)]
pub fn datasheet_suggestions(
    state: State<'_, AppState>,
    names: Vec<String>,
) -> Result<Vec<SheetSuggestion>, CommandError> {
    datasheet_suggestions_in(&state, &names)
}

fn datasheet_suggestions_in(
    state: &AppState,
    names: &[String],
) -> Result<Vec<SheetSuggestion>, CommandError> {
    let names: Vec<&str> = names.iter().map(String::as_str).take(8).collect();
    // A resistor needs no look into the files.
    if designations(&names).is_empty() {
        return Ok(Vec::new());
    }
    Ok(suggest(&sheets(&writable(state)?), &names, None))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use serde_json::json;

    const PDF: &[u8] =
        include_bytes!("../../../../crates/tronic-ai/tests/fixtures/test-datasheet.pdf");

    struct Setup {
        state: AppState,
        library: PathBuf,
        _dir: tempfile::TempDir,
    }

    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let mut state = AppState::for_tests().unwrap();
        let library = dir.path().join("Eigene");
        state.data_directory = Some(dir.path().join("data"));
        state.library_home = Some(library.clone());
        library_folder::create(&library, "Eigene").unwrap();
        Setup {
            state,
            library,
            _dir: dir,
        }
    }

    fn save(s: &Setup, name: &str, datasheet: Option<&str>) {
        let symbol: SymbolDef = serde_json::from_value(json!({
            "id": format!("own:{name}"), "name": name, "category": "custom",
            "reference_prefix": "U", "graphics": [],
            "pins": [{"number": "1", "name": "", "kind": "passive", "at": {"x": 0, "y": 0},
                "direction": "left", "length": 2_540_000}],
            "part": {"datasheet": datasheet},
            "provenance": {"source": "Own library", "author": "User", "license": "", "reviewed": false}
        }))
        .unwrap();
        library_folder::save_symbol(&s.library, &symbol).unwrap();
    }

    fn pdf(s: &Setup, name: &str, bytes: &[u8]) -> PathBuf {
        let path = s.library.join("datasheets").join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn parts_without_a_datasheet_get_suggestions_and_nothing_is_stored() {
        let s = setup();
        // The fixture names TST358 on its first page only.
        let by_page = pdf(&s, "DS12345678B.pdf", PDF);
        let by_name = pdf(&s, "tst358a.pdf", b"%PDF-1.4 broken");
        save(&s, "TST358", None);
        save(&s, "Widerstand", None);
        save(&s, "Web", Some("https://example.com/a.pdf"));
        save(&s, "Weg", Some("C:\\gibt\\es\\nicht.pdf"));
        let before = library_folder::read(&s.library).unwrap().symbols;
        let overview = datasheet_overview_in(&s.state).unwrap();
        let names: Vec<_> = overview.parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["TST358", "Weg", "Widerstand"]);
        let found: Vec<_> = overview.parts[0]
            .suggestions
            .iter()
            .map(|s| (s.path.clone(), s.evidence, s.exact))
            .collect();
        assert_eq!(
            found,
            vec![
                (by_name, Evidence::FileName, false),
                (by_page, Evidence::FirstPage, true)
            ]
        );
        assert!(overview.parts[1].missing.is_some());
        assert!(overview.parts[2].suggestions.is_empty());
        let texts: Vec<_> = overview.files.iter().map(|f| f.text).collect();
        assert_eq!(texts, vec![PageText::Read, PageText::Unreadable]);
        assert_eq!(library_folder::read(&s.library).unwrap().symbols, before);
    }

    #[test]
    fn a_ticked_datasheet_is_stored_in_the_symbol_only() {
        let s = setup();
        let path = pdf(&s, "DS12345678B.pdf", PDF);
        save(&s, "TST358", None);
        save(&s, "Anderes", None);
        let choice = |id: &str, path: &Path| SheetChoice {
            library: "own".to_owned(),
            id: id.to_owned(),
            path: path.to_owned(),
        };
        let report = datasheet_assign_in(&s.state, &[choice("own:TST358", &path)]).unwrap();
        assert_eq!(report.assigned, vec!["TST358"]);
        let overview = datasheet_overview_in(&s.state).unwrap();
        assert_eq!(overview.files[0].used, 1);
        assert_eq!(overview.parts.len(), 1);
        assert_eq!(overview.parts[0].name, "Anderes");

        // A file that was not offered is refused, as is a part that is gone.
        let outside = s.library.join("tronic-library.json");
        for wrong in [choice("own:Anderes", &outside), choice("own:Nie", &path)] {
            let error = datasheet_assign_in(&s.state, &[wrong]).unwrap_err();
            assert_eq!(error.code, "library.datasheetGone");
        }
    }

    #[test]
    fn a_placed_part_is_offered_the_users_pdf() {
        let s = setup();
        let path = pdf(&s, "DS12345678B.pdf", PDF);
        let ask = |names: &[&str]| {
            let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
            datasheet_suggestions_in(&s.state, &names).unwrap()
        };
        assert_eq!(ask(&["TST358DR", "Verstärker"])[0].path, path);
        assert!(ask(&["100n", "Kondensator"]).is_empty());
    }
}
