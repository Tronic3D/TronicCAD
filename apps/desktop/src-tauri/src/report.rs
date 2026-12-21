//! "Fehler melden": a report drafted in the program and handed to the browser as a
//! public issue draft on GitHub (decided 14.12.2026, until troniccad.de has a tracker
//! of its own, see `docs/specs/problem-reports.md`). The program sends nothing by
//! itself: the person reads the draft on GitHub, signs in there and files it.

use serde::Deserialize;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use crate::error::CommandError;

/// The only address a report can open, whatever the interface sends.
const ISSUE_URL: &str = "https://github.com/Tronic3D/TronicCAD/issues/new";
/// GitHub answers much longer addresses with an error.
pub(crate) const MAX_URL: usize = 8000;
pub(crate) const MAX_TITLE: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReportKind {
    Bug,
    Feature,
    Question,
}

impl ReportKind {
    /// The repository's standard labels. GitHub sets them only for people who may
    /// label issues; for everyone else they are left out without a word.
    fn label(self) -> &'static str {
        match self {
            Self::Bug => "bug",
            Self::Feature => "enhancement",
            Self::Question => "question",
        }
    }
}

/// Percent-encodes everything but the unreserved characters of RFC 3986.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The address of the draft. Without a title the first line of the description
/// stands in, as SolidCraft does it.
pub(crate) fn issue_url(kind: ReportKind, title: &str, body: &str) -> Result<String, CommandError> {
    let body = body.trim();
    let title = match title.trim() {
        "" => body.lines().next().unwrap_or_default().trim(),
        given => given,
    };
    if title.is_empty() {
        return Err(CommandError::new("report.empty"));
    }
    if title.chars().count() > MAX_TITLE || title.chars().any(char::is_control) {
        return Err(CommandError::new("report.badTitle").with("max", MAX_TITLE));
    }
    let url = format!(
        "{ISSUE_URL}?labels={}&title={}&body={}",
        kind.label(),
        encode(title),
        encode(body)
    );
    if url.len() > MAX_URL {
        return Err(CommandError::new("report.tooLong"));
    }
    Ok(url)
}

/// Opens the report as a GitHub issue draft in the system browser.
#[tauri::command(async)]
pub fn report_open(
    app: AppHandle,
    kind: ReportKind,
    title: String,
    body: String,
) -> Result<(), CommandError> {
    let url = issue_url(kind, &title, &body)?;
    app.opener().open_url(&url, None::<&str>).map_err(|error| {
        CommandError::new("app.openLink")
            .with("url", ISSUE_URL)
            .with("detail", error)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_draft_goes_to_the_fixed_address_with_everything_encoded() {
        let url = issue_url(
            ReportKind::Bug,
            "Kupferfläche weg & mehr",
            "Zeile 1\nZeile 2: 100 % #1",
        )
        .unwrap();
        assert!(url.starts_with("https://github.com/Tronic3D/TronicCAD/issues/new?labels=bug&"));
        assert!(url.contains("&title=Kupferfl%C3%A4che%20weg%20%26%20mehr&"));
        assert!(url.ends_with("&body=Zeile%201%0AZeile%202%3A%20100%20%25%20%231"));
    }

    #[test]
    fn each_kind_gets_its_label_and_a_missing_title_takes_the_first_line() {
        let url = issue_url(ReportKind::Feature, "  ", "\n Wunsch: Raster\nDetails").unwrap();
        assert!(url.contains("labels=enhancement&title=Wunsch%3A%20Raster&"));
        assert!(issue_url(ReportKind::Question, "Frage", "")
            .unwrap()
            .contains("labels=question&"));
    }

    #[test]
    fn empty_overlong_and_odd_reports_are_refused() {
        let code = |result: Result<String, CommandError>| result.unwrap_err().code;
        assert_eq!(
            code(issue_url(ReportKind::Bug, " ", " \n ")),
            "report.empty"
        );
        assert_eq!(
            code(issue_url(ReportKind::Bug, &"x".repeat(MAX_TITLE + 1), "")),
            "report.badTitle"
        );
        assert_eq!(
            code(issue_url(ReportKind::Bug, "Titel\u{7}", "")),
            "report.badTitle"
        );
        assert_eq!(
            code(issue_url(ReportKind::Bug, "Titel", &"ä".repeat(MAX_URL))),
            "report.tooLong"
        );
    }
}
