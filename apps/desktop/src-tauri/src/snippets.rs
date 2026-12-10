//! Snippets: parts of a schematic kept in a folder for later use.
//! The file format and all checks are in `tronic_project::snippet`.

use serde::Serialize;
use std::path::PathBuf;
use tauri::State;
use tronic_project::snippet::{self, Snippet, SnippetList};
use tronic_schematic::{Clip, EditCommand, ElementId, Point};

use crate::error::CommandError;
use crate::schematic::{view, ApplyResult};
use crate::{locked, AppState};

const FOLDER_KEY: &str = "snippet_folder";

#[derive(Serialize)]
pub struct SnippetFolder {
    path: Option<String>,
    /// True while the folder is the default one in the documents.
    default: bool,
}

/// The chosen folder, else `Documents\TronicCAD\Snippets`.
fn folder(state: &AppState) -> Result<PathBuf, CommandError> {
    let chosen = locked(&state.data)?
        .setting(FOLDER_KEY)?
        .filter(|path| !path.trim().is_empty());
    chosen
        .map(PathBuf::from)
        .or_else(|| state.snippet_home.clone())
        .ok_or_else(|| CommandError::new("snippet.noFolder"))
}

#[tauri::command(async)]
pub fn snippets_folder(state: State<'_, AppState>) -> Result<SnippetFolder, CommandError> {
    let chosen = locked(&state.data)?
        .setting(FOLDER_KEY)?
        .filter(|path| !path.trim().is_empty());
    Ok(SnippetFolder {
        default: chosen.is_none(),
        path: folder(&state).ok().map(|path| path.display().to_string()),
    })
}

/// Sets the folder; None goes back to the default one. The folder must exist.
#[tauri::command(async)]
pub fn snippets_set_folder(
    state: State<'_, AppState>,
    path: Option<PathBuf>,
) -> Result<SnippetFolder, CommandError> {
    let value = match path {
        Some(path) if !path.is_dir() => {
            return Err(CommandError::new("snippet.folderMissing").with("path", path.display()))
        }
        Some(path) => path.display().to_string(),
        None => String::new(),
    };
    locked(&state.data)?.set_setting(FOLDER_KEY, &value)?;
    snippets_folder(state)
}

#[tauri::command(async)]
pub fn snippets_list(state: State<'_, AppState>) -> Result<SnippetList, CommandError> {
    Ok(snippet::list(&folder(&state)?)?)
}

/// Keeps elements of the open schematic as a new snippet. Returns its file name.
#[tauri::command(async)]
pub fn snippet_save(
    state: State<'_, AppState>,
    name: String,
    description: String,
    created: String,
    clip: Clip,
) -> Result<String, CommandError> {
    let made: Snippet = state.with_session(|session| {
        Ok(snippet::make(
            session.schematic(),
            clip,
            &name,
            &description,
            &created,
            crate::frame::PROGRAM,
        )?)
    })?;
    Ok(snippet::save_new(&folder(&state)?, &made)?)
}

/// New name and description; returns the file name, which follows the name.
#[tauri::command(async)]
pub fn snippet_rename(
    state: State<'_, AppState>,
    file: String,
    name: String,
    description: String,
) -> Result<String, CommandError> {
    Ok(snippet::rename(
        &folder(&state)?,
        &file,
        &name,
        &description,
    )?)
}

#[tauri::command(async)]
pub fn snippet_delete(state: State<'_, AppState>, file: String) -> Result<(), CommandError> {
    Ok(snippet::delete(&folder(&state)?, &file)?)
}

/// Places a snippet on a sheet, moved by `delta` from the origin, in one undo
/// step. Symbols the project does not have yet come along; references are
/// given anew.
#[tauri::command(async)]
pub fn snippet_place(
    state: State<'_, AppState>,
    file: String,
    sheet: ElementId,
    delta: Point,
) -> Result<ApplyResult, CommandError> {
    let placed = snippet::load(&folder(&state)?, &file)?;
    state.with_session(|session| {
        let missing: Vec<_> = placed
            .symbols
            .into_iter()
            .filter(|symbol| !session.schematic().symbols.contains_key(&symbol.id))
            .collect();
        if !missing.is_empty() {
            session.add_symbols(missing);
        }
        let applied = session.apply(EditCommand::Paste {
            sheet,
            clip: placed.clip,
            delta: delta.snapped(),
        })?;
        Ok(ApplyResult {
            view: view(session, sheet)?,
            created: applied.created,
        })
    })
}
