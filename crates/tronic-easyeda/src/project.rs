//! A schematic and a board exported from EasyEDA Standard, joined into one
//! project: the parts take the footprints they have on the board, and the
//! board takes the schematic's net names.

use tronic_pcb::{adopt_board_footprints, adopt_schematic_nets, Board};
use tronic_schematic::{Connectivity, Netlist, Schematic, SymbolKind};

use crate::{
    board::import_board, kind_of, parse, schematic::import_schematic, DocumentKind, EasyedaError,
    Notes,
};

#[derive(Debug)]
pub struct ProjectImport {
    pub schematic: Option<Schematic>,
    pub board: Option<Board>,
    pub notes: Notes,
}

impl ProjectImport {
    /// Parts of the schematic, without supply symbols.
    pub fn parts(&self) -> usize {
        self.schematic.as_ref().map_or(0, |schematic| {
            schematic
                .sheets
                .iter()
                .flat_map(|sheet| sheet.components.iter())
                .filter(|component| {
                    schematic
                        .symbols
                        .get(&component.symbol)
                        .is_none_or(|symbol| symbol.kind != SymbolKind::SupplyPort)
                })
                .count()
        })
    }
}

fn merge(into: &mut Notes, from: Notes) {
    for (key, count) in from.0 {
        *into.0.entry(key).or_default() += count;
    }
}

/// Reads up to one schematic and one board, given as (file name, contents),
/// in any order. With both, they are joined; a board alone has its nets at
/// the pads, a schematic alone has no footprints yet.
pub fn import_project(files: &[(&str, &str)]) -> Result<ProjectImport, EasyedaError> {
    let mut schematic_file = None;
    let mut board_file = None;
    for &(name, text) in files {
        let slot = match kind_of(&parse(text)?)? {
            DocumentKind::Schematic => &mut schematic_file,
            DocumentKind::Board => &mut board_file,
            DocumentKind::Other(kind) => return Err(EasyedaError::Unsupported(kind)),
        };
        if slot.replace((name, text)).is_some() {
            return Err(EasyedaError::Twice);
        }
    }
    let mut notes = Notes::default();
    let mut schematic = match schematic_file {
        Some((name, text)) => {
            let import = import_schematic(text, name)?;
            merge(&mut notes, import.notes);
            Some(import.schematic)
        }
        None => None,
    };
    let mut board = match board_file {
        Some((name, text)) => {
            let import = import_board(text, name)?;
            merge(&mut notes, import.notes);
            Some(import.board)
        }
        None => None,
    };
    match (&mut schematic, &mut board) {
        (Some(schematic), Some(board)) => {
            adopt_board_footprints(schematic, board);
            let netlist = Netlist::build(schematic, &Connectivity::analyze(schematic));
            let adoption = adopt_schematic_nets(board, &netlist);
            if adoption.board_only > 0 {
                notes.0.insert("boardOnly".to_owned(), adoption.board_only);
            }
            if adoption.differing_pads > 0 {
                notes
                    .0
                    .insert("boardNetDiffers".to_owned(), adoption.differing_pads);
            }
        }
        // Without a schematic every part is only on the board.
        (None, Some(board)) => {
            notes
                .0
                .insert("boardWithoutSchematic".to_owned(), board.footprints.len());
        }
        (Some(_), None) => {}
        (None, None) => return Err(EasyedaError::NotEasyeda("no file".to_owned())),
    }
    Ok(ProjectImport {
        schematic,
        board,
        notes,
    })
}
