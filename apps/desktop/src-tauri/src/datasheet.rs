//! A part proposal from a datasheet, for the part designer.
//!
//! The PDF is read here, on this computer. What would be sent is built and
//! held by `part_datasheet_prepare` and shown to the user; `part_datasheet_send` sends
//! only that, and to an external provider only with consent for this one
//! request: a datasheet is the user's own material, and each one is decided
//! on its own. The answer fills the designer and changes nothing else.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tronic_ai::datasheet::{
    package_family, page_topic, part_request, pdf_pages, PageTopic, PartProposal, MAX_PDF_BYTES,
};
use tronic_ai::provider::{cut_suspected, origin};
use tronic_ai::{
    classify, ChatRequest, Consent, HttpProvider, Locality, ProviderConfig, StopReason,
};

use crate::ai::{required_config, stored_key, AiText};
use crate::error::CommandError;
use crate::{locked, AppState};

/// Reading a damaged file must not hold the application.
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const EXCERPT_CHARS: usize = 240;

pub(crate) struct DatasheetPending {
    id: u64,
    request: ChatRequest,
    config: ProviderConfig,
}

#[derive(Serialize)]
pub struct DatasheetPage {
    number: usize,
    chars: usize,
    excerpt: String,
    /// Pins or a package drawing, if the page is about either.
    topic: Option<PageTopic>,
    /// The package family a package page names, such as "SOIC".
    package: Option<&'static str>,
}

#[derive(Serialize)]
pub struct DatasheetOpened {
    name: String,
    pages: Vec<DatasheetPage>,
    /// Most characters one request may carry.
    limit: usize,
}

/// Reads the text of a PDF chosen by the user. Nothing leaves the computer.
#[tauri::command(async)]
pub fn part_datasheet_open(
    state: State<'_, AppState>,
    path: PathBuf,
) -> Result<DatasheetOpened, CommandError> {
    let io_error = |error: std::io::Error| {
        CommandError::new("datasheet.io")
            .with("path", path.display())
            .with("detail", error)
    };
    if std::fs::metadata(&path).map_err(io_error)?.len() > MAX_PDF_BYTES as u64 {
        return Err(CommandError::new("datasheet.tooLarge"));
    }
    let bytes = std::fs::read(&path).map_err(io_error)?;
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(pdf_pages(&bytes));
    });
    let pages = receiver
        .recv_timeout(READ_TIMEOUT)
        .map_err(|_| CommandError::new("datasheet.unreadable"))?
        .map_err(|error| CommandError::new(error_code(&error)))?;
    let opened = DatasheetOpened {
        name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        pages: pages
            .iter()
            .enumerate()
            .map(|(index, text)| {
                let topic = page_topic(text);
                DatasheetPage {
                    number: index + 1,
                    chars: text.chars().count(),
                    excerpt: text.chars().take(EXCERPT_CHARS).collect(),
                    topic,
                    package: (topic == Some(PageTopic::Package))
                        .then(|| package_family(text))
                        .flatten(),
                }
            })
            .collect(),
        limit: tronic_ai::datasheet::MAX_SENT_CHARS,
    };
    *locked(&state.ai.datasheet)? = Some(pages);
    Ok(opened)
}

/// What the pinout drawings of a datasheet give, read on this computer.
#[derive(Serialize)]
pub struct DatasheetPinouts {
    /// The part name printed on most pages, if any.
    name: Option<String>,
    pinouts: Vec<tronic_ai::pinout::Pinout>,
    /// Dimension tables of the package pages.
    tables: Vec<tronic_ai::dimensions::DimensionTable>,
}

/// Reads the pinout drawings of a PDF chosen by the user, without a model:
/// the pages on pins, or the first 40 pages if none says so. Nothing leaves
/// the computer.
#[tauri::command(async)]
pub fn part_datasheet_pinouts(
    app: tauri::AppHandle,
    path: PathBuf,
) -> Result<DatasheetPinouts, CommandError> {
    use tauri::Emitter;
    // How far reading is: "text" while the pages are read, then "drawings"
    // page by page. The interface shows it as a progress bar.
    let report = move |stage: &str, done: usize, total: usize| {
        let _ = app.emit(
            "datasheet-progress",
            serde_json::json!({ "stage": stage, "done": done, "total": total }),
        );
    };
    let io_error = |error: std::io::Error| {
        CommandError::new("datasheet.io")
            .with("path", path.display())
            .with("detail", error)
    };
    if std::fs::metadata(&path).map_err(io_error)?.len() > MAX_PDF_BYTES as u64 {
        return Err(CommandError::new("datasheet.tooLarge"));
    }
    let bytes = std::fs::read(&path).map_err(io_error)?;
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        report("text", 0, 0);
        let found = pdf_pages(&bytes).and_then(|pages| {
            let mut pin_pages: Vec<u32> = pages
                .iter()
                .enumerate()
                .filter(|(_, text)| page_topic(text) == Some(PageTopic::Pins))
                .map(|(index, _)| index as u32 + 1)
                .collect();
            if pin_pages.is_empty() {
                pin_pages = (1..=pages.len().min(40) as u32).collect();
            }
            let pinouts =
                tronic_ai::pinout::read_pinouts_with(&bytes, &pin_pages, &mut |done, total| {
                    report("drawings", done, total)
                })?;
            // Long datasheets put the package drawings at the end, beyond
            // the pages whose text is read.
            let count = tronic_ai::dimensions::page_count(&bytes)?;
            let table_pages = tronic_ai::dimensions::pages_to_scan(&pages, count);
            let tables = tronic_ai::dimensions::read_dimension_tables_with(
                &bytes,
                &table_pages,
                &mut |done, total| report("tables", done, total),
            )?;
            Ok(DatasheetPinouts {
                name: tronic_ai::pinout::printed_name(&pages),
                pinouts,
                tables,
            })
        });
        let _ = sender.send(found);
    });
    receiver
        .recv_timeout(READ_TIMEOUT * 2)
        .map_err(|_| CommandError::new("datasheet.unreadable"))?
        .map_err(|error| CommandError::new(error_code(&error)))
}

fn error_code(error: &tronic_ai::datasheet::DatasheetError) -> &'static str {
    use tronic_ai::datasheet::DatasheetError as E;
    match error {
        E::TooLarge => "datasheet.tooLarge",
        E::Unreadable => "datasheet.unreadable",
        E::NoText => "datasheet.noText",
        E::NoPages => "datasheet.noPages",
        E::TooMuchText => "datasheet.tooMuchText",
    }
}

#[derive(Serialize)]
pub struct DatasheetPrepared {
    id: u64,
    /// Exactly what would be sent.
    request: ChatRequest,
    locality: Locality,
    origin: String,
    model: String,
    needs_consent: bool,
}

/// Builds the request from the chosen pages and holds it. Nothing is sent.
#[tauri::command(async)]
pub fn part_datasheet_prepare(
    state: State<'_, AppState>,
    pages: Vec<usize>,
    language: String,
) -> Result<DatasheetPrepared, CommandError> {
    let config = required_config(&state)?;
    let locality = classify(&config.base_url)?;
    let provider_origin = origin(&config.base_url)?;
    let request = {
        let text = locked(&state.ai.datasheet)?;
        let text = text
            .as_ref()
            .ok_or_else(|| CommandError::new("datasheet.none"))?;
        part_request(text, &pages, &language).map_err(|error| {
            CommandError::new(error_code(&error))
                .with("limit", tronic_ai::datasheet::MAX_SENT_CHARS)
        })?
    };
    let id = state.ai.next_id.fetch_add(1, Ordering::Relaxed) + 1;
    *locked(&state.ai.datasheet_pending)? = Some(DatasheetPending {
        id,
        request: request.clone(),
        config: config.clone(),
    });
    Ok(DatasheetPrepared {
        id,
        request,
        locality,
        origin: provider_origin,
        model: config.model,
        needs_consent: locality == Locality::External,
    })
}

#[derive(Serialize)]
pub struct DatasheetReply {
    id: u64,
    /// The model's whole answer, for the user to read.
    text: String,
    stop: StopReason,
    seconds: f64,
    model: String,
    origin: String,
    /// None if the answer held no part.
    proposal: Option<PartProposal>,
    input_tokens: Option<u64>,
    /// How many tokens the model works with, as far as a local server says.
    context_length: Option<u64>,
    /// The server probably cut the request, so the model saw only part of it.
    possibly_cut: bool,
}

/// Sends the held request. An external provider needs consent for this one
/// request; a standing consent for a project does not count here.
#[tauri::command(async)]
pub fn part_datasheet_send(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u64,
    consent: Consent,
) -> Result<DatasheetReply, CommandError> {
    let pending = {
        let mut slot = locked(&state.ai.datasheet_pending)?;
        let held = slot
            .as_ref()
            .filter(|pending| pending.id == id)
            .ok_or_else(|| CommandError::new("ai.noRequest"))?;
        if classify(&held.config.base_url)? == Locality::External && consent != Consent::Once {
            // The request stays held, so that the user can still answer.
            return Err(CommandError::new("ai.consentRequired"));
        }
        slot.take()
            .ok_or_else(|| CommandError::new("ai.noRequest"))?
    };
    let provider_origin = origin(&pending.config.base_url)?;
    let model = pending.config.model.clone();
    let key = stored_key(&pending.config)?;
    let provider = HttpProvider::new(pending.config, key)?;
    state.ai.cancel.store(false, Ordering::Relaxed);
    let started = Instant::now();
    let mut on_text = |text: &str| {
        let _ = app.emit(
            "ai-text",
            AiText {
                id,
                text: text.to_owned(),
            },
        );
    };
    let outcome =
        tronic_ai::AiProvider::chat(&provider, &pending.request, &state.ai.cancel, &mut on_text)?;
    let sent_chars = pending.request.system.chars().count()
        + pending
            .request
            .messages
            .iter()
            .map(|message| message.content.chars().count())
            .sum::<usize>();
    let context_length = provider
        .loaded_models()
        .into_iter()
        .find(|loaded| loaded.name == model)
        .and_then(|loaded| loaded.context_length);
    let possibly_cut = cut_suspected(sent_chars, outcome.input_tokens, context_length);
    let proposal = (outcome.stop != StopReason::Cancelled)
        .then(|| tronic_ai::datasheet::read_proposal(&outcome.text))
        .flatten();
    Ok(DatasheetReply {
        id,
        text: outcome.text,
        stop: outcome.stop,
        seconds: started.elapsed().as_secs_f64(),
        model,
        origin: provider_origin,
        proposal,
        input_tokens: outcome.input_tokens,
        context_length,
        possibly_cut,
    })
}
