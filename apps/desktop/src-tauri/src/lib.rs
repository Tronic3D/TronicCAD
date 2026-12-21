//! TronicCAD desktop backend: a thin command layer over the core crates.
//! Application logic belongs into the crates, not here.

mod adopt;
mod ai;
mod base_library;
mod cloud;
mod datasheet;
mod datasheet_files;
mod editors;
mod error;
mod extensions;
mod frame;
mod library_care;
mod library_download;
mod migration;
mod own_library;
mod pcb;
mod prices;
mod profiles;
mod recent;
mod report;
mod schematic;
mod share;
mod shipped_examples;
mod sim;
mod snippets;
mod sources;
mod update;

use error::CommandError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tauri::{Emitter, Manager, State};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;
use tronic_appdata::AppData;
use tronic_pcb::Board;
use tronic_project::{AutosaveStore, ProjectSession, RecoveryEntry, SaveMode, FORMAT_VERSION};
use tronic_router::RouteResult;

const LANGUAGE_KEY: &str = "language";
const SUPPORTED_LANGUAGES: [&str; 4] = ["de-DE", "en-US", "zh-CN", "fr-FR"];
const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(30);
/// Overrides the data directory, for portable use and for isolated tests.
const DATA_DIR_VARIABLE: &str = "TRONICCAD_DATA_DIR";

pub(crate) struct AppState {
    session: Mutex<Option<ProjectSession>>,
    data: Mutex<AppData>,
    /// Held while the storage links of a project are read, changed and stored, so
    /// that two runs cannot overwrite each other's result.
    links: Mutex<()>,
    /// False if settings could not be opened and only live in memory.
    settings_persistent: bool,
    /// None if the snapshot directory is unavailable; the interface warns.
    autosave: Option<AutosaveStore>,
    route_cancel: AtomicBool,
    /// The last router result, with the board state it was computed for.
    route_proposal: Mutex<Option<(Board, Vec<RouteResult>)>>,
    ai: ai::AiState,
    update: update::UpdateState,
    sources: sources::SourcesState,
    base: base_library::BaseState,
    library_download: library_download::LibraryDownloadState,
    /// The default folder of the own library; None without a documents folder.
    library_home: Option<PathBuf>,
    /// The default folder of snippets; None without a documents folder.
    snippet_home: Option<PathBuf>,
    /// None if there is none: updates are then not possible.
    data_directory: Option<PathBuf>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectView {
    id: String,
    path: String,
    name: String,
    description: String,
    created_at: String,
    modified_at: String,
    dirty: bool,
    format_version: u32,
    /// Unsaved work of an ended application for this file, if any.
    recovery: Option<RecoveryEntry>,
    /// The file was older than this version and brought up to date on opening.
    upgraded: Option<UpgradeView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpgradeView {
    from: u32,
    to: u32,
    /// Saved in the current format, the old file kept as `.bak`. When false,
    /// saving failed and the project counts as unsaved.
    saved: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecentView {
    path: String,
    name: String,
    opened_at: String,
    /// Found in the projects folder, not opened here yet.
    found: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: &'static str,
    /// The name of a beta build, for example "Beta 1".
    beta: Option<&'static str>,
    /// An optimised build, as shipped; false while developing.
    release: bool,
    settings_persistent: bool,
    autosave_available: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AutosaveEvent {
    saved_at: Option<String>,
    error: Option<CommandError>,
}

fn rfc3339(value: OffsetDateTime) -> String {
    value.format(&Rfc3339).unwrap_or_default()
}

fn view(session: &ProjectSession) -> ProjectView {
    let project = session.project();
    ProjectView {
        id: project.id.to_string(),
        path: session.path().display().to_string(),
        name: project.name.clone(),
        description: project.description.clone(),
        created_at: rfc3339(project.created_at),
        modified_at: rfc3339(project.modified_at),
        dirty: session.is_dirty(),
        format_version: FORMAT_VERSION,
        recovery: None,
        upgraded: None,
    }
}

pub(crate) fn locked<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, CommandError> {
    mutex
        .lock()
        .map_err(|_| CommandError::new("internal.state"))
}

impl AppState {
    /// A state with settings in memory and nothing else, for tests.
    #[cfg(test)]
    pub(crate) fn for_tests() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            session: Mutex::new(None),
            data: Mutex::new(AppData::in_memory()?),
            links: Mutex::new(()),
            settings_persistent: false,
            autosave: None,
            route_cancel: AtomicBool::new(false),
            route_proposal: Mutex::new(None),
            ai: ai::AiState::default(),
            update: update::UpdateState::default(),
            sources: sources::SourcesState::default(),
            base: base_library::BaseState::default(),
            library_download: library_download::LibraryDownloadState::default(),
            library_home: None,
            snippet_home: None,
            data_directory: None,
        })
    }

    /// Records a project as recently used. A failure here must not fail the
    /// file operation that already succeeded.
    fn remember(&self, session: &ProjectSession) {
        let now = rfc3339(OffsetDateTime::now_utc());
        let path = session.path().display().to_string();
        let result = locked(&self.data).and_then(|data| {
            data.touch_recent(&path, &session.project().name, &now)
                .map_err(CommandError::from)
        });
        if let Err(error) = result {
            eprintln!("recent projects not updated: {error:?}");
        }
    }

    /// Drops this application's snapshot of a project that no longer needs one.
    fn forget_snapshot(&self, path: &Path) {
        if let Some(store) = &self.autosave {
            if let Err(error) = store.remove_own(path) {
                eprintln!("snapshot not removed: {error}");
            }
        }
    }

    fn install(&self, session: ProjectSession) -> Result<ProjectView, CommandError> {
        self.remember(&session);
        let result = view(&session);
        let mut guard = locked(&self.session)?;
        // Whoever replaces a project has already decided about its changes.
        if let Some(previous) = guard.as_ref() {
            if previous.path() != session.path() {
                self.forget_snapshot(previous.path());
            }
        }
        *guard = Some(session);
        Ok(result)
    }

    /// Writes a snapshot if there are new unsaved changes.
    fn autosave_tick(&self) -> Result<Option<String>, CommandError> {
        let Some(store) = &self.autosave else {
            return Ok(None);
        };
        let mut guard = locked(&self.session)?;
        let Some(session) = guard.as_mut() else {
            return Ok(None);
        };
        Ok(store.write_if_needed(session)?)
    }

    pub(crate) fn with_session<R>(
        &self,
        action: impl FnOnce(&mut ProjectSession) -> Result<R, CommandError>,
    ) -> Result<R, CommandError> {
        let mut guard = locked(&self.session)?;
        let session = guard
            .as_mut()
            .ok_or_else(|| CommandError::new("project.none"))?;
        action(session)
    }
}

#[tauri::command(async)]
fn app_info(state: State<'_, AppState>) -> Result<AppInfo, CommandError> {
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        beta: option_env!("TRONICCAD_BETA_LABEL"),
        release: !cfg!(debug_assertions),
        settings_persistent: state.settings_persistent,
        autosave_available: state.autosave.is_some(),
    })
}

/// What helps support, and nothing about projects or accounts.
#[derive(Serialize)]
struct SupportInfo {
    version: &'static str,
    platform: String,
    settings_persistent: bool,
    contact: Option<&'static str>,
}

#[tauri::command(async)]
fn support_info(state: State<'_, AppState>) -> Result<SupportInfo, CommandError> {
    Ok(SupportInfo {
        version: env!("CARGO_PKG_VERSION"),
        platform: tronic_update::this_platform(),
        settings_persistent: state.settings_persistent,
        contact: option_env!("TRONICCAD_SUPPORT_CONTACT"),
    })
}

/// Where a donation goes. Fixed here, so the interface cannot open anything else.
const DONATION_URL: &str = "https://ko-fi.com/H4Q12B1F4G";

/// Opens the donation page in the system browser. Nothing is loaded from
/// Ko-fi before the user asks for it.
#[tauri::command(async)]
fn open_donation(app: tauri::AppHandle) -> Result<(), CommandError> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(DONATION_URL, None::<&str>)
        .map_err(|error| {
            CommandError::new("app.openLink")
                .with("url", DONATION_URL)
                .with("detail", error)
        })
}

/// The page with the newest release on GitHub, where TronicCAD is downloaded
/// (decided 10.12.2026). Only this fixed address can be opened, whatever the
/// interface sends; the page is in English for every language.
fn download_page(_language: &str) -> &'static str {
    "https://github.com/Tronic3D/TronicCAD/releases/latest"
}

/// Opens the release page on GitHub in the system browser: new versions for a
/// program without a built-in update server.
#[tauri::command(async)]
fn open_download_page(app: tauri::AppHandle, language: String) -> Result<(), CommandError> {
    use tauri_plugin_opener::OpenerExt;
    let url = download_page(&language);
    app.opener().open_url(url, None::<&str>).map_err(|error| {
        CommandError::new("app.openLink")
            .with("url", url)
            .with("detail", error)
    })
}

// The arguments are the fields of the dialog, passed one by one by Tauri.
#[allow(clippy::too_many_arguments)]
#[tauri::command(async)]
fn project_create(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    location: PathBuf,
    name: String,
    description: String,
    own_folder: bool,
    outline: Option<Vec<tronic_schematic::Point>>,
    example: Option<String>,
    today: Option<String>,
) -> Result<ProjectView, CommandError> {
    if !location.is_absolute() {
        return Err(CommandError::new("settings.invalidDirectory"));
    }
    // A shipped example is a finished project: it is copied under the new name.
    if let Some(id) = example
        .as_deref()
        .filter(|id| shipped_examples::SHIPPED.contains(id))
    {
        let folder = shipped_examples::locate(&app)
            .ok_or_else(|| CommandError::new("project.unknownExample").with("id", id))?;
        let (schematic, board) = shipped_examples::read(&folder, id)
            .ok_or_else(|| CommandError::new("project.unknownExample").with("id", id))??;
        state.ai.reset();
        return state.install(ProjectSession::create_in_with(
            &location,
            &name,
            &description,
            own_folder,
            schematic,
            board,
        )?);
    }
    // A board template brings its outline, holes and header.
    if let Some(found) = example.as_deref().and_then(tronic_library::template) {
        let template = found.map_err(|error| match error {
            tronic_library::TemplateError::Schematic(error) => CommandError::from(error),
            tronic_library::TemplateError::Board(error) => CommandError::from(error),
            tronic_library::TemplateError::MissingFootprint(id) => {
                CommandError::new("project.unknownExample").with("id", id)
            }
        })?;
        state.ai.reset();
        let mut schematic = template.schematic;
        if schematic.frame.is_none() {
            schematic.frame = frame::project_frame(&*locked(&state.data)?, today.as_deref())?;
            schematic = frame::into_frame(schematic)?;
        }
        return state.install(ProjectSession::create_in_with(
            &location,
            &name,
            &description,
            own_folder,
            schematic,
            template.board,
        )?);
    }
    if let Some(id) = example {
        return Err(CommandError::new("project.unknownExample").with("id", id));
    }
    let mut schematic = tronic_schematic::Schematic::default();
    // The frame chosen in the settings, filled from the user's details.
    if schematic.frame.is_none() {
        schematic.frame = frame::project_frame(&*locked(&state.data)?, today.as_deref())?;
        schematic = frame::into_frame(schematic)?;
    }
    // The outline chosen in the dialog, checked like a drawn one.
    let mut board = tronic_pcb::PcbEditor::default();
    if let Some(points) = outline {
        board.apply(tronic_pcb::PcbCommand::SetOutline { points })?;
    }
    state.ai.reset();
    state.install(ProjectSession::create_in_with(
        &location,
        &name,
        &description,
        own_folder,
        schematic,
        board.board().clone(),
    )?)
}

/// What an import brought: the new project and what was changed or left out.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportResult {
    /// "kicad" or "easyeda".
    source: &'static str,
    project: ProjectView,
    /// Translation keys with counts.
    notes: std::collections::BTreeMap<String, usize>,
    files: usize,
    sheets: usize,
    parts: usize,
    /// What came from the board file, if there was one.
    board: Option<BoardSummary>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BoardSummary {
    parts: usize,
    tracks: usize,
    vias: usize,
    zones: usize,
}

/// Makes a new project from a KiCad schematic and its sub-sheets, and from
/// the board next to it if there is one. The KiCad files are only read.
#[tauri::command(async)]
fn project_import_kicad(
    state: State<'_, AppState>,
    location: PathBuf,
    schematic: PathBuf,
    own_folder: bool,
) -> Result<ImportResult, CommandError> {
    if !location.is_absolute() {
        return Err(CommandError::new("settings.invalidDirectory"));
    }
    let extension = |path: &Path, wanted: &str| {
        path.extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case(wanted))
    };
    // A project file stands for the schematic of the same name.
    let schematic = if extension(&schematic, "kicad_pro") {
        schematic.with_extension("kicad_sch")
    } else {
        schematic
    };
    if !extension(&schematic, "kicad_sch") || !schematic.is_file() {
        return Err(CommandError::new("import.notKicadSchematic").with("path", schematic.display()));
    }
    let mut import = tronic_kicad::import_schematic(&schematic)
        .map_err(|error| CommandError::new("import.kicadFailed").with("detail", error))?;
    let mut notes = import.notes.0;
    let mut files = import.files.len();
    let mut board = None;
    let board_file = schematic.with_extension("kicad_pcb");
    if board_file.is_file() {
        match tronic_kicad::import_board(&board_file) {
            Ok(read) => {
                let mut read_board = read.board;
                tronic_kicad::adopt_board_footprints(&mut import.schematic, &read_board);
                let doc = &import.schematic;
                let netlist = tronic_schematic::Netlist::build(
                    doc,
                    &tronic_schematic::Connectivity::analyze(doc),
                );
                let adoption = tronic_kicad::adopt_schematic_nets(&mut read_board, &netlist);
                notes.extend(read.notes.0);
                if adoption.board_only > 0 {
                    notes.insert("boardOnly".to_owned(), adoption.board_only);
                }
                if adoption.differing_pads > 0 {
                    notes.insert("boardNetDiffers".to_owned(), adoption.differing_pads);
                }
                files += 1;
                board = Some(read_board);
            }
            Err(error) => {
                eprintln!("KiCad board not read: {error}");
                notes.insert("boardUnreadable".to_owned(), 1);
            }
        }
    }
    let name = schematic
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "KiCad".to_owned());
    let sheets = import.schematic.sheets.len();
    let parts = import
        .schematic
        .sheets
        .iter()
        .map(|sheet| sheet.components.len())
        .sum();
    let mut session =
        ProjectSession::create_in(&location, &name, "Imported from KiCad", own_folder)?;
    session.commit_schematic(import.schematic);
    let board = board.map(|board| {
        let summary = BoardSummary {
            parts: board.footprints.len(),
            tracks: board.tracks.len(),
            vias: board.vias.len(),
            zones: board.zones.len(),
        };
        session.commit_board(board);
        summary
    });
    session.save(SaveMode::IfUnchanged)?;
    state.ai.reset();
    let project = state.install(session)?;
    Ok(ImportResult {
        source: "kicad",
        project,
        notes,
        files,
        sheets,
        parts,
        board,
    })
}

/// Makes a new project from a schematic and a board exported from EasyEDA
/// Standard, or from one of them alone. With both, the parts take their
/// footprints from the board and the board takes the schematic's nets. A
/// board alone has its nets at the pads. The files are only read.
#[tauri::command(async)]
fn project_import_easyeda(
    state: State<'_, AppState>,
    location: PathBuf,
    files: Vec<PathBuf>,
    own_folder: bool,
) -> Result<ImportResult, CommandError> {
    if !location.is_absolute() {
        return Err(CommandError::new("settings.invalidDirectory"));
    }
    if files.is_empty() || files.len() > 2 {
        return Err(CommandError::new("import.easyedaTwice"));
    }
    let mut texts = Vec::with_capacity(files.len());
    for file in &files {
        let io_error = |error: std::io::Error| {
            CommandError::new("import.easyedaUnreadable")
                .with("path", file.display())
                .with("detail", error)
        };
        if std::fs::metadata(file).map_err(io_error)?.len() > tronic_easyeda::MAX_FILE_BYTES {
            return Err(CommandError::new("import.easyedaTooLarge"));
        }
        let text = std::fs::read_to_string(file).map_err(io_error)?;
        match tronic_easyeda::document_kind(&text) {
            Ok(tronic_easyeda::DocumentKind::Other(kind)) => {
                return Err(CommandError::new("import.notEasyedaDocument").with("kind", kind))
            }
            Ok(_) => {}
            Err(_) => {
                return Err(CommandError::new("import.notEasyeda").with("path", file.display()))
            }
        }
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        texts.push((name, text));
    }
    let borrowed: Vec<(&str, &str)> = texts
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let read = tronic_easyeda::import_project(&borrowed).map_err(|error| match error {
        tronic_easyeda::EasyedaError::Twice => CommandError::new("import.easyedaTwice"),
        tronic_easyeda::EasyedaError::Inconsistent(detail) => {
            CommandError::new("import.easyedaInconsistent").with("detail", detail)
        }
        tronic_easyeda::EasyedaError::Unsupported(kind)
        | tronic_easyeda::EasyedaError::NotBoard(kind)
        | tronic_easyeda::EasyedaError::NotSchematic(kind) => {
            CommandError::new("import.notEasyedaDocument").with("kind", kind)
        }
        tronic_easyeda::EasyedaError::NotEasyeda(detail) => {
            CommandError::new("import.easyedaInconsistent").with("detail", detail)
        }
    })?;
    let parts = read.parts();
    // The project is named after the schematic if there is one.
    let named_by = files
        .iter()
        .zip(&texts)
        .find(|(_, (_, text))| {
            tronic_easyeda::document_kind(text).ok()
                == Some(tronic_easyeda::DocumentKind::Schematic)
        })
        .map_or(&files[0], |(file, _)| file);
    let name = named_by
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "EasyEDA".to_owned());
    let sheets = read.schematic.as_ref().map_or(0, |doc| doc.sheets.len());
    let mut session =
        ProjectSession::create_in(&location, &name, "Imported from EasyEDA", own_folder)?;
    if let Some(schematic) = read.schematic {
        session.commit_schematic(schematic);
    }
    let board = read.board.map(|board| {
        let summary = BoardSummary {
            parts: board.footprints.len(),
            tracks: board.tracks.len(),
            vias: board.vias.len(),
            zones: board.zones.len(),
        };
        session.commit_board(board);
        summary
    });
    session.save(SaveMode::IfUnchanged)?;
    state.ai.reset();
    let project = state.install(session)?;
    Ok(ImportResult {
        source: "easyeda",
        project,
        notes: read.notes.0,
        files: files.len(),
        sheets,
        parts,
        board,
    })
}

const THEME_KEY: &str = "theme";
const THEMES: [&str; 3] = ["system", "dark", "light"];
const PROJECTS_DIRECTORY_KEY: &str = "projects_directory";
const OWN_FOLDER_KEY: &str = "project_own_folder";
const SAVE_ON_SWITCH_KEY: &str = "save_on_switch";
const SAVE_ON_SWITCH: [&str; 3] = ["auto", "ask", "off"];
/// Whether messages of other programs are translated by the AI provider:
/// "ask" until the user decided.
pub(crate) const TRANSLATE_KEY: &str = "translate_messages";
const TRANSLATE: [&str; 3] = ["ask", "yes", "no"];
/// The version of the limitation of liability the user confirmed.
const DISCLAIMER_KEY: &str = "disclaimer_accepted";
/// Editor tools as icons only or with their name.
const TOOL_LABELS_KEY: &str = "tool_labels";
const TOOL_LABELS: [&str; 2] = ["icons", "text"];

/// Grid and crosshair of the schematic and the board editor, one set of keys
/// each with the prefix `schematic_` or `pcb_`.
const EDITORS: [&str; 2] = ["schematic", "pcb"];
const GRID_UNITS: [&str; 2] = ["mil", "mm"];
const CROSSHAIRS: [&str; 2] = ["small", "full"];
/// Grid sizes in nanometres: 100, 50, 25, 10 and 5 mil, then millimetres.
const SCHEMATIC_GRIDS: [i64; 11] = [
    2_540_000, 1_270_000, 635_000, 254_000, 127_000, 2_500_000, 2_000_000, 1_000_000, 500_000,
    250_000, 100_000,
];
const PCB_GRIDS: [i64; 10] = [
    2_540_000, 1_270_000, 635_000, 254_000, 127_000, 1_000_000, 500_000, 250_000, 100_000, 50_000,
];

/// How an editor shows its grid and the crosshair.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EditorView {
    grid_unit: String,
    /// Grid size in nanometres.
    grid: i64,
    crosshair: String,
    crosshair_always: bool,
}

fn editor_grids(editor: &str) -> &'static [i64] {
    if editor == "pcb" {
        &PCB_GRIDS
    } else {
        &SCHEMATIC_GRIDS
    }
}

/// Whether `key` is an editor setting, and if so whether `value` is valid.
fn editor_setting_valid(key: &str, value: &str) -> Option<bool> {
    let (editor, name) = key.split_once('_')?;
    if !EDITORS.contains(&editor) {
        return None;
    }
    Some(match name {
        "grid_unit" => GRID_UNITS.contains(&value),
        "grid" => value
            .parse::<i64>()
            .is_ok_and(|grid| editor_grids(editor).contains(&grid)),
        "crosshair" => CROSSHAIRS.contains(&value),
        "crosshair_always" => value == "true" || value == "false",
        _ => return None,
    })
}

fn editor_view(data: &AppData, editor: &str) -> Result<EditorView, CommandError> {
    let key = |name: &str| format!("{editor}_{name}");
    let pick = |name: &str, allowed: &[&str], default: &str| -> Result<String, CommandError> {
        Ok(data
            .setting(&key(name))?
            .filter(|value| allowed.contains(&value.as_str()))
            .unwrap_or_else(|| default.to_owned()))
    };
    let grids = editor_grids(editor);
    // The schematic in mil on 50 mil, where every pin lies; the board in mm.
    let (unit, grid) = if editor == "pcb" {
        ("mm", 500_000)
    } else {
        ("mil", 1_270_000)
    };
    Ok(EditorView {
        grid_unit: pick("grid_unit", &GRID_UNITS, unit)?,
        grid: data
            .setting(&key("grid"))?
            .and_then(|value| value.parse::<i64>().ok())
            .filter(|value| grids.contains(value))
            .unwrap_or(grid),
        crosshair: pick("crosshair", &CROSSHAIRS, "small")?,
        crosshair_always: data.setting(&key("crosshair_always"))?.as_deref() != Some("false"),
    })
}

/// Settings of the application, with their defaults filled in.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    theme: String,
    /// Where new projects go; the default if none was chosen.
    projects_directory: Option<String>,
    default_projects_directory: Option<String>,
    own_folder: bool,
    save_on_switch: String,
    translate_messages: String,
    disclaimer_accepted: Option<String>,
    tool_labels: String,
    schematic: EditorView,
    pcb: EditorView,
}

fn default_projects_directory(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path()
        .document_dir()
        .ok()
        .map(|documents| documents.join("TronicCAD"))
}

#[tauri::command(async)]
fn settings_get(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Settings, CommandError> {
    let data = locked(&state.data)?;
    let stored = |key: &str, allowed: &[&str], default: &str| -> Result<String, CommandError> {
        Ok(data
            .setting(key)?
            .filter(|value| allowed.contains(&value.as_str()))
            .unwrap_or_else(|| default.to_owned()))
    };
    let default_directory = default_projects_directory(&app).map(|path| path.display().to_string());
    let chosen = data
        .setting(PROJECTS_DIRECTORY_KEY)?
        .filter(|value| Path::new(value).is_absolute());
    Ok(Settings {
        theme: stored(THEME_KEY, &THEMES, "system")?,
        projects_directory: chosen.or_else(|| default_directory.clone()),
        default_projects_directory: default_directory,
        own_folder: data.setting(OWN_FOLDER_KEY)?.as_deref() != Some("false"),
        save_on_switch: stored(SAVE_ON_SWITCH_KEY, &SAVE_ON_SWITCH, "auto")?,
        translate_messages: stored(TRANSLATE_KEY, &TRANSLATE, "ask")?,
        disclaimer_accepted: data.setting(DISCLAIMER_KEY)?,
        tool_labels: stored(TOOL_LABELS_KEY, &TOOL_LABELS, "icons")?,
        schematic: editor_view(&data, "schematic")?,
        pcb: editor_view(&data, "pcb")?,
    })
}

#[tauri::command(async)]
fn settings_set(
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> Result<(), CommandError> {
    let valid = match key.as_str() {
        THEME_KEY => THEMES.contains(&value.as_str()),
        SAVE_ON_SWITCH_KEY => SAVE_ON_SWITCH.contains(&value.as_str()),
        TRANSLATE_KEY => TRANSLATE.contains(&value.as_str()),
        TOOL_LABELS_KEY => TOOL_LABELS.contains(&value.as_str()),
        DISCLAIMER_KEY => !value.is_empty() && value.chars().all(|c| c.is_ascii_digit()),
        OWN_FOLDER_KEY => value == "true" || value == "false",
        // Empty returns to the default.
        PROJECTS_DIRECTORY_KEY => {
            if !value.is_empty() && !Path::new(&value).is_absolute() {
                return Err(CommandError::new("settings.invalidDirectory"));
            }
            true
        }
        _ => match editor_setting_valid(&key, &value) {
            Some(valid) => valid,
            None => return Err(CommandError::new("settings.unknown").with("key", &key)),
        },
    };
    if !valid {
        return Err(CommandError::new("settings.invalidValue").with("key", &key));
    }
    locked(&state.data)?.set_setting(&key, &value)?;
    Ok(())
}

/// The user's own details, all optional, kept only on this computer. They are
/// meant for the title block of drawing sheets and are never sent anywhere.
const USER_PROFILE_KEY: &str = "user_profile";
/// Longest value of one field, in characters.
const PROFILE_FIELD_MAX: usize = 200;

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct UserProfile {
    pub(crate) company: String,
    pub(crate) department: String,
    pub(crate) first_name: String,
    pub(crate) last_name: String,
    street: String,
    postal_code: String,
    city: String,
    country: String,
    email: String,
    phone: String,
}

impl UserProfile {
    fn fields(&self) -> [(&'static str, &str); 10] {
        [
            ("company", &self.company),
            ("department", &self.department),
            ("firstName", &self.first_name),
            ("lastName", &self.last_name),
            ("street", &self.street),
            ("postalCode", &self.postal_code),
            ("city", &self.city),
            ("country", &self.country),
            ("email", &self.email),
            ("phone", &self.phone),
        ]
    }

    /// Trimmed, or the first field that is too long or holds control characters.
    fn checked(self) -> Result<Self, CommandError> {
        for (name, value) in self.fields() {
            if value.chars().count() > PROFILE_FIELD_MAX || value.chars().any(char::is_control) {
                return Err(CommandError::new("settings.invalidValue").with("key", name));
            }
        }
        let trim = |value: String| value.trim().to_owned();
        Ok(Self {
            company: trim(self.company),
            department: trim(self.department),
            first_name: trim(self.first_name),
            last_name: trim(self.last_name),
            street: trim(self.street),
            postal_code: trim(self.postal_code),
            city: trim(self.city),
            country: trim(self.country),
            email: trim(self.email),
            phone: trim(self.phone),
        })
    }
}

/// The stored profile; a damaged entry is treated as empty rather than
/// blocking the settings.
pub(crate) fn stored_profile(data: &AppData) -> Result<UserProfile, CommandError> {
    Ok(data
        .setting(USER_PROFILE_KEY)?
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

#[tauri::command(async)]
fn profile_get(state: State<'_, AppState>) -> Result<UserProfile, CommandError> {
    stored_profile(&*locked(&state.data)?)
}

#[tauri::command(async)]
fn profile_set(
    state: State<'_, AppState>,
    profile: UserProfile,
) -> Result<UserProfile, CommandError> {
    let profile = profile.checked()?;
    let text = serde_json::to_string(&profile)
        .map_err(|_| CommandError::new("settings.invalidValue").with("key", "profile"))?;
    locked(&state.data)?.set_setting(USER_PROFILE_KEY, &text)?;
    Ok(profile)
}

/// Opens a project. One of an older version is only opened once the user agreed to
/// save it in the current format (`upgrade`, decided 14.12.2026); until then the
/// answer is `project.upgradeNeeded` and nothing changes, neither the file nor what
/// is open now. Not while unsaved work of this file waits to be recovered: that
/// choice comes first, and saving it writes the current format anyway.
#[tauri::command(async)]
fn project_open(
    state: State<'_, AppState>,
    path: PathBuf,
    upgrade: Option<bool>,
) -> Result<ProjectView, CommandError> {
    let (mut session, needed) = ProjectSession::open_checked(&path)?;
    let recovery = state
        .autosave
        .as_ref()
        .and_then(|store| store.recoverable_for(&path));
    let needed = needed.filter(|_| recovery.is_none());
    if let Some(needed) = needed {
        if upgrade != Some(true) {
            return Err(CommandError::new("project.upgradeNeeded")
                .with("from", needed.from)
                .with("to", needed.to));
        }
    }
    state.ai.reset();
    if recovery.is_none() {
        // Reopening from disk after declining to save discards the snapshot.
        state.forget_snapshot(&path);
    }
    // Overwrites the file; like every save, the one before stays as `.bak`.
    let upgraded = needed.map(|needed| UpgradeView {
        from: needed.from,
        to: needed.to,
        saved: session.upgrade_file().is_ok(),
    });
    let mut result = state.install(session)?;
    result.recovery = recovery;
    result.upgraded = upgraded;
    Ok(result)
}

#[tauri::command(async)]
fn recovery_list(state: State<'_, AppState>) -> Vec<RecoveryEntry> {
    state
        .autosave
        .as_ref()
        .map(AutosaveStore::recoverable)
        .unwrap_or_default()
}

#[tauri::command(async)]
fn project_recover(state: State<'_, AppState>, path: PathBuf) -> Result<ProjectView, CommandError> {
    state.ai.reset();
    let store = state
        .autosave
        .as_ref()
        .ok_or_else(|| CommandError::new("project.none"))?;
    state.install(store.recover(&path)?)
}

#[tauri::command(async)]
fn recovery_discard(state: State<'_, AppState>, path: PathBuf) -> Result<(), CommandError> {
    if let Some(store) = &state.autosave {
        store.discard(&path)?;
    }
    Ok(())
}

#[tauri::command(async)]
fn autosave_now(state: State<'_, AppState>) -> Result<Option<String>, CommandError> {
    state.autosave_tick()
}

#[tauri::command(async)]
fn project_update(
    state: State<'_, AppState>,
    name: String,
    description: String,
) -> Result<ProjectView, CommandError> {
    state.with_session(|session| {
        session.update_metadata(&name, &description)?;
        Ok(view(session))
    })
}

#[tauri::command(async)]
fn project_save(state: State<'_, AppState>, overwrite: bool) -> Result<ProjectView, CommandError> {
    let mode = if overwrite {
        SaveMode::Overwrite
    } else {
        SaveMode::IfUnchanged
    };
    state.with_session(|session| {
        session.save(mode)?;
        state.forget_snapshot(session.path());
        state.remember(session);
        Ok(view(session))
    })
}

/// A linked file that was not there, for the report.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MissingFileView {
    /// "datasheet" or "model".
    kind: tronic_project::archive::FileKind,
    link: String,
}

fn missing_view(missing: Vec<tronic_project::archive::MissingFile>) -> Vec<MissingFileView> {
    missing
        .into_iter()
        .map(|file| MissingFileView {
            kind: file.kind,
            link: file.link,
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ArchiveReport {
    path: PathBuf,
    /// Linked files besides the project file.
    files: usize,
    bytes: u64,
    missing: Vec<MissingFileView>,
}

/// Writes an archive of the open project as it is now, with every local file
/// it links to. The project file itself is not saved or changed.
#[tauri::command(async)]
fn project_archive(
    state: State<'_, AppState>,
    path: PathBuf,
) -> Result<ArchiveReport, CommandError> {
    if !path.is_absolute() {
        return Err(CommandError::new("settings.invalidDirectory"));
    }
    state.with_session(|session| {
        let summary = tronic_project::archive::write_archive(
            session.project(),
            session.schematic(),
            session.board(),
            session.path(),
            &path,
            concat!("TronicCAD ", env!("CARGO_PKG_VERSION")),
            time::OffsetDateTime::now_utc(),
        )?;
        Ok(ArchiveReport {
            path: path.clone(),
            files: summary.files,
            bytes: summary.bytes,
            missing: missing_view(summary.missing),
        })
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RestoreReport {
    project: ProjectView,
    files: usize,
    missing: Vec<MissingFileView>,
}

/// Restores an archive into a new folder in `location` and opens it.
#[tauri::command(async)]
fn project_restore_archive(
    state: State<'_, AppState>,
    archive: PathBuf,
    location: PathBuf,
) -> Result<RestoreReport, CommandError> {
    if !location.is_absolute() {
        return Err(CommandError::new("settings.invalidDirectory"));
    }
    let restored = tronic_project::archive::restore_archive(&archive, &location)?;
    state.ai.reset();
    let session = ProjectSession::open(&restored.path)?;
    let project = state.install(session)?;
    Ok(RestoreReport {
        project,
        files: restored.files,
        missing: missing_view(restored.missing),
    })
}

#[tauri::command(async)]
fn project_save_as(state: State<'_, AppState>, path: PathBuf) -> Result<ProjectView, CommandError> {
    state.with_session(|session| {
        let previous = session.path().to_owned();
        session.save_as(&path)?;
        state.forget_snapshot(&previous);
        state.remember(session);
        Ok(view(session))
    })
}

#[tauri::command(async)]
fn project_close(state: State<'_, AppState>) -> Result<(), CommandError> {
    state.ai.reset();
    let closed = locked(&state.session)?.take();
    if let Some(session) = closed {
        state.forget_snapshot(session.path());
    }
    Ok(())
}

/// The projects of the start page: the recently opened ones and the ones in
/// the projects folder of the settings, newest first, at most five.
#[tauri::command(async)]
fn recent_list(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<RecentView>, CommandError> {
    let (entries, folder) = {
        let data = locked(&state.data)?;
        let folder = data
            .setting(PROJECTS_DIRECTORY_KEY)?
            .filter(|value| Path::new(value).is_absolute())
            .map(PathBuf::from)
            .or_else(|| default_projects_directory(&app));
        (data.recent()?, folder)
    };
    // A project whose file is gone is not offered. It stays in the list, so a
    // network drive that is only offline brings it back once it is reachable.
    let recent = entries
        .into_iter()
        .filter(|entry| Path::new(&entry.path).is_file())
        .map(|entry| recent::Shown {
            at: OffsetDateTime::parse(&entry.opened_at, &Rfc3339)
                .unwrap_or(OffsetDateTime::UNIX_EPOCH),
            path: entry.path,
            name: entry.name,
            found: false,
        })
        .collect();
    let found = folder
        .map(|folder| recent::projects_in(&folder))
        .unwrap_or_default();
    Ok(recent::merge(recent, found)
        .into_iter()
        .map(|shown| RecentView {
            path: shown.path,
            name: shown.name,
            opened_at: rfc3339(shown.at),
            found: shown.found,
        })
        .collect())
}

#[tauri::command(async)]
fn recent_remove(state: State<'_, AppState>, path: String) -> Result<(), CommandError> {
    locked(&state.data)?.remove_recent(&path)?;
    Ok(())
}

#[tauri::command(async)]
fn language_get(state: State<'_, AppState>) -> Result<Option<String>, CommandError> {
    let stored = locked(&state.data)?.setting(LANGUAGE_KEY)?;
    Ok(stored.filter(|value| SUPPORTED_LANGUAGES.contains(&value.as_str())))
}

#[tauri::command(async)]
fn language_set(state: State<'_, AppState>, language: String) -> Result<(), CommandError> {
    if !SUPPORTED_LANGUAGES.contains(&language.as_str()) {
        return Err(CommandError::new("language.unsupported"));
    }
    locked(&state.data)?.set_setting(LANGUAGE_KEY, &language)?;
    Ok(())
}

fn open_app_data(directory: &Path) -> Result<AppData, Box<dyn std::error::Error>> {
    std::fs::create_dir_all(directory)?;
    Ok(AppData::open(&directory.join("troniccad.db"))?)
}

/// Runs the application until its window closes.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg_attr(not(debug_assertions), allow(unused_mut))]
    let mut context = tauri::generate_context!();
    // In development only: the web view does not honor this variable everywhere, and
    // the end-to-end tests reach the interface through what it asks for.
    #[cfg(debug_assertions)]
    if let Ok(arguments) = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS") {
        for window in &mut context.config_mut().app.windows {
            window.additional_browser_args = Some(format!(
                "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection {arguments}"
            ));
        }
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let directory = match std::env::var_os(DATA_DIR_VARIABLE) {
                Some(directory) => Ok(PathBuf::from(directory)),
                None => app.path().app_data_dir(),
            };
            let data_directory = directory.as_ref().ok().cloned();
            // Large and fetched again at any time, so not in the part of the profile
            // that Windows may copy between computers.
            let library_downloads = match std::env::var_os(DATA_DIR_VARIABLE) {
                Some(_) => data_directory.clone(),
                None => app.path().app_local_data_dir().ok(),
            }
            .map(|directory| directory.join("library-versions"));
            // An isolated data directory, as in tests, keeps the own library too.
            let home = if std::env::var_os(DATA_DIR_VARIABLE).is_some() {
                data_directory.clone()
            } else {
                app.path()
                    .document_dir()
                    .ok()
                    .map(|documents| documents.join("TronicCAD"))
            };
            let library_home = home
                .as_ref()
                .map(|base| base.join("Bibliotheken").join("Eigene"));
            let snippet_home = home.map(|base| base.join("Snippets"));
            let (data, settings_persistent, autosave) = match directory {
                Ok(directory) => {
                    let autosave = AutosaveStore::open(&directory.join("autosave"))
                        .map_err(|error| eprintln!("autosave unavailable: {error}"))
                        .ok();
                    match open_app_data(&directory) {
                        Ok(data) => (data, true, autosave),
                        Err(error) => {
                            eprintln!("settings database unavailable: {error}");
                            (AppData::in_memory()?, false, autosave)
                        }
                    }
                }
                // The application stays usable; the interface shows warnings.
                Err(error) => {
                    eprintln!("data directory unavailable: {error}");
                    (AppData::in_memory()?, false, None)
                }
            };
            app.manage(AppState {
                session: Mutex::new(None),
                data: Mutex::new(data),
                links: Mutex::new(()),
                settings_persistent,
                autosave,
                route_cancel: AtomicBool::new(false),
                route_proposal: Mutex::new(None),
                ai: ai::AiState::default(),
                update: update::UpdateState::default(),
                sources: sources::SourcesState::default(),
                base: base_library::BaseState::new(library_downloads),
                library_download: library_download::LibraryDownloadState::default(),
                library_home,
                snippet_home,
                data_directory,
            });
            update::start_checking(app.handle().clone());
            sources::refresh_outdated(app.handle());
            base_library::start(app.handle());
            if let Err(error) = own_library::migrate(&app.state::<AppState>()) {
                eprintln!("own library not taken over: {error:?}");
            }
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(AUTOSAVE_INTERVAL);
                let event = match handle.state::<AppState>().autosave_tick() {
                    Ok(None) => continue,
                    Ok(Some(saved_at)) => AutosaveEvent {
                        saved_at: Some(saved_at),
                        error: None,
                    },
                    Err(error) => AutosaveEvent {
                        saved_at: None,
                        error: Some(error),
                    },
                };
                let _ = handle.emit("autosave", event);
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            support_info,
            open_donation,
            open_download_page,
            extensions::extensions_list,
            extensions::extensions_trust,
            extensions::extensions_untrust,
            extensions::extensions_run,
            extensions::extensions_open_folder,
            extensions::third_party_components,
            extensions::third_party_notices,
            extensions::own_license,
            project_create,
            project_open,
            project_update,
            project_save,
            project_save_as,
            project_close,
            project_recover,
            recovery_list,
            recovery_discard,
            autosave_now,
            recent_list,
            recent_remove,
            language_get,
            language_set,
            settings_get,
            project_import_kicad,
            project_import_easyeda,
            project_archive,
            project_restore_archive,
            settings_set,
            profile_get,
            profile_set,
            frame::frame_profile_values,
            frame::frame_default_get,
            frame::frame_default_set,
            schematic::schematic_view,
            schematic::schematic_apply,
            schematic::schematic_undo,
            schematic::schematic_redo,
            schematic::schematic_erc,
            schematic::schematic_netlist,
            schematic::schematic_export_netlist,
            schematic::schematic_net_of,
            schematic::library_list,
            pcb::pcb_view,
            pcb::pcb_apply,
            pcb::pcb_graphic_from_svg,
            snippets::snippets_folder,
            snippets::snippets_set_folder,
            snippets::snippets_list,
            snippets::snippet_save,
            snippets::snippet_rename,
            snippets::snippet_delete,
            snippets::snippet_place,
            pcb::pcb_undo,
            pcb::pcb_redo,
            pcb::pcb_sync,
            pcb::pcb_drc,
            pcb::pcb_readiness,
            pcb::pcb_export_step,
            prices::prices_setup,
            prices::prices_configure,
            prices::prices_consent,
            prices::prices_bom,
            prices::prices_fetch,
            sim::view3d_load_kicad_models,
            profiles::profile_list,
            profiles::pcb_profile_preview,
            profiles::pcb_profile_apply,
            profiles::profile_save_own,
            profiles::profile_import,
            profiles::profile_export,
            profiles::profile_delete,
            pcb::pcb_gerber_preview,
            pcb::pcb_export,
            pcb::library_footprints,
            pcb::library_package_choices,
            pcb::pcb_footprint_alternatives,
            pcb::pcb_swap_footprint,
            pcb::pcb_part,
            pcb::pcb_edit_part,
            schematic::datasheet_open,
            own_library::own_library_list,
            own_library::own_library_save,
            editors::symbol_editor_list,
            editors::symbol_editor_load,
            editors::symbol_editor_save,
            editors::symbol_editor_delete,
            editors::footprint_editor_list,
            editors::footprint_editor_load,
            editors::footprint_editor_save,
            editors::footprint_editor_delete,
            editors::footprint_editor_group,
            editors::footprint_editor_preview,
            editors::assign_libraries,
            editors::assign_footprints,
            editors::assign_parts,
            editors::assign_apply,
            editors::assign_similar,
            editors::assign_adopt,
            adopt::adopt_symbol,
            adopt::adopt_footprint,
            datasheet_files::datasheet_overview,
            datasheet_files::datasheet_assign,
            datasheet_files::datasheet_suggestions,
            library_care::library_check,
            library_care::library_changes,
            library_care::library_changes_apply,
            migration::migration_count,
            migration::migration_plan,
            migration::migration_check,
            migration::migration_apply,
            own_library::own_library_delete,
            own_library::own_library_import,
            report::report_open,
            own_library::own_library_export,
            own_library::own_library_info,
            own_library::own_library_set_path,
            own_library::libraries_writable,
            own_library::libraries_create,
            own_library::library_open_folder,
            own_library::footprint_template,
            own_library::footprint_check,
            own_library::package_preview,
            frame::schematic_frame,
            frame::schematic_frame_settings,
            frame::frame_preview,
            frame::frame_logo_load,
            frame::frame_templates,
            frame::frame_new,
            frame::frame_template_save,
            frame::frame_template_load,
            frame::export_pdf,
            share::share_settings,
            share::share_set_settings,
            share::share_preview,
            share::share_submit,
            share::share_submissions,
            share::share_refresh,
            share::share_withdraw,
            own_library::datasheet_store,
            sources::sources_list,
            sources::sources_detect,
            sources::sources_add,
            sources::sources_inspect,
            sources::sources_remove,
            sources::sources_reindex,
            sources::sources_licenses,
            base_library::base_library_view,
            base_library::base_library_groups,
            base_library::base_library_group,
            sources::library_search,
            sources::library_source_symbol,
            sources::library_source_libraries,
            sources::library_source_browse,
            pcb::pcb_route_start,
            pcb::pcb_route_cancel,
            pcb::pcb_route_accept,
            pcb::pcb_route_discard,
            sim::sim_prepare,
            sim::sim_run,
            sim::sim_save_text,
            sim::view3d_scene,
            sim::view3d_import_model,
            ai::ai_settings,
            ai::ai_set_provider,
            ai::ai_set_key,
            ai::ai_delete_key,
            ai::ai_status,
            ai::ai_analysis,
            ai::ai_prepare,
            ai::ai_send,
            ai::ai_cancel,
            ai::ai_apply,
            ai::ai_discard,
            ai::ai_translate,
            datasheet::part_datasheet_open,
            datasheet::part_datasheet_prepare,
            datasheet::part_datasheet_send,
            datasheet::part_datasheet_pinouts,
            cloud::cloud_overview,
            cloud::cloud_set_device,
            cloud::cloud_add_target,
            cloud::cloud_account,
            cloud::cloud_remove_target,
            cloud::cloud_links,
            cloud::cloud_link,
            cloud::cloud_unlink,
            cloud::cloud_sync,
            cloud::cloud_resolve,
            cloud::cloud_versions,
            cloud::cloud_compare,
            cloud::cloud_restore,
            cloud::team_call,
            cloud::team_clone,
            update::update_status,
            update::update_set_channel,
            update::update_set_automatic,
            update::update_check,
            update::update_download,
            update::update_install,
            update::update_confirm,
            library_download::library_download_status,
            library_download::library_download_check,
            library_download::library_download_install,
            library_download::library_download_cancel,
        ])
        .run(context)?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod profile_tests {
    use super::{download_page, editor_setting_valid, editor_view, UserProfile};
    use tronic_appdata::AppData;

    #[test]
    fn the_download_page_is_the_fixed_github_release_page() {
        for language in ["de-DE", "en-US", "zh-CN", "https://evil.example"] {
            // Whatever the interface sends, nothing else is opened.
            assert_eq!(
                download_page(language),
                "https://github.com/Tronic3D/TronicCAD/releases/latest"
            );
        }
    }

    #[test]
    fn editor_settings_take_only_known_values() {
        assert_eq!(
            editor_setting_valid("schematic_grid", "1270000"),
            Some(true)
        );
        assert_eq!(editor_setting_valid("schematic_grid", "50000"), Some(false));
        assert_eq!(editor_setting_valid("pcb_grid", "50000"), Some(true));
        assert_eq!(editor_setting_valid("pcb_grid_unit", "inch"), Some(false));
        assert_eq!(editor_setting_valid("pcb_crosshair", "full"), Some(true));
        assert_eq!(
            editor_setting_valid("schematic_crosshair_always", "ja"),
            Some(false)
        );
        assert_eq!(editor_setting_valid("schematic_colour", "red"), None);
        assert_eq!(editor_setting_valid("gerber_grid", "1"), None);
        let data = AppData::in_memory().unwrap();
        let schematic = editor_view(&data, "schematic").unwrap();
        assert_eq!(
            (schematic.grid_unit.as_str(), schematic.grid),
            ("mil", 1_270_000)
        );
        assert!(schematic.crosshair_always);
        let pcb = editor_view(&data, "pcb").unwrap();
        assert_eq!((pcb.grid_unit.as_str(), pcb.grid), ("mm", 500_000));
        // A grid of the other editor's list is not taken.
        data.set_setting("schematic_grid", "50000").unwrap();
        data.set_setting("schematic_crosshair_always", "false")
            .unwrap();
        let schematic = editor_view(&data, "schematic").unwrap();
        assert_eq!(schematic.grid, 1_270_000);
        assert!(!schematic.crosshair_always);
    }

    #[test]
    fn the_profile_is_trimmed_and_all_fields_are_optional() {
        let profile = UserProfile {
            company: "  Muster GmbH ".into(),
            city: "Berlin".into(),
            ..UserProfile::default()
        }
        .checked()
        .unwrap();
        assert_eq!(profile.company, "Muster GmbH");
        assert_eq!(profile.city, "Berlin");
        assert_eq!(profile.first_name, "");
        assert!(UserProfile::default().checked().is_ok());
    }

    #[test]
    fn a_too_long_field_or_a_control_character_is_refused() {
        let long = UserProfile {
            street: "x".repeat(201),
            ..UserProfile::default()
        };
        let error = long.checked().unwrap_err();
        assert_eq!(error.code, "settings.invalidValue");
        let broken = UserProfile {
            last_name: "Muster\nmann".into(),
            ..UserProfile::default()
        };
        assert!(broken.checked().is_err());
    }

    #[test]
    fn missing_fields_in_a_stored_profile_are_empty() {
        let profile: UserProfile = serde_json::from_str(r#"{"company":"A"}"#).unwrap();
        assert_eq!(profile.company, "A");
        assert_eq!(profile.phone, "");
    }
}
