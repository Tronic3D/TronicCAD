//! Looks through one of the user's libraries for parts that are incomplete
//! or do not fit together (docs/specs/library-care.md). It changes nothing.

use std::path::Path;

use serde::Serialize;
use tronic_pcb::FootprintDef;
use tronic_schematic::SymbolKind;

use crate::library_folder::Contents;

/// What is wrong; the order is the one the findings are listed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FindingKind {
    /// A file that cannot be read, or that holds a part another file has.
    Unreadable,
    /// The symbol names a footprint no library has.
    UnknownFootprint,
    /// Pins for which the symbol's footprint has no pad.
    PinWithoutPad,
    /// The file of the footprint's 3D model is not there.
    ModelMissing,
    NoFootprint,
    /// Neither a 3D model nor a body.
    NoModel,
    /// The library does not say under which licence its parts are.
    NoLicense,
}

impl FindingKind {
    /// Whether the part cannot work as it is; the others are hints.
    pub fn is_error(self) -> bool {
        self <= Self::ModelMissing
    }
}

/// What a finding is about, and so where it is put right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Subject {
    Symbol,
    Footprint,
    /// A file or the library as a whole.
    Library,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub kind: FindingKind,
    pub error: bool,
    pub subject: Subject,
    /// The part's id; empty for the library itself.
    pub id: String,
    /// The part's name, or the file that cannot be read.
    pub name: String,
    /// The footprint, the pin numbers, the model file or the reason.
    pub detail: String,
}

fn finding(
    kind: FindingKind,
    subject: Subject,
    id: &str,
    name: &str,
    detail: impl Into<String>,
) -> Finding {
    Finding {
        kind,
        error: kind.is_error(),
        subject,
        id: id.to_owned(),
        name: name.to_owned(),
        detail: detail.into(),
    }
}

/// Checks a library read from `folder`. `find` looks footprints up that are
/// not in this library; `model_exists` says whether a model file is there,
/// packed or not.
pub fn check(
    folder: &Path,
    contents: &Contents,
    find: &dyn Fn(&str) -> Option<FootprintDef>,
    model_exists: &dyn Fn(&Path) -> bool,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    if contents.manifest.license.trim().is_empty() {
        findings.push(finding(
            FindingKind::NoLicense,
            Subject::Library,
            "",
            &contents.manifest.name,
            "",
        ));
    }
    for problem in &contents.problems {
        findings.push(finding(
            FindingKind::Unreadable,
            Subject::Library,
            "",
            &problem.file,
            problem.detail.clone(),
        ));
    }
    let own: std::collections::HashMap<&str, &FootprintDef> = contents
        .footprints
        .iter()
        .map(|stored| (stored.footprint.id.as_str(), &stored.footprint))
        .collect();
    for symbol in &contents.symbols {
        // A supply symbol is not a part on the board.
        if symbol.kind == SymbolKind::SupplyPort {
            continue;
        }
        let about =
            |kind, detail: String| finding(kind, Subject::Symbol, &symbol.id, &symbol.name, detail);
        let Some(id) = symbol
            .part
            .footprint
            .as_deref()
            .filter(|id| !id.trim().is_empty())
        else {
            findings.push(about(FindingKind::NoFootprint, String::new()));
            continue;
        };
        let elsewhere;
        let footprint = match own.get(id) {
            Some(footprint) => *footprint,
            None => match find(id) {
                Some(found) => {
                    elsewhere = found;
                    &elsewhere
                }
                None => {
                    findings.push(about(FindingKind::UnknownFootprint, id.to_owned()));
                    continue;
                }
            },
        };
        let mut without: Vec<&str> = symbol
            .pins
            .iter()
            .map(|pin| pin.number.as_str())
            .filter(|number| footprint.pad_of_pin(number, symbol.pins.len()).is_none())
            .collect();
        // A pin that several units show is named once.
        let mut seen = std::collections::HashSet::new();
        without.retain(|number| seen.insert(*number));
        if !without.is_empty() {
            findings.push(about(FindingKind::PinWithoutPad, without.join(", ")));
        }
    }
    for stored in &contents.footprints {
        let footprint = &stored.footprint;
        let about = |kind, detail: String| {
            finding(
                kind,
                Subject::Footprint,
                &footprint.id,
                &footprint.name,
                detail,
            )
        };
        match &stored.model {
            Some(model) if !model_exists(&Contents::model_path(folder, model)) => {
                findings.push(about(FindingKind::ModelMissing, model.file.clone()));
            }
            Some(_) => {}
            // Holes and marks have no part on them.
            None if footprint.solids().is_empty()
                && footprint.pads.iter().any(|pad| !pad.number.is_empty()) =>
            {
                findings.push(about(FindingKind::NoModel, String::new()));
            }
            None => {}
        }
    }
    findings.sort_by(|a, b| {
        (a.kind, a.subject, a.name.to_lowercase()).cmp(&(b.kind, b.subject, b.name.to_lowercase()))
    });
    findings
}
