//! The user's libraries: parts made in the designer, available in every
//! project. Each is a TronicCAD library folder (`tronic_project::library_folder`):
//! the own library, by default in the documents folder, and any TronicCAD
//! library added as a source. A project gets a copy of a part when it is used.
//!
//! Older versions kept the own library as one `.troniclib` file in the data
//! directory. It is taken over into the folder once and stays as a backup.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;
use tauri::{AppHandle, State};
use tronic_library::{
    build_footprint, check_drawn, decode_full, dimensions_from_rows, land_pattern,
    rectangular_part, template_pads, CustomPartSpec, Density, DimensionRow, DrawnError,
    DrawnSymbol, FootprintDesign, FootprintTemplate, LandPattern, Library, PackageDimensions,
    PackageFamily, SpecPin, TightPads,
};
use tronic_pcb::{ImportedModel, PadDef};
use tronic_project::library_folder::{self, Contents, FolderKind, ModelSource};
use tronic_project::store;
use tronic_schematic::{validate_symbol, Provenance, SymbolDef};

use crate::error::CommandError;
use crate::{locked, AppState};

const LEGACY_FILE: &str = "own-library.troniclib";
const MAX_MODEL_BYTES: u64 = 256 * 1024 * 1024;
/// Where the own library is, if the user chose a folder.
pub const OWN_PATH_KEY: &str = "own_library_path";
/// How many parts were taken over from the old library file, once it was.
const MIGRATED_KEY: &str = "own_library_migrated";
/// The library the designer saved to last.
pub(crate) const LAST_KEY: &str = "designer_library";
/// The key of the own library among the writable ones; sources use their id.
const OWN: &str = "own";

fn legacy_path(state: &AppState) -> Option<PathBuf> {
    state
        .data_directory
        .as_ref()
        .map(|directory| directory.join("library").join(LEGACY_FILE))
}

fn setting(state: &AppState, key: &str) -> Result<Option<String>, CommandError> {
    Ok(locked(&state.data)?
        .setting(key)?
        .filter(|value| !value.is_empty()))
}

/// The default folder of the own library.
pub fn default_path(state: &AppState) -> Option<PathBuf> {
    state.library_home.clone()
}

/// The folder of the own library: the one the user chose, else the default.
pub fn own_path(state: &AppState) -> Result<PathBuf, CommandError> {
    if let Some(chosen) = setting(state, OWN_PATH_KEY)?
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
    {
        return Ok(chosen);
    }
    default_path(state).ok_or_else(|| CommandError::new("designer.noDataDirectory"))
}

/// A library the designer can write to.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Writable {
    /// "own" for the own library, else the id of its source.
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    pub(crate) own: bool,
    /// Its folder is there and is a library. The own library is made when
    /// the first part is saved.
    pub(crate) present: bool,
}

pub(crate) fn writable(state: &AppState) -> Result<Vec<Writable>, CommandError> {
    let mut list = Vec::new();
    if let Ok(path) = own_path(state) {
        let manifest = library_folder::manifest(&path).ok();
        list.push(Writable {
            key: OWN.to_owned(),
            name: manifest
                .as_ref()
                .map(|m| m.name.clone())
                .unwrap_or_default(),
            present: manifest.is_some(),
            path,
            own: true,
        });
    }
    for (id, name, path) in crate::sources::tronic_sources(state)? {
        if list.iter().any(|known| known.path == path) {
            continue;
        }
        list.push(Writable {
            key: id,
            name,
            present: library_folder::inspect(&path) == FolderKind::Library,
            path,
            own: false,
        });
    }
    Ok(list)
}

/// A model read once and kept while its file stays the same.
type ModelKey = (
    PathBuf,
    Option<SystemTime>,
    u64,
    u32,
    u32,
    [u32; 3],
    [u32; 3],
);
/// Models kept in memory at most; with the base library a session can look
/// at many, and the oldest are read again when needed.
const MAX_CACHED_MODELS: usize = 256;

fn model_cache() -> &'static Mutex<HashMap<ModelKey, Option<Arc<ImportedModel>>>> {
    static CACHE: OnceLock<Mutex<HashMap<ModelKey, Option<Arc<ImportedModel>>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Turns the triangles by the model's rotation, then moves them by its offset,
/// the way KiCad places a model: about X, Y and Z by the negated angles. The
/// offset is in millimetres and the positions are scaled when drawn, so it is
/// divided by the scale here; the scale is the same on all axes, so the turn
/// may come before it.
pub(crate) fn shift(positions: &mut [f32], reference: &library_folder::ModelRef) {
    if reference.scale <= 0.0 || (reference.offset == [0.0; 3] && reference.rotate == [0.0; 3]) {
        return;
    }
    let [ax, ay, az] = reference
        .rotate
        .map(|degrees| f64::from(-degrees).to_radians());
    let (sx, cx) = ax.sin_cos();
    let (sy, cy) = ay.sin_cos();
    let (sz, cz) = az.sin_cos();
    let step = reference
        .offset
        .map(|value| f64::from(value / reference.scale));
    for corner in positions.as_chunks_mut::<3>().0 {
        let mut v = corner.map(f64::from);
        v = [v[0], cx * v[1] - sx * v[2], sx * v[1] + cx * v[2]];
        v = [cy * v[0] + sy * v[2], v[1], -sy * v[0] + cy * v[2]];
        v = [cz * v[0] - sz * v[1], sz * v[0] + cz * v[1], v[2]];
        for (value, (turned, by)) in corner.iter_mut().zip(v.into_iter().zip(step)) {
            *value = (turned + by) as f32;
        }
    }
}

/// A STEP file that takes longer to read is left out, as for library sources.
const STEP_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

pub(crate) fn read_model(path: &Path) -> Result<tronic_3d::Mesh, CommandError> {
    let read_error = |source: std::io::Error| {
        CommandError::new("model.io")
            .with("path", path.display())
            .with("detail", source)
    };
    let packed = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(PACKED));
    let bytes = if packed {
        // The setup carries the base library's models packed; they are
        // unpacked here, no larger than an unpacked file may be.
        use std::io::Read;
        let file = std::fs::File::open(path).map_err(read_error)?;
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(file)
            .take(MAX_MODEL_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(read_error)?;
        bytes
    } else {
        if std::fs::metadata(path).map_err(read_error)?.len() > MAX_MODEL_BYTES {
            return Err(tronic_3d::ImportError::TooLarge.into());
        }
        std::fs::read(path).map_err(read_error)?
    };
    if bytes.len() as u64 > MAX_MODEL_BYTES {
        return Err(tronic_3d::ImportError::TooLarge.into());
    }
    let named = if packed {
        path.with_extension("")
    } else {
        path.to_path_buf()
    };
    let extension = named
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("");
    if extension.eq_ignore_ascii_case("step") || extension.eq_ignore_ascii_case("stp") {
        return Ok(tronic_3d::parse_step_within(&bytes, STEP_LIMIT)?);
    }
    Ok(tronic_3d::parse_model(extension, &bytes)?)
}

/// Extension of a packed model file, `<model>.step.gz` beside or instead of
/// `<model>.step`.
const PACKED: &str = library_folder::PACKED_EXTENSION;

/// The model file as named, or else its packed form.
pub(crate) fn model_file(path: PathBuf) -> Option<(PathBuf, std::fs::Metadata)> {
    if let Ok(meta) = std::fs::metadata(&path) {
        return Some((path, meta));
    }
    let mut packed = path.into_os_string();
    packed.push(".");
    packed.push(PACKED);
    let packed = PathBuf::from(packed);
    let meta = std::fs::metadata(&packed).ok()?;
    Some((packed, meta))
}

pub(crate) fn model(
    folder: &Path,
    reference: &library_folder::ModelRef,
) -> Option<Arc<ImportedModel>> {
    model_at(Contents::model_path(folder, reference), reference)
}

/// The model in a file, turned, moved and scaled as `reference` says;
/// `reference.file` only names it. Kept in a small cache.
pub(crate) fn model_at(
    path: PathBuf,
    reference: &library_folder::ModelRef,
) -> Option<Arc<ImportedModel>> {
    let (path, meta) = model_file(path)?;
    let key = (
        path.clone(),
        meta.modified().ok(),
        meta.len(),
        reference.scale.to_bits(),
        reference.z_offset.to_bits(),
        reference.offset.map(f32::to_bits),
        reference.rotate.map(f32::to_bits),
    );
    if let Some(found) = locked(model_cache()).ok()?.get(&key) {
        return found.clone();
    }
    let read = read_model(&path).ok().map(|mesh| {
        let mut positions = mesh.positions;
        shift(&mut positions, reference);
        Arc::new(ImportedModel {
            name: reference.file.clone(),
            positions,
            scale: reference.scale,
            z_offset: reference.z_offset,
            colors: mesh.colors,
        })
    });
    if let Ok(mut cache) = locked(model_cache()) {
        cache.retain(|known, _| known.0 != path);
        if cache.len() >= MAX_CACHED_MODELS {
            cache.clear();
        }
        cache.insert(key, read.clone());
    }
    read
}

/// The parts of one library folder, with their models.
fn read_folder(folder: &Path) -> Option<Library> {
    let contents = library_folder::read(folder).ok()?;
    let footprints = contents
        .footprints
        .into_iter()
        .map(|stored| {
            let mut footprint = stored.footprint;
            footprint.model = stored.model.as_ref().and_then(|m| model(folder, m));
            footprint
        })
        .collect();
    Some(Library {
        symbols: contents.symbols,
        footprints,
    })
}

fn legacy(state: &AppState) -> Result<Library, CommandError> {
    let Some(path) = legacy_path(state) else {
        return Ok(Library::default());
    };
    match store::read_if_exists(&path)? {
        Some(bytes) => Ok(decode_full(&bytes)?),
        None => Ok(Library::default()),
    }
}

fn merge(into: &mut Library, from: Library) {
    // A set of the ids already there: large libraries would otherwise take
    // a comparison with every known part for each new one.
    let mut symbols: std::collections::HashSet<String> =
        into.symbols.iter().map(|known| known.id.clone()).collect();
    for symbol in from.symbols {
        if symbols.insert(symbol.id.clone()) {
            into.symbols.push(symbol);
        }
    }
    let mut footprints: std::collections::HashSet<String> = into
        .footprints
        .iter()
        .map(|known| known.id.clone())
        .collect();
    for footprint in from.footprints {
        if footprints.insert(footprint.id.clone()) {
            into.footprints.push(footprint);
        }
    }
}

/// The parts of all the user's libraries, the own library first. Of two
/// parts with the same name, the first counts.
pub fn load(state: &AppState) -> Result<Library, CommandError> {
    let mut library = Library::default();
    for entry in writable(state)? {
        if let Some(found) = read_folder(&entry.path) {
            merge(&mut library, found);
        }
    }
    // Until it is taken over, the old file still counts.
    if setting(state, MIGRATED_KEY)?.is_none() {
        merge(&mut library, legacy(state)?);
    }
    Ok(library)
}

/// Where an own part comes from. A part from a model's proposal says so,
/// and that the user checked it before it could be saved.
pub(crate) fn proposal_provenance(checked_proposal: bool) -> Provenance {
    let mut provenance = provenance();
    if checked_proposal {
        provenance.reviewed = true;
        provenance.changes = vec!["aiProposal".to_owned()];
    }
    provenance
}

pub(crate) fn provenance() -> Provenance {
    Provenance {
        source: "Own library".to_owned(),
        author: "User".to_owned(),
        license: "Set by the user".to_owned(),
        reviewed: false,
        changes: Vec::new(),
    }
}

/// A 3D model made elsewhere, such as in FreeCAD or Blender.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSpec {
    path: PathBuf,
    scale: f32,
    z_offset: f32,
}

/// A part as the designer sends it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnPart {
    name: String,
    reference_prefix: String,
    pins: Vec<SpecPin>,
    footprint: FootprintDesign,
    #[serde(default)]
    model: Option<ModelSpec>,
    #[serde(default)]
    datasheet: Option<String>,
    /// Proposed by a model from a datasheet; the user has confirmed the check.
    #[serde(default)]
    checked_proposal: bool,
    /// Drawn by the user; without it the symbol is a box from the pin list.
    #[serde(default)]
    symbol: Option<DrawnSymbol>,
}

pub(crate) fn drawn_error(error: DrawnError) -> CommandError {
    match error {
        DrawnError::NoPins => CommandError::new("designer.symbolNoPins"),
        DrawnError::TooMany => CommandError::new("designer.symbolTooLarge"),
        DrawnError::BadPin(number) => {
            CommandError::new("designer.symbolBadPin").with("number", number)
        }
        DrawnError::PinOffGrid(number) => {
            CommandError::new("designer.symbolPinOffGrid").with("number", number)
        }
        DrawnError::BadGraphic(index) => {
            CommandError::new("designer.symbolBadGraphic").with("index", index + 1)
        }
    }
}

/// One part of the user's libraries, as the interface lists it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnPartEntry {
    id: String,
    name: String,
    pins: usize,
    pads: usize,
    footprint: Option<String>,
    model: Option<String>,
    /// Made from a model's proposal and checked by the user.
    from_proposal: bool,
    /// The key of its library.
    library: String,
}

#[cfg(test)]
impl OwnPartEntry {
    pub(crate) fn id(&self) -> &str {
        &self.id
    }
}

fn entries_of(library: &Library, key: &str) -> Vec<OwnPartEntry> {
    library
        .symbols
        .iter()
        .map(|symbol| {
            let footprint = symbol
                .part
                .footprint
                .as_ref()
                .and_then(|id| library.footprints.iter().find(|f| &f.id == id));
            OwnPartEntry {
                id: symbol.id.clone(),
                name: symbol.name.clone(),
                pins: symbol.pins.len(),
                pads: footprint.map_or(0, |f| f.pads.len()),
                footprint: footprint.map(|f| f.name.clone()),
                model: footprint.and_then(|f| f.model.as_ref().map(|m| m.name.clone())),
                from_proposal: symbol.provenance.changes.iter().any(|c| c == "aiProposal"),
                library: key.to_owned(),
            }
        })
        .collect()
}

pub(crate) fn entries(state: &AppState) -> Result<Vec<OwnPartEntry>, CommandError> {
    let mut list = Vec::new();
    for entry in writable(state)? {
        if let Some(found) = read_folder(&entry.path) {
            list.extend(entries_of(&found, &entry.key));
        }
    }
    if setting(state, MIGRATED_KEY)?.is_none() {
        let old = legacy(state)?;
        let known: Vec<String> = list.iter().map(|entry| entry.id.clone()).collect();
        list.extend(
            entries_of(&old, OWN)
                .into_iter()
                .filter(|entry| !known.contains(&entry.id)),
        );
    }
    Ok(list)
}

/// A part of a library folder as stored: its symbol, its footprint and
/// where its model file is, for sharing.
pub(crate) struct StoredPart {
    pub symbol: SymbolDef,
    pub footprint: Option<tronic_pcb::FootprintDef>,
    pub model: Option<(PathBuf, library_folder::ModelRef)>,
}

pub(crate) fn stored_part(
    state: &AppState,
    id: &str,
    library: &str,
) -> Result<StoredPart, CommandError> {
    let target = writable(state)?
        .into_iter()
        .find(|entry| entry.key == library)
        .ok_or_else(|| CommandError::new("designer.unknownLibrary"))?;
    let contents = library_folder::read(&target.path)?;
    let symbol = contents
        .symbols
        .into_iter()
        .find(|symbol| symbol.id == id)
        .ok_or_else(|| CommandError::new("share.partMissing"))?;
    let stored = symbol.part.footprint.as_ref().and_then(|footprint| {
        contents
            .footprints
            .into_iter()
            .find(|stored| &stored.footprint.id == footprint)
    });
    let (footprint, model) = match stored {
        Some(stored) => {
            let model = stored
                .model
                .map(|reference| (Contents::model_path(&target.path, &reference), reference));
            (Some(stored.footprint), model)
        }
        None => (None, None),
    };
    Ok(StoredPart {
        symbol,
        footprint,
        model,
    })
}

#[tauri::command(async)]
pub fn own_library_list(state: State<'_, AppState>) -> Result<Vec<OwnPartEntry>, CommandError> {
    entries(&state)
}

/// The libraries the designer can save to, and the one it used last.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WritableLibraries {
    libraries: Vec<Writable>,
    pub(crate) last: String,
}

pub(crate) fn writable_libraries(state: &AppState) -> Result<WritableLibraries, CommandError> {
    let libraries = writable(state)?;
    let last = setting(state, LAST_KEY)?
        .filter(|key| libraries.iter().any(|library| &library.key == key))
        .unwrap_or_else(|| OWN.to_owned());
    Ok(WritableLibraries { libraries, last })
}

#[tauri::command(async)]
pub fn libraries_writable(state: State<'_, AppState>) -> Result<WritableLibraries, CommandError> {
    writable_libraries(&state)
}

/// Sets a folder up as a TronicCAD library, adds it to the sources and makes
/// it the designer's choice. A folder of KiCad libraries is refused; one that
/// is a library already is only added.
pub(crate) fn libraries_create_in(
    state: &AppState,
    path: PathBuf,
    name: String,
) -> Result<WritableLibraries, CommandError> {
    if !path.is_absolute() {
        return Err(CommandError::new("sources.notAFolder").with("path", path.display()));
    }
    library_folder::create(&path, &name)?;
    let key = if own_path(state).is_ok_and(|own| own == path) {
        OWN.to_owned()
    } else {
        crate::sources::add_tronic(state, &path)?
    };
    locked(&state.data)?.set_setting(LAST_KEY, &key)?;
    writable_libraries(state)
}

/// The own library as the settings show it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnLibraryInfo {
    path: Option<PathBuf>,
    default_path: Option<PathBuf>,
    /// The folder is there and is a library.
    present: bool,
    symbols: usize,
    footprints: usize,
    unreadable: usize,
    /// Parts taken over from the old library file, which stays as a backup.
    migrated: Option<usize>,
    legacy_file: Option<PathBuf>,
    /// The previous folder, which was added as a source because it holds parts.
    previous_kept: Option<PathBuf>,
}

fn info(state: &AppState, previous_kept: Option<PathBuf>) -> Result<OwnLibraryInfo, CommandError> {
    let path = own_path(state).ok();
    let contents = path
        .as_deref()
        .and_then(|path| library_folder::read(path).ok());
    let legacy_file = legacy_path(state).filter(|path| path.is_file());
    Ok(OwnLibraryInfo {
        default_path: default_path(state),
        present: contents.is_some(),
        symbols: contents.as_ref().map_or(0, |c| c.symbols.len()),
        footprints: contents.as_ref().map_or(0, |c| c.footprints.len()),
        unreadable: contents.as_ref().map_or(0, |c| c.problems.len()),
        migrated: setting(state, MIGRATED_KEY)?
            .and_then(|count| count.parse().ok())
            .filter(|count| *count > 0),
        legacy_file,
        path,
        previous_kept,
    })
}

#[tauri::command(async)]
pub fn own_library_info(state: State<'_, AppState>) -> Result<OwnLibraryInfo, CommandError> {
    info(&state, None)
}

/// Moves the own library to another folder, or back to the default with
/// `None`. An empty or new folder is set up; a folder with other files only
/// with `setup`, since TronicCAD then adds its own files there. Parts in the
/// previous folder are not moved: it stays a source, so they are still found.
pub(crate) fn own_library_set_path_in(
    state: &AppState,
    path: Option<PathBuf>,
    setup: bool,
) -> Result<OwnLibraryInfo, CommandError> {
    let previous = own_path(state).ok();
    let target = match &path {
        Some(path) => path.clone(),
        None => default_path(state).ok_or_else(|| CommandError::new("designer.noDataDirectory"))?,
    };
    if !target.is_absolute() {
        return Err(CommandError::new("sources.notAFolder").with("path", target.display()));
    }
    match library_folder::inspect(&target) {
        FolderKind::Library => {
            library_folder::complete(&target)?;
        }
        FolderKind::Kicad => {
            return Err(CommandError::new("library.kicadFolder").with("path", target.display()))
        }
        FolderKind::Other if !setup => {
            return Err(CommandError::new("library.setupNeeded").with("path", target.display()))
        }
        FolderKind::Empty | FolderKind::Other => {
            library_folder::create(&target, "")?;
        }
    }
    let stored = path
        .map(|path| path.display().to_string())
        .unwrap_or_default();
    locked(&state.data)?.set_setting(OWN_PATH_KEY, &stored)?;
    // The new folder is the own library now, not a source next to it.
    crate::sources::forget_path(state, &target)?;
    let mut previous_kept = None;
    if let Some(previous) = previous.filter(|previous| *previous != target) {
        let holds_parts = library_folder::read(&previous)
            .is_ok_and(|contents| !contents.symbols.is_empty() || !contents.footprints.is_empty());
        if holds_parts {
            crate::sources::add_tronic(state, &previous)?;
            previous_kept = Some(previous);
        }
    }
    info(state, previous_kept)
}

/// Opens a library's folder in the file manager. The own library is made
/// first if it is not there yet.
#[tauri::command(async)]
pub fn library_open_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
) -> Result<(), CommandError> {
    use tauri_plugin_opener::OpenerExt;
    let library = writable(&state)?
        .into_iter()
        .find(|library| library.key == key)
        .ok_or_else(|| CommandError::new("designer.unknownLibrary"))?;
    if library.own && !library.present {
        library_folder::create(&library.path, "")?;
    }
    app.opener()
        .open_path(library.path.display().to_string(), None::<&str>)
        .map_err(|error| {
            CommandError::new("library.io")
                .with("path", library.path.display())
                .with("detail", error)
        })
}

/// The pads of a template, to fill the designer's table.
#[tauri::command(async)]
pub fn footprint_template(template: FootprintTemplate) -> Result<Vec<PadDef>, CommandError> {
    Ok(template_pads(&template)?)
}

/// A footprint and 3D body computed from a dimension table, before it is
/// saved: the table read as dimensions, the pads, and the body as triangles.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackagePreview {
    dimensions: PackageDimensions,
    pattern: LandPattern,
    meshes: Vec<tronic_3d::ColoredMesh>,
}

/// More rows than a table has are not taken.
const MAX_TABLE_ROWS: usize = 60;

pub(crate) fn package_preview_of(
    family: PackageFamily,
    pins: usize,
    rows: usize,
    columns: usize,
    table: &[DimensionRow],
    density: Density,
) -> Result<PackagePreview, CommandError> {
    if table.len() > MAX_TABLE_ROWS
        || pins > 400
        || rows.saturating_mul(columns) > 400
        || table.iter().any(|row| row.symbol.chars().count() > 8)
    {
        return Err(CommandError::new("designer.badDimension"));
    }
    let dimensions = dimensions_from_rows(family, pins, rows, columns, table)?;
    let pattern = land_pattern(&dimensions, density)?;
    let meshes = tronic_3d::footprint_meshes(&pattern.body);
    Ok(PackagePreview {
        dimensions,
        pattern,
        meshes,
    })
}

/// Footprint and body from the rows of a dimension table, to look at and
/// check before saving. Nothing is stored.
#[tauri::command(async)]
pub fn package_preview(
    family: PackageFamily,
    pins: usize,
    rows: Option<usize>,
    columns: Option<usize>,
    table: Vec<DimensionRow>,
    density: Option<Density>,
) -> Result<PackagePreview, CommandError> {
    package_preview_of(
        family,
        pins,
        rows.unwrap_or(0),
        columns.unwrap_or(0),
        &table,
        density.unwrap_or_default(),
    )
}

/// Checks a footprint without storing it.
#[tauri::command(async)]
pub fn footprint_check(design: FootprintDesign) -> Result<Vec<TightPads>, CommandError> {
    Ok(build_footprint("own:check", &design, provenance())?.1)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPart {
    id: String,
    tight: Vec<TightPads>,
    parts: Vec<OwnPartEntry>,
}

pub(crate) fn part_id(name: &str) -> Result<String, CommandError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return Err(CommandError::new("designer.noName"));
    }
    Ok(format!("own:{name}"))
}

pub(crate) fn library_name(library: &Writable) -> String {
    if library.name.trim().is_empty() {
        library.path.display().to_string()
    } else {
        library.name.clone()
    }
}

/// Stores a part in one of the user's libraries: its symbol, its footprint
/// and, if given, its 3D model, which is copied into the library. A part of
/// the same name in that library is replaced only with `replace`; in another
/// library it is refused, so that a name stays unique.
pub(crate) fn own_library_save_in(
    state: &AppState,
    part: OwnPart,
    library: Option<String>,
    replace: Option<bool>,
) -> Result<SavedPart, CommandError> {
    let replace = replace.unwrap_or(false);
    let id = part_id(&part.name)?;
    if part.reference_prefix.trim().is_empty() {
        return Err(CommandError::new("library.partIncomplete"));
    }
    let libraries = writable(state)?;
    let key = match library {
        Some(key) => key,
        None => writable_libraries(state)?.last,
    };
    let target = libraries
        .iter()
        .find(|library| library.key == key)
        .ok_or_else(|| CommandError::new("designer.unknownLibrary"))?;
    let (footprint, tight) = build_footprint(
        &id,
        &part.footprint,
        proposal_provenance(part.checked_proposal),
    )?;
    if let Some(drawn) = &part.symbol {
        check_drawn(drawn).map_err(drawn_error)?;
    }
    // Every pin of the symbol needs its pad.
    let numbers: Vec<&str> = match &part.symbol {
        Some(drawn) => drawn.pins.iter().map(|pin| pin.number.trim()).collect(),
        None => part.pins.iter().map(|pin| pin.number.as_str()).collect(),
    };
    for &number in &numbers {
        if footprint.pad_of_pin(number, numbers.len()).is_none() {
            return Err(CommandError::new("designer.pinWithoutPad").with("number", number));
        }
    }
    if let Some(model) = &part.model {
        if !(model.scale.is_finite() && model.scale > 0.0 && model.z_offset.is_finite()) {
            return Err(CommandError::new("model.invalidPlacement"));
        }
        // Read now, so that a model that cannot be used is reported here.
        read_model(&model.path)?;
    }

    let mut symbol = rectangular_part(&CustomPartSpec {
        id: id.clone(),
        name: part.name.trim().to_owned(),
        category: "custom".to_owned(),
        reference_prefix: part.reference_prefix.trim().to_owned(),
        value: part.name.trim().to_owned(),
        pins: part.pins,
        provenance: Some(proposal_provenance(part.checked_proposal)),
    });
    symbol.provenance = proposal_provenance(part.checked_proposal);
    if let Some(drawn) = part.symbol {
        symbol.graphics = drawn.graphics;
        symbol.pins = drawn
            .pins
            .into_iter()
            .map(|pin| tronic_schematic::PinDef {
                number: pin.number.trim().to_owned(),
                ..pin
            })
            .collect();
    }
    symbol.part.footprint = Some(id.clone());
    symbol.part.datasheet = match part.datasheet.as_deref().map(str::trim) {
        Some(link) if !link.is_empty() => Some(tronic_schematic::check_link(link)?),
        _ => None,
    };
    validate_symbol(&symbol).map_err(|detail| CommandError::invalid_library(&detail))?;

    for other in libraries.iter().filter(|library| library.key != target.key) {
        let taken = library_folder::read(&other.path)
            .is_ok_and(|contents| contents.symbols.iter().any(|known| known.id == id));
        if taken {
            return Err(CommandError::new("designer.nameInOtherLibrary")
                .with("name", symbol.name.as_str())
                .with("library", library_name(other)));
        }
    }
    if !target.present {
        if !target.own {
            return Err(
                CommandError::new("library.notALibraryFolder").with("path", target.path.display())
            );
        }
        library_folder::create(&target.path, "")?;
    }
    let exists = library_folder::read(&target.path)
        .is_ok_and(|contents| contents.symbols.iter().any(|known| known.id == id));
    if exists && !replace {
        return Err(CommandError::new("designer.partExists").with("name", symbol.name.as_str()));
    }
    let model = match &part.model {
        Some(spec) => ModelSource::File {
            path: &spec.path,
            scale: spec.scale,
            z_offset: spec.z_offset,
            offset: [0.0; 3],
            rotate: [0.0; 3],
        },
        None => ModelSource::None,
    };
    library_folder::save_part(&target.path, &symbol, &footprint, model)?;
    locked(&state.data)?.set_setting(LAST_KEY, &target.key)?;
    // An open project that already uses the part gets the new symbol.
    let _ = state.with_session(|session| {
        if session.schematic().symbols.contains_key(&id) {
            session.add_symbols([symbol]);
        }
        Ok(())
    });
    Ok(SavedPart {
        id,
        tight,
        parts: entries(state)?,
    })
}

/// Copies a datasheet on this computer into the `datasheets` folder of one of
/// the user's libraries, unless the same content is there already. Web links
/// are not given here; the interface stores them as they are.
pub(crate) fn datasheet_store_in(
    state: &AppState,
    path: String,
    library: Option<String>,
) -> Result<library_folder::StoredDatasheet, CommandError> {
    let source = PathBuf::from(path.trim());
    if path.len() > 4096 || !source.is_absolute() {
        return Err(CommandError::new("designer.datasheetPath"));
    }
    let key = match library {
        Some(key) => key,
        None => writable_libraries(state)?.last,
    };
    let target = writable(state)?
        .into_iter()
        .find(|library| library.key == key)
        .ok_or_else(|| CommandError::new("designer.unknownLibrary"))?;
    if !target.present {
        if !target.own {
            return Err(
                CommandError::new("library.notALibraryFolder").with("path", target.path.display())
            );
        }
        library_folder::create(&target.path, "")?;
    }
    Ok(library_folder::store_datasheet(&target.path, &source)?)
}

#[tauri::command]
pub fn datasheet_store(
    state: State<'_, AppState>,
    path: String,
    library: Option<String>,
) -> Result<library_folder::StoredDatasheet, CommandError> {
    datasheet_store_in(&state, path, library)
}

/// Removes a part from one of the user's libraries. Projects keep their copy.
pub(crate) fn own_library_delete_in(
    state: &AppState,
    id: String,
    library: Option<String>,
) -> Result<Vec<OwnPartEntry>, CommandError> {
    let key = library.unwrap_or_else(|| OWN.to_owned());
    let target = writable(state)?
        .into_iter()
        .find(|library| library.key == key)
        .ok_or_else(|| CommandError::new("designer.unknownLibrary"))?;
    let removed = target.present && library_folder::remove_part(&target.path, &id)?;
    if !removed && target.own && setting(state, MIGRATED_KEY)?.is_none() {
        // A part still only in the old file: it is taken out there.
        let mut old = legacy(state)?;
        old.symbols.retain(|symbol| symbol.id != id);
        old.footprints.retain(|footprint| footprint.id != id);
        if let Some(path) = legacy_path(state) {
            store::write_atomic(&path, &tronic_library::encode_full(&old)?)?;
        }
    }
    entries(state)
}

/// Takes the old library file over into the own library folder, once. The
/// file stays where it was, as a backup. Parts already in the folder are kept.
pub fn migrate(state: &AppState) -> Result<Option<usize>, CommandError> {
    if setting(state, MIGRATED_KEY)?.is_some() {
        return Ok(None);
    }
    let old = legacy(state)?;
    if old.symbols.is_empty() {
        if legacy_path(state).is_some_and(|path| path.is_file()) {
            locked(&state.data)?.set_setting(MIGRATED_KEY, "0")?;
        }
        return Ok(None);
    }
    let target = own_path(state)?;
    library_folder::create(&target, "")?;
    let present = library_folder::read(&target)?;
    let mut count = 0;
    for symbol in &old.symbols {
        if present.symbols.iter().any(|known| known.id == symbol.id) {
            continue;
        }
        let Some(footprint) = symbol
            .part
            .footprint
            .as_ref()
            .and_then(|id| old.footprints.iter().find(|f| &f.id == id))
        else {
            continue;
        };
        let model = match &footprint.model {
            Some(mesh) => ModelSource::Mesh {
                positions: &mesh.positions,
                scale: mesh.scale,
                z_offset: mesh.z_offset,
            },
            None => ModelSource::None,
        };
        library_folder::save_part(&target, symbol, footprint, model)?;
        count += 1;
    }
    locked(&state.data)?.set_setting(MIGRATED_KEY, &count.to_string())?;
    Ok(Some(count))
}

/// The symbols of the user's libraries, for the parts list of the schematic.
pub fn own_symbols(state: &AppState) -> Vec<SymbolDef> {
    load(state)
        .map(|library| library.symbols)
        .unwrap_or_default()
}

#[tauri::command(async)]
pub fn libraries_create(
    state: State<'_, AppState>,
    path: PathBuf,
    name: String,
) -> Result<WritableLibraries, CommandError> {
    libraries_create_in(&state, path, name)
}

#[tauri::command(async)]
pub fn own_library_set_path(
    state: State<'_, AppState>,
    path: Option<PathBuf>,
    setup: bool,
) -> Result<OwnLibraryInfo, CommandError> {
    own_library_set_path_in(&state, path, setup)
}

#[tauri::command(async)]
pub fn own_library_save(
    state: State<'_, AppState>,
    part: OwnPart,
    library: Option<String>,
    replace: Option<bool>,
) -> Result<SavedPart, CommandError> {
    own_library_save_in(&state, part, library, replace)
}

#[tauri::command(async)]
pub fn own_library_delete(
    state: State<'_, AppState>,
    id: String,
    library: Option<String>,
) -> Result<Vec<OwnPartEntry>, CommandError> {
    own_library_delete_in(&state, id, library)
}

/// The library a part goes to: the one named, else the one used last. The own
/// library is made when it is needed; another folder must be a library already.
fn target_library(state: &AppState, library: Option<String>) -> Result<Writable, CommandError> {
    let key = match library {
        Some(key) => key,
        None => writable_libraries(state)?.last,
    };
    let target = writable(state)?
        .into_iter()
        .find(|library| library.key == key)
        .ok_or_else(|| CommandError::new("designer.unknownLibrary"))?;
    if !target.present {
        if !target.own {
            return Err(
                CommandError::new("library.notALibraryFolder").with("path", target.path.display())
            );
        }
        library_folder::create(&target.path, "")?;
    }
    Ok(target)
}

/// What importing a library file brought.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedParts {
    imported: usize,
    /// Names already in one of the user's libraries: nothing is replaced.
    existing: Vec<String>,
    /// Names of parts that could not be taken over.
    invalid: Vec<String>,
    parts: Vec<OwnPartEntry>,
}

/// Takes the parts of a `.troniclib` file into one of the user's libraries
/// (decided 14.12.2026: importing belongs to the part editor). Each part is named
/// `own:<name>` like a part made in the editor; a footprint the file brings is
/// saved under the same name, one it only names (built in, or from a source)
/// stays a reference. Parts already there are left alone.
pub(crate) fn own_library_import_in(
    state: &AppState,
    path: PathBuf,
    library: Option<String>,
) -> Result<ImportedParts, CommandError> {
    let file = tronic_library::decode_full(&store::read_file(&path)?)?;
    let target = target_library(state, library)?;
    let mut taken: Vec<String> = Vec::new();
    for entry in writable(state)? {
        if let Ok(contents) = library_folder::read(&entry.path) {
            taken.extend(contents.symbols.into_iter().map(|symbol| symbol.id));
        }
    }
    let (mut imported, mut existing, mut invalid) = (0, Vec::new(), Vec::new());
    for mut symbol in file.symbols {
        let name = symbol.name.trim().to_owned();
        let Ok(id) = part_id(&name) else {
            invalid.push(name);
            continue;
        };
        if taken.contains(&id) {
            existing.push(name);
            continue;
        }
        let brought = symbol
            .part
            .footprint
            .as_ref()
            .and_then(|footprint| file.footprints.iter().find(|known| &known.id == footprint));
        symbol.id = id.clone();
        let saved = match brought {
            Some(footprint) => {
                let mut footprint = footprint.clone();
                footprint.id = id.clone();
                symbol.part.footprint = Some(id.clone());
                let model = match &footprint.model {
                    Some(mesh) => ModelSource::Mesh {
                        positions: &mesh.positions,
                        scale: mesh.scale,
                        z_offset: mesh.z_offset,
                    },
                    None => ModelSource::None,
                };
                library_folder::save_part(&target.path, &symbol, &footprint, model)
            }
            None => library_folder::save_symbol(&target.path, &symbol),
        };
        match saved {
            Ok(()) => {
                imported += 1;
                taken.push(id);
            }
            Err(library_folder::FolderError::InvalidPart { .. }) => invalid.push(name),
            Err(error) => return Err(error.into()),
        }
    }
    locked(&state.data)?.set_setting(LAST_KEY, &target.key)?;
    Ok(ImportedParts {
        imported,
        existing,
        invalid,
        parts: entries(state)?,
    })
}

/// Writes all parts of one of the user's libraries, with their footprints and
/// 3D models, into a `.troniclib` file for another computer. How many.
pub(crate) fn own_library_export_in(
    state: &AppState,
    path: PathBuf,
    library: Option<String>,
) -> Result<usize, CommandError> {
    let target = target_library(state, library)?;
    let contents = read_folder(&target.path).unwrap_or_default();
    if contents.symbols.is_empty() {
        return Err(CommandError::new("designer.nothingToExport"));
    }
    store::write_atomic(&path, &tronic_library::encode_full(&contents)?)?;
    Ok(contents.symbols.len())
}

#[tauri::command(async)]
pub fn own_library_import(
    state: State<'_, AppState>,
    path: PathBuf,
    library: Option<String>,
) -> Result<ImportedParts, CommandError> {
    own_library_import_in(&state, path, library)
}

#[tauri::command(async)]
pub fn own_library_export(
    state: State<'_, AppState>,
    path: PathBuf,
    library: Option<String>,
) -> Result<usize, CommandError> {
    own_library_export_in(&state, path, library)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn row(symbol: &str, min: Option<f64>, nom: Option<f64>, max: Option<f64>) -> DimensionRow {
        let nm = |v: f64| (v * 1_000_000.0).round() as i64;
        DimensionRow {
            symbol: symbol.to_owned(),
            min: min.map(nm),
            nom: nom.map(nm),
            max: max.map(nm),
        }
    }

    #[test]
    fn a_dimension_table_gives_pads_and_a_body_to_look_at() {
        let table = vec![
            row("A", None, None, Some(1.75)),
            row("A1", Some(0.1), None, Some(0.25)),
            row("b", Some(0.31), None, Some(0.51)),
            row("c", Some(0.17), None, Some(0.25)),
            row("D", Some(4.8), Some(4.9), Some(5.0)),
            row("E", Some(5.8), Some(6.0), Some(6.2)),
            row("E1", Some(3.8), Some(3.9), Some(4.0)),
            row("e", None, Some(1.27), None),
            row("L", Some(0.4), None, Some(1.27)),
        ];
        let preview = package_preview_of(
            PackageFamily::GullWingDual,
            8,
            0,
            0,
            &table,
            Density::Nominal,
        )
        .unwrap();
        assert_eq!(preview.pattern.pads.len(), 8);
        assert!(preview.meshes.iter().all(|m| m.mesh.triangle_count() > 0));
        // Body, pin-1 mark and eight leads.
        assert_eq!(preview.meshes.len(), 10);
        let missing: Vec<_> = table.iter().filter(|r| r.symbol != "b").cloned().collect();
        let error = package_preview_of(
            PackageFamily::GullWingDual,
            8,
            0,
            0,
            &missing,
            Density::Nominal,
        )
        .unwrap_err();
        assert_eq!(error.code, "package.missing");
        assert_eq!(error.params.get("symbol").map(String::as_str), Some("b"));
        let error = package_preview_of(
            PackageFamily::GullWingDual,
            9999,
            0,
            0,
            &table,
            Density::Nominal,
        )
        .unwrap_err();
        assert_eq!(error.code, "designer.badDimension");
    }

    struct Setup {
        state: AppState,
        home: PathBuf,
        _dir: tempfile::TempDir,
    }

    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let mut state = AppState::for_tests().unwrap();
        state.data_directory = Some(dir.path().join("data"));
        let home = dir.path().join("Bibliotheken").join("Eigene");
        state.library_home = Some(home.clone());
        Setup {
            state,
            home,
            _dir: dir,
        }
    }

    fn part(name: &str) -> OwnPart {
        serde_json::from_value(serde_json::json!({
            "name": name,
            "referencePrefix": "U",
            "pins": [{ "number": "1", "name": "A", "kind": "passive", "side": "left" }],
            "footprint": {
                "name": name,
                "pads": [{
                    "number": "1",
                    "at": { "x": 0, "y": 0 },
                    "size": { "x": 1000000, "y": 1000000 },
                    "shape": "rect",
                    "drill": null
                }],
                "body": { "width": 2000000, "length": 2000000, "height": 1000000, "color": [20, 20, 20] }
            }
        }))
        .unwrap()
    }

    fn code(error: CommandError) -> String {
        serde_json::to_value(&error).unwrap()["code"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn a_datasheet_goes_into_the_own_library_once() {
        let s = setup();
        let source = s._dir.path().join("TL072.pdf");
        std::fs::write(&source, b"%PDF tl072").unwrap();
        let path = source.display().to_string();
        let first = datasheet_store_in(&s.state, path.clone(), None).unwrap();
        assert_eq!(first.path, s.home.join("datasheets").join("TL072.pdf"));
        assert!(!first.already_there);
        assert!(
            datasheet_store_in(&s.state, path, None)
                .unwrap()
                .already_there
        );
        assert_eq!(
            code(datasheet_store_in(&s.state, "TL072.pdf".to_owned(), None).unwrap_err()),
            "designer.datasheetPath"
        );
        assert_eq!(
            code(
                datasheet_store_in(&s.state, "https://example.com/a.pdf".to_owned(), None)
                    .unwrap_err()
            ),
            "designer.datasheetPath"
        );
        assert_eq!(
            code(
                datasheet_store_in(
                    &s.state,
                    source.display().to_string(),
                    Some("nope".to_owned())
                )
                .unwrap_err()
            ),
            "designer.unknownLibrary"
        );
    }

    #[test]
    fn exported_parts_come_in_on_another_computer_with_their_footprints_once() {
        let from = setup();
        own_library_save_in(&from.state, part("Sensor"), None, None).unwrap();
        own_library_save_in(&from.state, part("Regler"), None, None).unwrap();
        let file = from._dir.path().join("eigene.troniclib");
        assert_eq!(
            own_library_export_in(&from.state, file.clone(), None).unwrap(),
            2
        );

        let to = setup();
        let report = own_library_import_in(&to.state, file.clone(), None).unwrap();
        assert_eq!(report.imported, 2);
        assert!(report.existing.is_empty() && report.invalid.is_empty());
        let library = load(&to.state).unwrap();
        let sensor = library
            .symbols
            .iter()
            .find(|s| s.id == "own:Sensor")
            .unwrap();
        assert_eq!(sensor.part.footprint.as_deref(), Some("own:Sensor"));
        assert!(library.footprints.iter().any(|f| f.id == "own:Sensor"));
        assert!(to.home.join("symbols/Sensor.tronicsym").is_file());

        // Nothing is replaced: the same file a second time brings nothing new.
        let again = own_library_import_in(&to.state, file, None).unwrap();
        assert_eq!(again.imported, 0);
        assert_eq!(again.existing.len(), 2);
    }

    #[test]
    fn a_file_of_project_symbols_keeps_the_footprints_it_only_names() {
        let s = setup();
        let mut symbol = rectangular_part(&CustomPartSpec {
            id: "project:Teil".to_owned(),
            name: "Teil".to_owned(),
            category: "custom".to_owned(),
            reference_prefix: "U".to_owned(),
            value: "Teil".to_owned(),
            pins: serde_json::from_value(serde_json::json!([
                { "number": "1", "name": "A", "kind": "passive", "side": "left" }
            ]))
            .unwrap(),
            provenance: None,
        });
        symbol.part.footprint = Some("chip:0805".to_owned());
        let file = s._dir.path().join("alt.troniclib");
        std::fs::write(
            &file,
            tronic_library::encode_full(&tronic_library::Library {
                symbols: vec![symbol],
                footprints: Vec::new(),
            })
            .unwrap(),
        )
        .unwrap();
        let report = own_library_import_in(&s.state, file, None).unwrap();
        assert_eq!(report.imported, 1);
        let library = load(&s.state).unwrap();
        let taken = library.symbols.iter().find(|s| s.id == "own:Teil").unwrap();
        assert_eq!(taken.part.footprint.as_deref(), Some("chip:0805"));
        assert!(library.footprints.is_empty());
    }

    #[test]
    fn nothing_to_export_and_no_library_file_are_said_as_such() {
        let s = setup();
        let file = s._dir.path().join("leer.troniclib");
        assert_eq!(
            code(own_library_export_in(&s.state, file.clone(), None).unwrap_err()),
            "designer.nothingToExport"
        );
        assert!(!file.exists());
        std::fs::write(&file, b"{\"format\":\"etwas anderes\"}").unwrap();
        assert_eq!(
            code(own_library_import_in(&s.state, file, None).unwrap_err()),
            "library.notALibrary"
        );
    }

    #[test]
    fn the_first_part_makes_the_own_library_with_all_its_folders() {
        let s = setup();
        assert!(!s.home.exists());
        own_library_save_in(&s.state, part("Teil A"), None, None).unwrap();
        for folder in library_folder::SUBFOLDERS {
            assert!(s.home.join(folder).is_dir(), "{folder}");
        }
        assert!(s.home.join("symbols/Teil A.tronicsym").is_file());
        let library = load(&s.state).unwrap();
        assert_eq!(library.symbols.len(), 1);
        assert_eq!(library.footprints.len(), 1);
    }

    fn drawn(pins: serde_json::Value) -> Option<DrawnSymbol> {
        serde_json::from_value(serde_json::json!({
            "graphics": [
                { "type": "circle", "center": { "x": 0, "y": 0 }, "radius": 2540000, "filled": false },
                { "type": "text", "at": { "x": 0, "y": 0 }, "text": "M", "size": 1270000 }
            ],
            "pins": pins
        }))
        .unwrap()
    }

    fn pin(number: &str, x: i64) -> serde_json::Value {
        serde_json::json!({
            "number": number, "name": "A", "kind": "passive",
            "at": { "x": x, "y": 0 }, "direction": "right", "length": 2540000
        })
    }

    #[test]
    fn a_drawn_symbol_replaces_the_box() {
        let s = setup();
        let mut drawn_part = part("Motor");
        drawn_part.symbol = drawn(serde_json::json!([pin("1", -5_080_000)]));
        own_library_save_in(&s.state, drawn_part, None, None).unwrap();
        let library = load(&s.state).unwrap();
        let symbol = &library.symbols[0];
        assert!(matches!(
            symbol.graphics[0],
            tronic_schematic::Graphic::Circle { .. }
        ));
        assert_eq!(symbol.graphics.len(), 2);
        assert_eq!(
            symbol.pins[0].at,
            tronic_schematic::Point::new(-5_080_000, 0)
        );
    }

    #[test]
    fn a_drawn_symbol_is_checked_like_its_pins() {
        let s = setup();
        let mut off_grid = part("Schief");
        off_grid.symbol = drawn(serde_json::json!([pin("1", -635_000)]));
        let error = own_library_save_in(&s.state, off_grid, None, None).unwrap_err();
        assert_eq!(code(error), "designer.symbolPinOffGrid");
        // A drawn pin needs its pad as well.
        let mut no_pad = part("Ohne Pad");
        no_pad.symbol = drawn(serde_json::json!([
            pin("1", -5_080_000),
            pin("2", 5_080_000)
        ]));
        let error = own_library_save_in(&s.state, no_pad, None, None).unwrap_err();
        assert_eq!(code(error), "designer.pinWithoutPad");
        let mut twice = part("Doppelt");
        twice.symbol = drawn(serde_json::json!([
            pin("1", -5_080_000),
            pin("1", 5_080_000)
        ]));
        let error = own_library_save_in(&s.state, twice, None, None).unwrap_err();
        assert_eq!(code(error), "designer.symbolBadPin");
        let mut empty = part("Leer");
        empty.symbol = drawn(serde_json::json!([]));
        assert_eq!(
            code(own_library_save_in(&s.state, empty, None, None).unwrap_err()),
            "designer.symbolNoPins"
        );
        assert!(
            load(&s.state).map_or(true, |library| library.symbols.is_empty()),
            "nothing stored"
        );
    }

    #[test]
    fn saving_the_same_name_again_asks_first() {
        let s = setup();
        own_library_save_in(&s.state, part("R"), None, None).unwrap();
        let error = own_library_save_in(&s.state, part("R"), None, None).unwrap_err();
        assert_eq!(code(error), "designer.partExists");
        own_library_save_in(&s.state, part("R"), None, Some(true)).unwrap();
        assert_eq!(load(&s.state).unwrap().symbols.len(), 1);
    }

    #[test]
    fn a_new_library_is_set_up_added_and_remembered() {
        let s = setup();
        let folder = s._dir.path().join("Team");
        let libraries = libraries_create_in(&s.state, folder.clone(), "Team".to_owned()).unwrap();
        assert!(folder.join(library_folder::MANIFEST_FILE).is_file());
        assert_ne!(libraries.last, OWN);
        assert!(libraries
            .libraries
            .iter()
            .any(|l| l.path == folder && l.present));
        own_library_save_in(&s.state, part("Gemeinsam"), None, None).unwrap();
        assert!(folder.join("symbols/Gemeinsam.tronicsym").is_file());
        assert!(!s.home.exists(), "the own library was not used");

        // A name stays unique across the user's libraries.
        let error = own_library_save_in(&s.state, part("Gemeinsam"), Some(OWN.to_owned()), None)
            .unwrap_err();
        assert_eq!(code(error), "designer.nameInOtherLibrary");
    }

    #[test]
    fn a_folder_with_other_files_becomes_the_own_library_only_when_confirmed() {
        let s = setup();
        own_library_save_in(&s.state, part("Alt"), None, None).unwrap();
        let other = s._dir.path().join("Ablage");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("liste.txt"), "x").unwrap();
        let error = own_library_set_path_in(&s.state, Some(other.clone()), false).unwrap_err();
        assert_eq!(code(error), "library.setupNeeded");
        let info = own_library_set_path_in(&s.state, Some(other.clone()), true).unwrap();
        assert_eq!(info.path, Some(other.clone()));
        assert!(other.join("liste.txt").is_file());
        // The parts of the previous folder are still found.
        assert_eq!(info.previous_kept, Some(s.home.clone()));
        assert!(load(&s.state)
            .unwrap()
            .symbols
            .iter()
            .any(|s| s.name == "Alt"));
    }

    #[test]
    fn a_kicad_folder_cannot_become_the_own_library() {
        let s = setup();
        let kicad = s._dir.path().join("kicad");
        std::fs::create_dir_all(kicad.join("Mine.pretty")).unwrap();
        let error = own_library_set_path_in(&s.state, Some(kicad.clone()), true).unwrap_err();
        assert_eq!(code(error), "library.kicadFolder");
        assert!(!kicad.join(library_folder::MANIFEST_FILE).exists());
    }

    #[test]
    fn the_old_library_file_is_taken_over_once_and_kept() {
        let s = setup();
        // An old own library: one file, the model embedded as triangles.
        let (mut footprint, _) =
            build_footprint("own:Alt", &part("Alt").footprint, provenance()).unwrap();
        let positions = vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.5];
        footprint.model = Some(Arc::new(ImportedModel {
            name: "alt.step".to_owned(),
            positions: positions.clone(),
            scale: 2.0,
            z_offset: 0.25,
            colors: Vec::new(),
        }));
        let mut symbol = rectangular_part(&CustomPartSpec {
            id: "own:Alt".to_owned(),
            name: "Alt".to_owned(),
            category: "custom".to_owned(),
            reference_prefix: "U".to_owned(),
            value: "Alt".to_owned(),
            pins: part("Alt").pins,
            provenance: Some(provenance()),
        });
        symbol.part.footprint = Some("own:Alt".to_owned());
        let legacy_file = legacy_path(&s.state).unwrap();
        std::fs::create_dir_all(legacy_file.parent().unwrap()).unwrap();
        let old = Library {
            symbols: vec![symbol],
            footprints: vec![footprint],
        };
        std::fs::write(&legacy_file, tronic_library::encode_full(&old).unwrap()).unwrap();
        assert_eq!(
            load(&s.state).unwrap().symbols.len(),
            1,
            "read before it is taken over"
        );

        assert_eq!(migrate(&s.state).unwrap(), Some(1));
        assert!(legacy_file.is_file(), "the old file stays as a backup");
        assert!(s.home.join("3dmodels/Alt.stl").is_file());
        let library = load(&s.state).unwrap();
        assert_eq!(library.symbols.len(), 1);
        let model = library.footprints[0].model.as_ref().unwrap();
        assert_eq!(model.positions, positions);
        assert_eq!((model.scale, model.z_offset), (2.0, 0.25));
        assert_eq!(info(&s.state, None).unwrap().migrated, Some(1));
        assert_eq!(migrate(&s.state).unwrap(), None, "only once");
    }

    #[test]
    fn a_part_is_deleted_from_its_library() {
        let s = setup();
        own_library_save_in(&s.state, part("Weg"), None, None).unwrap();
        let left = own_library_delete_in(&s.state, "own:Weg".to_owned(), None).unwrap();
        assert!(left.is_empty());
        assert!(!s.home.join("symbols/Weg.tronicsym").exists());
    }
}
