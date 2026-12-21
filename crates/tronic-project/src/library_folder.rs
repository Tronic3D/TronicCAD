//! A TronicCAD library folder: a manifest, one file per symbol and per
//! footprint, and the 3D models as their original files.
//!
//! ```text
//! <folder>/
//!   tronic-library.json      name, licence, description
//!   symbols/<part>.tronicsym
//!   footprints/<part>.tronicfp   refers to its model by file name
//!   3dmodels/<part>.step
//!   datasheets/              of the parts; symbols name them as datasheets/<file>
//! ```
//!
//! One file per part lets a library live in Git, on a network drive or in a
//! cloud folder without two people overwriting each other's parts. While a
//! part is written, a lock file keeps a second writer out.

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use thiserror::Error;
use tronic_pcb::FootprintDef;
use tronic_schematic::{validate_symbol, SymbolDef};

use crate::location::file_stem;
use crate::store::{read_if_exists, replace_atomic};

pub const MANIFEST_FILE: &str = "tronic-library.json";
pub const LOCK_FILE: &str = "tronic-library.lock";
pub const SYMBOLS_DIR: &str = "symbols";
pub const FOOTPRINTS_DIR: &str = "footprints";
pub const MODELS_DIR: &str = "3dmodels";
pub const DATASHEETS_DIR: &str = "datasheets";
/// The folders every library has, in the order they are created.
pub const SUBFOLDERS: [&str; 4] = [SYMBOLS_DIR, FOOTPRINTS_DIR, MODELS_DIR, DATASHEETS_DIR];
pub const SYMBOL_EXTENSION: &str = "tronicsym";
pub const FOOTPRINT_EXTENSION: &str = "tronicfp";

const FOLDER_FORMAT: &str = "troniclibraryfolder";
const SYMBOL_FORMAT: &str = "tronicsymbol";
const FOOTPRINT_FORMAT: &str = "tronicfootprint";
const FORMAT_VERSION: u32 = 1;
/// A lock older than this was left behind by a program that stopped.
const STALE_LOCK: Duration = Duration::from_secs(60);
/// Files the system puts into any folder; a folder with only these is empty.
const SYSTEM_FILES: [&str; 3] = ["desktop.ini", "thumbs.db", ".ds_store"];

#[derive(Debug, Error)]
pub enum FolderError {
    #[error("I/O error on {path}: {detail}")]
    Io { path: PathBuf, detail: String },
    #[error("{path} is not a TronicCAD library")]
    NotALibrary { path: PathBuf },
    #[error("{path} uses format {found}, this build supports up to {supported}")]
    UnsupportedVersion {
        path: PathBuf,
        found: u32,
        supported: u32,
    },
    #[error("{path} holds KiCad libraries")]
    KicadFolder { path: PathBuf },
    #[error("{path} is being written by another program")]
    Locked { path: PathBuf },
    #[error("invalid part: {detail}")]
    InvalidPart { detail: String },
    #[error("{path} is not a file of at most {limit} bytes")]
    UnusableFile { path: PathBuf, limit: u64 },
}

/// The largest datasheet that is copied into a library.
pub const MAX_DATASHEET_BYTES: u64 = 200 * 1024 * 1024;

/// A datasheet in the `datasheets` folder of a library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredDatasheet {
    pub path: PathBuf,
    /// The same content was there already, maybe under another name; nothing
    /// was copied.
    pub already_there: bool,
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).into()
}

/// Copies a datasheet into the `datasheets` folder of a library, unless a file
/// with the same content is there already: that one is returned instead. A
/// name that is taken by other content gets a number (`name-2.pdf`).
pub fn store_datasheet(folder: &Path, source: &Path) -> Result<StoredDatasheet, FolderError> {
    read_manifest_file(folder)?;
    complete(folder)?;
    let target_dir = folder.join(DATASHEETS_DIR);
    let unusable = || FolderError::UnusableFile {
        path: source.to_owned(),
        limit: MAX_DATASHEET_BYTES,
    };
    let meta = fs::metadata(source).map_err(|error| io(source, error))?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_DATASHEET_BYTES {
        return Err(unusable());
    }
    let bytes = fs::read(source).map_err(|error| io(source, error))?;
    let hash = sha256(&bytes);
    let _lock = Lock::take(folder)?;
    let entries = fs::read_dir(&target_dir).map_err(|error| io(&target_dir, error))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let same_size = entry
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() == meta.len());
        if same_size && fs::read(&path).is_ok_and(|other| sha256(&other) == hash) {
            return Ok(StoredDatasheet {
                path,
                already_there: true,
            });
        }
    }
    let name = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("datasheet");
    let stem = file_stem(name).unwrap_or_else(|_| "datasheet".to_owned());
    let extension: String = source
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("pdf")
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(8)
        .collect::<String>()
        .to_ascii_lowercase();
    let extension = if extension.is_empty() {
        "pdf".to_owned()
    } else {
        extension
    };
    let mut target = target_dir.join(format!("{stem}.{extension}"));
    let mut number = 2;
    while target.exists() {
        target = target_dir.join(format!("{stem}-{number}.{extension}"));
        number += 1;
    }
    replace_atomic(&target, &bytes).map_err(|error| io(&target, error))?;
    Ok(StoredDatasheet {
        path: target,
        already_there: false,
    })
}

fn io(path: &Path, error: impl std::fmt::Display) -> FolderError {
    FolderError::Io {
        path: path.to_owned(),
        detail: error.to_string(),
    }
}

/// What a folder is, before it is added as a library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FolderKind {
    /// A TronicCAD library: it has a manifest.
    Library,
    /// Missing, or with nothing in it but what the system puts there.
    Empty,
    /// KiCad symbol or footprint libraries.
    Kicad,
    /// Anything else.
    Other,
}

/// The manifest: what the library is called and under which licence its parts are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub license: String,
}

#[derive(Serialize, Deserialize)]
struct ManifestFile {
    format: String,
    format_version: u32,
    #[serde(flatten)]
    manifest: Manifest,
}

#[derive(Deserialize)]
struct Header {
    format: String,
    format_version: u32,
}

/// The 3D model of a footprint: a file in `3dmodels`, placed like in the designer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelRef {
    pub file: String,
    pub scale: f32,
    pub z_offset: f32,
    /// Shift of the model in millimetres (x, y with Y up, z), added after
    /// scaling. Most models need none.
    #[serde(default, skip_serializing_if = "no_offset")]
    pub offset: [f32; 3],
    /// Turn of the model in degrees about X, then Y, then Z, applied before
    /// the offset, as KiCad's `rotate`. Most models need none.
    #[serde(default, skip_serializing_if = "no_offset")]
    pub rotate: [f32; 3],
}

fn no_offset(offset: &[f32; 3]) -> bool {
    offset.iter().all(|value| *value == 0.0)
}

#[derive(Serialize, Deserialize)]
struct SymbolFile {
    format: String,
    format_version: u32,
    symbol: SymbolDef,
}

#[derive(Serialize, Deserialize)]
struct FootprintFile {
    format: String,
    format_version: u32,
    footprint: FootprintDef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<ModelRef>,
}

/// A footprint as stored: without its mesh, which is read from `model`.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredFootprint {
    pub footprint: FootprintDef,
    pub model: Option<ModelRef>,
    /// Its file name in `footprints`.
    pub file: String,
}

/// A file of the library that could not be read, with the reason.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileProblem {
    pub file: String,
    pub detail: String,
}

/// Everything a library folder holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Contents {
    pub manifest: Manifest,
    pub symbols: Vec<SymbolDef>,
    /// The file name in `symbols` of each symbol, by its id.
    pub symbol_files: std::collections::BTreeMap<String, String>,
    pub footprints: Vec<StoredFootprint>,
    pub problems: Vec<FileProblem>,
}

impl Contents {
    /// Where the model of a footprint is, if it has one.
    pub fn model_path(folder: &Path, model: &ModelRef) -> PathBuf {
        folder.join(MODELS_DIR).join(&model.file)
    }
}

/// Extension of a packed model file, `<model>.step.gz`, read in place of
/// `<model>.step`.
pub const PACKED_EXTENSION: &str = "gz";

/// The model a part gets when it is saved.
pub enum ModelSource<'a> {
    None,
    /// The model the footprint has in the library already, if any.
    Keep,
    /// A file made elsewhere; it is copied into `3dmodels`. A packed
    /// `<model>.step.gz` stays packed.
    File {
        path: &'a Path,
        scale: f32,
        z_offset: f32,
        /// Shift in millimetres and turn in degrees, as in [`ModelRef`].
        offset: [f32; 3],
        rotate: [f32; 3],
    },
    /// Triangles without their original file, written as STL.
    Mesh {
        positions: &'a [f32],
        scale: f32,
        z_offset: f32,
    },
}

fn entries(path: &Path) -> Vec<PathBuf> {
    fs::read_dir(path)
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default()
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .and_then(|found| found.to_str())
        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
}

fn holds_kicad(path: &Path) -> bool {
    entries(path).iter().any(|entry| {
        has_extension(entry, "kicad_sym") || (entry.is_dir() && has_extension(entry, "pretty"))
    })
}

/// Tells what a folder is. A missing folder counts as empty: it can be made.
pub fn inspect(path: &Path) -> FolderKind {
    if path.join(MANIFEST_FILE).is_file() {
        return FolderKind::Library;
    }
    let found = entries(path);
    let empty = found.iter().all(|entry| {
        entry
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| SYSTEM_FILES.contains(&name.to_ascii_lowercase().as_str()))
    });
    if empty {
        return FolderKind::Empty;
    }
    let kicad = holds_kicad(path)
        || holds_kicad(&path.join(SYMBOLS_DIR))
        || holds_kicad(&path.join(FOOTPRINTS_DIR));
    if kicad {
        FolderKind::Kicad
    } else {
        FolderKind::Other
    }
}

/// The subfolders a library lacks.
pub fn missing_subfolders(path: &Path) -> Vec<&'static str> {
    SUBFOLDERS
        .into_iter()
        .filter(|folder| !path.join(folder).is_dir())
        .collect()
}

/// The manifest of a library folder.
pub fn read_manifest_file(path: &Path) -> Result<Manifest, FolderError> {
    let file = path.join(MANIFEST_FILE);
    let bytes = read_if_exists(&file)
        .map_err(|error| io(&file, error))?
        .ok_or_else(|| FolderError::NotALibrary {
            path: path.to_owned(),
        })?;
    let header: Header = serde_json::from_slice(&bytes).map_err(|_| FolderError::NotALibrary {
        path: path.to_owned(),
    })?;
    if header.format != FOLDER_FORMAT {
        return Err(FolderError::NotALibrary {
            path: path.to_owned(),
        });
    }
    if header.format_version > FORMAT_VERSION {
        return Err(FolderError::UnsupportedVersion {
            path: file,
            found: header.format_version,
            supported: FORMAT_VERSION,
        });
    }
    let parsed: ManifestFile =
        serde_json::from_slice(&bytes).map_err(|_| FolderError::NotALibrary {
            path: path.to_owned(),
        })?;
    Ok(parsed.manifest)
}

/// The manifest of a library.
pub fn manifest(path: &Path) -> Result<Manifest, FolderError> {
    read_manifest_file(path)
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<(), FolderError> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|error| io(path, error))?;
    bytes.push(b'\n');
    replace_atomic(path, &bytes).map_err(|error| io(path, error))
}

/// Makes `path` a library: the folder, the manifest and the subfolders, as
/// far as they are missing. Files already there stay as they are. A folder of
/// KiCad libraries is refused, since TronicCAD only reads those. Returns what
/// was created.
pub fn create(path: &Path, name: &str) -> Result<Vec<String>, FolderError> {
    let kind = inspect(path);
    if kind == FolderKind::Kicad {
        return Err(FolderError::KicadFolder {
            path: path.to_owned(),
        });
    }
    let mut created = Vec::new();
    if !path.is_dir() {
        fs::create_dir_all(path).map_err(|error| io(path, error))?;
    }
    if kind != FolderKind::Library {
        let name = match name.trim() {
            "" => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "TronicCAD".to_owned()),
            name => name.to_owned(),
        };
        write_json(
            &path.join(MANIFEST_FILE),
            &ManifestFile {
                format: FOLDER_FORMAT.to_owned(),
                format_version: FORMAT_VERSION,
                manifest: Manifest {
                    name,
                    description: String::new(),
                    license: String::new(),
                },
            },
        )?;
        created.push(MANIFEST_FILE.to_owned());
    } else {
        read_manifest_file(path)?;
    }
    created.extend(complete(path)?);
    Ok(created)
}

/// Adds the subfolders a library lacks. Returns their names.
pub fn complete(path: &Path) -> Result<Vec<String>, FolderError> {
    let mut created = Vec::new();
    for folder in missing_subfolders(path) {
        let target = path.join(folder);
        fs::create_dir_all(&target).map_err(|error| io(&target, error))?;
        created.push(folder.to_owned());
    }
    Ok(created)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn decode<T: for<'de> Deserialize<'de>>(
    path: &Path,
    bytes: &[u8],
    format: &str,
) -> Result<T, String> {
    let header: Header = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    if header.format != format {
        return Err(format!("not a {format} file"));
    }
    if header.format_version > FORMAT_VERSION {
        return Err(format!(
            "format {} is newer than {FORMAT_VERSION}",
            header.format_version
        ));
    }
    serde_json::from_slice(bytes).map_err(|error| format!("{}: {error}", path.display()))
}

/// A model file name must stay inside `3dmodels`.
fn plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':'])
        && Path::new(name).file_name().and_then(|n| n.to_str()) == Some(name)
}

fn check_footprint(footprint: &FootprintDef) -> Result<(), String> {
    if footprint.id.trim().is_empty() || footprint.name.trim().is_empty() {
        return Err("id or name missing".to_owned());
    }
    if footprint.pads.is_empty() {
        return Err("no pads".to_owned());
    }
    // Several pads may share a number: they belong to the same pin.
    for pad in &footprint.pads {
        if let Some(problem) = pad.problem() {
            return Err(format!("pad {} {problem}", pad.number));
        }
    }
    Ok(())
}

fn files(path: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = entries(path)
        .into_iter()
        .filter(|entry| entry.is_file() && has_extension(entry, extension))
        .collect();
    found.sort();
    found
}

/// One symbol file, checked as when the folder is read.
pub fn read_symbol(file: &Path) -> Result<SymbolDef, String> {
    let bytes = read_if_exists(file)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "gone".to_owned())?;
    let parsed: SymbolFile = decode(file, &bytes, SYMBOL_FORMAT)?;
    let mut symbol = parsed.symbol;
    validate_symbol(&symbol)?;
    if let (Some(link), Some(folder)) = (
        symbol.part.datasheet.as_deref(),
        file.parent().and_then(Path::parent),
    ) {
        if let Some(found) = datasheet_in(folder, link) {
            symbol.part.datasheet = Some(found.display().to_string());
        }
    }
    Ok(symbol)
}

/// The file a symbol's link means, if it is one in the library's own
/// `datasheets` folder. Symbols are stored with `datasheets/<file>`, so that
/// a library can be moved; older ones have the full path, which is looked up
/// here once it no longer leads anywhere.
fn datasheet_in(folder: &Path, link: &str) -> Option<PathBuf> {
    let link = link.trim();
    let inside = |name: &str| plain_file_name(name).then(|| folder.join(DATASHEETS_DIR).join(name));
    if let Some(name) = link
        .strip_prefix(DATASHEETS_DIR)
        .and_then(|rest| rest.strip_prefix('/'))
    {
        return inside(name);
    }
    if link.contains("://") || Path::new(link).is_file() {
        return None;
    }
    let (_, name) = link.rsplit_once(['/', '\\'])?;
    inside(name).filter(|path| path.is_file())
}

/// How a link to a datasheet is stored: a file in the library's own folder
/// without where the library is.
fn stored_link(folder: &Path, link: &str) -> Option<String> {
    let path = Path::new(link.trim());
    let name = path.file_name()?.to_str()?;
    (path.parent()? == folder.join(DATASHEETS_DIR)).then(|| format!("{DATASHEETS_DIR}/{name}"))
}

/// The datasheets in a library, by name.
pub fn datasheets(folder: &Path) -> Vec<PathBuf> {
    files(&folder.join(DATASHEETS_DIR), "pdf")
}

/// One footprint file, checked as when the folder is read; without its mesh.
pub fn read_footprint(file: &Path) -> Result<StoredFootprint, String> {
    let bytes = read_if_exists(file)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "gone".to_owned())?;
    let parsed: FootprintFile = decode(file, &bytes, FOOTPRINT_FORMAT)?;
    let mut footprint = parsed.footprint;
    check_footprint(&footprint)?;
    // The mesh comes from the model file, never from the footprint file.
    footprint.model = None;
    if let Some(model) = &parsed.model {
        let placed = model.scale.is_finite()
            && model.scale > 0.0
            && model.z_offset.is_finite()
            && model.offset.iter().all(|value| value.is_finite())
            && model.rotate.iter().all(|value| value.is_finite());
        if !plain_file_name(&model.file) || !placed {
            return Err(format!("model {:?} is not usable", model.file));
        }
    }
    Ok(StoredFootprint {
        footprint,
        model: parsed.model,
        file: file_name(file),
    })
}

/// Reads a library. Files that cannot be read are reported, not fatal, so
/// that one broken part does not hide the others. Of two files with the same
/// part, the first by file name counts.
pub fn read(path: &Path) -> Result<Contents, FolderError> {
    let manifest = read_manifest_file(path)?;
    let mut problems = Vec::new();
    let mut symbols: Vec<SymbolDef> = Vec::new();
    let mut symbol_files = std::collections::BTreeMap::new();
    for file in files(&path.join(SYMBOLS_DIR), SYMBOL_EXTENSION) {
        match read_symbol(&file) {
            Ok(symbol) if symbols.iter().any(|known| known.id == symbol.id) => {
                problems.push(FileProblem {
                    file: format!("{SYMBOLS_DIR}/{}", file_name(&file)),
                    detail: format!("{} twice", symbol.id),
                })
            }
            Ok(symbol) => {
                symbol_files.insert(symbol.id.clone(), file_name(&file));
                symbols.push(symbol);
            }
            Err(detail) => problems.push(FileProblem {
                file: format!("{SYMBOLS_DIR}/{}", file_name(&file)),
                detail,
            }),
        }
    }
    let mut footprints: Vec<StoredFootprint> = Vec::new();
    for file in files(&path.join(FOOTPRINTS_DIR), FOOTPRINT_EXTENSION) {
        match read_footprint(&file) {
            Ok(stored)
                if footprints
                    .iter()
                    .any(|known| known.footprint.id == stored.footprint.id) =>
            {
                problems.push(FileProblem {
                    file: format!("{FOOTPRINTS_DIR}/{}", file_name(&file)),
                    detail: format!("{} twice", stored.footprint.id),
                })
            }
            Ok(stored) => footprints.push(stored),
            Err(detail) => problems.push(FileProblem {
                file: format!("{FOOTPRINTS_DIR}/{}", file_name(&file)),
                detail,
            }),
        }
    }
    symbols.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Contents {
        manifest,
        symbols,
        symbol_files,
        footprints,
        problems,
    })
}

/// Keeps other writers out while a part is written.
struct Lock(PathBuf);

impl Lock {
    fn take(folder: &Path) -> Result<Self, FolderError> {
        let path = folder.join(LOCK_FILE);
        for _ in 0..2 {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    let _ = writeln!(file, "{}", std::process::id());
                    return Ok(Self(path));
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                    let age = fs::metadata(&path)
                        .and_then(|meta| meta.modified())
                        .ok()
                        .and_then(|modified| modified.elapsed().ok());
                    if age.is_some_and(|age| age < STALE_LOCK) {
                        return Err(FolderError::Locked {
                            path: folder.to_owned(),
                        });
                    }
                    // Left behind by a program that stopped while writing.
                    let _ = fs::remove_file(&path);
                }
                Err(error) => return Err(io(&path, error)),
            }
        }
        Err(FolderError::Locked {
            path: folder.to_owned(),
        })
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// The files of a part already in the library, found by its id.
#[derive(Default)]
struct PartFiles {
    symbol: Option<PathBuf>,
    footprint: Option<(PathBuf, Option<ModelRef>)>,
}

fn part_files(folder: &Path, id: &str) -> PartFiles {
    let symbol = files(&folder.join(SYMBOLS_DIR), SYMBOL_EXTENSION)
        .into_iter()
        .find(|file| read_symbol(file).is_ok_and(|symbol| symbol.id == id));
    let footprint = files(&folder.join(FOOTPRINTS_DIR), FOOTPRINT_EXTENSION)
        .into_iter()
        .find_map(|file| {
            let stored = read_footprint(&file).ok()?;
            (stored.footprint.id == id).then_some((file, stored.model))
        });
    PartFiles { symbol, footprint }
}

fn stem_of(path: &Path) -> Option<String> {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
}

/// A file name for a new part that no other part uses.
fn free_stem(folder: &Path, name: &str) -> String {
    let base = file_stem(name).unwrap_or_else(|_| "part".to_owned());
    let taken = |stem: &str| {
        folder
            .join(SYMBOLS_DIR)
            .join(format!("{stem}.{SYMBOL_EXTENSION}"))
            .exists()
            || folder
                .join(FOOTPRINTS_DIR)
                .join(format!("{stem}.{FOOTPRINT_EXTENSION}"))
                .exists()
    };
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|stem| !taken(stem))
        .unwrap_or(base)
}

/// A file name that no other file of one kind uses: symbols and footprints of
/// the same name pair up, as a part saved at once would.
fn free_stem_in(folder: &Path, dir: &str, extension: &str, name: &str) -> String {
    let base = file_stem(name).unwrap_or_else(|_| "part".to_owned());
    let taken = |stem: &str| {
        folder
            .join(dir)
            .join(format!("{stem}.{extension}"))
            .exists()
    };
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|stem| !taken(stem))
        .unwrap_or(base)
}

/// Whether any footprint of the library other than `except` uses a model file.
fn model_in_use(folder: &Path, file: &str, except: &str) -> bool {
    files(&folder.join(FOOTPRINTS_DIR), FOOTPRINT_EXTENSION)
        .iter()
        .filter_map(|path| read_footprint(path).ok())
        .any(|stored| {
            stored.footprint.id != except
                && stored
                    .model
                    .as_ref()
                    .is_some_and(|model| model.file == file)
        })
}

/// Triangles as binary STL, for a model whose original file is gone.
fn stl(positions: &[f32]) -> Vec<u8> {
    let triangles = positions.len() / 9;
    let mut bytes = Vec::with_capacity(84 + triangles * 50);
    let mut header = [0u8; 80];
    let text = b"TronicCAD model";
    header[..text.len()].copy_from_slice(text);
    bytes.extend_from_slice(&header);
    bytes.extend_from_slice(&u32::try_from(triangles).unwrap_or(u32::MAX).to_le_bytes());
    for triangle in positions.chunks(9).filter(|chunk| chunk.len() == 9) {
        bytes.extend_from_slice(&[0u8; 12]);
        for value in triangle {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&[0u8; 2]);
    }
    bytes
}

fn copy_into(source: &Path, target: &Path) -> Result<(), FolderError> {
    let same = match (fs::canonicalize(source), fs::canonicalize(target)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same {
        return Ok(());
    }
    let bytes = fs::read(source).map_err(|error| io(source, error))?;
    replace_atomic(target, &bytes).map_err(|error| io(target, error))
}

/// Copies or writes the model of a footprint into `3dmodels` under `stem`.
fn store_model(
    folder: &Path,
    stem: &str,
    model: ModelSource<'_>,
    kept: Option<&ModelRef>,
) -> Result<Option<ModelRef>, FolderError> {
    let models = folder.join(MODELS_DIR);
    Ok(match model {
        ModelSource::None => None,
        ModelSource::Keep => kept.cloned(),
        ModelSource::File {
            path,
            scale,
            z_offset,
            offset,
            rotate,
        } => {
            let extension = |path: &Path| {
                path.extension()
                    .and_then(|extension| extension.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase()
            };
            let packed = extension(path) == PACKED_EXTENSION;
            let inner = if packed {
                extension(&path.with_extension(""))
            } else {
                extension(path)
            };
            // The reference names the unpacked file; a packed one is found
            // beside it under `<file>.gz`.
            let file = format!("{stem}.{inner}");
            let target = if packed {
                models.join(format!("{file}.{PACKED_EXTENSION}"))
            } else {
                models.join(&file)
            };
            copy_into(path, &target)?;
            Some(ModelRef {
                file,
                scale,
                z_offset,
                offset,
                rotate,
            })
        }
        ModelSource::Mesh {
            positions,
            scale,
            z_offset,
        } => {
            let file = format!("{stem}.stl");
            let target = models.join(&file);
            replace_atomic(&target, &stl(positions)).map_err(|error| io(&target, error))?;
            Some(ModelRef {
                file,
                scale,
                z_offset,
                offset: [0.0; 3],
                rotate: [0.0; 3],
            })
        }
    })
}

/// Writes a footprint file under `stem` and drops the model file it had
/// before, unless it keeps it or another footprint uses it.
fn write_footprint(
    folder: &Path,
    stem: &str,
    footprint: &FootprintDef,
    model: ModelSource<'_>,
    existing: Option<(PathBuf, Option<ModelRef>)>,
) -> Result<Option<ModelRef>, FolderError> {
    let old_model = existing.as_ref().and_then(|(_, model)| model.clone());
    let model_ref = store_model(folder, stem, model, old_model.as_ref())?;
    let mut stored = footprint.clone();
    stored.model = None;
    let footprint_path = existing
        .as_ref()
        .map(|(path, _)| path.clone())
        .unwrap_or_else(|| {
            folder
                .join(FOOTPRINTS_DIR)
                .join(format!("{stem}.{FOOTPRINT_EXTENSION}"))
        });
    write_json(
        &footprint_path,
        &FootprintFile {
            format: FOOTPRINT_FORMAT.to_owned(),
            format_version: FORMAT_VERSION,
            footprint: stored,
            model: model_ref.clone(),
        },
    )?;
    if let Some(old) = old_model {
        let replaced = model_ref.as_ref().is_none_or(|new| new.file != old.file);
        if replaced && !model_in_use(folder, &old.file, &footprint.id) {
            let old_path = folder.join(MODELS_DIR).join(&old.file);
            let _ = fs::remove_file(&old_path);
            let mut packed = old_path.into_os_string();
            packed.push(format!(".{PACKED_EXTENSION}"));
            let _ = fs::remove_file(PathBuf::from(packed));
        }
    }
    Ok(model_ref)
}

fn write_symbol(
    folder: &Path,
    stem: &str,
    symbol: &SymbolDef,
    existing: Option<PathBuf>,
) -> Result<(), FolderError> {
    let symbol_path = existing.unwrap_or_else(|| {
        folder
            .join(SYMBOLS_DIR)
            .join(format!("{stem}.{SYMBOL_EXTENSION}"))
    });
    let mut symbol = symbol.clone();
    if let Some(link) = symbol
        .part
        .datasheet
        .as_deref()
        .and_then(|link| stored_link(folder, link))
    {
        symbol.part.datasheet = Some(link);
    }
    write_json(
        &symbol_path,
        &SymbolFile {
            format: SYMBOL_FORMAT.to_owned(),
            format_version: FORMAT_VERSION,
            symbol,
        },
    )
}

/// Writes a part: its symbol, its footprint and its model. A part with the
/// same id is replaced in place, under its old file names. The model file of
/// the part it replaces goes, unless another footprint uses it.
pub fn save_part(
    folder: &Path,
    symbol: &SymbolDef,
    footprint: &FootprintDef,
    model: ModelSource<'_>,
) -> Result<(), FolderError> {
    validate_symbol(symbol).map_err(|detail| FolderError::InvalidPart { detail })?;
    check_footprint(footprint).map_err(|detail| FolderError::InvalidPart { detail })?;
    read_manifest_file(folder)?;
    complete(folder)?;
    let _lock = Lock::take(folder)?;
    let existing = part_files(folder, &symbol.id);
    let stem = existing
        .symbol
        .as_deref()
        .or(existing.footprint.as_ref().map(|(path, _)| path.as_path()))
        .and_then(stem_of)
        .unwrap_or_else(|| free_stem(folder, &symbol.name));
    let footprint_files = footprint_file(folder, &footprint.id);
    write_footprint(folder, &stem, footprint, model, footprint_files)?;
    write_symbol(folder, &stem, symbol, existing.symbol)
}

/// The file of a symbol, found by its id.
fn symbol_file(folder: &Path, id: &str) -> Option<PathBuf> {
    files(&folder.join(SYMBOLS_DIR), SYMBOL_EXTENSION)
        .into_iter()
        .find(|file| read_symbol(file).is_ok_and(|symbol| symbol.id == id))
}

/// The file of a footprint and its model, found by its id.
fn footprint_file(folder: &Path, id: &str) -> Option<(PathBuf, Option<ModelRef>)> {
    files(&folder.join(FOOTPRINTS_DIR), FOOTPRINT_EXTENSION)
        .into_iter()
        .find_map(|file| {
            let stored = read_footprint(&file).ok()?;
            (stored.footprint.id == id).then_some((file, stored.model))
        })
}

/// Writes only a symbol, as the symbol editor does. One with the same id is
/// replaced under its old file name.
pub fn save_symbol(folder: &Path, symbol: &SymbolDef) -> Result<(), FolderError> {
    validate_symbol(symbol).map_err(|detail| FolderError::InvalidPart { detail })?;
    read_manifest_file(folder)?;
    complete(folder)?;
    let _lock = Lock::take(folder)?;
    let existing = symbol_file(folder, &symbol.id);
    let stem = existing
        .as_deref()
        .and_then(stem_of)
        .unwrap_or_else(|| free_stem_in(folder, SYMBOLS_DIR, SYMBOL_EXTENSION, &symbol.name));
    write_symbol(folder, &stem, symbol, existing)
}

/// Writes only a footprint and its model, as the footprint editor does. One
/// with the same id is replaced under its old file name. Returns the model as
/// stored.
pub fn save_footprint(
    folder: &Path,
    footprint: &FootprintDef,
    model: ModelSource<'_>,
) -> Result<Option<ModelRef>, FolderError> {
    check_footprint(footprint).map_err(|detail| FolderError::InvalidPart { detail })?;
    read_manifest_file(folder)?;
    complete(folder)?;
    let _lock = Lock::take(folder)?;
    let existing = footprint_file(folder, &footprint.id);
    let stem = existing
        .as_ref()
        .and_then(|(path, _)| stem_of(path))
        .unwrap_or_else(|| {
            free_stem_in(folder, FOOTPRINTS_DIR, FOOTPRINT_EXTENSION, &footprint.name)
        });
    write_footprint(folder, &stem, footprint, model, existing)
}

/// Removes only a symbol. Returns whether it was there.
pub fn remove_symbol(folder: &Path, id: &str) -> Result<bool, FolderError> {
    read_manifest_file(folder)?;
    let _lock = Lock::take(folder)?;
    let Some(path) = symbol_file(folder, id) else {
        return Ok(false);
    };
    fs::remove_file(&path).map_err(|error| io(&path, error))?;
    Ok(true)
}

/// Removes only a footprint and, unless another footprint uses it, its model
/// file. Whether a symbol still needs it is for the caller to ask.
pub fn remove_footprint(folder: &Path, id: &str) -> Result<bool, FolderError> {
    read_manifest_file(folder)?;
    let _lock = Lock::take(folder)?;
    let Some((path, model)) = footprint_file(folder, id) else {
        return Ok(false);
    };
    fs::remove_file(&path).map_err(|error| io(&path, error))?;
    if let Some(model) = model {
        if !model_in_use(folder, &model.file, id) {
            let _ = fs::remove_file(folder.join(MODELS_DIR).join(&model.file));
        }
    }
    Ok(true)
}

/// Removes a part and, unless another footprint uses it, its model file.
/// Returns whether the part was there.
pub fn remove_part(folder: &Path, id: &str) -> Result<bool, FolderError> {
    read_manifest_file(folder)?;
    let _lock = Lock::take(folder)?;
    let existing = part_files(folder, id);
    let found = existing.symbol.is_some() || existing.footprint.is_some();
    if let Some(path) = &existing.symbol {
        fs::remove_file(path).map_err(|error| io(path, error))?;
    }
    if let Some((path, model)) = &existing.footprint {
        fs::remove_file(path).map_err(|error| io(path, error))?;
        if let Some(model) = model {
            if !model_in_use(folder, &model.file, id) {
                let _ = fs::remove_file(folder.join(MODELS_DIR).join(&model.file));
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use tronic_pcb::{ImportedModel, PadDef, PadShape};
    use tronic_schematic::{Point, Provenance};

    #[test]
    fn a_datasheet_link_moves_with_the_library() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("Lib");
        create(&library, "Lib").unwrap();
        let pdf = library.join(DATASHEETS_DIR).join("a b.pdf");
        fs::write(&pdf, b"%PDF-1.4").unwrap();
        let (mut symbol, _) = part("A");
        symbol.part.datasheet = Some(pdf.display().to_string());
        save_symbol(&library, &symbol).unwrap();

        let file = symbol_file(&library, &symbol.id).unwrap();
        assert!(fs::read_to_string(&file)
            .unwrap()
            .contains("\"datasheets/a b.pdf\""));
        let moved = dir.path().join("Anderswo");
        fs::rename(&library, &moved).unwrap();
        let file = symbol_file(&moved, &symbol.id).unwrap();
        let there = moved.join(DATASHEETS_DIR).join("a b.pdf");
        assert_eq!(
            read_symbol(&file).unwrap().part.datasheet,
            Some(there.display().to_string())
        );
        assert_eq!(datasheets(&moved), vec![there.clone()]);

        // A full path from before, whose place is gone, is found by its name.
        assert_eq!(
            datasheet_in(&moved, &pdf.display().to_string()),
            Some(there)
        );
        // Links to the web, other files and ways out of the folder stay as they are.
        for link in [
            "https://example.com/a b.pdf",
            "C:\\weg\\anders.pdf",
            "datasheets/../a b.pdf",
        ] {
            assert_eq!(datasheet_in(&moved, link), None, "{link}");
            assert_eq!(stored_link(&moved, link), None, "{link}");
        }
    }

    #[test]
    fn a_datasheet_is_copied_once_and_found_again_by_its_content() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("Lib");
        create(&library, "Lib").unwrap();
        let source = dir.path().join("LM317 Datenblatt.PDF");
        fs::write(&source, b"%PDF-1.4 lm317").unwrap();

        let first = store_datasheet(&library, &source).unwrap();
        assert!(!first.already_there);
        assert_eq!(
            first.path,
            library.join(DATASHEETS_DIR).join("LM317 Datenblatt.pdf")
        );
        assert_eq!(fs::read(&first.path).unwrap(), b"%PDF-1.4 lm317");

        // The same content under another name is not copied again.
        let renamed = dir.path().join("kopie.pdf");
        fs::copy(&source, &renamed).unwrap();
        let again = store_datasheet(&library, &renamed).unwrap();
        assert!(again.already_there);
        assert_eq!(again.path, first.path);

        // Other content under a taken name gets a number.
        fs::write(&source, b"%PDF-1.4 other").unwrap();
        let other = store_datasheet(&library, &source).unwrap();
        assert!(!other.already_there);
        assert_eq!(
            other.path,
            library.join(DATASHEETS_DIR).join("LM317 Datenblatt-2.pdf")
        );

        // The stored file itself is found, not copied onto itself.
        let itself = store_datasheet(&library, &first.path).unwrap();
        assert!(itself.already_there);
        assert_eq!(
            fs::read_dir(library.join(DATASHEETS_DIR)).unwrap().count(),
            2
        );
    }

    #[test]
    fn a_datasheet_needs_a_library_and_a_real_file() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("a.pdf");
        fs::write(&source, b"%PDF").unwrap();
        assert!(matches!(
            store_datasheet(&dir.path().join("none"), &source),
            Err(FolderError::NotALibrary { .. }) | Err(FolderError::Io { .. })
        ));
        let library = dir.path().join("Lib");
        create(&library, "Lib").unwrap();
        let empty = dir.path().join("leer.pdf");
        fs::write(&empty, b"").unwrap();
        assert!(matches!(
            store_datasheet(&library, &empty),
            Err(FolderError::UnusableFile { .. })
        ));
        assert!(matches!(
            store_datasheet(&library, dir.path()),
            Err(FolderError::UnusableFile { .. })
        ));
        assert!(store_datasheet(&library, &dir.path().join("fehlt.pdf")).is_err());
    }

    fn provenance() -> Provenance {
        Provenance {
            source: "Own library".to_owned(),
            author: "User".to_owned(),
            license: "Set by the user".to_owned(),
            reviewed: false,
            changes: Vec::new(),
        }
    }

    fn part(name: &str) -> (SymbolDef, FootprintDef) {
        let id = format!("own:{name}");
        let symbol = tronic_library::rectangular_part(&tronic_library::CustomPartSpec {
            id: id.clone(),
            name: name.to_owned(),
            category: "custom".to_owned(),
            reference_prefix: "U".to_owned(),
            value: name.to_owned(),
            pins: vec![tronic_library::SpecPin {
                number: "1".to_owned(),
                name: "A".to_owned(),
                kind: tronic_schematic::PinKind::Passive,
                side: tronic_library::PinSide::Left,
            }],
            provenance: Some(provenance()),
        });
        let footprint = FootprintDef {
            openings: Vec::new(),
            id,
            name: name.to_owned(),
            pads: vec![PadDef {
                slot: None,
                number: "1".to_owned(),
                at: Point { x: 0, y: 0 },
                size: Point {
                    x: 1_000_000,
                    y: 1_000_000,
                },
                shape: PadShape::Rect,
                drill: None,
                plated: true,
                back: false,
                paste: true,
                form: Default::default(),
                extra: Vec::new(),
            }],
            silk: Vec::new(),
            courtyard: [Point { x: -1, y: -1 }, Point { x: 1, y: 1 }],
            provenance: provenance(),
            body: Vec::new(),
            model: Some(std::sync::Arc::new(ImportedModel {
                name: "dropped".to_owned(),
                positions: vec![0.0; 9],
                scale: 1.0,
                z_offset: 0.0,
                colors: Vec::new(),
            })),
            graphics: Vec::new(),
        };
        (symbol, footprint)
    }

    #[test]
    fn a_new_folder_gets_the_whole_structure_and_keeps_foreign_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Neu");
        assert_eq!(inspect(&folder), FolderKind::Empty);
        let created = create(&folder, "Meine Teile").unwrap();
        assert_eq!(
            created,
            vec![
                MANIFEST_FILE,
                SYMBOLS_DIR,
                FOOTPRINTS_DIR,
                MODELS_DIR,
                DATASHEETS_DIR
            ]
        );
        assert_eq!(inspect(&folder), FolderKind::Library);
        assert_eq!(manifest(&folder).unwrap().name, "Meine Teile");

        let other = dir.path().join("Anderes");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("notiz.txt"), "bleibt").unwrap();
        assert_eq!(inspect(&other), FolderKind::Other);
        create(&other, "").unwrap();
        assert_eq!(manifest(&other).unwrap().name, "Anderes");
        assert_eq!(
            fs::read_to_string(other.join("notiz.txt")).unwrap(),
            "bleibt"
        );
    }

    #[test]
    fn missing_subfolders_are_added_and_nothing_else_changes() {
        let dir = tempfile::tempdir().unwrap();
        create(dir.path(), "x").unwrap();
        fs::remove_dir(dir.path().join(MODELS_DIR)).unwrap();
        fs::remove_dir(dir.path().join(DATASHEETS_DIR)).unwrap();
        assert_eq!(
            missing_subfolders(dir.path()),
            vec![MODELS_DIR, DATASHEETS_DIR]
        );
        let before = fs::read(dir.path().join(MANIFEST_FILE)).unwrap();
        assert_eq!(
            create(dir.path(), "anders").unwrap(),
            vec![MODELS_DIR, DATASHEETS_DIR]
        );
        assert_eq!(fs::read(dir.path().join(MANIFEST_FILE)).unwrap(), before);
    }

    #[test]
    fn kicad_folders_are_recognised_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("symbols")).unwrap();
        fs::write(
            dir.path().join("symbols").join("Device.kicad_sym"),
            "(kicad_symbol_lib)",
        )
        .unwrap();
        assert_eq!(inspect(dir.path()), FolderKind::Kicad);
        assert!(matches!(
            create(dir.path(), "x"),
            Err(FolderError::KicadFolder { .. })
        ));
        assert!(!dir.path().join(MANIFEST_FILE).exists());

        let pretty = tempfile::tempdir().unwrap();
        fs::create_dir_all(pretty.path().join("Eigene.pretty")).unwrap();
        assert_eq!(inspect(pretty.path()), FolderKind::Kicad);
    }

    #[test]
    fn system_files_do_not_make_a_folder_occupied() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("desktop.ini"), "").unwrap();
        assert_eq!(inspect(dir.path()), FolderKind::Empty);
    }

    #[test]
    fn a_part_is_saved_as_files_and_read_back_with_its_model() {
        let dir = tempfile::tempdir().unwrap();
        create(dir.path(), "x").unwrap();
        let model = dir.path().join("elsewhere.STEP");
        fs::write(&model, "ISO-10303-21;").unwrap();
        let (symbol, footprint) = part("NE555 / Eigen");
        save_part(
            dir.path(),
            &symbol,
            &footprint,
            ModelSource::File {
                path: &model,
                scale: 1.0,
                z_offset: 0.5,
                offset: [0.0; 3],
                rotate: [0.0; 3],
            },
        )
        .unwrap();
        assert!(dir.path().join("symbols/NE555 _ Eigen.tronicsym").is_file());
        assert!(dir
            .path()
            .join("footprints/NE555 _ Eigen.tronicfp")
            .is_file());
        assert!(dir.path().join("3dmodels/NE555 _ Eigen.step").is_file());
        assert!(!dir.path().join(LOCK_FILE).exists());

        let contents = read(dir.path()).unwrap();
        assert_eq!(contents.symbols, vec![symbol]);
        assert_eq!(contents.problems, Vec::new());
        let stored = &contents.footprints[0];
        assert_eq!(
            stored.footprint.model, None,
            "the mesh is not stored in the file"
        );
        assert_eq!(
            stored.model,
            Some(ModelRef {
                file: "NE555 _ Eigen.step".to_owned(),
                scale: 1.0,
                z_offset: 0.5,
                offset: [0.0; 3],
                rotate: [0.0; 3],
            })
        );
    }

    #[test]
    fn a_model_offset_is_read_and_a_missing_one_is_none() {
        let with: ModelRef = serde_json::from_str(
            r#"{"file":"a.step","scale":1.0,"z_offset":0.0,"offset":[1.5,-2.0,0.25]}"#,
        )
        .unwrap();
        assert_eq!(with.offset, [1.5, -2.0, 0.25]);
        assert_eq!(with.rotate, [0.0; 3]);
        let turned: ModelRef = serde_json::from_str(
            r#"{"file":"a.step","scale":1.0,"z_offset":0.0,"rotate":[0.0,0.0,90.0]}"#,
        )
        .unwrap();
        assert_eq!(turned.rotate, [0.0, 0.0, 90.0]);
        assert!(!serde_json::to_string(&with).unwrap().contains("rotate"));
        let without: ModelRef =
            serde_json::from_str(r#"{"file":"a.step","scale":1.0,"z_offset":0.0}"#).unwrap();
        assert_eq!(without.offset, [0.0; 3]);
        assert!(!serde_json::to_string(&without)
            .unwrap()
            .contains("\"offset\""));
    }

    #[test]
    fn saving_again_replaces_the_part_and_its_old_model() {
        let dir = tempfile::tempdir().unwrap();
        create(dir.path(), "x").unwrap();
        let (symbol, footprint) = part("R");
        let stl_file = dir.path().join("r.stl");
        fs::write(&stl_file, stl(&[0.0; 9])).unwrap();
        let with_model = ModelSource::File {
            path: &stl_file,
            scale: 1.0,
            z_offset: 0.0,
            offset: [0.0; 3],
            rotate: [0.0; 3],
        };
        save_part(dir.path(), &symbol, &footprint, with_model).unwrap();
        assert!(dir.path().join("3dmodels/R.stl").is_file());
        save_part(dir.path(), &symbol, &footprint, ModelSource::None).unwrap();
        assert!(!dir.path().join("3dmodels/R.stl").exists());
        let contents = read(dir.path()).unwrap();
        assert_eq!(contents.symbols.len(), 1);
        assert_eq!(contents.footprints.len(), 1);
        assert_eq!(contents.footprints[0].model, None);
    }

    #[test]
    fn a_packed_model_stays_packed_with_its_placement() {
        let dir = tempfile::tempdir().unwrap();
        create(dir.path(), "x").unwrap();
        let (symbol, footprint) = part("R");
        let packed = dir.path().join("SOIC-8.step.gz");
        fs::write(&packed, b"packed").unwrap();
        let stored = save_part(
            dir.path(),
            &symbol,
            &footprint,
            ModelSource::File {
                path: &packed,
                scale: 1.0,
                z_offset: 0.0,
                offset: [0.5, -1.0, 0.0],
                rotate: [0.0, 0.0, 90.0],
            },
        );
        assert!(stored.is_ok(), "{stored:?}");
        assert!(dir.path().join("3dmodels/R.step.gz").is_file());
        let contents = read(dir.path()).unwrap();
        let model = contents.footprints[0].model.clone().unwrap();
        assert_eq!(model.file, "R.step");
        assert_eq!(model.offset, [0.5, -1.0, 0.0]);
        assert_eq!(model.rotate, [0.0, 0.0, 90.0]);
        // Without a model, the packed file goes too.
        save_part(dir.path(), &symbol, &footprint, ModelSource::None).unwrap();
        assert!(!dir.path().join("3dmodels/R.step.gz").exists());
    }

    #[test]
    fn parts_whose_names_make_the_same_file_name_get_their_own_files() {
        let dir = tempfile::tempdir().unwrap();
        create(dir.path(), "x").unwrap();
        for name in ["A/B", "A_B"] {
            let (symbol, footprint) = part(name);
            save_part(dir.path(), &symbol, &footprint, ModelSource::None).unwrap();
        }
        assert!(dir.path().join("symbols/A_B.tronicsym").is_file());
        assert!(dir.path().join("symbols/A_B-2.tronicsym").is_file());
        assert_eq!(read(dir.path()).unwrap().symbols.len(), 2);
    }

    #[test]
    fn removing_a_part_removes_its_files() {
        let dir = tempfile::tempdir().unwrap();
        create(dir.path(), "x").unwrap();
        let (symbol, footprint) = part("C");
        let positions = [0.0f32; 18];
        let mesh = ModelSource::Mesh {
            positions: &positions,
            scale: 2.0,
            z_offset: 0.0,
        };
        save_part(dir.path(), &symbol, &footprint, mesh).unwrap();
        assert_eq!(
            fs::read(dir.path().join("3dmodels/C.stl")).unwrap().len(),
            84 + 2 * 50
        );
        assert!(remove_part(dir.path(), "own:C").unwrap());
        assert!(!remove_part(dir.path(), "own:C").unwrap());
        let contents = read(dir.path()).unwrap();
        assert!(contents.symbols.is_empty() && contents.footprints.is_empty());
        assert!(!dir.path().join("3dmodels/C.stl").exists());
    }

    #[test]
    fn symbol_and_footprint_are_saved_and_removed_on_their_own() {
        let dir = tempfile::tempdir().unwrap();
        create(dir.path(), "x").unwrap();
        let (mut symbol, footprint) = part("LM358");
        let step = dir.path().join("lm358.step");
        fs::write(&step, "ISO-10303-21;").unwrap();
        let stored = save_footprint(
            dir.path(),
            &footprint,
            ModelSource::File {
                path: &step,
                scale: 1.0,
                z_offset: 0.0,
                offset: [0.0; 3],
                rotate: [0.0; 3],
            },
        )
        .unwrap();
        assert_eq!(stored.unwrap().file, "LM358.step");
        // The footprint alone, no symbol yet.
        let contents = read(dir.path()).unwrap();
        assert!(contents.symbols.is_empty());
        assert_eq!(contents.footprints.len(), 1);

        symbol.part.footprint = Some(footprint.id.clone());
        save_symbol(dir.path(), &symbol).unwrap();
        assert!(dir.path().join("symbols/LM358.tronicsym").is_file());

        // Saving the footprint again keeps its model unless told otherwise.
        let mut wider = footprint.clone();
        wider.pads[0].size.x = 2_000_000;
        let kept = save_footprint(dir.path(), &wider, ModelSource::Keep).unwrap();
        assert_eq!(kept.unwrap().file, "LM358.step");
        assert!(dir.path().join("3dmodels/LM358.step").is_file());
        let contents = read(dir.path()).unwrap();
        assert_eq!(contents.footprints[0].footprint.pads[0].size.x, 2_000_000);

        // Removing the symbol leaves the footprint and its model.
        assert!(remove_symbol(dir.path(), &symbol.id).unwrap());
        assert!(!remove_symbol(dir.path(), &symbol.id).unwrap());
        let contents = read(dir.path()).unwrap();
        assert!(contents.symbols.is_empty());
        assert_eq!(contents.footprints.len(), 1);
        assert!(remove_footprint(dir.path(), &footprint.id).unwrap());
        assert!(!dir.path().join("3dmodels/LM358.step").exists());
        assert!(read(dir.path()).unwrap().footprints.is_empty());
    }

    #[test]
    fn a_footprint_and_a_symbol_of_the_same_name_share_the_file_name() {
        let dir = tempfile::tempdir().unwrap();
        create(dir.path(), "x").unwrap();
        let (symbol, footprint) = part("Q");
        save_symbol(dir.path(), &symbol).unwrap();
        save_footprint(dir.path(), &footprint, ModelSource::None).unwrap();
        // Another footprint of another name gets its own file.
        let mut other = footprint.clone();
        other.id = "own:Q2".to_owned();
        other.name = "Q2".to_owned();
        save_footprint(dir.path(), &other, ModelSource::None).unwrap();
        let contents = read(dir.path()).unwrap();
        assert_eq!(contents.footprints.len(), 2);
        assert_eq!(contents.symbols.len(), 1);
    }

    #[test]
    fn a_fresh_lock_keeps_a_second_writer_out_and_an_old_one_does_not() {
        let dir = tempfile::tempdir().unwrap();
        create(dir.path(), "x").unwrap();
        let (symbol, footprint) = part("L");
        fs::write(dir.path().join(LOCK_FILE), "4711").unwrap();
        assert!(matches!(
            save_part(dir.path(), &symbol, &footprint, ModelSource::None),
            Err(FolderError::Locked { .. })
        ));
        let old = std::time::SystemTime::now() - Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(dir.path().join(LOCK_FILE))
            .unwrap()
            .set_modified(old)
            .unwrap();
        save_part(dir.path(), &symbol, &footprint, ModelSource::None).unwrap();
        assert!(!dir.path().join(LOCK_FILE).exists());
    }

    #[test]
    fn broken_or_foreign_files_are_reported_and_the_rest_is_read() {
        let dir = tempfile::tempdir().unwrap();
        create(dir.path(), "x").unwrap();
        let (symbol, footprint) = part("OK");
        save_part(dir.path(), &symbol, &footprint, ModelSource::None).unwrap();
        fs::write(dir.path().join("symbols/kaputt.tronicsym"), "{").unwrap();
        let escaping = r#"{"format":"tronicfootprint","format_version":1,"footprint":FOOTPRINT,"model":{"file":"../../geheim.step","scale":1.0,"z_offset":0.0}}"#;
        let mut inner = footprint.clone();
        inner.id = "own:Bad".to_owned();
        inner.model = None;
        let text = escaping.replace("FOOTPRINT", &serde_json::to_string(&inner).unwrap());
        fs::write(dir.path().join("footprints/Bad.tronicfp"), text).unwrap();
        let contents = read(dir.path()).unwrap();
        assert_eq!(contents.symbols.len(), 1);
        assert_eq!(contents.footprints.len(), 1);
        let files: Vec<&str> = contents.problems.iter().map(|p| p.file.as_str()).collect();
        assert_eq!(
            files,
            vec!["symbols/kaputt.tronicsym", "footprints/Bad.tronicfp"]
        );
    }

    #[test]
    fn a_newer_format_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(MANIFEST_FILE),
            r#"{"format":"troniclibraryfolder","format_version":99,"name":"Zukunft"}"#,
        )
        .unwrap();
        assert!(matches!(
            read(dir.path()),
            Err(FolderError::UnsupportedVersion { found: 99, .. })
        ));
    }
}
