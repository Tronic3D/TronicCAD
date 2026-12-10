//! Reads boards and schematics exported from EasyEDA Standard. The files are
//! only read; they become a TronicCAD board and schematic, and what TronicCAD
//! cannot hold is counted in the notes. See `docs/specs/easyeda-import.md`.
//!
//! The format is not published as a standard. Every shape is one line of
//! fields separated by `~`; a part (`LIB`) holds its shapes separated by
//! `#@$`. One unit is 10 mil, and y points down, as in TronicCAD.

pub mod board;
mod path;
pub mod project;
pub mod schematic;

use std::collections::BTreeMap;

use serde_json::Value;

pub use board::{import_board, source_pads, BoardImport, SourcePad};
pub use project::{import_project, ProjectImport};
pub use schematic::{import_schematic, source_pins, SchematicImport, SourcePin};

/// Larger files are refused before they are read.
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EasyedaError {
    #[error("not an EasyEDA Standard file: {0}")]
    NotEasyeda(String),
    /// The file is a schematic, a symbol or a footprint, not a board.
    #[error("not a board but document type {0}")]
    NotBoard(String),
    /// The file is a board, a symbol or a footprint, not a schematic.
    #[error("not a schematic but document type {0}")]
    NotSchematic(String),
    /// The file is neither a board nor a schematic, but a symbol, a
    /// footprint or another document, by EasyEDA's number.
    #[error("neither a board nor a schematic but document type {0}")]
    Unsupported(String),
    /// Two boards or two schematics were given for one project.
    #[error("two boards or two schematics")]
    Twice,
    /// The file was read, but what it describes does not hold together.
    #[error("the file does not hold together: {0}")]
    Inconsistent(String),
}

/// What an EasyEDA Standard file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentKind {
    Board,
    Schematic,
    /// Another document, such as a symbol or a footprint, by EasyEDA's number.
    Other(String),
}

pub(crate) fn parse(text: &str) -> Result<Value, EasyedaError> {
    serde_json::from_str(text).map_err(|error| EasyedaError::NotEasyeda(error.to_string()))
}

pub(crate) fn kind_of(json: &Value) -> Result<DocumentKind, EasyedaError> {
    let read = |value: &Value| match value {
        Value::String(kind) => Some(kind.clone()),
        Value::Number(kind) => Some(kind.to_string()),
        _ => None,
    };
    let kind = json
        .get("head")
        .filter(|head| head.is_object())
        .and_then(|head| read(&head["docType"]))
        // A schematic of several sheets has its type at the top.
        .or_else(|| read(&json["docType"]))
        .ok_or_else(|| EasyedaError::NotEasyeda("no document type".to_owned()))?;
    let shapes = json["shape"].is_array();
    Ok(match kind.as_str() {
        "3" if shapes => DocumentKind::Board,
        "1" if shapes => DocumentKind::Schematic,
        "5" if json["schematics"].is_array() => DocumentKind::Schematic,
        "1" | "3" | "5" => return Err(EasyedaError::NotEasyeda("no shapes".to_owned())),
        _ => DocumentKind::Other(kind),
    })
}

/// Whether a file is a board, a schematic or something else.
pub fn document_kind(text: &str) -> Result<DocumentKind, EasyedaError> {
    kind_of(&parse(text)?)
}

/// What was changed or left out, as translation keys with counts.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Notes(pub BTreeMap<String, usize>);

impl Notes {
    pub(crate) fn add(&mut self, key: &str) {
        *self.0.entry(key.to_owned()).or_default() += 1;
    }
}
