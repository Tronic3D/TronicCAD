//! Looking for, fetching and installing updates. See `docs/specs/updates.md`.
//!
//! All decisions about a manifest are in `tronic_update`. This part does the fetching
//! and the exchange of the program file. The old program stays running until the new
//! one reports that its window came up, and takes itself back if that does not happen.

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use tronic_project::store;
use tronic_storage::{checked_base, get_following, StorageError};
use tronic_update::{
    check_artifact, decide, this_platform, Channel, Context, Decision, Notice, Offer,
    SignedManifest, UpdateError, UpdateKind, Version, MAX_MANIFEST_BYTES,
};

use crate::error::CommandError;
use crate::{locked, AppState};

const CHANNEL_KEY: &str = "update.channel";
const AUTO_KEY: &str = "update.auto";
const FAILED_KEY: &str = "update.failed";
const CHECKED_KEY: &str = "update.last_check";
const BUILD_URL: Option<&str> = option_env!("TRONICCAD_UPDATE_URL");
/// Comma separated: the current key and the next one.
const BUILD_KEYS: Option<&str> = option_env!("TRONICCAD_UPDATE_PUBLIC_KEYS");
/// GitHub answers release downloads with a redirect to its file servers.
/// Only these hosts (and the update address itself) are followed, over https;
/// the signed manifest and the hash of the file are checked anyway.
pub const TRUSTED_REDIRECTS: &[&str] = &["github.com", "githubusercontent.com"];
const CONFIRM_TIMEOUT: Duration = Duration::from_secs(60);
const FIRST_CHECK_AFTER: Duration = Duration::from_secs(30);
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 3600);
/// How long the old program may take to end after the new one confirmed its start.
const PREVIOUS_EXIT_WAIT: Duration = Duration::from_secs(120);
const PROGRESS_STEP: u64 = 4 * 1024 * 1024;
const COPY_BUFFER: usize = 64 * 1024;

#[derive(Default)]
pub struct UpdateState {
    available: Mutex<Option<Offer>>,
    /// A newer version without a file for this platform, to be fetched by hand.
    notice: Mutex<Option<Notice>>,
    staged: Mutex<Option<PathBuf>>,
    last_error: Mutex<Option<CommandError>>,
}

/// In development only: tests name their own version, address and key. None of this
/// is compiled into a release.
#[cfg(debug_assertions)]
fn development(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

#[cfg(not(debug_assertions))]
fn development(_name: &str) -> Option<String> {
    None
}

pub fn current_version() -> Result<Version, CommandError> {
    let text =
        development(test_names::VERSION).unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
    Version::parse(&text).map_err(error_of)
}

#[cfg(debug_assertions)]
mod test_names {
    pub const VERSION: &str = "TRONICCAD_TEST_APP_VERSION";
    pub const URL: &str = "TRONICCAD_TEST_UPDATE_URL";
    pub const KEYS: &str = "TRONICCAD_TEST_UPDATE_KEYS";
}

#[cfg(not(debug_assertions))]
mod test_names {
    pub const VERSION: &str = "";
    pub const URL: &str = "";
    pub const KEYS: &str = "";
}

fn update_url() -> Option<String> {
    development(test_names::URL).or_else(|| BUILD_URL.map(str::to_owned))
}

pub fn trusted_keys() -> Vec<String> {
    development(test_names::KEYS)
        .or_else(|| BUILD_KEYS.map(str::to_owned))
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn error_of(error: UpdateError) -> CommandError {
    match error {
        UpdateError::Malformed | UpdateError::UnknownFormat(_) | UpdateError::BadKey => {
            CommandError::new("update.unreadable")
        }
        UpdateError::BadSignature => CommandError::new("update.badSignature"),
        UpdateError::BadVersion(version) => {
            CommandError::new("update.unreadable").with("detail", version)
        }
        UpdateError::WrongChannel { .. } => CommandError::new("update.wrongChannel"),
        UpdateError::Replayed { .. } => CommandError::new("update.replayed"),
        UpdateError::Expired => CommandError::new("update.expired"),
        UpdateError::WrongPlatform(platform) => {
            CommandError::new("update.wrongPlatform").with("platform", platform)
        }
        UpdateError::BadAddress => CommandError::new("update.badAddress"),
        UpdateError::WrongSize { .. } | UpdateError::WrongContent => {
            CommandError::new("update.wrongContent")
        }
    }
}

fn io_failure(code: &'static str, error: impl std::fmt::Display) -> CommandError {
    CommandError::new(code).with("detail", error)
}

fn updates_dir(state: &AppState) -> Result<PathBuf, CommandError> {
    let directory = state
        .data_directory
        .as_ref()
        .ok_or_else(|| CommandError::new("update.noDataDirectory"))?
        .join("updates");
    std::fs::create_dir_all(&directory).map_err(|error| io_failure("update.io", error))?;
    Ok(directory)
}

fn channel(state: &AppState) -> Result<Channel, CommandError> {
    Ok(locked(&state.data)?
        .setting(CHANNEL_KEY)?
        .and_then(|text| serde_json::from_value(serde_json::Value::String(text)).ok())
        .unwrap_or(Channel::Stable))
}

/// On unless switched off. Looking only asks for a public file and sends nothing about
/// the user, and hearing of a security update late is the larger risk.
fn automatic(state: &AppState) -> Result<bool, CommandError> {
    Ok(locked(&state.data)?.setting(AUTO_KEY)?.as_deref() != Some("false"))
}

fn sequence_key(channel: Channel) -> String {
    format!("update.sequence.{}", channel.name())
}

pub fn now() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

#[derive(Serialize)]
pub struct AvailableView {
    version: String,
    kind: UpdateKind,
    notes: BTreeMap<String, String>,
    size: u64,
    downloaded: bool,
    failed_before: bool,
}

/// A newer version this installation hears of but cannot install by itself.
#[derive(Serialize)]
pub struct NoticeView {
    version: String,
    kind: UpdateKind,
    notes: BTreeMap<String, String>,
}

#[derive(Serialize)]
pub struct UpdateStatus {
    version: String,
    channel: Channel,
    automatic: bool,
    configured: bool,
    can_install: bool,
    last_check: Option<i64>,
    available: Option<AvailableView>,
    notice: Option<NoticeView>,
    last_error: Option<CommandError>,
}

#[tauri::command(async)]
pub fn update_status(state: State<'_, AppState>) -> Result<UpdateStatus, CommandError> {
    let (last_check, failed) = {
        let data = locked(&state.data)?;
        (
            data.setting(CHECKED_KEY)?
                .and_then(|text| text.parse().ok()),
            data.setting(FAILED_KEY)?,
        )
    };
    let staged = locked(&state.update.staged)?.is_some();
    let available = locked(&state.update.available)?
        .as_ref()
        .map(|offer| AvailableView {
            version: offer.version.to_string(),
            kind: offer.kind,
            notes: offer.notes.clone(),
            size: offer.artifact.size,
            downloaded: staged,
            failed_before: failed.as_deref() == Some(offer.version.to_string().as_str()),
        });
    let notice = locked(&state.update.notice)?
        .as_ref()
        .map(|notice| NoticeView {
            version: notice.version.to_string(),
            kind: notice.kind,
            notes: notice.notes.clone(),
        });
    Ok(UpdateStatus {
        version: current_version()?.to_string(),
        channel: channel(&state)?,
        automatic: automatic(&state)?,
        configured: update_url().is_some() && !trusted_keys().is_empty(),
        can_install: cfg!(windows),
        last_check,
        available,
        notice,
        last_error: locked(&state.update.last_error)?.clone(),
    })
}

#[tauri::command(async)]
pub fn update_set_channel(
    state: State<'_, AppState>,
    channel: Channel,
) -> Result<(), CommandError> {
    locked(&state.data)?.set_setting(CHANNEL_KEY, channel.name())?;
    // What another channel offered no longer holds. The version never goes back: a
    // channel that is behind simply has nothing to offer until it catches up.
    *locked(&state.update.available)? = None;
    discard_staged(&state)
}

#[tauri::command(async)]
pub fn update_set_automatic(
    state: State<'_, AppState>,
    automatic: bool,
) -> Result<(), CommandError> {
    locked(&state.data)?.set_setting(AUTO_KEY, if automatic { "true" } else { "false" })?;
    Ok(())
}

fn discard_staged(state: &AppState) -> Result<(), CommandError> {
    if let Some(path) = locked(&state.update.staged)?.take() {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

pub fn unreachable(error: StorageError) -> CommandError {
    CommandError::new("update.unreachable").with("detail", error.to_string())
}

fn fetch_manifest(base: &str, channel: Channel) -> Result<SignedManifest, CommandError> {
    let (base, _) = checked_base(base).map_err(CommandError::from)?;
    let url = format!("{base}/{}.json", channel.name());
    let mut response = get_following(&url, TRUSTED_REDIRECTS).map_err(unreachable)?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(CommandError::new("update.unreachable").with("detail", status));
    }
    let mut text = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_MANIFEST_BYTES)
        .read_to_end(&mut text)
        .map_err(|error| io_failure("update.unreachable", error))?;
    serde_json::from_slice(&text).map_err(|_| CommandError::new("update.unreadable"))
}

fn check_now(state: &AppState) -> Result<(), CommandError> {
    let base = update_url().ok_or_else(|| CommandError::new("update.notConfigured"))?;
    let keys = trusted_keys();
    if keys.is_empty() {
        return Err(CommandError::new("update.notConfigured"));
    }
    let channel = channel(state)?;
    let signed = fetch_manifest(&base, channel)?;
    let seen = locked(&state.data)?
        .setting(&sequence_key(channel))?
        .and_then(|text| text.parse().ok())
        .unwrap_or(0);
    let decision = decide(
        &signed,
        &Context {
            trusted_keys: &keys,
            channel,
            platform: &this_platform(),
            current: current_version()?,
            seen_sequence: seen,
            now: now(),
        },
    )
    .map_err(error_of)?;
    let (sequence, offer, notice) = match decision {
        Decision::UpToDate { sequence } => (sequence, None, None),
        Decision::Available(offer) => (offer.sequence, Some(*offer), None),
        Decision::Notice(notice) => (notice.sequence, None, Some(*notice)),
    };
    {
        let data = locked(&state.data)?;
        // Only a manifest that passed everything moves this on.
        data.set_setting(&sequence_key(channel), &sequence.to_string())?;
        data.set_setting(CHECKED_KEY, &now().to_string())?;
    }
    let same = locked(&state.update.available)?
        .as_ref()
        .map(|old| old.artifact.sha256.clone())
        == offer.as_ref().map(|new| new.artifact.sha256.clone());
    if !same {
        discard_staged(state)?;
    }
    *locked(&state.update.available)? = offer;
    *locked(&state.update.notice)? = notice;
    Ok(())
}

/// A failed check keeps nothing that was offered before: the offer can no longer be
/// trusted to be the current statement.
#[tauri::command(async)]
pub fn update_check(state: State<'_, AppState>) -> Result<(), CommandError> {
    let result = check_now(&state);
    *locked(&state.update.last_error)? = result.as_ref().err().cloned();
    if result.is_err() {
        *locked(&state.update.available)? = None;
        *locked(&state.update.notice)? = None;
        discard_staged(&state)?;
    }
    if crate::library_download::configured() {
        // Its own outcome is shown with the libraries.
        let _ = crate::library_download::check(&state);
    }
    result
}

#[derive(Clone, Serialize)]
struct Progress {
    done: u64,
    total: u64,
}

fn download(app: &AppHandle, state: &AppState, offer: &Offer) -> Result<PathBuf, CommandError> {
    let mut response =
        get_following(&offer.artifact.url, TRUSTED_REDIRECTS).map_err(unreachable)?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(CommandError::new("update.unreachable").with("detail", status));
    }
    let directory = updates_dir(state)?;
    let partial = directory.join("download.part");
    let mut file =
        std::fs::File::create(&partial).map_err(|error| io_failure("update.io", error))?;
    let mut hash = Sha256::new();
    let mut size = 0_u64;
    let mut reported = 0_u64;
    let mut buffer = vec![0_u8; COPY_BUFFER];
    // One byte more than signed is enough to know that it is wrong.
    let mut reader = response
        .body_mut()
        .as_reader()
        .take(offer.artifact.size + 1);
    loop {
        let count = reader
            .read(&mut buffer)
            .map_err(|error| io_failure("update.unreachable", error))?;
        if count == 0 {
            break;
        }
        let part = buffer.get(..count).unwrap_or_default();
        hash.update(part);
        file.write_all(part)
            .map_err(|error| io_failure("update.io", error))?;
        size += count as u64;
        if size - reported >= PROGRESS_STEP {
            reported = size;
            let _ = app.emit(
                "update-progress",
                Progress {
                    done: size,
                    total: offer.artifact.size,
                },
            );
        }
    }
    file.sync_all()
        .map_err(|error| io_failure("update.io", error))?;
    drop(file);
    let digest: String = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if let Err(error) = check_artifact(&offer.artifact, size, &digest) {
        // Nothing that failed the check may stay around.
        let _ = std::fs::remove_file(&partial);
        return Err(error_of(error));
    }
    let staged = directory.join(format!("update-{}.bin", offer.version));
    std::fs::rename(&partial, &staged).map_err(|error| io_failure("update.io", error))?;
    Ok(staged)
}

#[tauri::command(async)]
pub fn update_download(app: AppHandle, state: State<'_, AppState>) -> Result<(), CommandError> {
    let offer = locked(&state.update.available)?
        .clone()
        .ok_or_else(|| CommandError::new("update.nothingAvailable"))?;
    discard_staged(&state)?;
    let staged = download(&app, &state, &offer)?;
    *locked(&state.update.staged)? = Some(staged);
    Ok(())
}

fn program_path() -> Result<PathBuf, CommandError> {
    std::env::current_exe().map_err(|error| io_failure("update.io", error))
}

fn previous_path() -> Result<PathBuf, CommandError> {
    Ok(program_path()?.with_extension("previous"))
}

fn pending_path(state: &AppState) -> Result<PathBuf, CommandError> {
    Ok(updates_dir(state)?.join("pending.json"))
}

fn confirmed_path(state: &AppState) -> Result<PathBuf, CommandError> {
    Ok(updates_dir(state)?.join("confirmed"))
}

fn refuse_with_unsaved_work(state: &AppState) -> Result<(), CommandError> {
    if locked(&state.session)?
        .as_ref()
        .is_some_and(|session| session.is_dirty())
    {
        return Err(CommandError::new("update.saveFirst"));
    }
    Ok(())
}

/// Puts `new_file` in place of the running program. The running program can be renamed
/// on Windows but not overwritten. Undone completely if a step fails.
fn exchange(new_file: &Path) -> Result<(), CommandError> {
    let program = program_path()?;
    let previous = previous_path()?;
    let incoming = program.with_extension("incoming");
    let write_error = |error: std::io::Error| io_failure("update.notWritable", error);
    std::fs::copy(new_file, &incoming).map_err(write_error)?;
    let _ = std::fs::remove_file(&previous);
    if let Err(error) = std::fs::rename(&program, &previous) {
        let _ = std::fs::remove_file(&incoming);
        return Err(write_error(error));
    }
    if let Err(error) = std::fs::rename(&incoming, &program) {
        let _ = std::fs::rename(&previous, &program);
        let _ = std::fs::remove_file(&incoming);
        return Err(write_error(error));
    }
    Ok(())
}

/// Puts the previous program back after a failed start.
fn take_back(failed: &Path) -> Result<(), CommandError> {
    put_back(&program_path()?, &previous_path()?, failed)
        .map_err(|error| io_failure("update.takeBackFailed", error))
}

/// Moves the failed program aside and the previous one into its place. A failed
/// program that is already gone is no reason to stop: the previous one goes back all
/// the same (an installer offered as the update once removed it by itself).
fn put_back(program: &Path, previous: &Path, failed: &Path) -> std::io::Result<()> {
    let _ = std::fs::remove_file(failed);
    // The failed program may still be shutting down.
    let mut last = None;
    for _ in 0..50 {
        match std::fs::rename(program, failed) {
            Ok(()) => {
                last = None;
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                last = None;
                break;
            }
            Err(error) => {
                last = Some(error);
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    if let Some(error) = last {
        return Err(error);
    }
    std::fs::rename(previous, program)?;
    let _ = std::fs::remove_file(failed);
    Ok(())
}

enum Outcome {
    Confirmed,
    Failed,
}

/// Starts the new program and waits for it to report that it works.
fn start_and_wait(state: &AppState, to: &Version) -> Result<Outcome, CommandError> {
    let confirmed = confirmed_path(state)?;
    let _ = std::fs::remove_file(&confirmed);
    let mut command = std::process::Command::new(program_path()?);
    // A test's stand-in for what a really newer build would report by itself.
    #[cfg(debug_assertions)]
    command.env(test_names::VERSION, to.to_string());
    #[cfg(not(debug_assertions))]
    let _ = to;
    let Ok(mut child) = command.spawn() else {
        return Ok(Outcome::Failed);
    };
    let started = Instant::now();
    while started.elapsed() < CONFIRM_TIMEOUT {
        if confirmed.exists() {
            return Ok(Outcome::Confirmed);
        }
        if matches!(child.try_wait(), Ok(Some(_))) {
            return Ok(Outcome::Failed);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = child.kill();
    let _ = child.wait();
    Ok(Outcome::Failed)
}

fn run_exchange(app: &AppHandle, state: &AppState, to: &Version) -> Result<(), CommandError> {
    let window = app.get_webview_window("main");
    if let Some(window) = &window {
        let _ = window.hide();
    }
    let outcome = start_and_wait(state, to)?;
    if matches!(outcome, Outcome::Confirmed) {
        let _ = std::fs::remove_file(pending_path(state)?);
        app.exit(0);
        return Ok(());
    }
    let failed = program_path()?.with_extension("failed");
    let result = take_back(&failed);
    let _ = std::fs::remove_file(pending_path(state)?);
    if let Some(window) = &window {
        let _ = window.show();
    }
    result?;
    Err(CommandError::new("update.startFailed").with("version", to))
}

/// Installs what was fetched and checked. Asks for unsaved work to be saved first. The
/// fetched file is checked once more.
#[tauri::command(async)]
pub fn update_install(app: AppHandle, state: State<'_, AppState>) -> Result<(), CommandError> {
    if !cfg!(windows) {
        return Err(CommandError::new("update.installUnsupported"));
    }
    refuse_with_unsaved_work(&state)?;
    let offer = locked(&state.update.available)?
        .clone()
        .ok_or_else(|| CommandError::new("update.nothingAvailable"))?;
    let staged = locked(&state.update.staged)?
        .clone()
        .ok_or_else(|| CommandError::new("update.notDownloaded"))?;
    let bytes = std::fs::read(&staged).map_err(|error| io_failure("update.io", error))?;
    let digest: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    check_artifact(&offer.artifact, bytes.len() as u64, &digest).map_err(error_of)?;
    let from = current_version()?;
    let pending = serde_json::json!({"from": from.to_string(), "to": offer.version.to_string()});
    store::replace_atomic(&pending_path(&state)?, pending.to_string().as_bytes())
        .map_err(|error| io_failure("update.io", error))?;
    if let Err(error) = exchange(&staged) {
        let _ = std::fs::remove_file(pending_path(&state)?);
        return Err(error);
    }
    let result = run_exchange(&app, &state, &offer.version);
    if result.is_err() {
        // So that the same broken build is not recommended again without a word.
        locked(&state.data)?.set_setting(FAILED_KEY, &offer.version.to_string())?;
        discard_staged(&state)?;
    }
    result
}

/// The installer told Windows a version when it ran. An update changes the program
/// without it, so that entry is kept true here. Without an entry nothing is added:
/// then the program was not installed by the installer.
#[cfg(windows)]
fn list_version_in_windows(version: &Version) {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\TronicCAD";
    let run = |arguments: &[&str]| {
        std::process::Command::new("reg")
            .args(arguments)
            .creation_flags(NO_WINDOW)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    if run(&["query", KEY, "/v", "DisplayVersion"]) {
        // Only a list entry: a failure here takes nothing from the update.
        let _ = run(&[
            "add",
            KEY,
            "/v",
            "DisplayVersion",
            "/t",
            "REG_SZ",
            "/d",
            &version.to_string(),
            "/f",
        ]);
    }
}

#[cfg(not(windows))]
fn list_version_in_windows(_version: &Version) {}

/// Removes fetched update files for `current` or an older version, and an unfinished
/// download. Runs at start, before anything can be fetched. Failures are left alone:
/// the files only take room.
fn remove_outdated_downloads(directory: &Path, current: &Version) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let outdated = name == "download.part"
            || name
                .strip_prefix("update-")
                .and_then(|rest| rest.strip_suffix(".bin"))
                .and_then(|version| Version::parse(version).ok())
                .is_some_and(|version| version <= *current);
        if outdated {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Removes `path`, trying again while something still holds it, for at most `wait`.
/// Whether it is gone in the end.
fn remove_when_free(path: &Path, wait: Duration, pause: Duration) -> bool {
    let started = Instant::now();
    loop {
        match std::fs::remove_file(path) {
            Ok(()) => return true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) if started.elapsed() < wait => std::thread::sleep(pause),
            Err(_) => return false,
        }
    }
}

/// Removes the program kept from before an update, so that only the newest version
/// stays installed (decided 14.12.2026). The old program runs from that file until it
/// has seen the confirmation and ended, so this waits for it in the background.
fn remove_previous_program() {
    let Ok(previous) = previous_path() else {
        return;
    };
    if !previous.exists() {
        return;
    }
    std::thread::spawn(move || {
        remove_when_free(&previous, PREVIOUS_EXIT_WAIT, Duration::from_millis(500));
    });
}

/// The window of this program came up: called by the interface once it is running.
/// This is what the previous program waits for. Afterwards nothing needs the previous
/// program any more: only a start that never confirms is taken back.
#[tauri::command(async)]
pub fn update_confirm(state: State<'_, AppState>) -> Result<(), CommandError> {
    // A file fetched for this version or an older one is no longer needed: offers
    // are only ever newer. Left over after every update before this cleanup.
    if let Ok(directory) = updates_dir(&state) {
        remove_outdated_downloads(&directory, &current_version()?);
    }
    let path = pending_path(&state)?;
    let Ok(text) = std::fs::read_to_string(&path) else {
        // No exchange under way: a previous program still here is left over from an
        // update by a version that kept it.
        remove_previous_program();
        return Ok(());
    };
    let pending: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    if pending["to"].as_str() != Some(current_version()?.to_string().as_str()) {
        // Not the program that was waited for: the one waiting may still need to go back.
        return Ok(());
    }
    list_version_in_windows(&current_version()?);
    store::replace_atomic(&confirmed_path(&state)?, b"ok")
        .map_err(|error| io_failure("update.io", error))?;
    remove_previous_program();
    Ok(())
}

/// Looks once a day when that is switched on and a server is built in.
pub fn start_checking(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK_AFTER);
        loop {
            let state = app.state::<AppState>();
            if automatic(&state).unwrap_or(false) {
                if update_url().is_some() {
                    let result = check_now(&state);
                    if let Ok(mut slot) = locked(&state.update.last_error) {
                        *slot = result.err();
                    }
                }
                if crate::library_download::configured() {
                    // How it went is kept for the settings.
                    let _ = crate::library_download::check(&state);
                }
                let _ = app.emit("update-changed", ());
            }
            std::thread::sleep(CHECK_INTERVAL);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the manifest that is really published, with the real keys, on the system
    /// this runs on. Not part of the normal run: it needs the network and knows the
    /// newest version only from outside. Started by `.github/workflows/update-live.yml`
    /// on Linux and macOS:
    /// `TRONICCAD_LIVE_UPDATE_LATEST=0.3.0 TRONICCAD_LIVE_UPDATE_KEYS=<keys>
    ///  cargo test -p troniccad-desktop published_manifest -- --ignored`
    #[test]
    #[ignore = "needs the network and the published release"]
    #[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    fn the_published_manifest_is_read_and_judged_on_this_system() {
        let variable = |name: &str| std::env::var(name).unwrap_or_default();
        let base = Some(variable("TRONICCAD_LIVE_UPDATE_URL"))
            .filter(|url| !url.is_empty())
            .unwrap_or_else(|| {
                "https://github.com/Tronic3D/TronicCAD/releases/latest/download".to_owned()
            });
        let keys: Vec<String> = variable("TRONICCAD_LIVE_UPDATE_KEYS")
            .split(',')
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_owned)
            .collect();
        assert!(!keys.is_empty(), "TRONICCAD_LIVE_UPDATE_KEYS is not set");
        let latest = Version::parse(&variable("TRONICCAD_LIVE_UPDATE_LATEST"))
            .expect("TRONICCAD_LIVE_UPDATE_LATEST is not a version");
        let signed = fetch_manifest(&base, Channel::Stable)
            .unwrap_or_else(|error| panic!("fetching failed: {error:?}"));
        let platform = this_platform();
        let judge = |current: Version| {
            decide(
                &signed,
                &Context {
                    trusted_keys: &keys,
                    channel: Channel::Stable,
                    platform: &platform,
                    current,
                    seen_sequence: 0,
                    now: now(),
                },
            )
            .unwrap_or_else(|error| panic!("the manifest was refused on {platform}: {error:?}"))
        };
        let older = Version::parse("0.1.0").unwrap();
        match judge(older) {
            Decision::Available(offer) => {
                if !cfg!(windows) {
                    panic!("{platform} was offered a file: {:?}", offer.artifact);
                }
                assert_eq!(offer.version, latest);
            }
            Decision::Notice(notice) => {
                if cfg!(windows) {
                    panic!("Windows got only a notice");
                }
                assert_eq!(notice.version, latest);
            }
            Decision::UpToDate { .. } => {
                panic!("{platform}: an older version was told it is up to date")
            }
        }
        assert!(
            matches!(judge(latest.clone()), Decision::UpToDate { .. }),
            "{platform}: the newest version was not up to date"
        );
        println!("{platform}: {base} offers {latest}, signature valid");
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn downloads_for_this_or_an_older_version_are_removed_and_newer_ones_kept() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "update-0.2.0.bin",
            "update-0.3.0.bin",
            "update-0.4.0.bin",
            "download.part",
            "confirmed",
        ] {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        remove_outdated_downloads(dir.path(), &Version::parse("0.3.0").unwrap());
        let mut left: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["confirmed", "update-0.4.0.bin"]);
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn the_previous_program_is_removed_and_a_missing_one_is_no_failure() {
        let dir = tempfile::tempdir().unwrap();
        let previous = dir.path().join("troniccad.previous");
        std::fs::write(&previous, b"old program").unwrap();
        let quick = Duration::from_millis(10);
        assert!(remove_when_free(&previous, quick, quick));
        assert!(!previous.exists());
        assert!(remove_when_free(&previous, quick, quick));
    }

    /// Windows keeps a file that is open from being removed, as it does the file of a
    /// running program: removing waits until it is free.
    #[cfg(windows)]
    #[test]
    #[allow(clippy::unwrap_used)]
    fn the_previous_program_is_removed_once_it_has_ended() {
        let dir = tempfile::tempdir().unwrap();
        let previous = dir.path().join("troniccad.previous");
        std::fs::write(&previous, b"old program").unwrap();
        // Shared with nobody, like the image of a running program.
        let held = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&previous)
                .unwrap()
        };
        let quick = Duration::from_millis(10);
        assert!(
            !remove_when_free(&previous, Duration::ZERO, quick),
            "held: not removed"
        );
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            drop(held);
        });
        assert!(remove_when_free(&previous, Duration::from_secs(5), quick));
        release.join().unwrap();
        assert!(!previous.exists());
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn the_previous_program_goes_back_even_when_the_failed_one_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("troniccad.exe");
        let previous = dir.path().join("troniccad.previous");
        let failed = dir.path().join("troniccad.failed");
        std::fs::write(&previous, b"old program").unwrap();
        put_back(&program, &previous, &failed).unwrap();
        assert_eq!(std::fs::read(&program).unwrap(), b"old program");
        assert!(!previous.exists());
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn a_failed_program_is_put_aside_for_the_previous_one() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("troniccad.exe");
        let previous = dir.path().join("troniccad.previous");
        let failed = dir.path().join("troniccad.failed");
        std::fs::write(&program, b"new program").unwrap();
        std::fs::write(&previous, b"old program").unwrap();
        put_back(&program, &previous, &failed).unwrap();
        assert_eq!(std::fs::read(&program).unwrap(), b"old program");
        assert!(!failed.exists());
    }

    #[test]
    fn every_refusal_of_the_checks_has_a_message() {
        for (error, code) in [
            (UpdateError::BadSignature, "update.badSignature"),
            (UpdateError::Malformed, "update.unreadable"),
            (UpdateError::Expired, "update.expired"),
            (UpdateError::WrongContent, "update.wrongContent"),
            (UpdateError::BadAddress, "update.badAddress"),
            (
                UpdateError::Replayed { seen: 2, found: 1 },
                "update.replayed",
            ),
        ] {
            assert_eq!(error_of(error).code, code);
        }
    }

    #[test]
    fn a_channel_is_stored_by_its_own_name() {
        assert_eq!(sequence_key(Channel::Beta), "update.sequence.beta");
    }
}
