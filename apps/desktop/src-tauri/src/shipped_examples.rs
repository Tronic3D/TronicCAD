//! Example projects shipped with TronicCAD: finished boards from the base
//! library, from schematic to manufacturing data. Specification:
//! `docs/specs/beispielprojekte.md`. The files are made by the generator in
//! `shipped_examples/build.rs` and opened here as the start of a new project.

use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};
use tronic_pcb::Board;
use tronic_project::session::ProjectSession;
use tronic_schematic::Schematic;

use crate::error::CommandError;

/// The examples there are, by id; also the names of their files.
pub const SHIPPED: [&str; 3] = ["atmega328_isp", "ne555_wechselblinker", "uno_kompatibel"];

/// The folder of the examples beside the program, in the setup.
pub const RESOURCE_FOLDER: &str = "Beispiele";

/// Overrides the folder of the examples, for tests and development builds.
pub const FOLDER_VARIABLE: &str = "TRONICCAD_EXAMPLES";

/// The examples in the repository, where a development build finds them.
const SOURCE_FOLDER: &str = "beispiele";

/// Where the examples are: the variable, the setup's resources or, in a
/// development build, the repository.
pub fn locate(app: &AppHandle) -> Option<PathBuf> {
    if let Some(folder) = std::env::var_os(FOLDER_VARIABLE) {
        return Some(PathBuf::from(folder));
    }
    let bundled = app
        .path()
        .resource_dir()
        .ok()
        .map(|dir| dir.join(RESOURCE_FOLDER))
        .filter(|dir| dir.is_dir());
    if cfg!(debug_assertions) {
        bundled.or_else(|| Some(source_folder()).filter(|dir| dir.is_dir()))
    } else {
        bundled
    }
}

/// The examples in the repository.
fn source_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(SOURCE_FOLDER)
}

/// The file of an example in `folder`.
pub fn file(folder: &Path, id: &str) -> PathBuf {
    folder.join(format!("{id}.tronic"))
}

/// The schematic and board of a shipped example, or None for an id that is
/// no shipped example.
pub fn read(folder: &Path, id: &str) -> Option<Result<(Schematic, Board), CommandError>> {
    if !SHIPPED.contains(&id) {
        return None;
    }
    Some(
        ProjectSession::open(&file(folder, id))
            .map(|session| (session.schematic().clone(), session.board().clone()))
            .map_err(CommandError::from),
    )
}

#[cfg(test)]
mod build;
#[cfg(test)]
mod designs;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use tronic_schematic::{Connectivity, Netlist};

    /// What the setup ships is finished: it opens, has no errors and nothing
    /// open, uses only parts of the library and gives manufacturing data.
    #[test]
    fn every_shipped_example_is_ready_to_order() {
        for id in SHIPPED {
            let (schematic, board) = read(&source_folder(), id).unwrap().unwrap();
            assert!(tronic_erc::check(&schematic).is_empty(), "{id}: ERC");
            assert!(tronic_drc::check(&board).is_empty(), "{id}: DRC");
            assert!(
                tronic_pcb::view::board_view(&board).airwires.is_empty(),
                "{id}: open connections"
            );
            assert!(!board.tracks.is_empty() && !board.zones.is_empty(), "{id}");
            for instance in board.footprints.iter() {
                assert!(
                    instance.footprint.starts_with(crate::base_library::PREFIX),
                    "{id}: {} is not from the library",
                    instance.reference
                );
            }
            for symbol in schematic.symbols.keys() {
                assert!(
                    symbol.starts_with(crate::base_library::PREFIX),
                    "{id}: {symbol}"
                );
            }
            let netlist = Netlist::build(&schematic, &Connectivity::analyze(&schematic));
            let report = tronic_readiness::check(&schematic, &board, &netlist);
            assert_eq!(
                report.status(),
                tronic_readiness::Status::Ok,
                "{id}: {:?}",
                report.checks
            );
            let files = tronic_fab::generate(&board, id);
            assert!(
                files.iter().any(|f| f.name.ends_with("silk-top.gbr")),
                "{id}"
            );
        }
    }

    #[test]
    fn an_id_that_is_no_shipped_example_is_none() {
        assert!(read(&source_folder(), "ne555_blinker").is_none());
    }
}
