//! Tauri commands of the board editor and manufacturing export.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use tronic_drc::Violation;
use tronic_library::{alternatives, chip_size, mount_of, package_choices, Mount, PackageChoice};
use tronic_pcb::{board_view, compare_with_netlist, BoardView, Deviation, PcbCommand, SyncReport};
use tronic_project::{store, ProjectSession};
use tronic_router::{route_proposals, Proposal, RouteOptions};
use tronic_schematic::ElementId;

use crate::error::CommandError;
use crate::{locked, AppState};

/// Longest time the router runs before it returns what it has.
const ROUTE_TIME_LIMIT: Duration = Duration::from_secs(120);

#[derive(Serialize)]
pub struct PcbView {
    board: BoardView,
    deviations: Vec<Deviation>,
    can_undo: bool,
    can_redo: bool,
    dirty: bool,
}

fn view(session: &ProjectSession) -> PcbView {
    PcbView {
        board: board_view(session.board()),
        deviations: compare_with_netlist(session.board(), &session.netlist()),
        can_undo: session.pcb_can_undo(),
        can_redo: session.pcb_can_redo(),
        dirty: session.is_dirty(),
    }
}

#[tauri::command(async)]
pub fn pcb_view(state: State<'_, AppState>) -> Result<PcbView, CommandError> {
    state.with_session(|session| Ok(view(session)))
}

#[derive(Serialize)]
pub struct PcbApplyResult {
    view: PcbView,
    created: Vec<ElementId>,
}

impl PcbApplyResult {
    pub(crate) fn new(session: &ProjectSession, created: Vec<ElementId>) -> Self {
        Self {
            view: view(session),
            created,
        }
    }
}

/// Reads an SVG file as a filled graphic `width` nanometres wide, centred on
/// the origin, for placing with `add_drawing`. Changes nothing on the board.
#[tauri::command(async)]
pub fn pcb_graphic_from_svg(
    path: PathBuf,
    width: i64,
) -> Result<Vec<tronic_pcb::zones::FillShape>, CommandError> {
    let io = |error: std::io::Error| {
        CommandError::new("pcb.graphic.io")
            .with("path", path.display())
            .with("detail", error)
    };
    if std::fs::metadata(&path).map_err(io)?.len() > tronic_pcb::graphic::MAX_SVG_BYTES as u64 {
        return Err(tronic_pcb::GraphicError::TooLarge.into());
    }
    let bytes = std::fs::read(&path).map_err(io)?;
    Ok(tronic_pcb::svg_shapes(&bytes, width)?)
}

#[tauri::command(async)]
pub fn pcb_apply(
    state: State<'_, AppState>,
    command: PcbCommand,
) -> Result<PcbApplyResult, CommandError> {
    state.with_session(|session| {
        let applied = session.apply_pcb(command)?;
        Ok(PcbApplyResult {
            view: view(session),
            created: applied.created,
        })
    })
}

#[tauri::command(async)]
pub fn pcb_undo(state: State<'_, AppState>) -> Result<PcbView, CommandError> {
    state.with_session(|session| {
        session.undo_pcb()?;
        Ok(view(session))
    })
}

#[tauri::command(async)]
pub fn pcb_redo(state: State<'_, AppState>) -> Result<PcbView, CommandError> {
    state.with_session(|session| {
        session.redo_pcb()?;
        Ok(view(session))
    })
}

#[derive(Serialize)]
pub struct PcbSyncResult {
    view: PcbView,
    report: SyncReport,
}

#[tauri::command(async)]
pub fn pcb_sync(state: State<'_, AppState>) -> Result<PcbSyncResult, CommandError> {
    let find = crate::sources::finder(&state)?;
    state.with_session(|session| {
        let report = session.sync_board(&find);
        Ok(PcbSyncResult {
            view: view(session),
            report,
        })
    })
}

#[tauri::command(async)]
pub fn pcb_drc(state: State<'_, AppState>) -> Result<Vec<Violation>, CommandError> {
    state.with_session(|session| Ok(tronic_drc::check(session.board())))
}

/// The check list before ordering (N1). It changes nothing.
#[tauri::command(async)]
pub fn pcb_readiness(state: State<'_, AppState>) -> Result<tronic_readiness::Report, CommandError> {
    state.with_session(|session| Ok(readiness(session)))
}

fn readiness(session: &ProjectSession) -> tronic_readiness::Report {
    tronic_readiness::check(session.schematic(), session.board(), &session.netlist())
}

/// A note in the package naming the manufacturer profile the rules came
/// from, and whether they were changed by hand afterwards.
fn profile_note(report: &tronic_readiness::Report, project: &str) -> Option<tronic_fab::FabFile> {
    let note = report.profile.as_ref()?;
    let applied = &note.applied;
    let json = serde_json::json!({
        "format": "troniccad-profile",
        "format_version": 1,
        "id": applied.id,
        "name": applied.name,
        "manufacturer": applied.manufacturer,
        "source": applied.source,
        "retrieved": applied.retrieved,
        "revision": applied.revision,
        "builtin": applied.builtin,
        "reviewed": applied.reviewed,
        "changed_by_hand": note.changed,
        "note": "The manufacturer's own limits are authoritative and can change.",
    });
    Some(tronic_fab::FabFile {
        name: format!("{}-profile.json", tronic_fab::file_base(project)),
        content: format!(
            "{json:#}
"
        ),
    })
}

/// A note in the package naming the lines of the check list that were open
/// when the files were made, so that it is clear later that this was known.
/// None when every line was green.
fn readiness_note(report: &tronic_readiness::Report, project: &str) -> Option<tronic_fab::FabFile> {
    let open = report.open();
    if open.is_empty() {
        return None;
    }
    let lines: Vec<serde_json::Value> = open
        .iter()
        .map(|(id, status)| serde_json::json!({ "check": id, "status": status }))
        .collect();
    let note = serde_json::json!({
        "format": "troniccad-readiness",
        "format_version": 1,
        "exported_despite_open_checks": lines,
    });
    Some(tronic_fab::FabFile {
        name: format!("{}-readiness.json", tronic_fab::file_base(project)),
        content: format!(
            "{note:#}
"
        ),
    })
}

/// The manufacturing files as the export would write them, read back with
/// TronicCAD's own reader, and where they differ from the board (N3).
#[derive(Serialize)]
pub struct GerberPreview {
    layers: Vec<tronic_gerber::Layer>,
    mismatches: Vec<tronic_gerber::Mismatch>,
}

#[tauri::command(async)]
pub fn pcb_gerber_preview(state: State<'_, AppState>) -> Result<GerberPreview, CommandError> {
    state.with_session(|session| {
        let name = session.project().name.clone();
        let layers: Vec<tronic_gerber::Layer> = tronic_fab::generate(session.board(), &name)
            .iter()
            .filter(|file| file.name.ends_with(".gbr") || file.name.ends_with(".drl"))
            .map(|file| tronic_gerber::read_file(&file.name, &file.content))
            .collect();
        let mismatches = tronic_gerber::compare(session.board(), &layers);
        Ok(GerberPreview { layers, mismatches })
    })
}

/// How the manufacturing files are written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FabPackage {
    /// Each file on its own in the folder.
    #[default]
    Files,
    /// One ZIP archive, readable on every system and by every manufacturer.
    Zip,
    /// One gzip-compressed tar archive, usual on macOS and Linux.
    TarGz,
}

#[derive(Debug, Serialize)]
pub struct FabExport {
    /// The manufacturing files, also when they are packed.
    files: Vec<String>,
    /// The name of the archive in the folder, when packed.
    archive: Option<String>,
}

/// The time of the archive entries: now, in UTC.
fn now() -> time::OffsetDateTime {
    time::OffsetDateTime::now_utc()
}

/// Packs the files, or writes them on their own.
fn write_fab(
    directory: &std::path::Path,
    project: &str,
    files: Vec<tronic_fab::FabFile>,
    package: FabPackage,
) -> Result<FabExport, CommandError> {
    let names: Vec<String> = files.iter().map(|file| file.name.clone()).collect();
    let packed = |error: String| CommandError::new("pcb.exportPack").with("detail", error);
    let archive = match package {
        FabPackage::Files => {
            for file in &files {
                store::replace_atomic(&directory.join(&file.name), file.content.as_bytes())?;
            }
            None
        }
        FabPackage::Zip => {
            let at = now();
            let mut zip = tronic_project::zip::ZipWriter::new((
                u16::try_from(at.year()).unwrap_or(1980),
                u8::from(at.month()),
                at.day(),
                at.hour(),
                at.minute(),
                at.second(),
            ));
            for file in &files {
                zip.add(&file.name, file.content.as_bytes())
                    .map_err(|error| packed(error.to_string()))?;
            }
            let bytes = zip.finish().map_err(|error| packed(error.to_string()))?;
            let name = format!("{}-gerber.zip", tronic_fab::file_base(project));
            store::replace_atomic(&directory.join(&name), &bytes)?;
            Some(name)
        }
        FabPackage::TarGz => {
            let entries: Vec<(String, Vec<u8>)> = files
                .into_iter()
                .map(|file| (file.name, file.content.into_bytes()))
                .collect();
            let modified = u64::try_from(now().unix_timestamp()).unwrap_or(0);
            let bytes = tronic_project::tar::tar_gz(&entries, modified)
                .map_err(|error| packed(error.to_string()))?;
            let name = format!("{}-gerber.tar.gz", tronic_fab::file_base(project));
            store::replace_atomic(&directory.join(&name), &bytes)?;
            Some(name)
        }
    };
    Ok(FabExport {
        files: names,
        archive,
    })
}

impl From<tronic_step::StepError> for CommandError {
    fn from(error: tronic_step::StepError) -> Self {
        error
            .params()
            .into_iter()
            .fold(CommandError::new(error.code()), |e, (key, value)| {
                e.with(key, value)
            })
    }
}

/// Writes the board with its holes and parts as a STEP file for enclosure CAD.
#[tauri::command(async)]
pub fn pcb_export_step(
    state: State<'_, AppState>,
    path: PathBuf,
) -> Result<tronic_step::Summary, CommandError> {
    let stamp = time::OffsetDateTime::now_utc()
        .replace_nanosecond(0)
        .ok()
        .and_then(|now| {
            now.format(&time::format_description::well_known::Rfc3339)
                .ok()
        })
        .unwrap_or_default();
    let (bytes, summary) = state.with_session(|session| {
        let name = session.project().name.clone();
        Ok(tronic_step::write(session.board(), &name, &stamp)?)
    })?;
    store::write_atomic(&path, &bytes)?;
    Ok(summary)
}

/// Writes all manufacturing files, on their own or packed into one archive.
#[tauri::command(async)]
pub fn pcb_export(
    state: State<'_, AppState>,
    directory: PathBuf,
    package: Option<FabPackage>,
) -> Result<FabExport, CommandError> {
    state.with_session(|session| {
        let name = session.project().name.clone();
        let mut files = tronic_fab::generate(session.board(), &name);
        let report = readiness(session);
        files.extend(readiness_note(&report, &name));
        files.extend(profile_note(&report, &name));
        write_fab(&directory, &name, files, package.unwrap_or_default())
    })
}

#[derive(Serialize)]
pub struct FootprintEntry {
    id: String,
    name: String,
    mount: Mount,
    /// Chip size such as "0805", for chip parts.
    size: Option<String>,
    /// Numbered pads, each number once, to compare with the pins of a symbol.
    pads: usize,
}

fn entry(footprint: &tronic_pcb::FootprintDef) -> FootprintEntry {
    let numbers: std::collections::BTreeSet<&str> = footprint
        .pads
        .iter()
        .map(|pad| pad.number.as_str())
        .filter(|number| !number.is_empty())
        .collect();
    FootprintEntry {
        id: footprint.id.clone(),
        name: footprint.name.clone(),
        mount: mount_of(footprint),
        size: chip_size(&footprint.id).map(str::to_owned),
        pads: numbers.len(),
    }
}

/// The footprints to choose from by name: the user's own and those of the
/// TronicCAD library (the base library that comes with the program). The
/// generated built-in footprints are no longer offered; projects that use
/// them keep their copies.
#[tauri::command(async)]
pub fn library_footprints(state: State<'_, AppState>) -> Vec<FootprintEntry> {
    let own = crate::own_library::load(&state)
        .map(|library| library.footprints)
        .unwrap_or_default();
    let mut list: Vec<FootprintEntry> = own.iter().map(entry).collect();
    if let Some(base) = crate::base_library::index(&state) {
        list.extend(base.index.footprints().map(base_entry));
    }
    list
}

/// A footprint of the base library in a list, from its index entry.
fn base_entry(footprint: &tronic_kicad::FootprintEntry) -> FootprintEntry {
    FootprintEntry {
        id: crate::base_library::id(&footprint.name),
        name: footprint.name.clone(),
        mount: match footprint.mount() {
            Some(tronic_kicad::Mount::Smd) => Mount::Smd,
            Some(tronic_kicad::Mount::Tht) => Mount::Tht,
            _ => Mount::Mechanical,
        },
        size: None,
        pads: footprint.pads.len(),
    }
}

/// The chip sizes and the through-hole package a symbol can be placed in.
#[tauri::command(async)]
pub fn library_package_choices(symbol: String) -> Vec<PackageChoice> {
    package_choices(&symbol)
}

/// The footprints a placed part can change to, its current one included.
#[tauri::command(async)]
pub fn pcb_footprint_alternatives(
    state: State<'_, AppState>,
    reference: String,
) -> Result<Vec<FootprintEntry>, CommandError> {
    let own = crate::own_library::load(&state)?.footprints;
    let base = crate::base_library::index(&state);
    state.with_session(|session| {
        let (_, _, symbol) = session
            .component_by_reference(&reference)
            .ok_or_else(|| CommandError::new("schematic.unknownElement"))?;
        let instance = session
            .board()
            .footprints
            .iter()
            .find(|instance| instance.reference == reference)
            .ok_or_else(|| CommandError::new("schematic.unknownElement"))?;
        let Some(current) = session.board().footprint_defs.get(&instance.footprint) else {
            return Ok(Vec::new());
        };
        // Own footprints first, then those of the TronicCAD library.
        let mut list: Vec<FootprintEntry> = alternatives(symbol, current, &own)
            .into_iter()
            .map(entry)
            .collect();
        if let Some(base) = &base {
            // Pad numbers each once, unnumbered pads such as holes left out, as
            // the index counts them.
            let pads = current
                .pads
                .iter()
                .map(|pad| pad.number.as_str())
                .filter(|number| !number.is_empty())
                .collect::<std::collections::BTreeSet<_>>()
                .len();
            list.extend(
                crate::base_library::alternatives(base, symbol, &current.id, pads)
                    .into_iter()
                    .map(base_entry),
            );
        }
        // The current footprint is always there, also one that is no longer
        // offered (a built-in footprint of an older project).
        if !list.iter().any(|choice| choice.id == current.id) {
            list.insert(0, entry(current));
        }
        Ok(list)
    })
}

/// Gives a placed part another footprint, in the schematic and on the board.
#[tauri::command(async)]
pub fn pcb_swap_footprint(
    state: State<'_, AppState>,
    reference: String,
    footprint: String,
) -> Result<PcbSyncResult, CommandError> {
    let find = crate::sources::finder(&state)?;
    if find(&footprint).is_none() {
        return Err(CommandError::new("pcb.unknownFootprint").with("footprint", &footprint));
    }
    state.with_session(|session| {
        let report = session.swap_footprint(&reference, &footprint, &find)?;
        Ok(PcbSyncResult {
            view: view(session),
            report,
        })
    })
}

/// A placed part as the board editor shows it in its properties: the part
/// in the schematic, where its data lives, and its symbol.
#[derive(Serialize)]
pub struct PartView {
    sheet: u64,
    component: tronic_schematic::Component,
    symbol: tronic_schematic::SymbolDef,
}

/// The schematic part behind a part on the board; None for parts that
/// belong to the board alone, such as mounting holes.
#[tauri::command(async)]
pub fn pcb_part(
    state: State<'_, AppState>,
    reference: String,
) -> Result<Option<PartView>, CommandError> {
    state.with_session(|session| {
        let Some((sheet, id, symbol)) = session.component_by_reference(&reference) else {
            return Ok(None);
        };
        let symbol = symbol.clone();
        let component = session
            .schematic()
            .sheets
            .iter()
            .find(|item| item.id == sheet)
            .and_then(|item| item.components.iter().find(|part| part.id == id))
            .cloned();
        Ok(component.map(|component| PartView {
            sheet,
            component,
            symbol,
        }))
    })
}

/// Changes a placed part from the board editor: reference and value,
/// footprint, datasheet or the place of its texts in the schematic.
#[tauri::command(async)]
pub fn pcb_edit_part(
    state: State<'_, AppState>,
    reference: String,
    edit: tronic_project::PartEdit,
) -> Result<PcbSyncResult, CommandError> {
    if let tronic_project::PartEdit::Footprint {
        footprint: Some(footprint),
    } = &edit
    {
        let find = crate::sources::finder(&state)?;
        if find(footprint).is_none() {
            return Err(CommandError::new("pcb.unknownFootprint").with("footprint", footprint));
        }
    }
    let find = crate::sources::finder(&state)?;
    state.with_session(|session| {
        let report = session.edit_part(&reference, edit, &find)?;
        Ok(PcbSyncResult {
            view: view(session),
            report,
        })
    })
}

#[derive(Clone, Serialize)]
struct RouteProgress {
    done: usize,
    total: usize,
}

/// Routes outside the session lock, so that the application stays responsive,
/// and keeps the board state the proposal belongs to.
#[tauri::command(async)]
pub fn pcb_route_start(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<Proposal>, CommandError> {
    // Before waiting for the session: autosave can hold it for a while, and a
    // cancel arriving during that wait must not be wiped out.
    state.route_cancel.store(false, Ordering::Relaxed);
    let board = state.with_session(|session| Ok(session.board().clone()))?;
    let progress = |done: usize, total: usize| {
        let _ = app.emit("router-progress", RouteProgress { done, total });
    };
    let proposals = route_proposals(
        &board,
        &RouteOptions {
            time_limit: ROUTE_TIME_LIMIT,
            cancel: &state.route_cancel,
            progress: &progress,
        },
    )?;
    let results = proposals.iter().map(|p| p.result.clone()).collect();
    *locked(&state.route_proposal)? = Some((board, results));
    Ok(proposals)
}

#[tauri::command(async)]
pub fn pcb_route_cancel(state: State<'_, AppState>) {
    state.route_cancel.store(true, Ordering::Relaxed);
}

/// Applies the proposal as one undo step, if the board has not changed since.
#[tauri::command(async)]
/// Takes over one of the proposals of the last router run, by its place in
/// the list, as one undo step.
pub fn pcb_route_accept(
    state: State<'_, AppState>,
    index: usize,
) -> Result<PcbApplyResult, CommandError> {
    let (board, mut results) = locked(&state.route_proposal)?
        .take()
        .ok_or_else(|| CommandError::new("pcb.noProposal"))?;
    if index >= results.len() {
        return Err(CommandError::new("pcb.noProposal"));
    }
    let chosen = results.swap_remove(index);
    state.with_session(|session| {
        if *session.board() != board {
            return Err(CommandError::new("pcb.routeStale"));
        }
        let applied = session.apply_pcb(PcbCommand::AddRoutes {
            tracks: chosen.tracks,
            vias: chosen.vias,
        })?;
        Ok(PcbApplyResult {
            view: view(session),
            created: applied.created,
        })
    })
}

#[tauri::command(async)]
pub fn pcb_route_discard(state: State<'_, AppState>) -> Result<(), CommandError> {
    *locked(&state.route_proposal)? = None;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn files() -> Vec<tronic_fab::FabFile> {
        ["copper-l1-top.gbr", "bom.csv"]
            .into_iter()
            .map(|suffix| tronic_fab::FabFile {
                name: format!("Mein_Board-{suffix}"),
                content: format!("content of {suffix}"),
            })
            .collect()
    }

    #[test]
    fn open_checks_are_noted_in_the_package_and_a_clean_board_gets_no_note() {
        // An empty board has no outline: the check list is not green.
        let report = tronic_readiness::check(
            &tronic_schematic::Schematic::default(),
            &tronic_pcb::Board::default(),
            &tronic_schematic::Netlist::default(),
        );
        let note = readiness_note(&report, "Mein Board").unwrap();
        assert_eq!(note.name, "Mein_Board-readiness.json");
        let json: serde_json::Value = serde_json::from_str(&note.content).unwrap();
        assert_eq!(json["format"], "troniccad-readiness");
        let open = json["exported_despite_open_checks"].as_array().unwrap();
        assert!(open
            .iter()
            .any(|line| line["check"] == "outline" && line["status"] == "error"));

        let green = tronic_readiness::Report {
            checks: Vec::new(),
            profile: None,
        };
        assert!(readiness_note(&green, "Mein Board").is_none());
    }

    #[test]
    fn manufacturing_files_are_written_on_their_own_or_packed() {
        let folder = tempfile::tempdir().unwrap();
        let loose = write_fab(folder.path(), "Mein Board", files(), FabPackage::Files).unwrap();
        assert_eq!(loose.archive, None);
        assert!(folder.path().join("Mein_Board-bom.csv").is_file());

        let folder = tempfile::tempdir().unwrap();
        let zipped = write_fab(folder.path(), "Mein Board", files(), FabPackage::Zip).unwrap();
        assert_eq!(zipped.archive.as_deref(), Some("Mein_Board-gerber.zip"));
        assert_eq!(zipped.files.len(), 2);
        let listed: Vec<_> = std::fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(listed, ["Mein_Board-gerber.zip"], "only the archive");
        let bytes = std::fs::read(folder.path().join("Mein_Board-gerber.zip")).unwrap();
        let reader = tronic_project::zip::ZipReader::new(&bytes).unwrap();
        let entry = reader
            .entries
            .iter()
            .find(|entry| entry.name == "Mein_Board-bom.csv")
            .unwrap();
        assert_eq!(reader.read(entry, 1_000).unwrap(), b"content of bom.csv");

        let folder = tempfile::tempdir().unwrap();
        let tarred = write_fab(folder.path(), "Mein Board", files(), FabPackage::TarGz).unwrap();
        assert_eq!(tarred.archive.as_deref(), Some("Mein_Board-gerber.tar.gz"));
        assert!(folder.path().join("Mein_Board-gerber.tar.gz").is_file());
    }
}
