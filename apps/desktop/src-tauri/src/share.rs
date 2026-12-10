//! Sharing own parts: settings, preview, sending, status and withdrawal.
//! Specification: `docs/specs/sharing.md`, interface: `docs/SHARING_API.md`.
//!
//! Nothing is sent without the user's click, the consent to CC BY-SA 4.0 and
//! sharing switched on. The secret of each submission stays on this computer
//! and never goes to the interface.

use serde::{Deserialize, Serialize};
use tauri::State;
use tronic_share::{ModelSource, ShareClient, ShareError, Status, Submission, Summary};

use crate::error::CommandError;
use crate::own_library::stored_part;
use crate::{locked, AppState};

const SERVER_KEY: &str = "share_server";
const ENABLED_KEY: &str = "share_enabled";
const SUBMISSIONS_KEY: &str = "share_submissions";
/// A model file larger than this does not go into a package anyway.
const MAX_MODEL_BYTES: u64 = 2 * 1024 * 1024;
const MAX_SUBMISSIONS: usize = 500;

impl From<ShareError> for CommandError {
    fn from(error: ShareError) -> Self {
        match error {
            ShareError::NotOwn { origin } => Self::new("share.notOwn").with("origin", origin),
            ShareError::BadAttribution => Self::new("share.badAttribution"),
            ShareError::BadContact => Self::new("share.badContact"),
            ShareError::TooLarge => Self::new("share.tooLarge"),
            ShareError::BadServer => Self::new("share.badServer"),
            ShareError::Network { detail } => Self::new("share.network").with("detail", detail),
            ShareError::Timeout => Self::new("share.timeout"),
            ShareError::Server { status } => Self::new("share.server").with("status", status),
            ShareError::BadAnswer => Self::new("share.badAnswer"),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareSettings {
    server: String,
    enabled: bool,
    default_server: String,
}

fn setting(state: &AppState, key: &str) -> Result<Option<String>, CommandError> {
    Ok(locked(&state.data)?.setting(key)?)
}

fn settings_of(state: &AppState) -> Result<ShareSettings, CommandError> {
    Ok(ShareSettings {
        server: setting(state, SERVER_KEY)?
            .unwrap_or_else(|| tronic_share::DEFAULT_SERVER.to_owned()),
        enabled: setting(state, ENABLED_KEY)?.as_deref() == Some("true"),
        default_server: tronic_share::DEFAULT_SERVER.to_owned(),
    })
}

#[tauri::command(async)]
pub fn share_settings(state: State<'_, AppState>) -> Result<ShareSettings, CommandError> {
    settings_of(&state)
}

pub(crate) fn share_set_settings_in(
    state: &AppState,
    server: String,
    enabled: bool,
) -> Result<ShareSettings, CommandError> {
    let server = server.trim();
    let server = if server.is_empty() {
        tronic_share::DEFAULT_SERVER.to_owned()
    } else {
        // Checked here so that a wrong address is named at once.
        ShareClient::new(server)?;
        server.to_owned()
    };
    let data = locked(&state.data)?;
    data.set_setting(SERVER_KEY, &server)?;
    data.set_setting(ENABLED_KEY, if enabled { "true" } else { "false" })?;
    drop(data);
    settings_of(state)
}

#[tauri::command(async)]
pub fn share_set_settings(
    state: State<'_, AppState>,
    server: String,
    enabled: bool,
) -> Result<ShareSettings, CommandError> {
    share_set_settings_in(&state, server, enabled)
}

/// A submission as kept on this computer.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Kept {
    submission: Submission,
    server: String,
    part: String,
    name: String,
    sent_at: String,
    #[serde(default)]
    status: Option<Status>,
}

/// A submission as the interface sees it: without its secret.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmissionView {
    id: String,
    name: String,
    part: String,
    server: String,
    sent_at: String,
    status: Option<Status>,
    /// Why the last question about it failed, as an error code.
    problem: Option<String>,
}

fn kept(state: &AppState) -> Result<Vec<Kept>, CommandError> {
    Ok(setting(state, SUBMISSIONS_KEY)?
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

fn keep(state: &AppState, list: &[Kept]) -> Result<(), CommandError> {
    let text = serde_json::to_string(list)
        .map_err(|error| CommandError::new("appdata.failed").with("detail", error))?;
    locked(&state.data)?.set_setting(SUBMISSIONS_KEY, &text)?;
    Ok(())
}

fn views(list: &[Kept], problems: &[(String, String)]) -> Vec<SubmissionView> {
    list.iter()
        .rev()
        .map(|entry| SubmissionView {
            id: entry.submission.id.clone(),
            name: entry.name.clone(),
            part: entry.part.clone(),
            server: entry.server.clone(),
            sent_at: entry.sent_at.clone(),
            status: entry.status.clone(),
            problem: problems
                .iter()
                .find(|(id, _)| *id == entry.submission.id)
                .map(|(_, code)| code.clone()),
        })
        .collect()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharePreview {
    summary: Summary,
    symbol: tronic_schematic::SymbolDef,
    footprint: Option<tronic_pcb::FootprintDef>,
}

fn build(
    state: &AppState,
    id: &str,
    library: &str,
    own_model: bool,
    attribution: Option<&str>,
    contact: Option<&str>,
) -> Result<(tronic_share::SharedPart, Summary), CommandError> {
    let stored = stored_part(state, id, library)?;
    let model_found = stored.model.is_some();
    let model = match (&stored.model, own_model) {
        (Some((path, reference)), true) => {
            let io = |error: std::io::Error| {
                CommandError::new("model.io")
                    .with("path", path.display())
                    .with("detail", error)
            };
            if std::fs::metadata(path).map_err(io)?.len() > MAX_MODEL_BYTES {
                return Err(ShareError::TooLarge.into());
            }
            Some(ModelSource {
                name: reference.file.clone(),
                bytes: std::fs::read(path).map_err(io)?,
                scale: reference.scale,
                z_offset: reference.z_offset,
                own_work: true,
            })
        }
        _ => None,
    };
    let local_datasheet = stored.symbol.part.datasheet.as_deref().is_some_and(|d| {
        let lower = d.trim().to_ascii_lowercase();
        !d.trim().is_empty() && !lower.starts_with("https://") && !lower.starts_with("http://")
    });
    let part = tronic_share::package(
        &stored.symbol,
        stored.footprint.as_ref(),
        model,
        attribution,
        contact,
        &format!("TronicCAD {}", env!("CARGO_PKG_VERSION")),
    )?;
    let summary = tronic_share::summary(&part, model_found, local_datasheet);
    Ok((part, summary))
}

/// What would go out for a part, shown before anything is sent.
pub(crate) fn share_preview_in(
    state: &AppState,
    id: &str,
    library: &str,
    own_model: bool,
) -> Result<SharePreview, CommandError> {
    let (part, summary) = build(state, id, library, own_model, None, None)?;
    Ok(SharePreview {
        summary,
        symbol: part.symbol,
        footprint: part.footprint,
    })
}

#[tauri::command(async)]
pub fn share_preview(
    state: State<'_, AppState>,
    id: String,
    library: String,
    own_model: bool,
) -> Result<SharePreview, CommandError> {
    share_preview_in(&state, &id, &library, own_model)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareRequest {
    id: String,
    library: String,
    own_model: bool,
    /// The name to credit; none or empty for an anonymous part.
    attribution: Option<String>,
    contact: Option<String>,
    /// The user ticked the licence; without it nothing is sent.
    consent: bool,
}

pub(crate) fn share_submit_in(
    state: &AppState,
    request: ShareRequest,
) -> Result<Vec<SubmissionView>, CommandError> {
    if !request.consent {
        return Err(CommandError::new("share.noConsent"));
    }
    let settings = settings_of(state)?;
    if !settings.enabled {
        return Err(CommandError::new("share.disabled"));
    }
    let (part, summary) = build(
        state,
        &request.id,
        &request.library,
        request.own_model,
        request.attribution.as_deref(),
        request.contact.as_deref(),
    )?;
    let client = ShareClient::new(&settings.server)?;
    let submission = client.submit(&part)?;
    let sent_at = time::OffsetDateTime::now_utc()
        .replace_nanosecond(0)
        .ok()
        .and_then(|now| {
            now.format(&time::format_description::well_known::Rfc3339)
                .ok()
        })
        .unwrap_or_default();
    let mut list = kept(state)?;
    list.push(Kept {
        submission,
        server: settings.server,
        part: request.id,
        name: summary.name,
        sent_at,
        status: Some(Status::Submitted),
    });
    if list.len() > MAX_SUBMISSIONS {
        list.remove(0);
    }
    keep(state, &list)?;
    Ok(views(&list, &[]))
}

#[tauri::command(async)]
pub fn share_submit(
    state: State<'_, AppState>,
    request: ShareRequest,
) -> Result<Vec<SubmissionView>, CommandError> {
    share_submit_in(&state, request)
}

#[tauri::command(async)]
pub fn share_submissions(state: State<'_, AppState>) -> Result<Vec<SubmissionView>, CommandError> {
    Ok(views(&kept(&state)?, &[]))
}

/// Asks the servers about every submission not decided yet.
pub(crate) fn share_refresh_in(state: &AppState) -> Result<Vec<SubmissionView>, CommandError> {
    let mut list = kept(state)?;
    let mut problems = Vec::new();
    for entry in &mut list {
        if matches!(
            entry.status,
            Some(Status::Accepted { .. } | Status::Rejected { .. } | Status::Withdrawn)
        ) {
            continue;
        }
        let answer =
            ShareClient::new(&entry.server).and_then(|client| client.status(&entry.submission));
        match answer {
            Ok(status) => entry.status = Some(status),
            Err(error) => problems.push((
                entry.submission.id.clone(),
                CommandError::from(error).code.to_owned(),
            )),
        }
    }
    keep(state, &list)?;
    Ok(views(&list, &problems))
}

#[tauri::command(async)]
pub fn share_refresh(state: State<'_, AppState>) -> Result<Vec<SubmissionView>, CommandError> {
    share_refresh_in(&state)
}

pub(crate) fn share_withdraw_in(
    state: &AppState,
    id: &str,
) -> Result<Vec<SubmissionView>, CommandError> {
    let mut list = kept(state)?;
    let entry = list
        .iter_mut()
        .find(|entry| entry.submission.id == id)
        .ok_or_else(|| CommandError::new("share.unknownSubmission"))?;
    if matches!(entry.status, Some(Status::Accepted { .. })) {
        return Err(CommandError::new("share.alreadyAccepted"));
    }
    ShareClient::new(&entry.server)?.withdraw(&entry.submission)?;
    entry.status = Some(Status::Withdrawn);
    keep(state, &list)?;
    Ok(views(&list, &[]))
}

#[tauri::command(async)]
pub fn share_withdraw(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<SubmissionView>, CommandError> {
    share_withdraw_in(&state, &id)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read as _, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    /// A sharing server on this computer with canned replies; it reports the
    /// requests it got.
    fn server(replies: Vec<(u16, &'static str)>) -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!(
            "http://127.0.0.1:{}/api/v1/",
            listener.local_addr().unwrap().port()
        );
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            for (status, body) in replies {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut head = String::new();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    head.push_str(&line);
                    if line == "\r\n" {
                        break;
                    }
                }
                let mut bytes = vec![0; length];
                reader.read_exact(&mut bytes).unwrap();
                head.push_str(&String::from_utf8_lossy(&bytes));
                sender.send(head).unwrap();
                let mut stream = stream;
                write!(
                    stream,
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        (address, receiver)
    }

    fn state() -> (AppState, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let mut state = AppState::for_tests().unwrap();
        state.data_directory = Some(dir.path().join("data"));
        state.library_home = Some(dir.path().join("Bibliotheken").join("Eigene"));
        let part = serde_json::from_value(serde_json::json!({
            "name": "Sensor",
            "referencePrefix": "U",
            "pins": [{ "number": "1", "name": "A", "kind": "passive", "side": "left" }],
            "footprint": {
                "name": "Sensor",
                "pads": [{ "number": "1", "at": { "x": 0, "y": 0 }, "size": { "x": 1000000, "y": 1000000 }, "shape": "rect", "drill": null }],
                "body": { "width": 2000000, "length": 2000000, "height": 1000000, "color": [20, 20, 20] }
            },
            "datasheet": "C:/Daten/sensor.pdf"
        }))
        .unwrap();
        crate::own_library::own_library_save_in(&state, part, None, None).unwrap();
        (state, dir)
    }

    fn request(consent: bool) -> ShareRequest {
        ShareRequest {
            id: "own:Sensor".into(),
            library: "own".into(),
            own_model: false,
            attribution: Some("Erika".into()),
            contact: None,
            consent,
        }
    }

    #[test]
    fn a_part_is_shown_sent_followed_and_kept_without_its_secret() {
        let (state, _dir) = state();
        let id = crate::own_library::entries(&state).unwrap()[0]
            .id()
            .to_owned();
        let mut ask = request(true);
        ask.id = id.clone();
        let preview = share_preview_in(&state, &id, "own", false).unwrap();
        assert_eq!((preview.summary.pins, preview.summary.pads), (1, 1));
        assert!(
            preview.summary.datasheet_left_out,
            "the local file stays here"
        );
        // Nothing goes out while sharing is off or without consent.
        assert_eq!(
            share_submit_in(&state, request(true)).unwrap_err().code,
            "share.disabled"
        );
        let (address, requests) = server(vec![
            (201, r#"{"id":"p1","token":"geheim"}"#),
            (
                200,
                r#"{"status":"accepted","link":"https://troniccad.de/teile/p1"}"#,
            ),
        ]);
        share_set_settings_in(&state, address, true).unwrap();
        let mut without = request(false);
        without.id = id.clone();
        assert_eq!(
            share_submit_in(&state, without).unwrap_err().code,
            "share.noConsent"
        );
        let list = share_submit_in(&state, ask).unwrap();
        assert_eq!(list.len(), 1);
        assert!(matches!(list[0].status, Some(Status::Submitted)));
        let sent = requests.recv().unwrap();
        assert!(
            sent.contains(r#""attribution":"Erika""#) && !sent.contains("C:/Daten"),
            "{sent}"
        );
        assert!(!serde_json::to_string(&list).unwrap().contains("geheim"));
        let list = share_refresh_in(&state).unwrap();
        assert!(matches!(
            &list[0].status,
            Some(Status::Accepted { link: Some(_) })
        ));
        assert_eq!(
            share_withdraw_in(&state, "p1").unwrap_err().code,
            "share.alreadyAccepted"
        );
        assert_eq!(
            share_withdraw_in(&state, "nope").unwrap_err().code,
            "share.unknownSubmission"
        );
    }

    #[test]
    fn a_wrong_server_address_is_named_and_an_empty_one_goes_back_to_the_default() {
        let (state, _dir) = state();
        assert_eq!(
            share_set_settings_in(&state, "http://example.org/".into(), true)
                .unwrap_err()
                .code,
            "share.badServer"
        );
        let settings = share_set_settings_in(&state, " ".into(), false).unwrap();
        assert_eq!(settings.server, tronic_share::DEFAULT_SERVER);
        assert!(!settings.enabled);
    }
}
