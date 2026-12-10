//! Manufacturer profiles: the shipped ones and the user's own, which are JSON
//! files in the data directory. Applying one is a board command with undo.

use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::State;
use tronic_profiles::{OwnDetails, Plan, Profile, ProfileError, Status};
use tronic_project::{store, ProjectSession};

use crate::error::CommandError;
use crate::pcb::PcbApplyResult;
use crate::AppState;

impl From<ProfileError> for CommandError {
    fn from(error: ProfileError) -> Self {
        error
            .params()
            .into_iter()
            .fold(CommandError::new(error.code()), |e, (key, value)| {
                e.with(key, value)
            })
    }
}

fn io_error(path: &Path, error: impl ToString) -> CommandError {
    CommandError::new("profile.io")
        .with("path", path.display())
        .with("detail", error.to_string())
}

fn directory(state: &AppState) -> Option<PathBuf> {
    state
        .data_directory
        .as_ref()
        .map(|directory| directory.join("profiles"))
}

/// An own profile file that could not be read.
#[derive(Serialize)]
pub struct Broken {
    file: String,
    error: CommandError,
}

fn own_files(state: &AppState) -> (Vec<(Profile, PathBuf)>, Vec<Broken>) {
    let mut profiles = Vec::new();
    let mut broken = Vec::new();
    let Some(entries) = directory(state).and_then(|d| std::fs::read_dir(d).ok()) else {
        return (profiles, broken);
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .collect();
    paths.sort();
    for path in paths {
        let file = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        match std::fs::read(&path)
            .map_err(|error| io_error(&path, error))
            .and_then(|bytes| Ok(tronic_profiles::parse(&bytes)?))
        {
            Ok(profile) => profiles.push((profile, path)),
            Err(error) => broken.push(Broken { file, error }),
        }
    }
    (profiles, broken)
}

fn own(state: &AppState) -> (Vec<Profile>, Vec<Broken>) {
    let (files, broken) = own_files(state);
    (
        files.into_iter().map(|(profile, _)| profile).collect(),
        broken,
    )
}

/// Every profile with whether it is shipped (`true`) or the user's own.
fn available(state: &AppState) -> (Vec<(Profile, bool)>, Vec<Broken>) {
    let (own, broken) = own(state);
    let mut all: Vec<(Profile, bool)> = tronic_profiles::builtin()
        .into_iter()
        .map(|profile| (profile, true))
        .collect();
    all.extend(own.into_iter().map(|profile| (profile, false)));
    (all, broken)
}

fn find(state: &AppState, id: &str, builtin: bool) -> Result<Profile, CommandError> {
    available(state)
        .0
        .into_iter()
        .find(|(profile, b)| profile.id == id && *b == builtin)
        .map(|(profile, _)| profile)
        .ok_or_else(|| CommandError::new("profile.unknown").with("id", id))
}

#[derive(Serialize)]
pub struct Entry {
    profile: Profile,
    builtin: bool,
}

#[derive(Serialize)]
pub struct ProfileList {
    profiles: Vec<Entry>,
    broken: Vec<Broken>,
    /// The open board's profile, if one was applied.
    status: Option<Status>,
}

fn list(state: &AppState) -> ProfileList {
    let (all, broken) = available(state);
    let status = state
        .with_session(|session: &mut ProjectSession| {
            Ok(tronic_profiles::status(session.board(), &all))
        })
        .ok()
        .flatten();
    ProfileList {
        profiles: all
            .into_iter()
            .map(|(profile, builtin)| Entry { profile, builtin })
            .collect(),
        broken,
        status,
    }
}

#[tauri::command(async)]
pub fn profile_list(state: State<'_, AppState>) -> ProfileList {
    list(&state)
}

/// What applying the profile would change, without changing anything.
#[tauri::command(async)]
pub fn pcb_profile_preview(
    state: State<'_, AppState>,
    id: String,
    builtin: bool,
) -> Result<Plan, CommandError> {
    let profile = find(&state, &id, builtin)?;
    state.with_session(|session| Ok(tronic_profiles::plan(session.board(), &profile, builtin)))
}

#[tauri::command(async)]
pub fn pcb_profile_apply(
    state: State<'_, AppState>,
    id: String,
    builtin: bool,
) -> Result<PcbApplyResult, CommandError> {
    let profile = find(&state, &id, builtin)?;
    state.with_session(|session| {
        let plan = tronic_profiles::plan(session.board(), &profile, builtin);
        let applied = session.apply_pcb(plan.command())?;
        Ok(PcbApplyResult::new(session, applied.created))
    })
}

fn write(state: &AppState, profile: &Profile) -> Result<(), CommandError> {
    let directory =
        directory(state).ok_or_else(|| CommandError::new("designer.noDataDirectory"))?;
    std::fs::create_dir_all(&directory).map_err(|error| io_error(&directory, error))?;
    let path = directory.join(format!("{}.json", profile.id));
    store::write_atomic(&path, &tronic_profiles::to_json(profile))?;
    Ok(())
}

fn free_id(state: &AppState, name: &str) -> String {
    let taken: Vec<String> = own(state).0.into_iter().map(|p| p.id).collect();
    tronic_profiles::own_id(name, &|id| taken.iter().any(|t| t == id))
}

/// Saves the open board's rules, layer count and thickness as an own profile.
#[tauri::command(async)]
pub fn profile_save_own(
    state: State<'_, AppState>,
    details: OwnDetails,
) -> Result<ProfileList, CommandError> {
    let id = free_id(&state, &details.name);
    let profile = state
        .with_session(|session| Ok(tronic_profiles::from_board(session.board(), id, 1, details)))?;
    tronic_profiles::validate(&profile)?;
    write(&state, &profile)?;
    Ok(list(&state))
}

/// Takes over a profile file, such as one passed on by someone else. It
/// becomes an own profile; an id already in use gets a new one.
#[tauri::command(async)]
pub fn profile_import(
    state: State<'_, AppState>,
    path: PathBuf,
) -> Result<ProfileList, CommandError> {
    let bytes = std::fs::read(&path).map_err(|error| io_error(&path, error))?;
    let mut profile = tronic_profiles::parse(&bytes)?;
    if own(&state).0.iter().any(|p| p.id == profile.id) {
        profile.id = free_id(&state, &profile.name);
    }
    write(&state, &profile)?;
    Ok(list(&state))
}

#[tauri::command(async)]
pub fn profile_export(
    state: State<'_, AppState>,
    id: String,
    builtin: bool,
    path: PathBuf,
) -> Result<(), CommandError> {
    let profile = find(&state, &id, builtin)?;
    store::write_atomic(&path, &tronic_profiles::to_json(&profile))?;
    Ok(())
}

#[tauri::command(async)]
pub fn profile_delete(state: State<'_, AppState>, id: String) -> Result<ProfileList, CommandError> {
    let path = own_files(&state)
        .0
        .into_iter()
        .find(|(profile, _)| profile.id == id)
        .map(|(_, path)| path)
        .ok_or_else(|| CommandError::new("profile.unknown").with("id", &id))?;
    std::fs::remove_file(&path).map_err(|error| io_error(&path, error))?;
    Ok(list(&state))
}
