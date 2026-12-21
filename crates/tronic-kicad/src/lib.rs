//! Reads KiCad libraries. The files are only read, never written: TronicCAD
//! keeps converted copies in the project, with their origin, licence and a
//! list of what differs from the original.

pub mod board;
pub mod footprints;
pub mod index;
pub mod ipc;
pub mod model3d;
pub mod schematic;
pub mod sexpr;
pub mod symbols;

use std::path::Path;

pub use board::{import_board, BoardImport};
pub use footprints::{import_footprint, ImportedFootprint};
pub use index::{
    build_index, default_footprint, footprint_candidates, plainest_fitting, FootprintEntry, Index,
    Mount, SymbolEntry,
};
pub use schematic::{import_schematic, Notes, SchematicImport};
pub use symbols::{import_library, ImportedSymbol, SymbolImport, SymbolSource, UnitPlacement};
pub use tronic_pcb::{adopt_board_footprints, adopt_schematic_nets, NetAdoption};

/// The licence of KiCad's own libraries, with the exception that designs made
/// with them are not covered by it.
pub const KICAD_LICENSE: &str = "CC-BY-SA-4.0 with KiCad library exception";

#[derive(Debug, thiserror::Error)]
pub enum KicadError {
    #[error("{0}")]
    Io(String),
    #[error("{0}")]
    Parse(String),
    #[error("not found")]
    NotFound,
    #[error("cannot be used: {0}")]
    Unsupported(String),
}

fn read(path: &Path) -> Result<sexpr::Sexpr, KicadError> {
    let text = std::fs::read_to_string(path).map_err(|error| KicadError::Io(error.to_string()))?;
    sexpr::parse(&text).map_err(|error| KicadError::Parse(error.to_string()))
}

/// One symbol of a library file, converted.
pub fn load_symbol(
    file: &Path,
    library: &str,
    name: &str,
    source: &str,
    license: &str,
) -> Result<ImportedSymbol, KicadError> {
    let tree = read(file)?;
    let import = import_library(
        &tree,
        &SymbolSource {
            library,
            source,
            license,
        },
    );
    if let Some((_, reason)) = import.skipped.iter().find(|(skipped, _)| skipped == name) {
        return Err(KicadError::Unsupported(reason.clone()));
    }
    import
        .symbols
        .into_iter()
        .find(|imported| imported.symbol.name == name)
        .ok_or(KicadError::NotFound)
}

/// One footprint file, converted.
pub fn load_footprint(
    file: &Path,
    library: &str,
    source: &str,
    license: &str,
) -> Result<ImportedFootprint, KicadError> {
    import_footprint(&read(file)?, library, source, license)
        .map_err(|reason| KicadError::Unsupported(reason.to_owned()))
}
