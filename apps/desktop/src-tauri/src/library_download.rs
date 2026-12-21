//! New versions of the TronicCAD library (docs/specs/library-download.md): looked
//! for together with updates of the program, fetched only on request, and put
//! beside the library of the setup, which stays as it is.
//!
//! A version is gathered in a folder of its own. It is used once every file in it
//! has the signed hash, so a broken or stopped download changes nothing.

use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tronic_project::library_folder::MANIFEST_FILE;
use tronic_storage::{checked_base, get_following};
use tronic_update::library::{
    decide_library, LibraryContext, LibraryDecision, LibraryIndex, LibraryManifest, Pack,
    PackedFile, MANIFEST_NAME,
};
use tronic_update::library_files::{
    finish, local_index, make_folders, matches, read_index, take_over, unpack, version_of,
};
use tronic_update::{sha256_hex, SignedManifest, UpdateError, MAX_MANIFEST_BYTES};

use crate::error::CommandError;
use crate::update::{current_version, error_of, now, trusted_keys, unreachable, TRUSTED_REDIRECTS};
use crate::{base_library, locked, AppState};

const SEQUENCE_KEY: &str = "library.sequence";
const CHECKED_KEY: &str = "library.last_check";
const BUILD_URL: Option<&str> = option_env!("TRONICCAD_LIBRARY_URL");
/// Where a version is gathered. What a stopped download left is used by the next.
const WORK_FOLDER: &str = "new";
/// A download nobody went on with is removed after this time.
const WORK_KEPT: Duration = Duration::from_secs(14 * 24 * 3600);
const PROGRESS_STEP: u64 = 2 * 1024 * 1024;

#[derive(Default)]
pub struct LibraryDownloadState {
    offer: Mutex<Option<Offer>>,
    last_error: Mutex<Option<CommandError>>,
    working: AtomicBool,
    cancel: AtomicBool,
}

#[derive(Clone)]
struct Offer {
    manifest: LibraryManifest,
    /// None when this TronicCAD is too old for the library.
    index: Option<LibraryIndex>,
    /// What has to be fetched at most.
    fetch: u64,
}

/// In development only, like the names in `update`.
#[cfg(debug_assertions)]
fn development_url() -> Option<String> {
    std::env::var("TRONICCAD_TEST_LIBRARY_URL")
        .ok()
        .filter(|value| !value.is_empty())
}

#[cfg(not(debug_assertions))]
fn development_url() -> Option<String> {
    None
}

fn library_url() -> Option<String> {
    development_url().or_else(|| BUILD_URL.map(str::to_owned))
}

pub fn configured() -> bool {
    library_url().is_some() && !trusted_keys().is_empty()
}

fn io_failure(error: impl std::fmt::Display) -> CommandError {
    CommandError::new("libraryDownload.io").with("detail", error)
}

/// The refusals of a program update, said of the library.
fn refusal(error: UpdateError) -> CommandError {
    let code = match error {
        UpdateError::BadSignature => "libraryDownload.badSignature",
        UpdateError::Replayed { .. } => "libraryDownload.replayed",
        UpdateError::BadAddress => "libraryDownload.badAddress",
        UpdateError::WrongContent | UpdateError::WrongSize { .. } => "libraryDownload.wrongContent",
        UpdateError::Malformed | UpdateError::UnknownFormat(_) => "libraryDownload.unreadable",
        other => return error_of(other),
    };
    CommandError::new(code)
}

/// The folders of fetched versions in `downloads`, newest first.
fn fetched(downloads: &Path) -> Vec<(u32, PathBuf)> {
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(downloads)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let version = entry.file_name().to_str()?.parse().ok()?;
            let path = entry.path();
            (version_of(&path) == version && path.join(MANIFEST_FILE).is_file())
                .then_some((version, path))
        })
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    found
}

/// The library to use: a fetched one only when it is newer than that of the setup.
pub fn newest(setup: Option<PathBuf>, downloads: Option<&Path>) -> Option<PathBuf> {
    let best = downloads.and_then(|folder| fetched(folder).into_iter().next());
    match (setup, best) {
        (Some(setup), Some((version, _))) if version <= version_of(&setup) => Some(setup),
        (_, Some((_, path))) => Some(path),
        (setup, None) => setup,
    }
}

/// Removes fetched versions other than the one in use, and an old unfinished one.
pub fn clean(downloads: &Path, used: Option<&Path>) {
    for entry in std::fs::read_dir(downloads).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let outdated = if name == WORK_FOLDER {
            entry
                .metadata()
                .and_then(|meta| meta.modified())
                .is_ok_and(|time| {
                    SystemTime::now()
                        .duration_since(time)
                        .is_ok_and(|age| age > WORK_KEPT)
                })
        } else {
            name.parse::<u32>().is_ok() && used != Some(path.as_path())
        };
        if outdated {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// A public file of at most `limit` bytes.
fn fetch(url: &str, limit: u64) -> Result<Vec<u8>, CommandError> {
    let mut bytes = Vec::new();
    open(url)?
        .take(limit)
        .read_to_end(&mut bytes)
        .map_err(|error| CommandError::new("libraryDownload.unreachable").with("detail", error))?;
    Ok(bytes)
}

fn open(url: &str) -> Result<impl Read, CommandError> {
    let failed =
        |detail: String| CommandError::new("libraryDownload.unreachable").with("detail", detail);
    let response = get_following(url, TRUSTED_REDIRECTS)
        .map_err(|error| failed(unreachable(error).params["detail"].clone()))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(failed(status.to_string()));
    }
    Ok(response.into_body().into_reader())
}

/// Asks the server for the newest library and keeps what it offers.
fn check_now(state: &AppState) -> Result<(), CommandError> {
    let base = library_url().ok_or_else(|| CommandError::new("libraryDownload.notConfigured"))?;
    let keys = trusted_keys();
    if keys.is_empty() {
        return Err(CommandError::new("libraryDownload.notConfigured"));
    }
    let (base, _) = checked_base(&base).map_err(CommandError::from)?;
    let bytes = fetch(&format!("{base}/{MANIFEST_NAME}"), MAX_MANIFEST_BYTES)?;
    let signed: SignedManifest = serde_json::from_slice(&bytes)
        .map_err(|_| CommandError::new("libraryDownload.unreadable"))?;
    let root = base_library::folder(state);
    let seen_sequence = locked(&state.data)?
        .setting(SEQUENCE_KEY)?
        .and_then(|text| text.parse().ok())
        .unwrap_or(0);
    let decision = decide_library(
        &signed,
        &LibraryContext {
            trusted_keys: &keys,
            current: root.as_deref().map_or(0, version_of),
            app: current_version()?,
            seen_sequence,
        },
    )
    .map_err(refusal)?;
    let (sequence, offer) = match decision {
        LibraryDecision::UpToDate { sequence } => (sequence, None),
        LibraryDecision::NeedsApp(manifest) => (
            manifest.sequence,
            Some(Offer {
                manifest: *manifest,
                index: None,
                fetch: 0,
            }),
        ),
        LibraryDecision::Available(manifest) => {
            let index = fetch_index(&manifest)?;
            let local = root.as_deref().and_then(local_index);
            let offer = Offer {
                fetch: index.download_size(local.as_ref()),
                index: Some(index),
                manifest: *manifest,
            };
            (offer.manifest.sequence, Some(offer))
        }
    };
    let data = locked(&state.data)?;
    // Only a manifest that passed everything moves this on.
    data.set_setting(SEQUENCE_KEY, &sequence.to_string())?;
    data.set_setting(CHECKED_KEY, &now().to_string())?;
    drop(data);
    *locked(&state.library_download.offer)? = offer;
    Ok(())
}

fn fetch_index(manifest: &LibraryManifest) -> Result<LibraryIndex, CommandError> {
    // One byte more than signed is enough to know that it is wrong.
    let packed = fetch(&manifest.index.url, manifest.index.size + 1)?;
    if packed.len() as u64 != manifest.index.size || sha256_hex(&packed) != manifest.index.sha256 {
        return Err(CommandError::new("libraryDownload.wrongContent"));
    }
    let index = read_index(&packed).map_err(refusal)?;
    if index.version != manifest.version {
        return Err(CommandError::new("libraryDownload.unreadable"));
    }
    Ok(index)
}

/// Looks for a new library and notes how that went. Nothing is offered after a
/// failed look: the offer may no longer be the current statement.
pub fn check(state: &AppState) -> Result<(), CommandError> {
    let result = check_now(state);
    if result.is_err() {
        *locked(&state.library_download.offer)? = None;
    }
    *locked(&state.library_download.last_error)? = result.as_ref().err().cloned();
    result
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryOffer {
    version: u32,
    name: String,
    notes: BTreeMap<String, String>,
    /// Bytes to fetch, at most: files already here are found while fetching.
    fetch: u64,
    /// Bytes the library takes on the disk.
    size: u64,
    /// The TronicCAD this library needs, when this one is too old.
    needs_app: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryDownloadView {
    configured: bool,
    /// The version in use; 0 when it has none.
    version: u32,
    available: Option<LibraryOffer>,
    last_check: Option<i64>,
    last_error: Option<CommandError>,
    working: bool,
}

#[tauri::command(async)]
pub fn library_download_status(
    state: State<'_, AppState>,
) -> Result<LibraryDownloadView, CommandError> {
    let last_check = locked(&state.data)?
        .setting(CHECKED_KEY)?
        .and_then(|text| text.parse().ok());
    let available = locked(&state.library_download.offer)?
        .as_ref()
        .map(|offer| LibraryOffer {
            version: offer.manifest.version,
            name: offer.manifest.name.clone(),
            notes: offer.manifest.notes.clone(),
            fetch: offer.fetch,
            size: offer.index.as_ref().map_or(0, LibraryIndex::bytes),
            needs_app: offer
                .index
                .is_none()
                .then(|| offer.manifest.min_app.clone()),
        });
    let last_error = locked(&state.library_download.last_error)?.clone();
    Ok(LibraryDownloadView {
        configured: configured(),
        version: base_library::folder(&state)
            .as_deref()
            .map_or(0, version_of),
        available,
        last_check,
        last_error,
        working: state.library_download.working.load(Ordering::SeqCst),
    })
}

#[tauri::command(async)]
pub fn library_download_check(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), CommandError> {
    let result = check(&state);
    let _ = app.emit("update-changed", ());
    result
}

#[derive(Clone, Serialize)]
pub struct Progress {
    done: u64,
    total: u64,
}

/// The network side of a pack: counts what came, and remembers a failure, which
/// would otherwise look like one of the disk.
struct Counted<'a, R> {
    inner: R,
    failed: &'a Cell<Option<io::Error>>,
    came: &'a Cell<u64>,
    stop: &'a dyn Fn() -> bool,
}

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        // Heard within a large file too, not only after it.
        if (self.stop)() {
            return Err(io::Error::other("stopped"));
        }
        loop {
            match self.inner.read(buffer) {
                Ok(count) => {
                    self.came.set(self.came.get() + count as u64);
                    return Ok(count);
                }
                // Asked again here: further out this means that someone stopped it.
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => {
                    let kind = error.kind();
                    self.failed.set(Some(error));
                    return Err(kind.into());
                }
            }
        }
    }
}

fn stopped() -> CommandError {
    CommandError::new("libraryDownload.stopped")
}

type Open<'a> = dyn Fn(&str) -> Result<Box<dyn Read>, CommandError> + 'a;

/// What `gather` needs from outside, so that tests need no network.
struct Sources<'a> {
    open: &'a Open<'a>,
    stop: &'a dyn Fn() -> bool,
    progress: &'a dyn Fn(Progress),
}

fn fetch_pack(
    pack: &Pack,
    missing: &HashSet<&str>,
    to: &Path,
    before: u64,
    total: u64,
    sources: &Sources<'_>,
) -> Result<(), CommandError> {
    let failed = Cell::new(None);
    let came = Cell::new(0);
    let reported = Cell::new(0);
    let reader = Counted {
        inner: (sources.open)(&pack.url)?,
        failed: &failed,
        came: &came,
        stop: sources.stop,
    };
    let wanted = |file: &PackedFile| missing.contains(file.path.as_str());
    let result = unpack(reader, pack, &wanted, to, &mut |_| {
        if came.get() - reported.get() >= PROGRESS_STEP {
            reported.set(came.get());
            (sources.progress)(Progress {
                done: before + came.get(),
                total,
            });
        }
        true
    });
    let Err(error) = result else {
        return Ok(());
    };
    if (sources.stop)() {
        return Err(stopped());
    }
    if let Some(cause) = failed.take() {
        return Err(CommandError::new("libraryDownload.unreachable").with("detail", cause));
    }
    Err(match error.kind() {
        io::ErrorKind::InvalidData | io::ErrorKind::InvalidInput | io::ErrorKind::UnexpectedEof => {
            CommandError::new("libraryDownload.wrongContent")
        }
        _ => io_failure(error),
    })
}

/// Puts every file of `index` into `to`: from what an earlier try left there, from
/// the library in use, and the rest from the server. `own` says that this program
/// made the library in use.
fn gather(
    index: &LibraryIndex,
    used: Option<&Path>,
    own: bool,
    to: &Path,
    sources: &Sources<'_>,
) -> Result<(), CommandError> {
    make_folders(index, to).map_err(io_failure)?;
    let files: Vec<&PackedFile> = index.files().collect();
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let mut missing: HashSet<&str> = HashSet::new();
    // In parts, so that a request to stop is heard soon.
    for part in files.chunks(2048) {
        if (sources.stop)() {
            return Err(stopped());
        }
        let found: Vec<io::Result<Vec<&str>>> = std::thread::scope(|scope| {
            let workers: Vec<_> = part
                .chunks(part.len().div_ceil(threads).max(1))
                .map(|share| {
                    scope.spawn(move || {
                        let mut lacking = Vec::new();
                        for file in share {
                            let here = matches(to, file)
                                || match used {
                                    Some(used) => take_over(used, to, file, own)?,
                                    None => false,
                                };
                            if !here {
                                lacking.push(file.path.as_str());
                            }
                        }
                        Ok(lacking)
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|worker| {
                    worker
                        .join()
                        .unwrap_or_else(|_| Err(io::Error::other("a worker ended early")))
                })
                .collect()
        });
        for lacking in found {
            missing.extend(lacking.map_err(io_failure)?);
        }
    }
    let packs = index.packs_for(&|file| missing.contains(file.path.as_str()));
    let total: u64 = packs.iter().map(|pack| pack.size).sum();
    let mut before = 0;
    for pack in packs {
        if (sources.stop)() {
            return Err(stopped());
        }
        (sources.progress)(Progress {
            done: before,
            total,
        });
        fetch_pack(pack, &missing, to, before, total, sources)?;
        before += pack.size;
    }
    (sources.progress)(Progress { done: total, total });
    finish(index, to).map_err(io_failure)
}

/// Gives the finished folder its name. A virus scanner may still hold a new file
/// for a moment, so this is tried for a while.
fn settle(work: &Path, target: &Path) -> io::Result<()> {
    if target.exists() {
        std::fs::remove_dir_all(target)?;
    }
    let mut tries = 0;
    loop {
        match std::fs::rename(work, target) {
            Err(_) if tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(500));
            }
            result => return result,
        }
    }
}

fn install(app: &AppHandle, state: &AppState) -> Result<(), CommandError> {
    let offer = locked(&state.library_download.offer)?
        .clone()
        .ok_or_else(|| CommandError::new("libraryDownload.nothingAvailable"))?;
    let index = offer.index.ok_or_else(|| {
        CommandError::new("libraryDownload.needsApp").with("version", &offer.manifest.min_app)
    })?;
    let downloads = base_library::downloads(state)
        .ok_or_else(|| CommandError::new("libraryDownload.noDataDirectory"))?;
    let used = base_library::folder(state);
    let own = used
        .as_deref()
        .is_some_and(|folder| folder.starts_with(&downloads));
    let work = downloads.join(WORK_FOLDER);
    gather(
        &index,
        used.as_deref(),
        own,
        &work,
        &Sources {
            open: &|url| Ok(Box::new(open(url)?)),
            stop: &|| state.library_download.cancel.load(Ordering::SeqCst),
            progress: &|progress| {
                let _ = app.emit("library-download-progress", progress);
            },
        },
    )?;
    let target = downloads.join(index.version.to_string());
    settle(&work, &target).map_err(io_failure)?;
    if !base_library::change_to(state, &target) {
        let _ = std::fs::remove_dir_all(&target);
        return Err(CommandError::new("libraryDownload.wrongContent"));
    }
    *locked(&state.library_download.offer)? = None;
    let _ = app.emit("sources-changed", ());
    Ok(())
}

/// Fetches the library offered and uses it at once. Parts already placed in
/// projects are not touched: a project holds its own copy of them.
#[tauri::command(async)]
pub fn library_download_install(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), CommandError> {
    let update = &state.library_download;
    if update.working.swap(true, Ordering::SeqCst) {
        return Err(CommandError::new("libraryDownload.working"));
    }
    update.cancel.store(false, Ordering::SeqCst);
    let result = install(&app, &state);
    update.working.store(false, Ordering::SeqCst);
    let _ = app.emit("update-changed", ());
    result
}

#[tauri::command(async)]
pub fn library_download_cancel(state: State<'_, AppState>) {
    state.library_download.cancel.store(true, Ordering::SeqCst);
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::fs;
    use tronic_update::library_files::{differences, make_packs, mark};

    const URL: &str = "https://example.test/v";

    fn library(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(MANIFEST_FILE), "{}").unwrap();
        fs::create_dir(dir.path().join("symbols")).unwrap();
        for (name, text) in files {
            fs::write(dir.path().join("symbols").join(name), text).unwrap();
        }
        dir
    }

    /// Opens packs in `folder` and counts them.
    fn gather_from(
        index: &LibraryIndex,
        used: Option<&Path>,
        to: &Path,
        folder: &Path,
        stop: &dyn Fn() -> bool,
    ) -> (Result<(), CommandError>, u32) {
        let opened = Cell::new(0);
        let result = gather(
            index,
            used,
            false,
            to,
            &Sources {
                open: &|url| {
                    opened.set(opened.get() + 1);
                    let name = url.rsplit('/').next().unwrap();
                    let bytes = fs::read(folder.join(name))
                        .map_err(|_| CommandError::new("libraryDownload.unreachable"))?;
                    Ok(Box::new(io::Cursor::new(bytes)))
                },
                stop,
                progress: &|_| {},
            },
        );
        (result, opened.get())
    }

    #[test]
    fn only_packs_with_something_new_are_fetched() {
        let source = library(&[("a", "eins"), ("b", "zwei")]);
        let packs = tempfile::tempdir().unwrap();
        let first = make_packs(source.path(), None, 1, URL, packs.path()).unwrap();
        let installed = tempfile::tempdir().unwrap();
        let never = || false;
        let (result, opened) = gather_from(&first, None, installed.path(), packs.path(), &never);
        assert!(result.is_ok());
        assert_eq!(opened, 1);

        // The second version changes one file; the rest is taken from here.
        fs::write(source.path().join("symbols/c"), "drei").unwrap();
        let second = make_packs(source.path(), Some(&first), 2, URL, packs.path()).unwrap();
        let next = tempfile::tempdir().unwrap();
        let used = Some(installed.path());
        let (result, opened) = gather_from(&second, used, next.path(), packs.path(), &never);
        assert!(result.is_ok());
        assert_eq!(opened, 1);
        assert!(differences(&second, next.path()).unwrap().is_empty());
        assert_eq!(version_of(next.path()), 2);

        // A setup library that was never marked saves the download as well.
        let again = tempfile::tempdir().unwrap();
        let used = Some(source.path());
        let (result, opened) = gather_from(&second, used, again.path(), packs.path(), &never);
        assert!(result.is_ok());
        assert_eq!(opened, 0);
    }

    #[test]
    fn a_stopped_or_failed_download_is_not_a_library_and_can_go_on() {
        let source = library(&[("a", "eins"), ("b", "zwei")]);
        let packs = tempfile::tempdir().unwrap();
        let index = make_packs(source.path(), None, 1, URL, packs.path()).unwrap();
        let pack = packs.path().join("library-1-001.pack");
        let good = fs::read(&pack).unwrap();
        let downloads = tempfile::tempdir().unwrap();
        let work = downloads.path().join(WORK_FOLDER);
        let code = |result: Result<(), CommandError>| result.unwrap_err().code;

        let calls = Cell::new(0);
        let after_one = || {
            calls.set(calls.get() + 1);
            calls.get() > 2
        };
        let (result, _) = gather_from(&index, None, &work, packs.path(), &after_one);
        assert_eq!(code(result), "libraryDownload.stopped");
        assert_eq!(version_of(&work), 0);

        fs::write(&pack, &good[..good.len() / 2]).unwrap();
        let (result, _) = gather_from(&index, None, &work, packs.path(), &|| false);
        assert_eq!(code(result), "libraryDownload.wrongContent");
        fs::remove_file(&pack).unwrap();
        let (result, _) = gather_from(&index, None, &work, packs.path(), &|| false);
        assert_eq!(code(result), "libraryDownload.unreachable");
        assert_eq!(newest(None, Some(downloads.path())), None);

        fs::write(&pack, &good).unwrap();
        let (result, _) = gather_from(&index, None, &work, packs.path(), &|| false);
        assert!(result.is_ok());
        let target = downloads.path().join("1");
        settle(&work, &target).unwrap();
        assert_eq!(newest(None, Some(downloads.path())), Some(target));
    }

    #[test]
    fn a_connection_that_breaks_off_is_not_taken_for_a_disk_error() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::new(io::ErrorKind::ConnectionReset, "weg"))
            }
        }
        let source = library(&[("a", "eins")]);
        let (packs, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let index = make_packs(source.path(), None, 1, URL, packs.path()).unwrap();
        let sources = Sources {
            open: &|_| Ok(Box::new(Broken)),
            stop: &|| false,
            progress: &|_| {},
        };
        let error = gather(&index, None, false, to.path(), &sources).unwrap_err();
        assert_eq!(error.code, "libraryDownload.unreachable");
        assert_eq!(error.params["detail"], "weg");
    }

    #[test]
    fn the_newer_of_setup_and_download_is_used_and_the_rest_removed() {
        let source = library(&[("a", "eins")]);
        let out = tempfile::tempdir().unwrap();
        let downloads = tempfile::tempdir().unwrap();
        let mut index = make_packs(source.path(), None, 1, URL, out.path()).unwrap();
        let folder = |name: &str| downloads.path().join(name);
        for (name, version) in [("2", 2), ("3", 3), ("7", 4)] {
            index.version = version;
            fs::create_dir(folder(name)).unwrap();
            fs::write(folder(name).join(MANIFEST_FILE), "{}").unwrap();
            mark(&index, &folder(name)).unwrap();
        }
        fs::create_dir(folder(WORK_FOLDER)).unwrap();
        let setup = source.path().to_path_buf();
        let choose = || newest(Some(setup.clone()), Some(downloads.path()));
        assert_eq!(choose(), Some(folder("3")), "one without version loses");
        index.version = 3;
        mark(&index, &setup).unwrap();
        assert_eq!(choose(), Some(setup.clone()), "a setup as new is taken");
        assert_eq!(newest(None, None), None);

        clean(downloads.path(), Some(&folder("3")));
        assert!(folder("3").exists() && folder(WORK_FOLDER).exists());
        assert!(!folder("2").exists() && !folder("7").exists());
    }

    #[test]
    fn every_refusal_has_a_message_about_the_library() {
        let codes: HashMap<&str, UpdateError> = HashMap::from([
            ("libraryDownload.badSignature", UpdateError::BadSignature),
            ("libraryDownload.unreadable", UpdateError::Malformed),
            (
                "libraryDownload.replayed",
                UpdateError::Replayed { seen: 2, found: 1 },
            ),
            ("libraryDownload.badAddress", UpdateError::BadAddress),
            ("libraryDownload.wrongContent", UpdateError::WrongContent),
        ]);
        for (code, error) in codes {
            assert_eq!(refusal(error).code, code);
        }
    }
}
