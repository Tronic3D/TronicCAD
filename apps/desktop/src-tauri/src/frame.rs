//! Drawing frame, title block templates and PDF output of the schematic.
//! Specification: `docs/specs/drawing-frame.md`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use tauri::State;
use tronic_project::store;
use tronic_schematic::{
    frame::check_template, frame_drawing, BuiltinTemplate, DrawingFrame, ElementId, FrameDrawing,
    PaperFormat, SheetInfo, TitleBlockTemplate,
};

use crate::error::CommandError;
use crate::{locked, stored_profile, AppState};
use tronic_appdata::AppData;

/// Program and version, in the note at the bottom of every title block.
pub(crate) const PROGRAM: &str = concat!("TronicCAD V", env!("CARGO_PKG_VERSION"));
/// The frame new projects get, as JSON of a [`DrawingFrame`], or "none".
const DEFAULT_FRAME_KEY: &str = "schematic_frame";
const NO_FRAME: &str = "none";

/// Field names in the interface's language: at most this many, this long.
const MAX_LABELS: usize = 60;
const MAX_LABEL_CHARS: usize = 80;
/// A template file larger than this is not read.
const MAX_TEMPLATE_BYTES: u64 = 1024 * 1024;
const TEMPLATE_FORMAT: &str = "tronic-title-block";

fn checked_labels(
    labels: BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, CommandError> {
    if labels.len() > MAX_LABELS
        || labels
            .iter()
            .any(|(k, v)| k.chars().count() > 40 || v.chars().count() > MAX_LABEL_CHARS)
    {
        return Err(CommandError::new("frame.tooMuchText"));
    }
    Ok(labels)
}

/// The frame of one sheet as lines and texts, or nothing without a frame.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetFrame {
    drawing: FrameDrawing,
    format: PaperFormat,
}

#[tauri::command(async)]
pub fn schematic_frame(
    state: State<'_, AppState>,
    sheet: ElementId,
    labels: BTreeMap<String, String>,
) -> Result<Option<SheetFrame>, CommandError> {
    let labels = checked_labels(labels)?;
    state.with_session(|session| {
        let doc = session.schematic();
        let Some(frame) = &doc.frame else {
            return Ok(None);
        };
        let Some(index) = doc.sheets.iter().position(|s| s.id == sheet) else {
            return Err(CommandError::new("schematic.unknownSheet"));
        };
        let current = &doc.sheets[index];
        let format = current.format.unwrap_or(frame.format);
        let info = SheetInfo {
            number: index + 1,
            count: doc.sheets.len(),
            name: current.name.clone(),
            project: session.project().name.clone(),
            program: PROGRAM.to_owned(),
        };
        Ok(Some(SheetFrame {
            drawing: frame_drawing(frame, format, &info, &labels),
            format,
        }))
    })
}

/// The frame as it would look, for the preview of the dialog; nothing is stored.
#[tauri::command(async)]
pub fn frame_preview(
    state: State<'_, AppState>,
    frame: DrawingFrame,
    labels: BTreeMap<String, String>,
) -> Result<FrameDrawing, CommandError> {
    let labels = checked_labels(labels)?;
    frame.check()?;
    // The open project's name, if there is one (not in the settings).
    let project = state
        .with_session(|session| Ok(session.project().name.clone()))
        .unwrap_or_default();
    let info = SheetInfo {
        number: 1,
        count: 1,
        name: String::new(),
        project,
        program: PROGRAM.to_owned(),
    };
    Ok(frame_drawing(&frame, frame.format, &info, &labels))
}

/// Reads a logo file: PNG or JPEG of at most 200 KiB, as stored in the project.
#[tauri::command(async)]
pub fn frame_logo_load(path: PathBuf) -> Result<tronic_schematic::frame::Logo, CommandError> {
    let io = |error: std::io::Error| {
        CommandError::new("frame.io")
            .with("path", path.display())
            .with("detail", error)
    };
    if std::fs::metadata(&path).map_err(io)?.len() > tronic_schematic::frame::MAX_LOGO_BYTES as u64
    {
        return Err(CommandError::new("frame.badLogo"));
    }
    let bytes = std::fs::read(&path).map_err(io)?;
    let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else {
        return Err(CommandError::new("frame.badLogo"));
    };
    Ok(tronic_schematic::frame::Logo {
        mime: mime.to_owned(),
        data: base64(&bytes),
    })
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(chunk.get(1).copied().unwrap_or(0)) << 8)
            | u32::from(chunk.get(2).copied().unwrap_or(0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The frame of the schematic as stored, to edit it.
#[tauri::command(async)]
pub fn schematic_frame_settings(
    state: State<'_, AppState>,
) -> Result<Option<DrawingFrame>, CommandError> {
    state.with_session(|session| Ok(session.schematic().frame.clone()))
}

/// The built-in title block templates.
#[tauri::command]
pub fn frame_templates() -> Vec<TitleBlockTemplate> {
    vec![
        BuiltinTemplate::Iso7200.template(),
        BuiltinTemplate::Ansi.template(),
    ]
}

/// A new frame for a paper format, with the template that goes with it and
/// the values taken from the user's details.
#[tauri::command(async)]
pub fn frame_new(
    state: State<'_, AppState>,
    format: PaperFormat,
) -> Result<DrawingFrame, CommandError> {
    let mut frame = DrawingFrame::new(format);
    frame.values = profile_values(&*locked(&state.data)?)?;
    Ok(frame)
}

/// Values of the title block from the user's details (docs/specs/drawing-frame.md):
/// creator = first and last name, department, owner = company or else the
/// name, title = the project's name as a variable. Empty ones are left out.
pub(crate) fn profile_values(data: &AppData) -> Result<BTreeMap<String, String>, CommandError> {
    let profile = stored_profile(data)?;
    let name = format!("{} {}", profile.first_name, profile.last_name)
        .trim()
        .to_owned();
    let owner = if profile.company.is_empty() {
        name.clone()
    } else {
        profile.company.clone()
    };
    Ok([
        ("creator", name),
        ("department", profile.department.clone()),
        ("owner", owner),
        ("title", "{project}".to_owned()),
    ]
    .into_iter()
    .filter(|(_, value)| !value.is_empty())
    .map(|(key, value)| (key.to_owned(), value))
    .collect())
}

/// The values from the user's details, to fill an existing frame again.
#[tauri::command(async)]
pub fn frame_profile_values(
    state: State<'_, AppState>,
) -> Result<BTreeMap<String, String>, CommandError> {
    profile_values(&*locked(&state.data)?)
}

/// The frame chosen in the settings for new projects. Nothing chosen: ISO 7200
/// on A4 landscape; `None`: new projects start without a frame.
fn stored_default(data: &AppData) -> Result<Option<DrawingFrame>, CommandError> {
    let fallback = || {
        Some(DrawingFrame::new(PaperFormat {
            size: tronic_schematic::PaperSize::A4,
            orientation: tronic_schematic::Orientation::Landscape,
        }))
    };
    Ok(match data.setting(DEFAULT_FRAME_KEY)?.as_deref() {
        Some(NO_FRAME) => None,
        // A damaged entry falls back to the factory default.
        Some(text) => serde_json::from_str::<DrawingFrame>(text)
            .ok()
            .filter(|frame| frame.check().is_ok())
            .or_else(fallback),
        None => fallback(),
    })
}

#[tauri::command(async)]
pub fn frame_default_get(state: State<'_, AppState>) -> Result<Option<DrawingFrame>, CommandError> {
    stored_default(&*locked(&state.data)?)
}

/// Stores the frame for new projects, or none. Values that come from the
/// user's details and the date are filled in for each project and not stored.
#[tauri::command(async)]
pub fn frame_default_set(
    state: State<'_, AppState>,
    frame: Option<DrawingFrame>,
) -> Result<Option<DrawingFrame>, CommandError> {
    let text = match &frame {
        Some(frame) => {
            frame.check()?;
            let mut kept = frame.clone();
            for key in ["creator", "department", "owner", "title", "date"] {
                kept.values.remove(key);
            }
            serde_json::to_string(&kept)
                .map_err(|_| CommandError::new("settings.invalidValue").with("key", "frame"))?
        }
        None => NO_FRAME.to_owned(),
    };
    let data = locked(&state.data)?;
    data.set_setting(DEFAULT_FRAME_KEY, &text)?;
    stored_default(&data)
}

/// The frame a new project starts with: the default of the settings with the
/// user's details, the date and the project's name as title. `today` is the
/// local date the interface sends (JJJJ-MM-TT); without a valid one the date
/// in UTC is taken.
pub(crate) fn project_frame(
    data: &AppData,
    today: Option<&str>,
) -> Result<Option<DrawingFrame>, CommandError> {
    let Some(mut frame) = stored_default(data)? else {
        return Ok(None);
    };
    frame.values.extend(profile_values(data)?);
    let date = today.filter(|date| is_date(date)).map_or_else(
        || {
            let utc = time::OffsetDateTime::now_utc().date();
            format!(
                "{:04}-{:02}-{:02}",
                utc.year(),
                u8::from(utc.month()),
                utc.day()
            )
        },
        str::to_owned,
    );
    frame.values.insert("date".to_owned(), date);
    Ok(Some(frame))
}

/// Moves the content of each sheet into its frame, centred in the space above
/// the title block and kept on the 50 mil grid. An example or a template brings
/// a circuit drawn around the origin, where the frame has its top left corner.
/// Sheets that already lie inside, or have no content, stay as they are.
pub(crate) fn into_frame(
    doc: tronic_schematic::Schematic,
) -> Result<tronic_schematic::Schematic, tronic_schematic::EditError> {
    use tronic_schematic::{EditCommand, Editor, Point, GRID};
    // Room around the points for symbol bodies and texts.
    const PAD: i64 = 10 * 1_000_000;
    let Some(frame) = doc.frame.clone() else {
        return Ok(doc);
    };
    let mut moves = Vec::new();
    for sheet in &doc.sheets {
        let mut points: Vec<Point> = Vec::new();
        for component in &sheet.components {
            points.push(component.at);
            points.extend(doc.pin_points(component));
        }
        points.extend(
            sheet
                .wires
                .iter()
                .chain(&sheet.buses)
                .flat_map(|s| [s.a, s.b]),
        );
        points.extend(sheet.labels.iter().map(|l| l.at));
        points.extend(
            sheet
                .no_connects
                .iter()
                .chain(&sheet.junctions)
                .map(|m| m.at),
        );
        for instance in &sheet.instances {
            points.push(instance.at);
            points.push(instance.at.offset(instance.size));
        }
        let (Some(min_x), Some(max_x), Some(min_y), Some(max_y)) = (
            points.iter().map(|p| p.x).min(),
            points.iter().map(|p| p.x).max(),
            points.iter().map(|p| p.y).min(),
            points.iter().map(|p| p.y).max(),
        ) else {
            continue;
        };
        let format = sheet.format.unwrap_or(frame.format);
        let paper = format.paper();
        let [left, top, right, bottom] = format.margins();
        let area = (
            left + PAD,
            top + PAD,
            paper.x - right - PAD,
            paper.y - bottom - frame.template.size.y - PAD,
        );
        let inside = min_x >= area.0 && max_x <= area.2 && min_y >= area.1 && max_y <= area.3;
        if inside {
            continue;
        }
        // Centred where it fits, else from the top left of the space.
        let place = |low: i64, high: i64, from: i64, to: i64| {
            if high - low <= to - from {
                (from + to) / 2 - (low + high) / 2
            } else {
                from - low
            }
        };
        let snap = |v: i64| (v as f64 / GRID as f64).round() as i64 * GRID;
        let delta = Point::new(
            snap(place(min_x, max_x, area.0, area.2)),
            snap(place(min_y, max_y, area.1, area.3)),
        );
        let mut ids: Vec<_> = sheet.components.iter().map(|c| c.id).collect();
        ids.extend(sheet.wires.iter().chain(&sheet.buses).map(|s| s.id));
        ids.extend(sheet.labels.iter().map(|l| l.id));
        ids.extend(
            sheet
                .no_connects
                .iter()
                .chain(&sheet.junctions)
                .map(|m| m.id),
        );
        ids.extend(sheet.instances.iter().map(|i| i.id));
        moves.push((sheet.id, ids, delta));
    }
    if moves.is_empty() {
        return Ok(doc);
    }
    let mut editor = Editor::new(doc);
    for (sheet, ids, delta) in moves {
        editor.apply(EditCommand::Move { sheet, ids, delta })?;
    }
    Ok(editor.doc().clone())
}

/// JJJJ-MM-TT with digits only.
fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| match i {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        })
}

#[derive(Serialize, Deserialize)]
struct TemplateFile {
    format: String,
    template: TitleBlockTemplate,
}

/// Saves a title block template as a file of its own, to give it to others.
#[tauri::command(async)]
pub fn frame_template_save(
    path: PathBuf,
    template: TitleBlockTemplate,
) -> Result<(), CommandError> {
    let largest = PaperFormat {
        size: tronic_schematic::PaperSize::A0,
        orientation: tronic_schematic::Orientation::Landscape,
    };
    check_template(&template, largest)?;
    let file = TemplateFile {
        format: TEMPLATE_FORMAT.to_owned(),
        template,
    };
    let bytes = serde_json::to_vec_pretty(&file)
        .map_err(|error| CommandError::new("frame.badTemplateFile").with("detail", error))?;
    store::write_atomic(&path, &bytes)?;
    Ok(())
}

/// Reads a title block template file written by [`frame_template_save`].
#[tauri::command(async)]
pub fn frame_template_load(path: PathBuf) -> Result<TitleBlockTemplate, CommandError> {
    let io = |error: std::io::Error| {
        CommandError::new("frame.io")
            .with("path", path.display())
            .with("detail", error)
    };
    if std::fs::metadata(&path).map_err(io)?.len() > MAX_TEMPLATE_BYTES {
        return Err(CommandError::new("frame.badTemplateFile").with("detail", "size"));
    }
    let bytes = std::fs::read(&path).map_err(io)?;
    let file: TemplateFile = serde_json::from_slice(&bytes)
        .map_err(|error| CommandError::new("frame.badTemplateFile").with("detail", error))?;
    if file.format != TEMPLATE_FORMAT {
        return Err(CommandError::new("frame.badTemplateFile").with("detail", file.format));
    }
    let largest = PaperFormat {
        size: tronic_schematic::PaperSize::A0,
        orientation: tronic_schematic::Orientation::Landscape,
    };
    check_template(&file.template, largest)?;
    Ok(file.template)
}

pub(crate) fn write_pdf(
    path: &std::path::Path,
    document: &tronic_pdf::Document,
) -> Result<usize, CommandError> {
    let bytes = tronic_pdf::write(document).map_err(|error| {
        CommandError::new(match error {
            tronic_pdf::PdfError::TooLarge => "pdf.tooLarge",
            tronic_pdf::PdfError::BadValue => "pdf.badValue",
            tronic_pdf::PdfError::BadImage => "pdf.badImage",
            tronic_pdf::PdfError::Font => "pdf.font",
        })
    })?;
    store::write_atomic(path, &bytes)?;
    Ok(bytes.len())
}

/// Writes the pages the interface drew as a PDF file. Returns its size.
#[tauri::command(async)]
pub fn export_pdf(path: PathBuf, document: tronic_pdf::Document) -> Result<usize, CommandError> {
    write_pdf(&path, &document)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn data_with_profile(profile: &str) -> AppData {
        let data = AppData::in_memory().unwrap();
        data.set_setting("user_profile", profile).unwrap();
        data
    }

    #[test]
    fn a_template_lands_inside_the_frame_above_the_title_block() {
        let frame = DrawingFrame::new(PaperFormat {
            size: tronic_schematic::PaperSize::A4,
            orientation: tronic_schematic::Orientation::Landscape,
        });
        let mut example = tronic_library::template("arduino_uno_shield")
            .unwrap()
            .unwrap()
            .schematic;
        example.frame = Some(frame.clone());
        let before = example.clone();
        let placed = into_frame(example).unwrap();
        let paper = frame.format.paper();
        let [left, top, right, bottom] = frame.format.margins();
        let block_top = paper.y - bottom - frame.template.size.y;
        let sheet = &placed.sheets[0];
        let mut points: Vec<tronic_schematic::Point> =
            sheet.wires.iter().flat_map(|w| [w.a, w.b]).collect();
        for component in &sheet.components {
            points.extend(placed.pin_points(component));
        }
        assert!(!points.is_empty());
        for p in &points {
            assert!(p.x > left && p.x < paper.x - right, "x {p:?}");
            assert!(p.y > top && p.y < block_top, "y {p:?}");
            // Still on the 50 mil grid of the pins.
            assert_eq!(p.x % tronic_schematic::GRID, 0, "{p:?}");
        }
        // The circuit is the same, only moved.
        let netlist = |doc: &tronic_schematic::Schematic| {
            tronic_schematic::Netlist::build(doc, &tronic_schematic::Connectivity::analyze(doc))
                .to_text()
        };
        assert_eq!(netlist(&before), netlist(&placed));
    }

    #[test]
    fn the_title_block_is_filled_from_the_users_details() {
        let data = data_with_profile(
            r#"{"company":"Muster GmbH","department":"Entwicklung","firstName":"Erika","lastName":"Muster"}"#,
        );
        let values = profile_values(&data).unwrap();
        assert_eq!(values["creator"], "Erika Muster");
        assert_eq!(values["department"], "Entwicklung");
        assert_eq!(values["owner"], "Muster GmbH");
        assert_eq!(values["title"], "{project}");
        // Without a company the person is the owner; empty fields stay out.
        let data = data_with_profile(r#"{"firstName":"Erika","lastName":"Muster"}"#);
        let values = profile_values(&data).unwrap();
        assert_eq!(values["owner"], "Erika Muster");
        assert!(!values.contains_key("department"));
    }

    #[test]
    fn new_projects_get_the_frame_of_the_settings_with_date_and_details() {
        let data = data_with_profile(r#"{"lastName":"Muster"}"#);
        // Nothing chosen: ISO 7200 on A4 landscape.
        let frame = project_frame(&data, Some("2026-12-04")).unwrap().unwrap();
        assert_eq!(frame.format.size, tronic_schematic::PaperSize::A4);
        assert_eq!(frame.template.name, "ISO 7200");
        assert_eq!(frame.values["date"], "2026-12-04");
        assert_eq!(frame.values["creator"], "Muster");
        // A wrong date from outside is not taken.
        let frame = project_frame(&data, Some("4.12.2026")).unwrap().unwrap();
        assert!(is_date(&frame.values["date"]));
        // A stored default keeps its own values but not those of a person.
        let mut chosen = DrawingFrame::new(PaperFormat {
            size: tronic_schematic::PaperSize::A3,
            orientation: tronic_schematic::Orientation::Landscape,
        });
        chosen.values.insert("approved".into(), "Prüfstelle".into());
        chosen.values.insert("creator".into(), "Jemand".into());
        let text = serde_json::to_string(&chosen).unwrap();
        data.set_setting(DEFAULT_FRAME_KEY, &text).unwrap();
        let frame = project_frame(&data, None).unwrap().unwrap();
        assert_eq!(frame.format.size, tronic_schematic::PaperSize::A3);
        assert_eq!(frame.values["approved"], "Prüfstelle");
        assert_eq!(frame.values["creator"], "Muster");
        // "none": new projects start without a frame.
        data.set_setting(DEFAULT_FRAME_KEY, NO_FRAME).unwrap();
        assert!(project_frame(&data, None).unwrap().is_none());
        // A damaged entry falls back to the factory default.
        data.set_setting(DEFAULT_FRAME_KEY, "{kaputt").unwrap();
        assert!(project_frame(&data, None).unwrap().is_some());
    }

    #[test]
    fn a_template_file_goes_out_and_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("block.tronicframe");
        let mut template = BuiltinTemplate::Iso7200.template();
        template.name = "Firma".into();
        frame_template_save(path.clone(), template.clone()).unwrap();
        assert_eq!(frame_template_load(path.clone()).unwrap(), template);
        // Something else is refused with its reason.
        std::fs::write(&path, br#"{"format":"other","template":null}"#).unwrap();
        assert_eq!(
            frame_template_load(path.clone()).unwrap_err().code,
            "frame.badTemplateFile"
        );
        let mut too_big = BuiltinTemplate::Iso7200.template();
        too_big.size.x = 2_000_000_000;
        assert_eq!(
            frame_template_save(path, too_big).unwrap_err().code,
            "frame.templateTooLarge"
        );
    }

    #[test]
    fn a_logo_is_read_as_base64_and_other_files_are_refused() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("logo.png");
        std::fs::write(&png, [0x89, b'P', b'N', b'G', 13, 10, 26, 10]).unwrap();
        let logo = frame_logo_load(png).unwrap();
        assert_eq!(logo.mime, "image/png");
        let text = dir.path().join("logo.txt");
        std::fs::write(&text, b"hello").unwrap();
        assert_eq!(frame_logo_load(text).unwrap_err().code, "frame.badLogo");
        let large = dir.path().join("large.png");
        std::fs::write(&large, vec![0x89; 300 * 1024]).unwrap();
        assert_eq!(frame_logo_load(large).unwrap_err().code, "frame.badLogo");
    }

    #[test]
    fn a_pdf_is_written_and_bad_pages_are_named() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plan.pdf");
        let document: tronic_pdf::Document = serde_json::from_value(serde_json::json!({
            "title": "Plan",
            "pages": [{ "width": 297.0, "height": 210.0, "items": [
                { "kind": "path", "points": [[10.0, 10.0], [20.0, 20.0]], "stroke": [0.35, [0, 0, 0]] },
                { "kind": "text", "at": [20.0, 30.0], "size": 3.5, "text": "R1" }
            ]}],
            "bookmarks": [{ "title": "Blatt 1", "page": 0 }]
        }))
        .unwrap();
        assert!(write_pdf(&path, &document).unwrap() > 1000);
        assert!(std::fs::read(&path).unwrap().starts_with(b"%PDF"));
        let mut empty = document;
        empty.pages.clear();
        assert_eq!(write_pdf(&path, &empty).unwrap_err().code, "pdf.tooLarge");
    }
}
