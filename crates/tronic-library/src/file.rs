//! The `.troniclib` library file: symbols and footprints in JSON, version
//! checked. Files without footprints are what older versions wrote.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use thiserror::Error;
use tronic_pcb::FootprintDef;
use tronic_schematic::{validate_symbol, SymbolDef};

pub const LIBRARY_EXTENSION: &str = "troniclib";
const FORMAT_ID: &str = "troniclibrary";
const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum LibraryError {
    #[error("not a TronicCAD library")]
    NotALibrary,
    #[error("library uses format {found}, this build supports up to {supported}")]
    UnsupportedVersion { found: u32, supported: u32 },
    #[error("invalid symbol: {0}")]
    InvalidSymbol(String),
    #[error("invalid footprint: {0}")]
    InvalidFootprint(String),
}

/// Everything a library file holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Library {
    pub symbols: Vec<SymbolDef>,
    pub footprints: Vec<FootprintDef>,
}

#[derive(Serialize, Deserialize)]
struct LibraryFile {
    format: String,
    format_version: u32,
    #[serde(default)]
    symbols: Vec<SymbolDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    footprints: Vec<FootprintDef>,
}

#[derive(Deserialize)]
struct Header {
    format: String,
    format_version: u32,
}

pub fn encode_library(symbols: &[SymbolDef]) -> Result<Vec<u8>, LibraryError> {
    encode_full(&Library {
        symbols: symbols.to_vec(),
        footprints: Vec::new(),
    })
}

pub fn decode_library(bytes: &[u8]) -> Result<Vec<SymbolDef>, LibraryError> {
    Ok(decode_full(bytes)?.symbols)
}

pub fn encode_full(library: &Library) -> Result<Vec<u8>, LibraryError> {
    let file = LibraryFile {
        format: FORMAT_ID.to_owned(),
        format_version: FORMAT_VERSION,
        symbols: library.symbols.clone(),
        footprints: library.footprints.clone(),
    };
    serde_json::to_vec_pretty(&file).map_err(|_| LibraryError::NotALibrary)
}

fn check_footprint(footprint: &FootprintDef) -> Result<(), String> {
    if footprint.id.trim().is_empty() || footprint.name.trim().is_empty() {
        return Err("id or name missing".to_owned());
    }
    if footprint.pads.is_empty() {
        return Err(format!("{}: no pads", footprint.id));
    }
    let mut numbers = HashSet::new();
    for pad in &footprint.pads {
        if pad.size.x <= 0 || pad.size.y <= 0 || pad.drill.is_some_and(|drill| drill <= 0) {
            return Err(format!("{}: pad {} has no size", footprint.id, pad.number));
        }
        if !pad.number.is_empty() && !numbers.insert(pad.number.as_str()) {
            return Err(format!("{}: pad {} twice", footprint.id, pad.number));
        }
    }
    Ok(())
}

pub fn decode_full(bytes: &[u8]) -> Result<Library, LibraryError> {
    let header: Header = serde_json::from_slice(bytes).map_err(|_| LibraryError::NotALibrary)?;
    if header.format != FORMAT_ID {
        return Err(LibraryError::NotALibrary);
    }
    if header.format_version > FORMAT_VERSION {
        return Err(LibraryError::UnsupportedVersion {
            found: header.format_version,
            supported: FORMAT_VERSION,
        });
    }
    let file: LibraryFile = serde_json::from_slice(bytes).map_err(|_| LibraryError::NotALibrary)?;
    for symbol in &file.symbols {
        validate_symbol(symbol).map_err(LibraryError::InvalidSymbol)?;
    }
    let mut ids = HashSet::new();
    for footprint in &file.footprints {
        check_footprint(footprint).map_err(LibraryError::InvalidFootprint)?;
        if !ids.insert(footprint.id.as_str()) {
            return Err(LibraryError::InvalidFootprint(format!(
                "{} twice",
                footprint.id
            )));
        }
    }
    Ok(Library {
        symbols: file.symbols,
        footprints: file.footprints,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::builtin;

    #[test]
    fn round_trip_keeps_all_symbols() {
        let symbols = builtin();
        let bytes = encode_library(&symbols).unwrap();
        assert_eq!(decode_library(&bytes).unwrap(), symbols);
    }

    #[test]
    fn rejects_foreign_files_and_newer_versions() {
        assert!(matches!(
            decode_library(b"{}"),
            Err(LibraryError::NotALibrary)
        ));
        assert!(matches!(
            decode_library(br#"{"format":"other","format_version":1}"#),
            Err(LibraryError::NotALibrary)
        ));
        assert!(matches!(
            decode_library(br#"{"format":"troniclibrary","format_version":9}"#),
            Err(LibraryError::UnsupportedVersion { found: 9, .. })
        ));
    }

    #[test]
    fn footprints_travel_with_the_symbols_and_old_files_still_read() {
        let library = Library {
            symbols: builtin().into_iter().take(2).collect(),
            footprints: crate::footprints().into_iter().take(3).collect(),
        };
        let bytes = encode_full(&library).unwrap();
        assert_eq!(decode_full(&bytes).unwrap(), library);
        // A file of the first version has no footprints.
        let old = encode_library(&library.symbols).unwrap();
        assert!(!String::from_utf8_lossy(&old).contains("footprints"));
        assert_eq!(decode_full(&old).unwrap().footprints, Vec::new());

        let mut broken = library.clone();
        broken.footprints[0].pads.clear();
        assert!(matches!(
            decode_full(&encode_full(&broken).unwrap()),
            Err(LibraryError::InvalidFootprint(_))
        ));
        let mut twice = library;
        twice.footprints[1] = twice.footprints[0].clone();
        assert!(matches!(
            decode_full(&encode_full(&twice).unwrap()),
            Err(LibraryError::InvalidFootprint(_))
        ));
    }

    #[test]
    fn rejects_symbols_with_repeated_pins() {
        let mut symbol = builtin().remove(0);
        let first = symbol.pins[0].clone();
        symbol.pins.push(first);
        let bytes = encode_library(&[symbol]).unwrap();
        assert!(matches!(
            decode_library(&bytes),
            Err(LibraryError::InvalidSymbol(_))
        ));
    }
}
