//! Sharing parts of the user's own libraries with everyone.
//! Specification: `docs/specs/sharing.md`, interface: `docs/SHARING_API.md`.
//!
//! A part is sent as one package: symbol, footprint with its body, a 3D
//! model only if the user made it, a datasheet only as a web link. Nothing
//! is sent without the user's click and consent to CC BY-SA 4.0. Parts that
//! came from another library (KiCad, EasyEDA, the built-in one) cannot be
//! shared: their licences do not simply allow it.

pub mod accept;
mod client;

pub use client::{ShareClient, Status, Submission};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tronic_pcb::FootprintDef;
use tronic_schematic::SymbolDef;

pub const FORMAT: &str = "tronic-shared-part";
pub const VERSION: u32 = 1;
/// The licence every shared part is given (SPDX).
pub const LICENSE: &str = "CC-BY-SA-4.0";
/// The provenance source of parts made in the program's designer.
pub const OWN_SOURCE: &str = "Own library";
/// Largest package, as JSON.
pub const MAX_PACKAGE_BYTES: usize = 2 * 1024 * 1024;
/// The address used until troniccad.de offers the interface.
pub const DEFAULT_SERVER: &str = "https://troniccad.de/api/v1/";
const MAX_NAME_CHARS: usize = 80;
const MAX_CONTACT_CHARS: usize = 120;

#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum ShareError {
    #[error("the part comes from {origin} and cannot be shared")]
    NotOwn { origin: String },
    #[error("the name for the credit is too long or holds control characters")]
    BadAttribution,
    #[error("the contact address is not an e-mail address")]
    BadContact,
    #[error("the package is larger than 2 MB")]
    TooLarge,
    #[error("the server address must be https (http only on this computer)")]
    BadServer,
    #[error("the server could not be reached: {detail}")]
    Network { detail: String },
    #[error("the server did not answer in time")]
    Timeout,
    #[error("the server answered with status {status}")]
    Server { status: u16 },
    #[error("the server's answer could not be read")]
    BadAnswer,
}

/// A 3D model the user made, as its file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelFile {
    pub name: String,
    /// The file, base64.
    pub data: String,
    pub scale: f32,
    pub z_offset: f32,
}

/// One part as it is sent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SharedPart {
    pub format: String,
    pub version: u32,
    pub license: String,
    /// The name to credit; none for an anonymous part.
    pub attribution: Option<String>,
    /// An address for questions of the reviewers; never published.
    pub contact: Option<String>,
    /// The program that made the package, such as "TronicCAD 0.1.0".
    pub program: String,
    pub symbol: SymbolDef,
    pub footprint: Option<FootprintDef>,
    pub model: Option<ModelFile>,
    /// The datasheet as a web link; local files are never sent.
    pub datasheet: Option<String>,
}

/// A model file found with the part, and whether the user made it.
pub struct ModelSource {
    pub name: String,
    pub bytes: Vec<u8>,
    pub scale: f32,
    pub z_offset: f32,
    pub own_work: bool,
}

/// What goes out, for the preview: nothing here is hidden from the user.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub name: String,
    pub pins: usize,
    pub pads: usize,
    pub body_parts: usize,
    pub model: Option<String>,
    /// A model was found but stays here, because the user did not make it.
    pub model_left_out: bool,
    pub datasheet: Option<String>,
    /// A local datasheet file was found and stays here.
    pub datasheet_left_out: bool,
    pub bytes: usize,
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

fn web_link(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && !lower.contains(char::is_whitespace)
}

fn clean_name(name: Option<&str>) -> Result<Option<String>, ShareError> {
    let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    if name.chars().count() > MAX_NAME_CHARS || name.chars().any(char::is_control) {
        return Err(ShareError::BadAttribution);
    }
    Ok(Some(name.to_owned()))
}

fn clean_contact(contact: Option<&str>) -> Result<Option<String>, ShareError> {
    let Some(contact) = contact.map(str::trim).filter(|c| !c.is_empty()) else {
        return Ok(None);
    };
    let parts: Vec<&str> = contact.split('@').collect();
    let valid = parts.len() == 2
        && !parts[0].is_empty()
        && parts[1].contains('.')
        && !parts[1].starts_with('.')
        && !parts[1].ends_with('.')
        && contact.chars().count() <= MAX_CONTACT_CHARS
        && !contact.chars().any(|c| c.is_whitespace() || c.is_control());
    if !valid {
        return Err(ShareError::BadContact);
    }
    Ok(Some(contact.to_owned()))
}

/// Makes the package of a part, after the checks that keep others' work out.
pub fn package(
    symbol: &SymbolDef,
    footprint: Option<&FootprintDef>,
    model: Option<ModelSource>,
    attribution: Option<&str>,
    contact: Option<&str>,
    program: &str,
) -> Result<SharedPart, ShareError> {
    if symbol.provenance.source != OWN_SOURCE {
        return Err(ShareError::NotOwn {
            origin: symbol.provenance.source.clone(),
        });
    }
    if let Some(footprint) = footprint {
        if footprint.provenance.source != OWN_SOURCE {
            return Err(ShareError::NotOwn {
                origin: footprint.provenance.source.clone(),
            });
        }
    }
    let attribution = clean_name(attribution)?;
    let contact = clean_contact(contact)?;
    let datasheet = symbol
        .part
        .datasheet
        .as_deref()
        .filter(|link| web_link(link))
        .map(|link| link.trim().to_owned());
    let mut symbol = symbol.clone();
    // A local path tells about the user's computer: it stays here.
    if symbol
        .part
        .datasheet
        .as_deref()
        .is_some_and(|d| !web_link(d))
    {
        symbol.part.datasheet = None;
    }
    // The model goes as its file, not as the mesh read from it.
    let footprint = footprint.map(|f| {
        let mut f = f.clone();
        f.model = None;
        f
    });
    let model = model.filter(|m| m.own_work).map(|m| ModelFile {
        name: m.name,
        data: base64(&m.bytes),
        scale: m.scale,
        z_offset: m.z_offset,
    });
    let part = SharedPart {
        format: FORMAT.to_owned(),
        version: VERSION,
        license: LICENSE.to_owned(),
        attribution,
        contact,
        program: program.to_owned(),
        symbol,
        footprint,
        model,
        datasheet,
    };
    if size(&part) > MAX_PACKAGE_BYTES {
        return Err(ShareError::TooLarge);
    }
    Ok(part)
}

fn size(part: &SharedPart) -> usize {
    serde_json::to_vec(part).map_or(usize::MAX, |bytes| bytes.len())
}

/// What a package holds, for the preview before sending.
pub fn summary(part: &SharedPart, model_found: bool, local_datasheet: bool) -> Summary {
    Summary {
        name: part.symbol.name.clone(),
        pins: part.symbol.pins.len(),
        pads: part.footprint.as_ref().map_or(0, |f| f.pads.len()),
        body_parts: part.footprint.as_ref().map_or(0, |f| f.body.len()),
        model: part.model.as_ref().map(|m| m.name.clone()),
        model_left_out: model_found && part.model.is_none(),
        datasheet: part.datasheet.clone(),
        datasheet_left_out: local_datasheet,
        bytes: size(part),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use tronic_schematic::Provenance;

    fn provenance(source: &str) -> Provenance {
        Provenance {
            source: source.to_owned(),
            author: "User".to_owned(),
            license: "Set by the user".to_owned(),
            reviewed: false,
            changes: Vec::new(),
        }
    }

    fn symbol(source: &str, datasheet: Option<&str>) -> SymbolDef {
        let mut symbol: SymbolDef = serde_json::from_value(serde_json::json!({
            "id": "own:sensor", "name": "Sensor", "category": "custom", "kind": "part",
            "reference_prefix": "U", "default_value": "Sensor", "description": "",
            "graphics": [], "pins": [],
            "part": {}, "provenance": { "source": "x", "author": "x", "license": "x", "reviewed": false }
        }))
        .unwrap();
        symbol.provenance = provenance(source);
        symbol.part.datasheet = datasheet.map(str::to_owned);
        symbol
    }

    fn model(own_work: bool) -> ModelSource {
        ModelSource {
            name: "sensor.step".into(),
            bytes: b"ISO-10303-21;".to_vec(),
            scale: 1.0,
            z_offset: 0.0,
            own_work,
        }
    }

    #[test]
    fn an_own_part_goes_out_with_its_licence_and_without_local_paths() {
        let part = package(
            &symbol(OWN_SOURCE, Some("C:\\Daten\\sensor.pdf")),
            None,
            Some(model(true)),
            Some("  Erika  "),
            Some("erika@example.org"),
            "TronicCAD 0.1.0",
        )
        .unwrap();
        assert_eq!(
            (part.format.as_str(), part.version, part.license.as_str()),
            (FORMAT, 1, LICENSE)
        );
        assert_eq!(part.attribution.as_deref(), Some("Erika"));
        assert_eq!(part.symbol.part.datasheet, None);
        assert_eq!(part.datasheet, None);
        assert_eq!(part.model.as_ref().unwrap().data, "SVNPLTEwMzAzLTIxOw==");
        let text = serde_json::to_string(&part).unwrap();
        assert!(!text.contains("C:\\\\Daten"), "{text}");
        let preview = summary(&part, true, true);
        assert!(preview.datasheet_left_out && !preview.model_left_out);
    }

    #[test]
    fn a_web_datasheet_goes_along_and_a_model_of_others_stays() {
        let part = package(
            &symbol(OWN_SOURCE, Some("https://example.org/sensor.pdf")),
            None,
            Some(model(false)),
            None,
            None,
            "TronicCAD",
        )
        .unwrap();
        assert_eq!(
            part.datasheet.as_deref(),
            Some("https://example.org/sensor.pdf")
        );
        assert!(part.model.is_none() && part.attribution.is_none());
        assert!(summary(&part, true, false).model_left_out);
    }

    #[test]
    fn parts_of_other_libraries_and_bad_input_are_refused() {
        assert_eq!(
            package(&symbol("KiCad device", None), None, None, None, None, "T"),
            Err(ShareError::NotOwn {
                origin: "KiCad device".into()
            })
        );
        let own = symbol(OWN_SOURCE, None);
        assert_eq!(
            package(&own, None, None, Some(&"x".repeat(81)), None, "T"),
            Err(ShareError::BadAttribution)
        );
        for bad in ["nobody", "a@b", "a @b.de", "@b.de", "a@.de"] {
            assert_eq!(
                package(&own, None, None, None, Some(bad), "T"),
                Err(ShareError::BadContact),
                "{bad}"
            );
        }
        let large = ModelSource {
            bytes: vec![0; 2 * 1024 * 1024],
            ..model(true)
        };
        assert_eq!(
            package(&own, None, Some(large), None, None, "T"),
            Err(ShareError::TooLarge)
        );
    }
}
