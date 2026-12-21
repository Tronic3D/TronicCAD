//! The base library that comes with TronicCAD: a read-only TronicCAD library
//! folder with tens of thousands of parts. Reading all of them takes seconds
//! and their 3D models gigabytes, so the library is searched through an
//! index, built once in the background and kept, and a part is read only when
//! it is shown or placed.
//!
//! Its parts have ids starting with `lib:`, so that they never meet the
//! user's own parts (`own:`) or those of KiCad sources (`kicad:`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tronic_kicad::index::FileEntry;
use tronic_kicad::{FootprintEntry, Index, SymbolEntry};
use tronic_pcb::FootprintDef;
use tronic_project::library_folder::{
    self, FOOTPRINTS_DIR, FOOTPRINT_EXTENSION, MANIFEST_FILE, SYMBOLS_DIR, SYMBOL_EXTENSION,
};
use tronic_schematic::SymbolDef;

use crate::error::CommandError;
use crate::{locked, AppState};

/// The prefix of the ids of the base library's parts.
pub const PREFIX: &str = "lib:";
/// Points to another base library folder, for tests and development.
pub const FOLDER_VARIABLE: &str = "TRONICCAD_BASE_LIBRARY";
/// The folder name in the installed program's resources.
pub const RESOURCE_FOLDER: &str = "Basisbibliothek";
const INDEX_FILE: &str = "index-base.json";
/// Raised when what the index holds changes, so that old ones are rebuilt.
const INDEX_VERSION: u32 = 4;
/// The library a part belongs to when its origin names none.
const FALLBACK_LIBRARY: &str = "Basisbibliothek";

/// What tells whether the folder changed since the index was built: the
/// manifest, and the number and newest change of the part files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    manifest: (u64, u64),
    symbols: (usize, u64),
    footprints: (usize, u64),
}

#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    root: PathBuf,
    stamp: Stamp,
    name: String,
    license: String,
    index: Index,
}

/// The index of the base library, with where each part is stored.
#[derive(Debug)]
pub struct BaseIndex {
    pub name: String,
    pub license: String,
    pub root: PathBuf,
    pub index: Index,
    symbol_files: HashMap<String, PathBuf>,
    footprint_files: HashMap<String, PathBuf>,
}

impl BaseIndex {
    fn new(root: PathBuf, name: String, license: String, index: Index) -> Self {
        let mut symbol_files = HashMap::new();
        let mut footprint_files = HashMap::new();
        for (relative, file) in &index.files {
            for symbol in &file.symbols {
                symbol_files.insert(symbol.name.clone(), root.join(relative));
            }
            for footprint in &file.footprints {
                footprint_files.insert(footprint.name.clone(), root.join(relative));
            }
        }
        Self {
            name,
            license,
            root,
            index,
            symbol_files,
            footprint_files,
        }
    }

    pub fn symbols(&self) -> usize {
        self.symbol_files.len()
    }

    pub fn footprints(&self) -> usize {
        self.footprint_files.len()
    }

    pub fn has_footprint(&self, id: &str) -> bool {
        id.strip_prefix(PREFIX)
            .is_some_and(|name| self.footprint_files.contains_key(name))
    }

    pub fn symbol_entry(&self, name: &str) -> Option<&SymbolEntry> {
        let file = self.index.files.values().find(|file| {
            file.symbols
                .first()
                .is_some_and(|symbol| symbol.name == name)
        })?;
        file.symbols.first()
    }
}

/// Where the base library is and its index, once built.
#[derive(Default)]
pub struct BaseState {
    folder: Mutex<Option<PathBuf>>,
    index: Mutex<Option<Arc<BaseIndex>>>,
    building: AtomicBool,
    /// Held while an index is read, so that the last one asked for stays.
    loading: Mutex<()>,
    /// Where fetched versions of the library lie; None without a data folder.
    downloads: Option<PathBuf>,
}

impl BaseState {
    pub fn new(downloads: Option<PathBuf>) -> Self {
        Self {
            downloads,
            ..Self::default()
        }
    }

    /// A base library in this folder; for tests and at start.
    pub fn set_folder(&self, folder: Option<PathBuf>) {
        if let Ok(mut current) = self.folder.lock() {
            *current = folder;
        }
        if let Ok(mut index) = self.index.lock() {
            *index = None;
        }
    }
}

/// The id of a base library part.
pub fn id(name: &str) -> String {
    format!("{PREFIX}{name}")
}

/// A Windows path without the `\\?\` prefix, as people know it.
fn plain(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => path,
    }
}

/// The base library folder of the program: the one named by the variable, else the
/// one in the program's resources, if it holds a library.
fn shipped(app: &AppHandle) -> Option<PathBuf> {
    let folder = match std::env::var_os(FOLDER_VARIABLE) {
        Some(folder) => PathBuf::from(folder),
        None => plain(app.path().resource_dir().ok()?).join(RESOURCE_FOLDER),
    };
    folder.join(MANIFEST_FILE).is_file().then_some(folder)
}

/// The folder of the library in use.
pub fn folder(state: &AppState) -> Option<PathBuf> {
    locked(&state.base.folder).ok()?.clone()
}

/// Where fetched versions of the library lie.
pub fn downloads(state: &AppState) -> Option<PathBuf> {
    state.base.downloads.clone()
}

/// Uses another library folder from now on. The one before serves until the new
/// one is read, and stays when that fails. Whether it worked.
pub fn change_to(state: &AppState, root: &Path) -> bool {
    let set = |root: Option<PathBuf>| {
        locked(&state.base.folder).map(|mut folder| std::mem::replace(&mut *folder, root))
    };
    let Ok(before) = set(Some(root.to_path_buf())) else {
        return false;
    };
    let read = load_now(state).is_some_and(|base| base.root == root && base.symbols() > 0);
    if !read {
        let _ = set(before);
        load_now(state);
    }
    read
}

fn file_stamp(path: &Path) -> (u64, u64) {
    std::fs::metadata(path)
        .ok()
        .and_then(|meta| {
            let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            Some((modified.as_secs(), meta.len()))
        })
        .unwrap_or_default()
}

/// The part files of a subfolder, sorted, and their count and newest change.
fn part_files(folder: &Path, extension: &str) -> (Vec<PathBuf>, (usize, u64)) {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension()
                        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let newest = files
        .iter()
        .map(|file| file_stamp(file).0)
        .max()
        .unwrap_or(0);
    let count = files.len();
    (files, (count, newest))
}

/// The library of KiCad's that a part came from, as its origin names it, such
/// as "Device" in "KiCad-Bibliothek Device:R, Tag 9.0.9, umgewandelt".
fn origin_library(source: &str) -> String {
    source
        .split_whitespace()
        .find_map(|word| word.split_once(':').map(|(library, _)| library))
        .filter(|library| !library.is_empty())
        .unwrap_or(FALLBACK_LIBRARY)
        .to_owned()
}

fn sorted_numbers<'a>(numbers: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut list: Vec<String> = numbers
        .filter(|number| !number.is_empty())
        .map(str::to_owned)
        .collect();
    list.sort();
    list.dedup();
    list
}

fn symbol_entry(symbol: &SymbolDef) -> SymbolEntry {
    SymbolEntry {
        library: origin_library(&symbol.provenance.source),
        name: symbol.name.clone(),
        description: symbol.description.clone(),
        keywords: symbol.part.keywords.clone(),
        footprint: symbol
            .part
            .footprint
            .as_deref()
            .map(|footprint| id(footprint.strip_prefix("own:").unwrap_or(footprint))),
        footprint_filters: symbol.part.footprint_filters.clone(),
        pins: sorted_numbers(symbol.pins.iter().map(|pin| pin.number.as_str())),
        skipped: None,
        prefix: symbol.reference_prefix.clone(),
    }
}

fn footprint_entry(footprint: &FootprintDef) -> FootprintEntry {
    FootprintEntry {
        library: origin_library(&footprint.provenance.source),
        name: footprint.name.clone(),
        skipped: None,
        pads: sorted_numbers(footprint.pads.iter().map(|pad| pad.number.as_str())),
        through_hole: Some(tronic_kicad::index::has_through_hole(footprint)),
        pattern: tronic_kicad::index::pad_pattern(footprint),
    }
}

fn entry_of(file: &Path, symbol: bool) -> FileEntry {
    let mut entry = FileEntry {
        stamp: file_stamp(file),
        symbols: Vec::new(),
        footprints: Vec::new(),
        error: None,
    };
    if symbol {
        match library_folder::read_symbol(file) {
            Ok(read) => entry.symbols.push(symbol_entry(&read)),
            Err(error) => entry.error = Some(error),
        }
    } else {
        match library_folder::read_footprint(file) {
            Ok(read) => entry.footprints.push(footprint_entry(&read.footprint)),
            Err(error) => entry.error = Some(error),
        }
    }
    entry
}

/// Reads every part file of the folder, on all processor cores.
pub fn build(root: &Path) -> Result<BaseIndex, String> {
    let manifest = library_folder::read_manifest_file(root).map_err(|error| error.to_string())?;
    let (symbols, _) = part_files(&root.join(SYMBOLS_DIR), SYMBOL_EXTENSION);
    let (footprints, _) = part_files(&root.join(FOOTPRINTS_DIR), FOOTPRINT_EXTENSION);
    let jobs: Vec<(&PathBuf, bool)> = symbols
        .iter()
        .map(|file| (file, true))
        .chain(footprints.iter().map(|file| (file, false)))
        .collect();
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let chunk = jobs.len().div_ceil(threads).max(1);
    let read: Vec<(String, FileEntry)> = std::thread::scope(|scope| {
        let workers: Vec<_> = jobs
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|(file, symbol)| {
                            let relative = file
                                .strip_prefix(root)
                                .unwrap_or(file)
                                .to_string_lossy()
                                .replace('\\', "/");
                            (relative, entry_of(file, *symbol))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap_or_default())
            .collect()
    });
    let index = Index {
        version: tronic_kicad::index::INDEX_VERSION,
        root: root.to_path_buf(),
        files: read.into_iter().collect(),
    };
    Ok(BaseIndex::new(
        root.to_path_buf(),
        manifest.name,
        manifest.license,
        index,
    ))
}

fn stamp_of(root: &Path) -> Stamp {
    Stamp {
        manifest: file_stamp(&root.join(MANIFEST_FILE)),
        symbols: part_files(&root.join(SYMBOLS_DIR), SYMBOL_EXTENSION).1,
        footprints: part_files(&root.join(FOOTPRINTS_DIR), FOOTPRINT_EXTENSION).1,
    }
}

fn index_path(state: &AppState) -> Option<PathBuf> {
    state
        .data_directory
        .as_ref()
        .map(|directory| directory.join("library").join(INDEX_FILE))
}

/// The kept index, if it belongs to this folder as it is now.
fn kept(state: &AppState, root: &Path, stamp: Stamp) -> Option<BaseIndex> {
    let bytes = std::fs::read(index_path(state)?).ok()?;
    let stored: Stored = serde_json::from_slice(&bytes).ok()?;
    (stored.version == INDEX_VERSION && stored.root == root && stored.stamp == stamp)
        .then(|| BaseIndex::new(stored.root, stored.name, stored.license, stored.index))
}

fn keep(state: &AppState, base: &BaseIndex, stamp: Stamp) {
    let Some(path) = index_path(state) else {
        return;
    };
    let stored = Stored {
        version: INDEX_VERSION,
        root: base.root.clone(),
        stamp,
        name: base.name.clone(),
        license: base.license.clone(),
        index: base.index.clone(),
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec(&stored) {
        let _ = tronic_project::store::write_atomic(&path, &bytes);
    }
}

/// Builds or reads the index now, on this thread.
pub fn load_now(state: &AppState) -> Option<Arc<BaseIndex>> {
    let _reading = locked(&state.base.loading).ok()?;
    let root = locked(&state.base.folder).ok()?.clone()?;
    let stamp = stamp_of(&root);
    let base = match kept(state, &root, stamp) {
        Some(base) => base,
        None => {
            let base = build(&root)
                .map_err(|error| eprintln!("base library not readable: {error}"))
                .ok()?;
            keep(state, &base, stamp);
            base
        }
    };
    let base = Arc::new(base);
    if let Ok(mut index) = locked(&state.base.index) {
        *index = Some(base.clone());
    }
    Some(base)
}

/// Finds the base library and reads its index in the background; the
/// interface hears of it when it is ready.
pub fn start(app: &AppHandle) {
    let state = app.state::<AppState>();
    let downloads = downloads(&state);
    let used = crate::library_download::newest(shipped(app), downloads.as_deref());
    state.base.set_folder(used.clone());
    if state.base.building.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        let state = handle.state::<AppState>();
        load_now(&state);
        state.base.building.store(false, Ordering::SeqCst);
        // Also when it could not be read: the interface stops waiting.
        let _ = handle.emit("sources-changed", ());
        if let Some(downloads) = downloads {
            crate::library_download::clean(&downloads, used.as_deref());
        }
    });
}

/// The index, if it is ready.
pub fn index(state: &AppState) -> Option<Arc<BaseIndex>> {
    locked(&state.base.index).ok()?.clone()
}

/// Whether the library is there but its index is not ready yet.
pub fn is_reading(state: &AppState) -> bool {
    index(state).is_none() && state.base.building.load(Ordering::SeqCst)
}

/// How the base library stands, for the settings.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BaseView {
    /// "ready", "indexing" or "missing".
    status: &'static str,
    name: String,
    license: String,
    path: Option<PathBuf>,
    symbols: usize,
    footprints: usize,
}

pub fn view(state: &AppState) -> BaseView {
    let folder = folder(state);
    match index(state) {
        Some(base) => BaseView {
            status: "ready",
            name: base.name.clone(),
            license: base.license.clone(),
            path: Some(base.root.clone()),
            symbols: base.symbols(),
            footprints: base.footprints(),
        },
        None => BaseView {
            status: if folder.is_some() && state.base.building.load(Ordering::SeqCst) {
                "indexing"
            } else {
                "missing"
            },
            name: String::new(),
            license: String::new(),
            path: folder,
            symbols: 0,
            footprints: 0,
        },
    }
}

#[tauri::command(async)]
pub fn base_library_view(state: tauri::State<'_, AppState>) -> BaseView {
    view(&state)
}

/// The designator a part is listed under: its reference prefix without a
/// trailing unit number ("U6" is "U"), "IC" as "U", and every flag or power
/// symbol ("#GND", "#FLG") with the power symbols.
pub fn designator(prefix: &str) -> String {
    let prefix = prefix.trim();
    if prefix.starts_with('#') {
        return "#PWR".to_owned();
    }
    let letters = prefix.trim_end_matches(|c: char| c.is_ascii_digit());
    match letters {
        "" => "?".to_owned(),
        "IC" => "U".to_owned(),
        other => other.to_owned(),
    }
}

/// A part of the base library as the part list shows it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BasePart {
    pub id: String,
    pub name: String,
    pub description: String,
    /// The library of KiCad's it came from, such as "Device".
    pub library: String,
}

/// How many parts each designator has.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BaseGroup {
    pub designator: String,
    pub count: usize,
}

pub fn groups(base: &BaseIndex) -> Vec<BaseGroup> {
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    for entry in base.index.symbols() {
        *counts.entry(designator(&entry.prefix)).or_default() += 1;
    }
    counts
        .into_iter()
        .map(|(designator, count)| BaseGroup { designator, count })
        .collect()
}

/// The parts of the designators given, sorted by name. The interface asks for
/// several at once when it puts unknown designators into one group.
pub fn group_parts(base: &BaseIndex, designators: &[String]) -> Vec<BasePart> {
    let mut parts: Vec<BasePart> = base
        .index
        .symbols()
        .filter(|entry| designators.contains(&designator(&entry.prefix)))
        .map(|entry| BasePart {
            id: id(&entry.name),
            name: entry.name.clone(),
            description: entry.description.clone(),
            library: entry.library.clone(),
        })
        .collect();
    parts.sort_by_cached_key(|part| part.name.to_lowercase());
    parts
}

#[tauri::command(async)]
pub fn base_library_groups(state: tauri::State<'_, AppState>) -> Vec<BaseGroup> {
    index(&state).map(|base| groups(&base)).unwrap_or_default()
}

#[tauri::command(async)]
pub fn base_library_group(
    state: tauri::State<'_, AppState>,
    designators: Vec<String>,
) -> Vec<BasePart> {
    index(&state)
        .map(|base| group_parts(&base, &designators))
        .unwrap_or_default()
}

/// A symbol of the base library, with ids the program uses for it: its own,
/// that of its footprint, and its library as category.
pub fn symbol(state: &AppState, id: &str) -> Result<Option<SymbolDef>, CommandError> {
    let Some(name) = id.strip_prefix(PREFIX) else {
        return Ok(None);
    };
    let Some(base) = index(state) else {
        return Ok(None);
    };
    let Some(file) = base.symbol_files.get(name) else {
        return Ok(None);
    };
    let mut symbol = library_folder::read_symbol(file).map_err(|detail| {
        CommandError::new("sources.unreadable")
            .with("name", name)
            .with("detail", detail)
    })?;
    let entry = symbol_entry(&symbol);
    symbol.id = self::id(name);
    symbol.category = format!("{PREFIX}{}", entry.library);
    symbol.part.footprint = match entry.footprint.as_deref() {
        Some(own) if base.has_footprint(own) => Some(own.to_owned()),
        _ => tronic_kicad::plainest_fitting(&[&base.index], &entry)
            .map(|footprint| self::id(&footprint.name)),
    };
    Ok(Some(symbol))
}

/// A footprint of the base library, with its 3D model if `models` is set.
pub fn footprint(base: &BaseIndex, id: &str, models: bool) -> Option<FootprintDef> {
    let name = id.strip_prefix(PREFIX)?;
    let stored = library_folder::read_footprint(base.footprint_files.get(name)?).ok()?;
    let mut footprint = stored.footprint;
    footprint.id = self::id(name);
    if models {
        footprint.model = stored
            .model
            .as_ref()
            .and_then(|model| crate::own_library::model(&base.root, model));
    }
    Some(footprint)
}

/// Where the model of a footprint of the base library is and how it sits;
/// None without one.
pub fn model_ref(base: &BaseIndex, id: &str) -> Option<(PathBuf, library_folder::ModelRef)> {
    let name = id.strip_prefix(PREFIX)?;
    let stored = library_folder::read_footprint(base.footprint_files.get(name)?).ok()?;
    let model = stored.model?;
    Some((
        library_folder::Contents::model_path(&base.root, &model),
        model,
    ))
}

/// The footprints that fit a symbol of the base library, by its filters.
pub fn candidates<'a>(base: &'a BaseIndex, symbol: &str) -> Vec<&'a FootprintEntry> {
    let Some(entry) = symbol
        .strip_prefix(PREFIX)
        .and_then(|name| base.symbol_entry(name))
    else {
        return Vec::new();
    };
    tronic_kicad::footprint_candidates(&[&base.index], entry)
}

/// The footprints of the base library a placed part can change to: a pad for
/// every pin and `pads` pads, as many as its current footprint, sorted by name.
/// Of those, the ones the symbol's footprint filters allow; without such, the
/// ones of the library the current footprint (`current`) comes from; only then
/// all. A two-pin part fits nearly 3000 footprints, which no list can show.
/// The index knows the pad numbers, so no footprint is read for this.
pub fn alternatives<'a>(
    base: &'a BaseIndex,
    symbol: &SymbolDef,
    current: &str,
    pads: usize,
) -> Vec<&'a FootprintEntry> {
    if symbol.pins.is_empty() {
        return Vec::new();
    }
    let fits = |footprint: &&FootprintEntry| {
        footprint.pads.len() == pads
            && symbol
                .pins
                .iter()
                .all(|pin| footprint.pads.contains(&pin.number))
    };
    let mut found: Vec<&FootprintEntry> = candidates(base, &symbol.id)
        .into_iter()
        .filter(fits)
        .collect();
    if found.is_empty() {
        let library = current.strip_prefix(PREFIX).and_then(|name| {
            base.index
                .footprints()
                .find(|footprint| footprint.name == name)
                .map(|footprint| footprint.library.as_str())
        });
        if let Some(library) = library {
            found = base
                .index
                .footprints()
                .filter(|footprint| footprint.library == library)
                .filter(fits)
                .collect();
        }
    }
    if found.is_empty() {
        found = base.index.footprints().filter(fits).collect();
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found.dedup_by(|a, b| a.name == b.name);
    found
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn symbol_json(name: &str, library: &str, footprint: Option<&str>, pins: &[&str]) -> String {
        let pins: Vec<String> = pins
            .iter()
            .enumerate()
            .map(|(i, number)| {
                format!(
                    r#"{{"number":"{number}","name":"","kind":"passive","at":{{"x":0,"y":{}}},"direction":"right","length":2540000}}"#,
                    i64::try_from(i).unwrap() * 2_540_000
                )
            })
            .collect();
        let footprint = footprint.map_or("null".to_owned(), |f| format!("\"own:{f}\""));
        format!(
            r#"{{"format":"tronicsymbol","format_version":1,"symbol":{{"id":"own:{name}","name":"{name}","category":"custom","kind":"part","reference_prefix":"R","default_value":"{name}","description":"Widerstand {name}","graphics":[],"pins":[{}],"part":{{"footprint":{footprint},"model_3d":null,"manufacturer":"","part_number":"","datasheet":null,"limits":[],"keywords":"resistor","footprint_filters":["R_*"]}},"provenance":{{"source":"KiCad-Bibliothek {library}:{name}, Tag 9.0.9, umgewandelt","author":"KiCad Libraries Team","license":"CC BY-SA 4.0","reviewed":false}}}}}}"#,
            pins.join(",")
        )
    }

    fn footprint_json(name: &str, library: &str, pads: &[&str], model: Option<&str>) -> String {
        let pads: Vec<String> = pads
            .iter()
            .enumerate()
            .map(|(i, number)| {
                format!(
                    r#"{{"number":"{number}","at":{{"x":{},"y":0}},"size":{{"x":1000000,"y":1000000}},"shape":"rect","drill":null,"plated":true}}"#,
                    i64::try_from(i).unwrap() * 2_000_000
                )
            })
            .collect();
        let model = model.map_or(String::new(), |file| {
            format!(
                r#","model":{{"file":"{file}","scale":1.0,"z_offset":0.0,"offset":[1.0,0.0,0.0]}}"#
            )
        });
        format!(
            r#"{{"format":"tronicfootprint","format_version":1,"footprint":{{"id":"own:{name}","name":"{name}","pads":[{}],"silk":[],"courtyard":[{{"x":-1000000,"y":-1000000}},{{"x":3000000,"y":1000000}}],"provenance":{{"source":"KiCad-Bibliothek {library}:{name}, Tag 9.0.9, umgewandelt","author":"KiCad Libraries Team","license":"CC BY-SA 4.0","reviewed":false}},"body":[],"graphics":[{{"layer":"fab","width":100000,"shape":{{"type":"rect","a":{{"x":-1000000,"y":-625000}},"b":{{"x":3000000,"y":625000}},"filled":false}}}}]}}{model}}}"#,
            pads.join(",")
        )
    }

    /// A small base library: a resistor that names its footprint, one that
    /// names none, two footprints, one with a model.
    fn folder() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for sub in ["symbols", "footprints", "3dmodels", "datasheets"] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
        }
        std::fs::write(
            root.join(MANIFEST_FILE),
            r#"{"format":"troniclibraryfolder","format_version":1,"name":"Basisbibliothek Test","description":"","license":"CC BY-SA 4.0"}"#,
        )
        .unwrap();
        let write = |path: &str, text: String| std::fs::write(root.join(path), text).unwrap();
        write(
            "symbols/R.tronicsym",
            symbol_json("R", "Device", Some("R_0805"), &["1", "2"]),
        );
        write(
            "symbols/R_Small.tronicsym",
            symbol_json("R_Small", "Device", None, &["1", "2"]),
        );
        write("symbols/kaputt.tronicsym", "{".to_owned());
        write(
            "footprints/R_0805.tronicfp",
            footprint_json("R_0805", "Resistor_SMD", &["1", "2"], Some("R_0805.stl")),
        );
        write(
            "footprints/R_1206.tronicfp",
            footprint_json("R_1206", "Resistor_SMD", &["1", "2"], None),
        );
        // One triangle, 1 mm wide, at the origin.
        let mut stl = vec![0u8; 80];
        stl.extend_from_slice(&1u32.to_le_bytes());
        for value in [
            0.0f32, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0,
        ] {
            stl.extend_from_slice(&value.to_le_bytes());
        }
        stl.extend_from_slice(&[0, 0]);
        std::fs::write(root.join("3dmodels/R_0805.stl"), stl).unwrap();
        dir
    }

    fn state_with(root: &Path, data: &Path) -> AppState {
        let mut state = AppState::for_tests().unwrap();
        state.data_directory = Some(data.to_path_buf());
        state.base.set_folder(Some(root.to_path_buf()));
        state
    }

    #[test]
    fn the_index_holds_every_readable_part_with_its_library_of_origin() {
        let dir = folder();
        let base = build(dir.path()).unwrap();
        assert_eq!(base.name, "Basisbibliothek Test");
        assert_eq!((base.symbols(), base.footprints()), (2, 2));
        let r = base.symbol_entry("R").unwrap();
        assert_eq!(r.library, "Device");
        assert_eq!(r.footprint.as_deref(), Some("lib:R_0805"));
        assert_eq!(r.pins, vec!["1".to_owned(), "2".to_owned()]);
        let broken = &base.index.files["symbols/kaputt.tronicsym"];
        assert!(broken.error.is_some());
        let found: Vec<&str> = base
            .index
            .search("resistor", 10)
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(found, vec!["R", "R_Small"]);
    }

    #[test]
    fn a_part_is_read_when_needed_with_base_ids_and_a_fitting_footprint() {
        let dir = folder();
        let data = tempfile::tempdir().unwrap();
        let state = state_with(dir.path(), data.path());
        assert!(
            symbol(&state, "lib:R").unwrap().is_none(),
            "not before the index"
        );
        load_now(&state).unwrap();
        let r = symbol(&state, "lib:R").unwrap().unwrap();
        assert_eq!(r.id, "lib:R");
        assert_eq!(r.category, "lib:Device");
        assert_eq!(r.part.footprint.as_deref(), Some("lib:R_0805"));
        // Without a footprint of its own, the plainest that fits its filter.
        let small = symbol(&state, "lib:R_Small").unwrap().unwrap();
        assert_eq!(small.part.footprint.as_deref(), Some("lib:R_0805"));
        assert!(symbol(&state, "lib:Nichts").unwrap().is_none());
        assert!(symbol(&state, "own:R").unwrap().is_none());
        let fitting: Vec<String> = candidates(&index(&state).unwrap(), "lib:R")
            .iter()
            .map(|footprint| footprint.name.clone())
            .collect();
        assert_eq!(fitting, vec!["R_0805".to_owned(), "R_1206".to_owned()]);
    }

    #[test]
    fn a_footprint_brings_its_model_only_when_asked_and_shifted_by_its_offset() {
        let dir = folder();
        let base = build(dir.path()).unwrap();
        let plain = footprint(&base, "lib:R_0805", false).unwrap();
        assert_eq!(plain.id, "lib:R_0805");
        assert!(plain.model.is_none());
        let with = footprint(&base, "lib:R_0805", true).unwrap();
        let model = with.model.unwrap();
        // The corners moved 1 mm in x.
        assert_eq!(&model.positions[0..3], &[1.0, 0.0, 0.0]);
        assert_eq!(&model.positions[3..6], &[2.0, 0.0, 0.0]);
        assert!(footprint(&base, "lib:R_1206", true)
            .unwrap()
            .model
            .is_none());
        assert!(footprint(&base, "lib:Nichts", true).is_none());
    }

    /// Colours and the view from above of real models, with the time each
    /// takes; after a release build.
    #[test]
    #[ignore = "needs target/release/Basisbibliothek"]
    fn library_models_have_colours_and_a_view_from_above() {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/release/Basisbibliothek");
        for name in [
            "SOIC-8_3.9x4.9mm_P1.27mm",
            "R_0805_2012Metric",
            "LED_D5.0mm",
            "CP_Radial_D10.0mm_P5.00mm",
            "TO-220-3_Vertical",
            "PinHeader_1x04_P2.54mm_Vertical",
            "Molex_SlimStack_54722-0804_2x40_P0.50mm_Vertical",
            "L_CommonMode_Toroid_Vertical_L30.5mm_W15.2mm_Px10.16mm_Py20.32mm_Bourns_8100",
        ] {
            let reference = library_folder::ModelRef {
                file: format!("{name}.step"),
                scale: 1.0,
                z_offset: 0.0,
                offset: [0.0; 3],
                rotate: [0.0; 3],
            };
            let start = std::time::Instant::now();
            let model = crate::own_library::model(&root, &reference).unwrap();
            let read = start.elapsed();
            let start = std::time::Instant::now();
            let view = tronic_pcb::model_view::top_view(&model);
            let points: usize = view
                .iter()
                .flat_map(|piece| piece.shapes.iter().flatten())
                .map(Vec::len)
                .sum();
            println!(
                "{name}: {} triangles, {} colours, read {read:?}, top view {:?}, {} pieces, {points} points",
                model.positions.len() / 9,
                model.colors.len(),
                start.elapsed(),
                view.len(),
            );
            assert!(!view.is_empty(), "{name}");
        }
    }

    #[test]
    fn a_library_footprint_opens_with_its_model_and_keeps_it_placed_in_a_copy() {
        use crate::editors::{
            footprint_editor_load_in, footprint_editor_preview_in, footprint_editor_save_in,
        };
        let dir = folder();
        let data = tempfile::tempdir().unwrap();
        let mut state = state_with(dir.path(), data.path());
        state.library_home = Some(data.path().join("Eigene"));
        load_now(&state).unwrap();
        let opened = serde_json::to_value(
            footprint_editor_load_in(&state, "lib:R_0805")
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        let model = &opened["model"];
        assert!(
            model["path"].as_str().unwrap().ends_with("R_0805.stl"),
            "{model}"
        );
        assert_eq!(model["offset"], serde_json::json!([1.0, 0.0, 0.0]));

        // Turned a quarter about Z and lifted: the preview shows it so, with
        // the pads on the plate.
        let spec = |name: &str| {
            let mut model = model.clone();
            model["rotate"] = serde_json::json!([0.0, 0.0, 90.0]);
            model["offset"] = serde_json::json!([1.0, 0.0, 0.5]);
            serde_json::from_value(serde_json::json!({
                "name": name,
                "pads": opened["pads"],
                "graphics": opened["graphics"],
                "body": opened["body"],
                "model": model,
            }))
            .unwrap()
        };
        let preview =
            serde_json::to_value(footprint_editor_preview_in(&state, spec("R")).unwrap()).unwrap();
        assert_eq!(preview["modelFailed"], false);
        assert_eq!(preview["board"]["pads"].as_array().unwrap().len(), 2);
        let part = &preview["scene"]["parts"][0];
        assert_eq!(part["has_model"], true);
        let corners: Vec<f64> = part["meshes"][0]["mesh"]["positions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_f64().unwrap())
            .collect();
        // (1,0,0) turns to (0,-1,0) as in KiCad, moves to (1,-1,0.5); the
        // scene's Y points up as the model's, Z is the height.
        let near = |a: f64, b: f64| (a - b).abs() < 1e-4;
        assert!(
            near(corners[3], 1.0) && near(corners[4], -1.0) && near(corners[5], 0.5),
            "{corners:?}"
        );

        // Saved as a copy, the model goes along with its placement.
        footprint_editor_save_in(&state, spec("R Kopie"), None, false).unwrap();
        let copy = serde_json::to_value(
            footprint_editor_load_in(&state, "own:R Kopie")
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        assert!(copy["model"]["path"]
            .as_str()
            .unwrap()
            .ends_with("R Kopie.stl"));
        assert_eq!(copy["model"]["rotate"], serde_json::json!([0.0, 0.0, 90.0]));
        assert_eq!(copy["model"]["offset"], serde_json::json!([1.0, 0.0, 0.5]));

        // A model that cannot be read leaves the body and says so.
        let mut missing = spec("R");
        missing.model.as_mut().unwrap().path = data.path().join("fehlt.step");
        let preview = footprint_editor_preview_in(&state, missing).unwrap();
        assert!(serde_json::to_value(&preview).unwrap()["modelFailed"] == true);
    }

    #[test]
    fn a_footprint_without_a_model_has_no_body_either() {
        let dir = folder();
        let base = build(dir.path()).unwrap();
        let chip = footprint(&base, "lib:R_0805", false).unwrap();
        assert!(chip.body.is_empty() && !chip.has_3d());
    }

    #[test]
    fn a_packed_model_is_read_like_the_plain_one() {
        use std::io::Write;
        let dir = folder();
        let models = dir.path().join("3dmodels");
        let plain = std::fs::read(models.join("R_0805.stl")).unwrap();
        let mut packer = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        packer.write_all(&plain).unwrap();
        std::fs::write(models.join("R_0805.stl.gz"), packer.finish().unwrap()).unwrap();
        std::fs::remove_file(models.join("R_0805.stl")).unwrap();
        let base = build(dir.path()).unwrap();
        let model = footprint(&base, "lib:R_0805", true).unwrap().model.unwrap();
        assert_eq!(model.name, "R_0805.stl");
        assert_eq!(&model.positions[0..3], &[1.0, 0.0, 0.0]);
        // A broken packed file is no model, not an error of the footprint.
        std::fs::write(models.join("R_0805.stl.gz"), b"kaputt").unwrap();
        let base = build(dir.path()).unwrap();
        assert!(footprint(&base, "lib:R_0805", true)
            .unwrap()
            .model
            .is_none());
    }

    #[test]
    fn parts_are_listed_by_designator() {
        assert_eq!(designator("U6"), "U");
        assert_eq!(designator("IC"), "U");
        assert_eq!(designator("#GND"), "#PWR");
        assert_eq!(designator(" RN "), "RN");
        assert_eq!(designator(""), "?");
        let dir = folder();
        let base = build(dir.path()).unwrap();
        assert_eq!(
            groups(&base),
            vec![BaseGroup {
                designator: "R".to_owned(),
                count: 2
            }]
        );
        let parts = group_parts(&base, &["R".to_owned()]);
        assert_eq!(
            parts
                .iter()
                .map(|part| part.id.as_str())
                .collect::<Vec<_>>(),
            ["lib:R", "lib:R_Small"]
        );
        assert_eq!(parts[0].library, "Device");
        assert!(group_parts(&base, &["U".to_owned()]).is_empty());
    }

    #[test]
    fn a_placed_part_can_change_to_base_footprints_with_its_pads() {
        let dir = folder();
        let root = dir.path();
        // A capacitor footprint with two pads, from another library.
        std::fs::write(
            root.join("footprints/C_0805.tronicfp"),
            footprint_json("C_0805", "Capacitor_SMD", &["1", "2"], None),
        )
        .unwrap();
        let base = build(root).unwrap();
        let names = |found: Vec<&FootprintEntry>| {
            found
                .iter()
                .map(|footprint| footprint.name.clone())
                .collect::<Vec<_>>()
        };
        // The base resistor allows R_* only.
        let mut resistor = tronic_library::builtin()
            .into_iter()
            .find(|symbol| symbol.id == "device:resistor")
            .unwrap();
        resistor.id = "lib:R".to_owned();
        assert_eq!(
            names(alternatives(&base, &resistor, "lib:R_0805", 2)),
            ["R_0805", "R_1206"]
        );
        // Without filters: the library of the current footprint, else all.
        resistor.id = "device:resistor".to_owned();
        assert_eq!(
            names(alternatives(&base, &resistor, "lib:C_0805", 2)),
            ["C_0805"]
        );
        assert_eq!(
            names(alternatives(&base, &resistor, "builtin:R_0603", 2)),
            ["C_0805", "R_0805", "R_1206"]
        );
        // As many pads as the current footprint, and one for every pin.
        assert!(alternatives(&base, &resistor, "lib:R_0805", 3).is_empty());
        let mut odd = resistor.clone();
        odd.pins[1].number = "3".to_owned();
        assert!(alternatives(&base, &odd, "lib:R_0805", 2).is_empty());
    }

    #[test]
    fn the_index_is_kept_and_built_again_when_the_folder_changes() {
        let dir = folder();
        let data = tempfile::tempdir().unwrap();
        let state = state_with(dir.path(), data.path());
        load_now(&state).unwrap();
        assert!(data.path().join("library").join(INDEX_FILE).is_file());
        let stamp = stamp_of(dir.path());
        assert!(kept(&state, dir.path(), stamp).is_some());
        std::fs::write(
            dir.path().join("symbols/C.tronicsym"),
            symbol_json("C", "Device", None, &["1", "2"]),
        )
        .unwrap();
        assert!(kept(&state, dir.path(), stamp_of(dir.path())).is_none());
        assert_eq!(load_now(&state).unwrap().symbols(), 3);
    }

    #[test]
    fn without_a_folder_there_is_no_base_library() {
        let state = AppState::for_tests().unwrap();
        assert!(load_now(&state).is_none());
        assert_eq!(view(&state).status, "missing");
    }

    #[test]
    fn the_library_of_origin_is_read_from_the_source() {
        assert_eq!(
            origin_library("KiCad-Bibliothek Device:R, Tag 9.0.9, umgewandelt"),
            "Device"
        );
        assert_eq!(origin_library("eigene Zeichnung"), FALLBACK_LIBRARY);
        assert_eq!(origin_library(":R"), FALLBACK_LIBRARY);
    }

    #[test]
    fn a_model_is_turned_and_moved_as_kicad_places_it() {
        let corners = vec![1.0f32, 0.0, 0.0, 0.0, 2.0, 0.5, -1.5, 0.25, 1.0];
        let reference = library_folder::ModelRef {
            file: "a.step".to_owned(),
            scale: 1.0,
            z_offset: 0.0,
            offset: [0.5, -1.0, 0.25],
            rotate: [30.0, -45.0, 90.0],
        };
        let mut ours = corners.clone();
        crate::own_library::shift(&mut ours, &reference);
        let mut kicad = corners;
        tronic_kicad::model3d::ModelRef {
            path: String::new(),
            offset: [0.5, -1.0, 0.25],
            scale: [1.0; 3],
            rotate: [30.0, -45.0, 90.0],
        }
        .place(&mut kicad);
        for (a, b) in ours.iter().zip(&kicad) {
            assert!((a - b).abs() < 1e-5, "{ours:?} {kicad:?}");
        }
        // A quarter turn about Z takes x to -y, then the offset is added.
        let mut point = vec![1.0f32, 0.0, 0.0];
        crate::own_library::shift(
            &mut point,
            &library_folder::ModelRef {
                rotate: [0.0, 0.0, 90.0],
                offset: [0.5, 0.0, 0.0],
                ..reference
            },
        );
        assert!(
            (point[0] - 0.5).abs() < 1e-6 && (point[1] + 1.0).abs() < 1e-6,
            "{point:?}"
        );
    }

    #[test]
    fn the_resource_path_is_shown_without_the_long_path_prefix() {
        assert_eq!(
            plain(PathBuf::from(r"\\?\C:\Programme\TronicCAD")),
            PathBuf::from(r"C:\Programme\TronicCAD")
        );
        assert_eq!(
            plain(PathBuf::from(r"\\?\UNC\nas\x")),
            PathBuf::from(r"\\?\UNC\nas\x")
        );
        assert_eq!(
            plain(PathBuf::from("/opt/troniccad")),
            PathBuf::from("/opt/troniccad")
        );
    }

    #[test]
    fn pin_and_pad_numbers_are_sorted_once_without_empty_ones() {
        assert_eq!(
            sorted_numbers(["2", "1", "", "2"].into_iter()),
            vec!["1".to_owned(), "2".to_owned()]
        );
    }
}
