//! Circuit board model, edit commands, copper connectivity and zone filling.
//! Specification: `docs/specs/pcb.md`.

pub mod adopt;
pub mod copper;
pub mod editor;
pub mod font;
pub mod footprint_graphics;
pub mod geom;
pub mod graphic;
pub mod model;
pub mod model_view;
pub mod sync;
pub mod update;
pub mod view;
pub mod zones;

pub use adopt::{adopt_board_footprints, adopt_schematic_nets, NetAdoption};
pub use copper::{analyze, Airwire, CopperAnalysis, CopperItem, ItemKind};
pub use editor::{Applied, NewTrack, NewVia, PcbCommand, PcbEditor, PcbError};
pub use footprint_graphics::{
    check_graphics, courtyard_of, graphics_or_legacy, silk_of, FootprintGraphicError,
};
pub use geom::{Grid, Shape};
pub use graphic::{svg_shapes, GraphicError};
pub use model::*;
pub use sync::{compare_with_netlist, sync_board, Deviation, SyncReport};
pub use view::{board_view, BoardView};
pub use zones::{fill_zones, ZoneFill};
