//! Library sources: folders with KiCad libraries, read where they are and
//! never changed, and TronicCAD library folders, which the designer writes.
//! A search index per KiCad folder is kept in the data directory. Parts taken
//! from a source are converted copies in the project, carrying the source,
//! its licence and what differs from the original.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tronic_kicad::index::INDEX_VERSION;
use tronic_kicad::{
    build_index, default_footprint, footprint_candidates, load_footprint, load_symbol, Index,
    KICAD_LICENSE,
};
use tronic_library::find_footprint;
use tronic_pcb::FootprintDef;
use tronic_project::library_folder::{self, FolderKind};
use tronic_schematic::SymbolDef;

use crate::error::CommandError;
use crate::{locked, AppState};

const SOURCES_KEY: &str = "library_sources";
const SEARCH_LIMIT: usize = 100;

/// What a source holds. Sources stored before there were TronicCAD library
/// folders are KiCad sources.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceKind {
    #[default]
    Kicad,
    Tronic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    id: String,
    name: String,
    path: PathBuf,
    license: String,
    enabled: bool,
    #[serde(default)]
    kind: SourceKind,
}

/// The indexes in memory, and the sources being indexed right now.
#[derive(Default)]
pub struct SourcesState {
    indexes: Mutex<HashMap<String, Arc<Index>>>,
    building: Mutex<HashSet<String>>,
}

fn sources(state: &AppState) -> Result<Vec<Source>, CommandError> {
    let stored = locked(&state.data)?.setting(SOURCES_KEY)?;
    Ok(stored
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

fn store_sources(state: &AppState, list: &[Source]) -> Result<(), CommandError> {
    let text = serde_json::to_string(list).map_err(|_| CommandError::new("internal"))?;
    locked(&state.data)?.set_setting(SOURCES_KEY, &text)?;
    Ok(())
}

fn index_path(state: &AppState, id: &str) -> Option<PathBuf> {
    state
        .data_directory
        .as_ref()
        .map(|directory| directory.join("library").join(format!("index-{id}.json")))
}

/// The index of a source: from memory, else from the data directory.
fn index_of(state: &AppState, id: &str) -> Option<Arc<Index>> {
    if let Some(index) = locked(&state.sources.indexes).ok()?.get(id) {
        return Some(index.clone());
    }
    let bytes = std::fs::read(index_path(state, id)?).ok()?;
    let index: Index = serde_json::from_slice(&bytes).ok()?;
    let index = Arc::new(index);
    locked(&state.sources.indexes)
        .ok()?
        .insert(id.to_owned(), index.clone());
    Some(index)
}

/// Builds the index of a source in the background and tells the interface.
fn start_indexing(app: &AppHandle, source: Source) {
    let state = app.state::<AppState>();
    if let Ok(mut building) = locked(&state.sources.building) {
        if !building.insert(source.id.clone()) {
            return;
        }
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        let state = handle.state::<AppState>();
        let previous = index_of(&state, &source.id);
        let index = build_index(
            &source.path,
            previous.as_deref(),
            &source.name,
            &source.license,
        );
        if let Some(path) = index_path(&state, &source.id) {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(bytes) = serde_json::to_vec(&index) {
                let _ = tronic_project::store::write_atomic(&path, &bytes);
            }
        }
        if let Ok(mut indexes) = locked(&state.sources.indexes) {
            indexes.insert(source.id.clone(), Arc::new(index));
        }
        if let Ok(mut building) = locked(&state.sources.building) {
            building.remove(&source.id);
        }
        let _ = handle.emit("sources-changed", ());
    });
}

/// Reads again, in the background, the sources whose index was made by an
/// older TronicCAD or never finished, so that what this version reads from a
/// library, such as the footprints that fit a symbol, is there.
pub fn refresh_outdated(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Ok(list) = sources(&state) else {
        return;
    };
    for source in list {
        let outdated =
            index_of(&state, &source.id).is_none_or(|index| index.version != INDEX_VERSION);
        if source.kind == SourceKind::Kicad && source.enabled && source.path.is_dir() && outdated {
            start_indexing(app, source);
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceView {
    #[serde(flatten)]
    source: Source,
    /// "indexing", "ready", "missing" or "new".
    status: &'static str,
    symbols: usize,
    usable: usize,
    /// Every footprint read, and of them those that can be used.
    footprints: usize,
    usable_footprints: usize,
    unreadable: usize,
}

fn views(state: &AppState) -> Result<Vec<SourceView>, CommandError> {
    let building = locked(&state.sources.building)?.clone();
    Ok(sources(state)?
        .into_iter()
        .map(|source| {
            if source.kind == SourceKind::Tronic {
                return tronic_view(source);
            }
            let index = index_of(state, &source.id);
            let status = if building.contains(&source.id) {
                "indexing"
            } else if !source.path.is_dir() {
                "missing"
            } else if index.is_some() {
                "ready"
            } else {
                "new"
            };
            let (symbols, usable, footprints, usable_footprints, unreadable) =
                index.map_or((0, 0, 0, 0, 0), |index| {
                    (
                        index.symbols().count(),
                        index
                            .symbols()
                            .filter(|symbol| symbol.skipped.is_none())
                            .count(),
                        index.all_footprints().count(),
                        index.footprints().count(),
                        index
                            .files
                            .values()
                            .filter(|file| file.error.is_some())
                            .count(),
                    )
                });
            SourceView {
                source,
                status,
                symbols,
                usable,
                footprints,
                usable_footprints,
                unreadable,
            }
        })
        .collect())
}

/// A TronicCAD library: what it holds, read from its files.
fn tronic_view(source: Source) -> SourceView {
    let contents = library_folder::read(&source.path).ok();
    let status = if contents.is_some() {
        "ready"
    } else {
        "missing"
    };
    let (symbols, footprints, unreadable) = contents.map_or((0, 0, 0), |contents| {
        (
            contents.symbols.len(),
            contents.footprints.len(),
            contents.problems.len(),
        )
    });
    SourceView {
        source,
        status,
        symbols,
        usable: symbols,
        footprints,
        usable_footprints: footprints,
        unreadable,
    }
}

#[tauri::command(async)]
pub fn sources_list(state: State<'_, AppState>) -> Result<Vec<SourceView>, CommandError> {
    views(&state)
}

/// KiCad installations found in the usual places, not yet added.
#[tauri::command(async)]
pub fn sources_detect(state: State<'_, AppState>) -> Result<Vec<PathBuf>, CommandError> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for base in [
        "C:/Program Files/KiCad",
        "/usr/share/kicad",
        "/Applications/KiCad/KiCad.app/Contents/SharedSupport",
    ] {
        let base = Path::new(base);
        if base.join("symbols").is_dir() {
            candidates.push(base.to_path_buf());
        }
        if let Ok(versions) = std::fs::read_dir(base) {
            for version in versions.flatten() {
                let share = version.path().join("share").join("kicad");
                if share.join("symbols").is_dir() {
                    candidates.push(share);
                }
            }
        }
    }
    let known: Vec<PathBuf> = sources(&state)?
        .into_iter()
        .map(|source| source.path)
        .collect();
    candidates.retain(|candidate| !known.contains(candidate));
    candidates.sort();
    Ok(candidates)
}

/// A name for a folder: "KiCad 10.0" for an installation, else its name.
fn name_for(path: &Path) -> String {
    let parts: Vec<String> = path
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    if let Some(at) = parts
        .iter()
        .position(|part| part.eq_ignore_ascii_case("KiCad"))
    {
        if let Some(version) = parts
            .get(at + 1)
            .filter(|version| version.chars().next().is_some_and(|c| c.is_ascii_digit()))
        {
            return format!("KiCad {version}");
        }
        return "KiCad".to_owned();
    }
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn next_id(list: &[Source]) -> String {
    let next = (1..)
        .find(|n| !list.iter().any(|source| source.id == format!("s{n}")))
        .unwrap_or(1);
    format!("s{next}")
}

/// What a folder is, so the interface can ask before it adds or sets one up.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderInspection {
    kind: FolderKind,
    /// The library's own name, or the folder's.
    name: String,
    /// What setting the folder up as a library would create.
    missing: Vec<String>,
}

#[tauri::command(async)]
pub fn sources_inspect(path: PathBuf) -> Result<FolderInspection, CommandError> {
    if !path.is_absolute() {
        return Err(CommandError::new("sources.notAFolder").with("path", path.display()));
    }
    let kind = library_folder::inspect(&path);
    let name = match kind {
        FolderKind::Library => library_folder::manifest(&path)?.name,
        _ => name_for(&path),
    };
    let mut missing: Vec<String> = Vec::new();
    if kind != FolderKind::Library {
        missing.push(library_folder::MANIFEST_FILE.to_owned());
    }
    missing.extend(
        library_folder::missing_subfolders(&path)
            .into_iter()
            .map(str::to_owned),
    );
    Ok(FolderInspection {
        kind,
        name,
        missing,
    })
}

/// The TronicCAD libraries among the sources, enabled ones only: id, name, folder.
pub fn tronic_sources(state: &AppState) -> Result<Vec<(String, String, PathBuf)>, CommandError> {
    Ok(sources(state)?
        .into_iter()
        .filter(|source| source.kind == SourceKind::Tronic && source.enabled)
        .map(|source| (source.id, source.name, source.path))
        .collect())
}

/// Adds a TronicCAD library folder as a source, unless it is one already.
/// Returns its id.
pub fn add_tronic(state: &AppState, path: &Path) -> Result<String, CommandError> {
    let mut list = sources(state)?;
    if let Some(known) = list.iter().find(|source| source.path == path) {
        return Ok(known.id.clone());
    }
    let manifest = library_folder::manifest(path)?;
    let id = next_id(&list);
    list.push(Source {
        id: id.clone(),
        name: manifest.name,
        path: path.to_owned(),
        // Empty if the library does not state one; the interface says so.
        license: manifest.license.trim().to_owned(),
        enabled: true,
        kind: SourceKind::Tronic,
    });
    store_sources(state, &list)?;
    Ok(id)
}

/// Takes a folder off the sources, as when it becomes the own library.
pub fn forget_path(state: &AppState, path: &Path) -> Result<(), CommandError> {
    let mut list = sources(state)?;
    let before = list.len();
    list.retain(|source| source.path != path);
    if list.len() != before {
        store_sources(state, &list)?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn sources_add(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
) -> Result<Vec<SourceView>, CommandError> {
    if !path.is_absolute() || !path.is_dir() {
        return Err(CommandError::new("sources.notAFolder").with("path", path.display()));
    }
    let mut list = sources(&state)?;
    if list.iter().any(|source| source.path == path) {
        return Err(CommandError::new("sources.known").with("path", path.display()));
    }
    if crate::own_library::own_path(&state).is_ok_and(|own| own == path) {
        return Err(CommandError::new("sources.ownLibrary").with("path", path.display()));
    }
    match library_folder::inspect(&path) {
        FolderKind::Library => {
            // A library copied without all of its folders gets them back.
            library_folder::complete(&path)?;
            add_tronic(&state, &path)?;
            return views(&state);
        }
        // The interface offers to set an empty folder up as a library.
        FolderKind::Empty => {
            return Err(CommandError::new("sources.emptyFolder").with("path", path.display()))
        }
        FolderKind::Kicad | FolderKind::Other => {}
    }
    // KiCad's own libraries have a known licence; other folders say their own.
    let official = path.join("symbols").join("Device.kicad_sym").is_file();
    let source = Source {
        id: next_id(&list),
        name: name_for(&path),
        path,
        license: if official {
            KICAD_LICENSE.to_owned()
        } else {
            "See the library's own notes".to_owned()
        },
        enabled: true,
        kind: SourceKind::Kicad,
    };
    list.push(source.clone());
    store_sources(&state, &list)?;
    start_indexing(&app, source);
    views(&state)
}

#[tauri::command(async)]
pub fn sources_remove(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<SourceView>, CommandError> {
    let mut list = sources(&state)?;
    list.retain(|source| source.id != id);
    store_sources(&state, &list)?;
    locked(&state.sources.indexes)?.remove(&id);
    if let Some(path) = index_path(&state, &id) {
        let _ = std::fs::remove_file(path);
    }
    views(&state)
}

#[tauri::command(async)]
pub fn sources_reindex(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<SourceView>, CommandError> {
    let source = sources(&state)?
        .into_iter()
        .find(|source| source.id == id)
        .ok_or_else(|| CommandError::new("sources.unknown"))?;
    if source.kind == SourceKind::Kicad {
        start_indexing(&app, source);
    } else {
        // Its files are read when they are needed; the list reads them again.
        if library_folder::inspect(&source.path) == FolderKind::Library {
            library_folder::complete(&source.path)?;
        }
        let _ = app.emit("sources-changed", ());
    }
    views(&state)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    id: String,
    library: String,
    name: String,
    description: String,
    source: String,
    footprint: Option<String>,
    skipped: Option<String>,
}

/// Searches the parts of all enabled sources.
#[tauri::command(async)]
pub fn library_search(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<SearchHit>, CommandError> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut hits = Vec::new();
    for source in sources(&state)?.into_iter().filter(|source| source.enabled) {
        let Some(index) = index_of(&state, &source.id) else {
            continue;
        };
        for entry in index.search(&query, SEARCH_LIMIT) {
            hits.push(SearchHit {
                id: format!("kicad:{}:{}", entry.library, entry.name),
                library: entry.library.clone(),
                name: entry.name.clone(),
                description: entry.description.clone(),
                source: source.name.clone(),
                footprint: entry.footprint.clone(),
                skipped: entry.skipped.clone(),
            });
        }
    }
    hits.truncate(SEARCH_LIMIT);
    Ok(hits)
}

/// A symbol library of a source, for browsing.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceLibrary {
    source: String,
    library: String,
    /// Parts that can be placed.
    usable: usize,
}

/// The symbol libraries of all enabled sources, by name.
#[tauri::command(async)]
pub fn library_source_libraries(
    state: State<'_, AppState>,
) -> Result<Vec<SourceLibrary>, CommandError> {
    let mut libraries = Vec::new();
    for source in sources(&state)?.into_iter().filter(|source| source.enabled) {
        let Some(index) = index_of(&state, &source.id) else {
            continue;
        };
        let mut usable = std::collections::BTreeMap::<&str, usize>::new();
        for entry in index.symbols() {
            *usable.entry(entry.library.as_str()).or_default() +=
                usize::from(entry.skipped.is_none());
        }
        libraries.extend(usable.into_iter().map(|(library, usable)| SourceLibrary {
            source: source.name.clone(),
            library: library.to_owned(),
            usable,
        }));
    }
    Ok(libraries)
}

/// The parts of one symbol library of the sources, by name.
#[tauri::command(async)]
pub fn library_source_browse(
    state: State<'_, AppState>,
    library: String,
) -> Result<Vec<SearchHit>, CommandError> {
    let mut hits = Vec::new();
    for source in sources(&state)?.into_iter().filter(|source| source.enabled) {
        let Some(index) = index_of(&state, &source.id) else {
            continue;
        };
        for entry in index.symbols().filter(|entry| entry.library == library) {
            hits.push(SearchHit {
                id: format!("kicad:{}:{}", entry.library, entry.name),
                library: entry.library.clone(),
                name: entry.name.clone(),
                description: entry.description.clone(),
                source: source.name.clone(),
                footprint: entry.footprint.clone(),
                skipped: entry.skipped.clone(),
            });
        }
    }
    hits.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(hits)
}

/// The definition of a part from a source, for the preview while placing. Placing
/// copies it into the project; this only reads it.
#[tauri::command(async)]
pub fn library_source_symbol(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<SymbolDef>, CommandError> {
    kicad_symbol(&state, &id)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceFootprint {
    id: String,
    library: String,
    name: String,
    /// One pad for each pin number of the symbol, no more and no less.
    fits: bool,
    mount: Option<tronic_kicad::Mount>,
}

/// The footprints of the sources that fit a symbol by KiCad's filters, for
/// choosing one in the schematic.
#[tauri::command(async)]
pub fn library_source_footprints(
    state: State<'_, AppState>,
    symbol: String,
) -> Result<Vec<SourceFootprint>, CommandError> {
    let Some((library, name)) = split_id(&symbol) else {
        return Ok(Vec::new());
    };
    let indexes = enabled_indexes(&state)?;
    let all: Vec<&Index> = indexes.iter().map(Arc::as_ref).collect();
    let Some(entry) = all.iter().find_map(|index| index.symbol(library, name)) else {
        return Ok(Vec::new());
    };
    Ok(footprint_candidates(&all, entry)
        .into_iter()
        .map(|footprint| SourceFootprint {
            id: footprint.id(),
            library: footprint.library.clone(),
            name: footprint.name.clone(),
            fits: footprint.pads == entry.pins,
            mount: footprint.mount(),
        })
        .collect())
}

/// A footprint of a library source found by its name.
#[derive(Serialize)]
pub struct FootprintHit {
    id: String,
    library: String,
    name: String,
    /// Numbered pads, each number once.
    pads: usize,
    mount: Option<tronic_kicad::Mount>,
}

/// Searches the footprints of all enabled sources by library and name.
#[tauri::command(async)]
pub fn library_footprint_search(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<FootprintHit>, CommandError> {
    let mut hits = Vec::new();
    for index in enabled_indexes(&state)? {
        for footprint in index.search_footprints(&query, SEARCH_LIMIT) {
            hits.push(FootprintHit {
                id: footprint.id(),
                library: footprint.library.clone(),
                name: footprint.name.clone(),
                pads: footprint.pads.len(),
                mount: footprint.mount(),
            });
        }
    }
    hits.truncate(SEARCH_LIMIT);
    Ok(hits)
}

pub(crate) fn enabled_indexes(state: &AppState) -> Result<Vec<Arc<Index>>, CommandError> {
    Ok(sources(state)?
        .into_iter()
        .filter(|source| source.enabled)
        .filter_map(|source| index_of(state, &source.id))
        .collect())
}

/// "kicad:Device:R" as library and name.
fn split_id(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix("kicad:")?.split_once(':')
}

/// A symbol of a source, converted, by its TronicCAD id.
pub fn kicad_symbol(state: &AppState, id: &str) -> Result<Option<SymbolDef>, CommandError> {
    let Some((library, name)) = split_id(id) else {
        return Ok(None);
    };
    for source in sources(state)?.into_iter().filter(|source| source.enabled) {
        let Some(index) = index_of(state, &source.id) else {
            continue;
        };
        let Some(file) = index.symbol_file(library) else {
            continue;
        };
        return match load_symbol(&file, library, name, &source.name, &source.license) {
            Ok(imported) => {
                let mut symbol = imported.symbol;
                // KiCad leaves the footprint of many parts open, naming only
                // those that fit; the part gets the one that fits best.
                let indexes = enabled_indexes(state)?;
                let all: Vec<&Index> = indexes.iter().map(Arc::as_ref).collect();
                if let Some(entry) = index.symbol(library, name) {
                    symbol.part.footprint = default_footprint(&all, entry);
                }
                Ok(Some(symbol))
            }
            Err(tronic_kicad::KicadError::Unsupported(reason)) => {
                Err(CommandError::new("sources.unsupported")
                    .with("name", name)
                    .with("reason", reason))
            }
            Err(error) => Err(CommandError::new("sources.unreadable")
                .with("name", name)
                .with("detail", error)),
        };
    }
    Ok(None)
}

/// Largest model file read on its own, as for models the user picks.
const MAX_KICAD_MODEL_BYTES: u64 = 64 * 1024 * 1024;
/// A model that takes longer is left out; the part keeps its body.
const KICAD_MODEL_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

/// The 3D model a KiCad footprint names, read and placed as KiCad places it.
/// None if the file is missing, unreadable or too slow; the part then keeps
/// its approximated body.
pub fn kicad_model(
    model: &tronic_kicad::model3d::ModelRef,
    footprint_file: &Path,
) -> Option<tronic_pcb::ImportedModel> {
    let file = model
        .candidates(footprint_file)
        .into_iter()
        .find(|candidate| candidate.is_file())?;
    if std::fs::metadata(&file).ok()?.len() > MAX_KICAD_MODEL_BYTES {
        return None;
    }
    let bytes = std::fs::read(&file).ok()?;
    let extension = file.extension()?.to_str()?.to_ascii_lowercase();
    let mut positions = match extension.as_str() {
        "step" | "stp" => {
            tronic_3d::parse_step_within(&bytes, KICAD_MODEL_LIMIT)
                .ok()?
                .positions
        }
        // KiCad's VRML models count in tenths of an inch.
        "wrl" => {
            let mut mesh = tronic_3d::parse_model("wrl", &bytes).ok()?;
            mesh.positions.iter_mut().for_each(|value| *value *= 2.54);
            mesh.positions
        }
        _ => return None,
    };
    model.place(&mut positions);
    Some(tronic_pcb::ImportedModel {
        name: file.file_name()?.to_string_lossy().into_owned(),
        positions,
        scale: 1.0,
        z_offset: 0.0,
    })
}

/// A KiCad footprint from the sources, with its 3D model if `models` is set.
fn load_kicad(file: &Path, library: &str, source: &Source, models: bool) -> Option<FootprintDef> {
    let imported = load_footprint(file, library, &source.name, &source.license).ok()?;
    let mut footprint = imported.footprint;
    if models {
        if let Some(model) = imported
            .model
            .as_ref()
            .and_then(|model| kicad_model(model, file))
        {
            footprint.model = Some(Arc::new(model));
            // The model is no longer left out.
            footprint
                .provenance
                .changes
                .retain(|change| change != "model");
        }
    }
    Some(footprint)
}

/// Finds a footprint: built in, in the own library, then in the sources.
/// KiCad footprints come with their 3D model, which takes a moment to read.
pub fn finder(state: &AppState) -> Result<impl Fn(&str) -> Option<FootprintDef>, CommandError> {
    finder_with(state, true)
}

/// As `finder`, without reading 3D models, for previews.
pub fn finder_with(
    state: &AppState,
    models: bool,
) -> Result<impl Fn(&str) -> Option<FootprintDef>, CommandError> {
    let own = crate::own_library::load(state)?.footprints;
    let kicad: Vec<(Source, Arc<Index>)> = sources(state)?
        .into_iter()
        .filter(|source| source.enabled)
        .filter_map(|source| {
            let index = index_of(state, &source.id)?;
            Some((source, index))
        })
        .collect();
    Ok(move |id: &str| {
        if let Some(found) =
            find_footprint(id).or_else(|| own.iter().find(|footprint| footprint.id == id).cloned())
        {
            return Some(found);
        }
        let (library, name) = split_id(id)?;
        kicad.iter().find_map(|(source, index)| {
            let file = index.footprint_file(library, name)?;
            load_kicad(&file, library, source, models)
        })
    })
}

/// What the properties show of a footprint: pads, print and courtyard.
#[derive(Serialize)]
pub struct FootprintPreview {
    name: String,
    pads: Vec<tronic_pcb::PadDef>,
    silk: Vec<[tronic_schematic::Point; 2]>,
    courtyard: [tronic_schematic::Point; 2],
}

/// A footprint for its preview: built in, own, or from a source.
#[tauri::command(async)]
pub fn library_footprint_preview(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<FootprintPreview>, CommandError> {
    let find = finder_with(&state, false)?;
    Ok(find(&id).map(|footprint| FootprintPreview {
        name: footprint.name,
        pads: footprint.pads,
        silk: footprint.silk,
        courtyard: footprint.courtyard,
    }))
}

/// The licences of the enabled sources, for the licence page.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceLicense {
    name: String,
    path: PathBuf,
    license: String,
}

#[tauri::command(async)]
pub fn sources_licenses(state: State<'_, AppState>) -> Result<Vec<SourceLicense>, CommandError> {
    Ok(sources(&state)?
        .into_iter()
        .map(|source| SourceLicense {
            name: source.name,
            path: source.path,
            license: source.license,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installations_get_a_readable_name() {
        assert_eq!(
            name_for(Path::new("C:/Program Files/KiCad/10.0/share/kicad")),
            "KiCad 10.0"
        );
        assert_eq!(name_for(Path::new("/usr/share/kicad")), "KiCad");
        assert_eq!(name_for(Path::new("D:/Bibliotheken/Meine")), "Meine");
        assert_eq!(split_id("kicad:Device:R"), Some(("Device", "R")));
        assert_eq!(split_id("device:resistor"), None);
    }
}
