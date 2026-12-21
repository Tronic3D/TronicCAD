//! Accepted parts go into the TronicCAD library (Etappe D4, docs/specs/sharing.md):
//! after the review on the website, the package of a part is written into the
//! library folder with its credit, and goes out with the next library version.
//!
//! Each part carries in its provenance where it came from, whom it credits and
//! its licence; `LIZENZEN/EINREICHUNGEN.md` lists them all. The contact address
//! of a package is never written anywhere.

use std::fs;
use std::path::Path;

use thiserror::Error;
use tronic_project::library_folder::{self, ModelSource};

use crate::{clean_name, web_link, SharedPart, FORMAT, LICENSE, OWN_SOURCE, VERSION};

/// The credit of an anonymous part.
pub const COMMUNITY: &str = "TronicCAD-Gemeinschaft";
/// The licence as the library names it.
pub const LIBRARY_LICENSE: &str = "CC BY-SA 4.0";
/// The list of accepted parts and their credits, in the licence folder.
pub const CREDITS_FILE: &str = "LIZENZEN/EINREICHUNGEN.md";
const MODEL_EXTENSIONS: [&str; 5] = ["step", "stp", "wrl", "stl", "obj"];

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AcceptError {
    #[error("not a shared part of version 1 under CC-BY-SA-4.0")]
    NotAPackage,
    #[error("{0} was not made in the designer, so it may not go into the library")]
    NotOwn(String),
    #[error("the name for the credit is too long or holds control characters")]
    BadAttribution,
    #[error("the library already has a part named {0}; rename the part first")]
    NameTaken(String),
    #[error("the 3D model is no file of the kinds STEP, WRL, STL or OBJ")]
    BadModel,
    #[error("the date must be written as YYYY-MM-DD")]
    BadDate,
    #[error("{0}")]
    Library(String),
}

/// What was written, for the report of the tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accepted {
    pub symbol: String,
    pub footprint: Option<String>,
    pub model: bool,
    pub credit: String,
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let clean: Vec<u8> = text.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    if !clean.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for chunk in clean.chunks(4) {
        let padding = chunk.iter().rev().take_while(|c| **c == b'=').count();
        if padding > 2 {
            return None;
        }
        let mut n = 0_u32;
        for (i, c) in chunk.iter().enumerate() {
            let digit = if i >= 4 - padding { 0 } else { value(*c)? };
            n = (n << 6) | u32::from(digit);
        }
        let bytes = n.to_be_bytes();
        out.extend_from_slice(bytes.get(1..4 - padding).unwrap_or_default());
    }
    Some(out)
}

fn valid_date(date: &str) -> bool {
    let parts: Vec<&str> = date.split('-').collect();
    matches!(parts.as_slice(), [y, m, d]
        if y.len() == 4 && m.len() == 2 && d.len() == 2
            && date.chars().all(|c| c.is_ascii_digit() || c == '-')
            && (1..=12).contains(&m.parse::<u32>().unwrap_or(0))
            && (1..=31).contains(&d.parse::<u32>().unwrap_or(0)))
}

fn library_error(error: impl std::fmt::Display) -> AcceptError {
    AcceptError::Library(error.to_string())
}

/// Whether a symbol or footprint of this name is in the library already.
fn taken(folder: &Path, name: &str) -> Result<bool, AcceptError> {
    let contents = library_folder::read(folder).map_err(library_error)?;
    let same = |other: &str| other.eq_ignore_ascii_case(name);
    Ok(contents.symbols.iter().any(|symbol| same(&symbol.name))
        || contents
            .footprints
            .iter()
            .any(|stored| same(&stored.footprint.name)))
}

/// Writes an accepted part into the library folder `folder`, accepted on `date`
/// (YYYY-MM-DD). Nothing is written when a check fails.
///
/// # Errors
/// When the package is not one the program sends, came from elsewhere, holds a
/// name the library has, or the folder cannot be written.
pub fn accept(part: &SharedPart, folder: &Path, date: &str) -> Result<Accepted, AcceptError> {
    if part.format != FORMAT || part.version != VERSION || part.license != LICENSE {
        return Err(AcceptError::NotAPackage);
    }
    if !valid_date(date) {
        return Err(AcceptError::BadDate);
    }
    // The server is meant to check this too; the library must not rely on it.
    if part.symbol.provenance.source != OWN_SOURCE {
        return Err(AcceptError::NotOwn(part.symbol.name.clone()));
    }
    if let Some(footprint) = part
        .footprint
        .as_ref()
        .filter(|footprint| footprint.provenance.source != OWN_SOURCE)
    {
        return Err(AcceptError::NotOwn(footprint.name.clone()));
    }
    let credit = clean_name(part.attribution.as_deref())
        .map_err(|_| AcceptError::BadAttribution)?
        .unwrap_or_else(|| COMMUNITY.to_owned());
    let names = std::iter::once(part.symbol.name.as_str()).chain(
        part.footprint
            .as_ref()
            .map(|footprint| footprint.name.as_str()),
    );
    for name in names {
        if taken(folder, name)? {
            return Err(AcceptError::NameTaken(name.to_owned()));
        }
    }
    let model = match &part.model {
        None => None,
        Some(file) => {
            let extension = file
                .name
                .rsplit_once('.')
                .map(|(_, extension)| extension.to_ascii_lowercase())
                .filter(|extension| MODEL_EXTENSIONS.contains(&extension.as_str()))
                .ok_or(AcceptError::BadModel)?;
            let bytes = decode_base64(&file.data)
                .filter(|bytes| !bytes.is_empty())
                .ok_or(AcceptError::BadModel)?;
            Some((extension, bytes, file.scale, file.z_offset))
        }
    };

    let provenance = |name: &str, mut old: tronic_schematic::Provenance| {
        old.source = format!("Einreichung Gemeinschaft:{name}, angenommen {date}");
        old.author.clone_from(&credit);
        old.license = LIBRARY_LICENSE.to_owned();
        old.reviewed = true;
        old.changes.clear();
        old
    };
    let mut symbol = part.symbol.clone();
    symbol.id = format!("own:{}", symbol.name);
    symbol.provenance = provenance(&symbol.name, symbol.provenance.clone());
    // A datasheet goes along only as a web link.
    symbol.part.datasheet = part
        .datasheet
        .clone()
        .or(symbol.part.datasheet.clone())
        .filter(|link| web_link(link));
    symbol.part.model_3d = None;

    match &part.footprint {
        None => {
            symbol.part.footprint = None;
            library_folder::save_symbol(folder, &symbol).map_err(library_error)?;
        }
        Some(footprint) => {
            let mut footprint = footprint.clone();
            footprint.id = format!("own:{}", footprint.name);
            footprint.provenance = provenance(&footprint.name, footprint.provenance.clone());
            footprint.model = None;
            symbol.part.footprint = Some(footprint.id.clone());
            // The model is written to a file of its own first, because the
            // library takes models only as files; it goes with `staged`.
            let staged = tempfile::tempdir().map_err(library_error)?;
            let model_path = staged.path().join(format!(
                "{}.{}",
                tronic_project::location::file_stem(&footprint.name)
                    .unwrap_or_else(|_| "model".to_owned()),
                model
                    .as_ref()
                    .map_or("step", |(extension, ..)| extension.as_str())
            ));
            let source = match &model {
                None => ModelSource::None,
                Some((_, bytes, scale, z_offset)) => {
                    fs::write(&model_path, bytes).map_err(library_error)?;
                    ModelSource::File {
                        path: &model_path,
                        scale: *scale,
                        z_offset: *z_offset,
                        offset: [0.0; 3],
                        rotate: [0.0; 3],
                    }
                }
            };
            library_folder::save_part(folder, &symbol, &footprint, source)
                .map_err(library_error)?;
        }
    }
    let accepted = Accepted {
        symbol: symbol.name.clone(),
        footprint: part
            .footprint
            .as_ref()
            .map(|footprint| footprint.name.clone()),
        model: model.is_some(),
        credit,
    };
    note_credit(folder, &accepted, date)?;
    Ok(accepted)
}

/// Adds the part to the list of accepted parts, which comes with the library.
fn note_credit(folder: &Path, accepted: &Accepted, date: &str) -> Result<(), AcceptError> {
    let path = folder.join(CREDITS_FILE);
    let mut text = fs::read_to_string(&path).unwrap_or_else(|_| {
        "# Eingereichte Bauteile\n\nDiese Bauteile wurden von Nutzerinnen und Nutzern \
         eingereicht, geprüft und angenommen. Sie stehen unter CC BY-SA 4.0 und nennen \
         ihre Urheber; anonyme Beiträge als TronicCAD-Gemeinschaft.\n\n\
         | Bauteil | Footprint | 3D-Modell | Urheber | Angenommen |\n|---|---|---|---|---|\n"
            .to_owned()
    });
    let cell = |value: &str| value.replace('|', "\\|");
    text.push_str(&format!(
        "| {} | {} | {} | {} | {date} |\n",
        cell(&accepted.symbol),
        accepted.footprint.as_deref().map_or("–".to_owned(), cell),
        if accepted.model { "ja" } else { "nein" },
        cell(&accepted.credit),
    ));
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(library_error)?;
    }
    fs::write(&path, text).map_err(library_error)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::{base64, ModelFile};
    use tronic_pcb::FootprintDef;
    use tronic_schematic::SymbolDef;

    fn package(name: &str) -> SharedPart {
        let symbol: SymbolDef = serde_json::from_value(serde_json::json!({
            "id": format!("own:{name}"), "name": name, "category": "custom", "kind": "part",
            "reference_prefix": "U", "default_value": name, "description": "Sensor",
            "graphics": [],
            "pins": [
                {"number":"1","name":"VCC","kind":"power_in","at":{"x":0,"y":0},"direction":"left","length":2540000},
                {"number":"2","name":"GND","kind":"power_in","at":{"x":0,"y":2540000},"direction":"left","length":2540000}
            ],
            "part": {"footprint": null, "model_3d": null, "manufacturer": "", "part_number": "", "datasheet": "C:/lokal.pdf", "limits": [], "keywords": "", "footprint_filters": []},
            "provenance": {"source": "Own library", "author": "", "license": "", "reviewed": false}
        }))
        .unwrap();
        let footprint: FootprintDef = serde_json::from_value(serde_json::json!({
            "id": format!("own:{name}_FP"), "name": format!("{name}_FP"),
            "pads": [
                {"number":"1","at":{"x":0,"y":0},"size":{"x":1000000,"y":1000000},"shape":"rect","drill":null,"plated":true},
                {"number":"2","at":{"x":2000000,"y":0},"size":{"x":1000000,"y":1000000},"shape":"rect","drill":null,"plated":true}
            ],
            "silk": [], "courtyard": [{"x":-1000000,"y":-1000000},{"x":3000000,"y":1000000}],
            "provenance": {"source": "Own library", "author": "", "license": "", "reviewed": false},
            "body": [], "graphics": []
        }))
        .unwrap();
        SharedPart {
            format: FORMAT.to_owned(),
            version: VERSION,
            license: LICENSE.to_owned(),
            attribution: Some("Erika Muster".to_owned()),
            contact: Some("erika@example.org".to_owned()),
            program: "TronicCAD 0.4.0".to_owned(),
            symbol,
            footprint: Some(footprint),
            model: Some(ModelFile {
                name: "eigen.STL".to_owned(),
                data: base64(b"solid x\nendsolid x\n"),
                scale: 1.0,
                z_offset: 0.0,
            }),
            datasheet: Some("https://example.org/sensor.pdf".to_owned()),
        }
    }

    fn library() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        library_folder::create(dir.path(), "Basisbibliothek Test").unwrap();
        dir
    }

    fn everything_in(folder: &Path) -> String {
        let mut text = String::new();
        for sub in ["symbols", "footprints", "LIZENZEN"] {
            for entry in fs::read_dir(folder.join(sub))
                .into_iter()
                .flatten()
                .flatten()
            {
                text.push_str(&fs::read_to_string(entry.path()).unwrap_or_default());
            }
        }
        text
    }

    #[test]
    fn an_accepted_part_goes_in_with_its_credit_and_licence_but_without_the_contact() {
        let dir = library();
        let accepted = accept(&package("Sensor"), dir.path(), "2026-12-20").unwrap();
        assert_eq!(accepted.credit, "Erika Muster");
        assert!(accepted.model);
        let contents = library_folder::read(dir.path()).unwrap();
        let symbol = &contents.symbols[0];
        assert_eq!(symbol.id, "own:Sensor");
        assert_eq!(symbol.part.footprint.as_deref(), Some("own:Sensor_FP"));
        assert_eq!(
            symbol.part.datasheet.as_deref(),
            Some("https://example.org/sensor.pdf")
        );
        assert_eq!(symbol.provenance.author, "Erika Muster");
        assert_eq!(symbol.provenance.license, "CC BY-SA 4.0");
        assert_eq!(
            symbol.provenance.source,
            "Einreichung Gemeinschaft:Sensor, angenommen 2026-12-20"
        );
        let stored = &contents.footprints[0];
        assert_eq!(stored.footprint.provenance.author, "Erika Muster");
        let model = stored.model.as_ref().expect("the model came along");
        let bytes = fs::read(dir.path().join("3dmodels").join(&model.file)).unwrap();
        assert_eq!(bytes, b"solid x\nendsolid x\n");
        let all = everything_in(dir.path());
        assert!(!all.contains("erika@example.org"), "the contact stays out");
        assert!(all.contains("| Sensor | Sensor_FP | ja | Erika Muster | 2026-12-20 |"));
    }

    #[test]
    fn an_anonymous_part_credits_the_community_and_a_second_one_is_listed_too() {
        let dir = library();
        let mut anonymous = package("Anonym");
        anonymous.attribution = None;
        anonymous.model = None;
        anonymous.footprint = None;
        let accepted = accept(&anonymous, dir.path(), "2026-12-21").unwrap();
        assert_eq!(accepted.credit, COMMUNITY);
        accept(&package("Sensor"), dir.path(), "2026-12-21").unwrap();
        let list = fs::read_to_string(dir.path().join(CREDITS_FILE)).unwrap();
        assert!(list.contains("| Anonym | – | nein | TronicCAD-Gemeinschaft | 2026-12-21 |"));
        assert_eq!(list.matches("2026-12-21 |").count(), 2);
    }

    #[test]
    fn what_may_not_go_in_is_refused_and_nothing_is_written() {
        let dir = library();
        accept(&package("Sensor"), dir.path(), "2026-12-20").unwrap();
        let before = everything_in(dir.path());
        let mut foreign = package("Fremd");
        foreign.symbol.provenance.source = "KiCad-Bibliothek Device:R".to_owned();
        let mut foreign_footprint = package("Fremd2");
        if let Some(footprint) = foreign_footprint.footprint.as_mut() {
            footprint.provenance.source = "EasyEDA".to_owned();
        }
        let mut other_licence = package("Lizenz");
        other_licence.license = "MIT".to_owned();
        let mut bad_model = package("Modell");
        if let Some(model) = bad_model.model.as_mut() {
            model.name = "virus.exe".to_owned();
        }
        let mut bad_data = package("Daten");
        if let Some(model) = bad_data.model.as_mut() {
            model.data = "%%%".to_owned();
        }
        let mut long_credit = package("Lang");
        long_credit.attribution = Some("x".repeat(200));
        let cases = [
            (
                package("sensor"),
                AcceptError::NameTaken("sensor".to_owned()),
            ),
            (foreign, AcceptError::NotOwn("Fremd".to_owned())),
            (
                foreign_footprint,
                AcceptError::NotOwn("Fremd2_FP".to_owned()),
            ),
            (other_licence, AcceptError::NotAPackage),
            (bad_model, AcceptError::BadModel),
            (bad_data, AcceptError::BadModel),
            (long_credit, AcceptError::BadAttribution),
        ];
        for (part, error) in cases {
            assert_eq!(accept(&part, dir.path(), "2026-12-20"), Err(error));
        }
        assert_eq!(
            accept(&package("Datum"), dir.path(), "20.12.2026"),
            Err(AcceptError::BadDate)
        );
        assert_eq!(everything_in(dir.path()), before);
    }

    #[test]
    fn base64_comes_back_as_it_went() {
        for bytes in [&b""[..], b"a", b"ab", b"abc", b"abcd", &[0, 255, 128, 7, 9]] {
            assert_eq!(decode_base64(&base64(bytes)).as_deref(), Some(bytes));
        }
        assert_eq!(decode_base64("QQ="), None);
        assert_eq!(decode_base64("Q==="), None);
    }
}
