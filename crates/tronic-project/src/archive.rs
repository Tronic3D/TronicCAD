//! Project archives: one ZIP file with the project and every local file it
//! links to, and a list of contents with checksums. Specification:
//! `docs/specs/project-archive.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use tronic_pcb::Board;
use tronic_schematic::Schematic;

use crate::format::{self, sha256_hex, Document, EXTENSION};
use crate::location::file_stem;
use crate::store::{io_error, replace_atomic};
use crate::zip::{ZipError, ZipReader, ZipWriter};
use crate::ProjectError;
use tronic_core::Project;

pub const ARCHIVE_FORMAT: &str = "tronicarchive";
pub const ARCHIVE_VERSION: u32 = 1;
pub const MANIFEST: &str = "tronic-archive.json";
/// Largest file taken into an archive or read from one.
pub const MAX_ENTRY_BYTES: u64 = 1 << 30;
/// Largest archive, so that no ZIP64 is needed.
pub const MAX_ARCHIVE_BYTES: u64 = 2 << 30;
const MAX_MANIFEST_BYTES: u64 = 16 << 20;
const DATASHEETS: &str = "files/datasheets";
const MODELS: &str = "files/models";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Project,
    Datasheet,
    Model,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub kind: FileKind,
    /// The link in the project this file was found by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// A linked local file that was not there when archiving.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingFile {
    pub kind: FileKind,
    pub link: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestProject {
    pub id: String,
    pub name: String,
    pub file: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    #[serde(with = "time::serde::rfc3339")]
    pub created: OffsetDateTime,
    pub application: String,
    pub project: ManifestProject,
    pub entries: Vec<ManifestEntry>,
    #[serde(default)]
    pub missing: Vec<MissingFile>,
}

/// What archiving did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveSummary {
    /// Files besides the project file.
    pub files: usize,
    pub bytes: u64,
    pub missing: Vec<MissingFile>,
}

/// What restoring did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restored {
    /// The restored project file.
    pub path: PathBuf,
    /// Files besides the project file.
    pub files: usize,
    pub missing: Vec<MissingFile>,
}

fn invalid(path: &Path, detail: impl Into<String>) -> ProjectError {
    ProjectError::InvalidArchive {
        path: path.to_owned(),
        detail: detail.into(),
    }
}

fn zip_error(path: &Path, error: ZipError) -> ProjectError {
    match error {
        ZipError::TooLarge(_) | ZipError::NeedsZip64 => ProjectError::TooLarge {
            path: path.to_owned(),
            limit: MAX_ARCHIVE_BYTES,
        },
        other => invalid(path, other.to_string()),
    }
}

/// A web address rather than a file.
fn is_web(link: &str) -> bool {
    let lower = link.trim().to_ascii_lowercase();
    lower.contains("://") || lower.starts_with("www.") || lower.starts_with("mailto:")
}

/// Every link to a file in the project: datasheets of parts and symbols,
/// and 3D models of symbols.
fn links(schematic: &Schematic) -> BTreeSet<(FileKind, String)> {
    let mut out = BTreeSet::new();
    let mut add = |kind: FileKind, link: &Option<String>| {
        if let Some(link) = link.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
            if !is_web(link) {
                out.insert((kind, link.to_owned()));
            }
        }
    };
    for symbol in schematic.symbols.values() {
        add(FileKind::Datasheet, &symbol.part.datasheet);
        add(FileKind::Model, &symbol.part.model_3d);
    }
    for sheet in &schematic.sheets {
        for component in &sheet.components {
            add(FileKind::Datasheet, &component.datasheet);
        }
    }
    out
}

/// Changes every link that `map` knows.
fn relink(schematic: &mut Schematic, map: &BTreeMap<String, String>) {
    let swap = |link: &mut Option<String>| {
        if let Some(new) = link.as_deref().map(str::trim).and_then(|l| map.get(l)) {
            *link = Some(new.clone());
        }
    };
    for symbol in schematic.symbols.values_mut() {
        let needs = [&symbol.part.datasheet, &symbol.part.model_3d]
            .iter()
            .any(|l| {
                l.as_deref()
                    .map(str::trim)
                    .is_some_and(|l| map.contains_key(l))
            });
        if needs {
            let symbol = Arc::make_mut(symbol);
            swap(&mut symbol.part.datasheet);
            swap(&mut symbol.part.model_3d);
        }
    }
    for sheet in &mut schematic.sheets {
        let needs = sheet.components.iter().any(|c| {
            c.datasheet
                .as_deref()
                .map(str::trim)
                .is_some_and(|l| map.contains_key(l))
        });
        if needs {
            for component in &mut Arc::make_mut(sheet).components {
                swap(&mut component.datasheet);
            }
        }
    }
}

/// A file name that is safe on every system, from the last part of a link.
fn safe_name(link: &Path) -> String {
    let name = link
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_. ".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(100)
        .collect();
    let cleaned = cleaned.trim_matches(['.', ' ']).to_owned();
    if cleaned.is_empty() {
        "file".to_owned()
    } else {
        cleaned
    }
}

fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>, ProjectError> {
    let file = std::fs::File::open(path).map_err(|e| io_error(path, e))?;
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| io_error(path, e))?;
    if bytes.len() as u64 > limit {
        return Err(ProjectError::TooLarge {
            path: path.to_owned(),
            limit,
        });
    }
    Ok(bytes)
}

/// Writes an archive of the project as it is now to `target`. `project_path`
/// is where the project is stored; links relative to it are found from there.
pub fn write_archive(
    project: &Project,
    schematic: &Schematic,
    board: &Board,
    project_path: &Path,
    target: &Path,
    application: &str,
    now: OffsetDateTime,
) -> Result<ArchiveSummary, ProjectError> {
    let stem = file_stem(&project.name)?;
    let project_file = format!("{stem}.{EXTENSION}");
    let project_bytes = format::encode(project, schematic, board, project_path)?;
    let folder = project_path.parent().unwrap_or(Path::new("."));
    let mut entries = vec![ManifestEntry {
        path: project_file.clone(),
        size: project_bytes.len() as u64,
        sha256: sha256_hex(&project_bytes),
        kind: FileKind::Project,
        link: None,
    }];
    let mut contents: Vec<Vec<u8>> = vec![project_bytes];
    let mut missing = Vec::new();
    let mut total = contents[0].len() as u64;
    for (kind, link) in links(schematic) {
        let path = PathBuf::from(&link);
        let path = if path.is_absolute() {
            path
        } else {
            folder.join(path)
        };
        if !path.is_file() {
            missing.push(MissingFile { kind, link });
            continue;
        }
        let bytes = read_limited(&path, MAX_ENTRY_BYTES)?;
        total += bytes.len() as u64;
        if total > MAX_ARCHIVE_BYTES {
            return Err(ProjectError::TooLarge {
                path: target.to_owned(),
                limit: MAX_ARCHIVE_BYTES,
            });
        }
        let directory = if kind == FileKind::Model {
            MODELS
        } else {
            DATASHEETS
        };
        entries.push(ManifestEntry {
            path: format!("{directory}/{}-{}", entries.len(), safe_name(&path)),
            size: bytes.len() as u64,
            sha256: sha256_hex(&bytes),
            kind,
            link: Some(link),
        });
        contents.push(bytes);
    }
    let manifest = Manifest {
        format: ARCHIVE_FORMAT.to_owned(),
        format_version: ARCHIVE_VERSION,
        created: now,
        application: application.to_owned(),
        project: ManifestProject {
            id: project.id.to_string(),
            name: project.name.clone(),
            file: project_file,
        },
        entries,
        missing: missing.clone(),
    };
    let manifest_bytes =
        serde_json::to_vec_pretty(&manifest).map_err(|e| io_error(target, e.into()))?;
    let mut zip = ZipWriter::new((
        u16::try_from(now.year()).unwrap_or(1980),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
    ));
    let to_zip = |e| zip_error(target, e);
    zip.add(MANIFEST, &manifest_bytes).map_err(to_zip)?;
    for (entry, bytes) in manifest.entries.iter().zip(&contents) {
        zip.add(&entry.path, bytes).map_err(to_zip)?;
    }
    let archive = zip.finish().map_err(to_zip)?;
    replace_atomic(target, &archive)?;
    Ok(ArchiveSummary {
        files: manifest.entries.len() - 1,
        bytes: archive.len() as u64,
        missing,
    })
}

/// A plain relative path inside an archive: the project file at the top, or
/// a file in one of the two folders for linked files.
fn safe_entry(path: &str, kind: FileKind) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let name = parts.last().copied().unwrap_or("");
    let plain = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && !part
                .chars()
                .any(|c| c.is_control() || "<>:\"\\|?*".contains(c))
            && file_stem(part).is_ok_and(|stem| stem == part)
    };
    let place = match kind {
        FileKind::Project => parts.len() == 1 && name.ends_with(&format!(".{EXTENSION}")),
        FileKind::Datasheet => {
            parts.len() == 3 && format!("{}/{}", parts[0], parts[1]) == DATASHEETS
        }
        FileKind::Model => parts.len() == 3 && format!("{}/{}", parts[0], parts[1]) == MODELS,
    };
    place && plain(name)
}

/// Restores an archive into a new folder named after the project in
/// `location`. Nothing is overwritten, and nothing is left after a failure.
pub fn restore_archive(archive: &Path, location: &Path) -> Result<Restored, ProjectError> {
    let bytes = read_limited(archive, MAX_ARCHIVE_BYTES)?;
    let zip = ZipReader::new(&bytes).map_err(|e| zip_error(archive, e))?;
    let entry = |name: &str| zip.entries.iter().find(|e| e.name == name);
    let manifest_entry = entry(MANIFEST).ok_or_else(|| invalid(archive, "no list of contents"))?;
    let manifest_bytes = zip
        .read(manifest_entry, MAX_MANIFEST_BYTES)
        .map_err(|e| zip_error(archive, e))?;
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| invalid(archive, format!("list of contents: {e}")))?;
    if manifest.format != ARCHIVE_FORMAT {
        return Err(invalid(archive, "not a TronicCAD archive"));
    }
    if manifest.format_version > ARCHIVE_VERSION {
        return Err(ProjectError::UnsupportedVersion {
            path: archive.to_owned(),
            found: manifest.format_version,
            supported: ARCHIVE_VERSION,
        });
    }
    // Exactly the listed entries, each once, and nothing else.
    let listed: BTreeSet<&str> = manifest.entries.iter().map(|e| e.path.as_str()).collect();
    if listed.len() != manifest.entries.len() {
        return Err(invalid(archive, "an entry is listed twice"));
    }
    let present: BTreeSet<&str> = zip.entries.iter().map(|e| e.name.as_str()).collect();
    if present.len() != zip.entries.len() {
        return Err(invalid(archive, "an entry is stored twice"));
    }
    if let Some(extra) = present
        .iter()
        .find(|name| **name != MANIFEST && !listed.contains(*name))
    {
        return Err(invalid(archive, format!("unlisted entry {extra}")));
    }
    let projects: Vec<&ManifestEntry> = manifest
        .entries
        .iter()
        .filter(|e| e.kind == FileKind::Project)
        .collect();
    let [project_entry] = projects.as_slice() else {
        return Err(invalid(archive, "not exactly one project file"));
    };
    let mut contents = Vec::with_capacity(manifest.entries.len());
    for listed in &manifest.entries {
        if !safe_entry(&listed.path, listed.kind) {
            return Err(invalid(archive, format!("unsafe path {}", listed.path)));
        }
        let stored = entry(&listed.path)
            .ok_or_else(|| invalid(archive, format!("missing entry {}", listed.path)))?;
        if stored.size != listed.size {
            return Err(invalid(archive, format!("size of {}", listed.path)));
        }
        let data = zip
            .read(stored, listed.size.min(MAX_ENTRY_BYTES))
            .map_err(|e| zip_error(archive, e))?;
        if sha256_hex(&data) != listed.sha256 {
            return Err(invalid(archive, format!("checksum of {}", listed.path)));
        }
        contents.push(data);
    }
    let project_index = manifest
        .entries
        .iter()
        .position(|e| e.kind == FileKind::Project)
        .unwrap_or(0);
    let Document {
        project,
        mut schematic,
        board,
    } = format::decode(
        &contents[project_index],
        &PathBuf::from(&project_entry.path),
    )?;
    let stem = file_stem(&project.name)?;
    let folder = location.join(&stem);
    if folder.exists() {
        return Err(ProjectError::AlreadyExists { path: folder });
    }
    // Everything is written into a temporary folder first and renamed at the end.
    let temporary = tempfile::Builder::new()
        .prefix(".tronic-restore-")
        .tempdir_in(location)
        .map_err(|e| io_error(location, e))?;
    let mut relinked = BTreeMap::new();
    for (listed, data) in manifest.entries.iter().zip(&contents) {
        if listed.kind == FileKind::Project {
            continue;
        }
        let relative: PathBuf = listed.path.split('/').collect();
        let path = temporary.path().join(&relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| io_error(parent, e))?;
        }
        std::fs::write(&path, data).map_err(|e| io_error(&path, e))?;
        if let Some(link) = &listed.link {
            relinked.insert(
                link.trim().to_owned(),
                folder.join(&relative).display().to_string(),
            );
        }
    }
    relink(&mut schematic, &relinked);
    let project_path = folder.join(format!("{stem}.{EXTENSION}"));
    let encoded = format::encode(&project, &schematic, &board, &project_path)?;
    let temporary_project = temporary.path().join(format!("{stem}.{EXTENSION}"));
    std::fs::write(&temporary_project, encoded).map_err(|e| io_error(&temporary_project, e))?;
    let kept = temporary.keep();
    if let Err(error) = std::fs::rename(&kept, &folder) {
        let _ = std::fs::remove_dir_all(&kept);
        return Err(io_error(&folder, error));
    }
    Ok(Restored {
        path: project_path,
        files: manifest.entries.len() - 1,
        missing: manifest.missing,
    })
}
