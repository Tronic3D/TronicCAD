//! Schematic data model, edit commands, connectivity and netlist.
//! See `docs/specs/schematic.md` for the rules implemented here.

pub mod connectivity;
pub mod editor;
pub mod frame;
pub mod geometry;
pub mod model;
pub mod netlist;
mod normalize;

pub use connectivity::{Connectivity, Net, NetAttachment, PinNode};
pub use editor::{
    check_link, Applied, Clip, EditCommand, EditError, Editor, FootprintAssignment, TextField,
    MAX_TEXT_OFFSET,
};
pub use frame::{
    frame_drawing, BuiltinTemplate, DrawingFrame, FrameDrawing, FrameError, Orientation,
    PaperFormat, PaperSize, SheetInfo, TitleBlockTemplate,
};
pub use geometry::{Point, Rotation, GRID};
pub use model::*;
pub use netlist::Netlist;
