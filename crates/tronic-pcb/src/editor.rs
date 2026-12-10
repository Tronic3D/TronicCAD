//! All changes to a board, as atomic commands with undo.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;
use thiserror::Error;
use tronic_schematic::geometry::Transform;
use tronic_schematic::{ElementId, Netlist, Point};

use crate::model::*;
use crate::sync::{sync_board, SyncReport};

const MAX_UNDO: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PcbError {
    #[error("{0} copper layers are not supported")]
    UnsupportedLayerCount(u8),
    #[error("layer {0} does not exist")]
    UnknownLayer(u8),
    #[error("copper on layer {0} would be lost")]
    LayerInUse(u8),
    #[error("a track needs a net")]
    NoNet,
    #[error("a size must be positive")]
    InvalidSize,
    #[error("the board has only one copper layer")]
    SingleLayerBoard,
    #[error("a polygon needs at least three corners and must not cross itself")]
    InvalidPolygon,
    #[error("this footprint is not on the board")]
    UnknownFootprint,
    #[error("nothing to undo or redo")]
    NothingToRestore,
    #[error("{0} is locked")]
    Locked(String),
    #[error("text must have one to {MAX_TEXT} characters and no line breaks")]
    InvalidText,
    #[error("a graphic is filled, lies on silkscreen or outer copper and has real areas")]
    InvalidGraphic,
    #[error("copper takes only text and graphics as drawings")]
    NotOnCopper,
    #[error("this layer needs a closed area")]
    NeedsArea,
    #[error("the bottom side needs a board with two copper layers")]
    NoBottomSide,
    #[error("the reference must stay within 50 mm of its part")]
    TextTooFar,
    #[error("this text is not on the board")]
    UnknownText,
    #[error("{0} is on the board already")]
    ReferenceTaken(String),
}

/// Longest text on the board, in characters.
pub const MAX_TEXT: usize = 200;
/// How far the reference may be moved from its part.
pub const MAX_TEXT_OFFSET: i64 = 50_000_000;

/// A track without an id yet, as proposed by the router.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewTrack {
    pub net: String,
    pub layer: u8,
    pub a: Point,
    pub b: Point,
    pub width: i64,
}

/// A via without an id yet, as proposed by the router.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewVia {
    pub net: String,
    pub at: Point,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PcbCommand {
    AddRoutes {
        tracks: Vec<NewTrack>,
        vias: Vec<NewVia>,
    },
    SetOutline {
        points: Vec<Point>,
    },
    AddTracks {
        net: String,
        layer: u8,
        points: Vec<Point>,
        width: i64,
    },
    AddVia {
        net: String,
        at: Point,
    },
    /// A line, area or text on silkscreen, mask, paste, mechanics,
    /// documentation or a keepout.
    AddDrawing {
        layer: DrawLayer,
        shape: DrawShape,
        width: i64,
        #[serde(default)]
        filled: bool,
        /// Copper drawings only: open the solder mask over them.
        #[serde(default)]
        mask_open: bool,
    },
    AddZone {
        net: String,
        layer: u8,
        outline: Vec<Point>,
    },
    Move {
        ids: Vec<ElementId>,
        delta: Point,
    },
    Rotate {
        ids: Vec<ElementId>,
    },
    Flip {
        ids: Vec<ElementId>,
    },
    Delete {
        ids: Vec<ElementId>,
    },
    SetRules {
        rules: DesignRules,
    },
    SetLayerCount {
        layers: u8,
    },
    SetMechanics {
        mechanics: Mechanics,
    },
    SetFootprintModel {
        footprint: String,
        model: Option<ImportedModel>,
    },
    /// Sets rules, layer count and thickness from a manufacturer profile in
    /// one step. `None` leaves that value as it is.
    ApplyProfile {
        rules: DesignRules,
        layers: Option<u8>,
        thickness: Option<i64>,
        profile: Option<Box<AppliedProfile>>,
    },
    /// Moves the reference of a part on the silkscreen, so that it covers
    /// nothing. `offset` is the bottom centre of the text from the part's
    /// origin; None puts it back above the part.
    MoveReference {
        id: ElementId,
        offset: Option<Point>,
    },
    /// Fixes a part in place, or frees it again.
    SetLocked {
        ids: Vec<ElementId>,
        locked: bool,
    },
    /// Gives a part on the board the new reference its schematic part got,
    /// so that it keeps its place, rotation and side. Refused if another
    /// part on the board has that reference already.
    RenamePart {
        from: String,
        to: String,
    },
    /// Changes a placed text: its content, height and, on copper, whether
    /// the solder mask opens over it. Position and layer stay.
    EditText {
        id: ElementId,
        text: String,
        height: i64,
        #[serde(default)]
        mask_open: bool,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Applied {
    pub created: Vec<ElementId>,
}

#[derive(Debug, Clone, Default)]
pub struct PcbEditor {
    board: Board,
    undo: Vec<Board>,
    redo: Vec<Board>,
}

/// Refuses to change a locked part.
fn refuse_locked(board: &Board, ids: &HashSet<ElementId>) -> Result<(), PcbError> {
    match board
        .footprints
        .iter()
        .find(|item| item.locked && ids.contains(&item.id))
    {
        Some(item) => Err(PcbError::Locked(item.reference.clone())),
        None => Ok(()),
    }
}

fn allocate(board: &mut Board) -> ElementId {
    let id = board.next_id;
    board.next_id += 1;
    id
}

fn check_layer(board: &Board, layer: u8) -> Result<(), PcbError> {
    if layer >= board.copper_layers {
        return Err(PcbError::UnknownLayer(layer));
    }
    Ok(())
}

/// A drawing as it may be stored: sizes positive, areas valid, text short and
/// on one line, closed shapes where the layer needs an area.
fn check_drawing(
    board: &Board,
    layer: DrawLayer,
    shape: DrawShape,
    width: i64,
    filled: bool,
) -> Result<DrawShape, PcbError> {
    if layer.is_bottom() && board.copper_layers < 2 {
        return Err(PcbError::NoBottomSide);
    }
    let area_layer = matches!(
        layer,
        DrawLayer::Keepout
            | DrawLayer::MaskTop
            | DrawLayer::MaskBottom
            | DrawLayer::PasteTop
            | DrawLayer::PasteBottom
    );
    // Copper carries only text and graphics: lines and areas there would be tracks and zones.
    if layer.is_copper() && !matches!(shape, DrawShape::Text { .. } | DrawShape::Graphic { .. }) {
        return Err(PcbError::NotOnCopper);
    }
    // Mask and paste openings and keepouts are areas; an outline alone means nothing there.
    if area_layer && shape.area().is_none() {
        return Err(PcbError::NeedsArea);
    }
    let outlined = !(filled || area_layer);
    if (outlined || matches!(shape, DrawShape::Line { .. } | DrawShape::Text { .. })) && width <= 0
    {
        return Err(PcbError::InvalidSize);
    }
    if !(0..=MAX_DRAW_SIZE).contains(&width) {
        return Err(PcbError::InvalidSize);
    }
    let shape = match shape {
        DrawShape::Line { points } => {
            let mut points = points;
            points.dedup();
            if points.len() < 2 {
                return Err(PcbError::InvalidSize);
            }
            DrawShape::Line { points }
        }
        DrawShape::Polygon { points } => {
            let points = crate::geom::clean_polygon(points);
            if crate::geom::polygon_is_invalid(&points) {
                return Err(PcbError::InvalidPolygon);
            }
            DrawShape::Polygon { points }
        }
        DrawShape::Rect { a, b } => {
            if a.x == b.x || a.y == b.y {
                return Err(PcbError::InvalidSize);
            }
            DrawShape::Rect {
                a: Point::new(a.x.min(b.x), a.y.min(b.y)),
                b: Point::new(a.x.max(b.x), a.y.max(b.y)),
            }
        }
        DrawShape::Circle { center, radius } => {
            if radius <= 0 || radius > MAX_DRAW_SIZE {
                return Err(PcbError::InvalidSize);
            }
            DrawShape::Circle { center, radius }
        }
        DrawShape::Text { at, text, height } => {
            let text = text.trim().to_owned();
            if text.is_empty()
                || text.chars().count() > MAX_TEXT
                || text.chars().any(char::is_control)
            {
                return Err(PcbError::InvalidText);
            }
            if height <= 0 || height > MAX_DRAW_SIZE {
                return Err(PcbError::InvalidSize);
            }
            DrawShape::Text { at, text, height }
        }
        DrawShape::Graphic { shapes } => {
            // Only on silkscreen and outer copper, always filled; each contour a real area.
            let allowed =
                matches!(layer, DrawLayer::SilkTop | DrawLayer::SilkBottom) || layer.is_copper();
            if !allowed || !filled {
                return Err(PcbError::InvalidGraphic);
            }
            let count: usize = shapes.iter().flatten().map(Vec::len).sum();
            if shapes.is_empty() || count > crate::graphic::MAX_GRAPHIC_POINTS {
                return Err(PcbError::InvalidGraphic);
            }
            let mut cleaned = Vec::with_capacity(shapes.len());
            for shape in shapes {
                if shape.is_empty() {
                    return Err(PcbError::InvalidGraphic);
                }
                let mut contours = Vec::with_capacity(shape.len());
                for contour in shape {
                    let contour = crate::geom::clean_polygon(contour);
                    if contour.len() < 3
                        || contour
                            .iter()
                            .any(|p| p.x.abs() > MAX_BOARD_COORD || p.y.abs() > MAX_BOARD_COORD)
                    {
                        return Err(PcbError::InvalidGraphic);
                    }
                    contours.push(contour);
                }
                cleaned.push(contours);
            }
            DrawShape::Graphic { shapes: cleaned }
        }
    };
    Ok(shape)
}

/// Coordinates of a graphic stay within one metre of the origin.
const MAX_BOARD_COORD: i64 = 1_000_000_000;

/// Largest stroke width, radius or text height of a drawing: 100 mm.
const MAX_DRAW_SIZE: i64 = 100_000_000;

fn run(board: &mut Board, command: PcbCommand) -> Result<Applied, PcbError> {
    let mut applied = Applied::default();
    match command {
        PcbCommand::AddRoutes { tracks, vias } => {
            let mut new_tracks = Vec::with_capacity(tracks.len());
            for track in tracks {
                check_layer(board, track.layer)?;
                if track.width <= 0 {
                    return Err(PcbError::InvalidSize);
                }
                let id = allocate(board);
                new_tracks.push(Track {
                    id,
                    net: track.net,
                    layer: track.layer,
                    a: track.a,
                    b: track.b,
                    width: track.width,
                });
                applied.created.push(id);
            }
            let mut new_vias = Vec::with_capacity(vias.len());
            for via in vias {
                let id = allocate(board);
                new_vias.push(Via {
                    id,
                    net: via.net,
                    at: via.at,
                    drill: board.rules.via_drill,
                    diameter: board.rules.via_diameter,
                });
                applied.created.push(id);
            }
            Arc::make_mut(&mut board.tracks).extend(new_tracks);
            Arc::make_mut(&mut board.vias).extend(new_vias);
        }
        PcbCommand::SetOutline { points } => {
            let points = crate::geom::clean_polygon(points);
            if !points.is_empty() && crate::geom::polygon_is_invalid(&points) {
                return Err(PcbError::InvalidPolygon);
            }
            board.outline = points;
        }
        PcbCommand::AddTracks {
            net,
            layer,
            points,
            width,
        } => {
            check_layer(board, layer)?;
            if net.trim().is_empty() {
                return Err(PcbError::NoNet);
            }
            if width <= 0 {
                return Err(PcbError::InvalidSize);
            }
            let mut added = Vec::new();
            for pair in points.windows(2) {
                if pair[0] != pair[1] {
                    let id = allocate(board);
                    added.push(Track {
                        id,
                        net: net.clone(),
                        layer,
                        a: pair[0],
                        b: pair[1],
                        width,
                    });
                    applied.created.push(id);
                }
            }
            Arc::make_mut(&mut board.tracks).extend(added);
        }
        PcbCommand::AddVia { net, at } => {
            if net.trim().is_empty() {
                return Err(PcbError::NoNet);
            }
            let id = allocate(board);
            let via = Via {
                id,
                net,
                at,
                drill: board.rules.via_drill,
                diameter: board.rules.via_diameter,
            };
            Arc::make_mut(&mut board.vias).push(via);
            applied.created.push(id);
        }
        PcbCommand::AddDrawing {
            layer,
            shape,
            width,
            filled,
            mask_open,
        } => {
            let shape = check_drawing(board, layer, shape, width, filled)?;
            let id = allocate(board);
            Arc::make_mut(&mut board.drawings).push(Drawing {
                id,
                layer,
                shape,
                width,
                filled: filled || layer == DrawLayer::Keepout,
                mask_open: mask_open && layer.is_copper(),
            });
            applied.created.push(id);
        }
        PcbCommand::AddZone {
            net,
            layer,
            outline,
        } => {
            check_layer(board, layer)?;
            if net.trim().is_empty() {
                return Err(PcbError::NoNet);
            }
            let outline = crate::geom::clean_polygon(outline);
            if crate::geom::polygon_is_invalid(&outline) {
                return Err(PcbError::InvalidPolygon);
            }
            let id = allocate(board);
            Arc::make_mut(&mut board.zones).push(Zone {
                id,
                net,
                layer,
                outline,
            });
            applied.created.push(id);
        }
        PcbCommand::Move { ids, delta } => {
            let ids: HashSet<ElementId> = ids.into_iter().collect();
            refuse_locked(board, &ids)?;
            let moved = |p: &mut Point| *p = p.offset(delta);
            if board.footprints.iter().any(|e| ids.contains(&e.id)) {
                for item in Arc::make_mut(&mut board.footprints) {
                    if ids.contains(&item.id) {
                        moved(&mut item.at);
                    }
                }
            }
            if board.tracks.iter().any(|e| ids.contains(&e.id)) {
                for item in Arc::make_mut(&mut board.tracks) {
                    if ids.contains(&item.id) {
                        moved(&mut item.a);
                        moved(&mut item.b);
                    }
                }
            }
            if board.vias.iter().any(|e| ids.contains(&e.id)) {
                for item in Arc::make_mut(&mut board.vias) {
                    if ids.contains(&item.id) {
                        moved(&mut item.at);
                    }
                }
            }
            if board.zones.iter().any(|e| ids.contains(&e.id)) {
                for item in Arc::make_mut(&mut board.zones) {
                    if ids.contains(&item.id) {
                        item.outline.iter_mut().for_each(moved);
                    }
                }
            }
            if board.drawings.iter().any(|e| ids.contains(&e.id)) {
                for item in Arc::make_mut(&mut board.drawings) {
                    if ids.contains(&item.id) {
                        item.shape.points_mut().into_iter().for_each(moved);
                    }
                }
            }
        }
        PcbCommand::Rotate { ids } => {
            let ids: HashSet<ElementId> = ids.into_iter().collect();
            refuse_locked(board, &ids)?;
            for item in Arc::make_mut(&mut board.footprints) {
                if ids.contains(&item.id) {
                    let (rotation, _) =
                        Transform::RotateClockwise(item.at).orientation(item.rotation, false);
                    item.rotation = rotation;
                    // A reference moved by hand goes back above the turned part.
                    item.reference_at = None;
                }
            }
        }
        PcbCommand::Flip { ids } => {
            if board.copper_layers < 2 {
                return Err(PcbError::SingleLayerBoard);
            }
            let ids: HashSet<ElementId> = ids.into_iter().collect();
            refuse_locked(board, &ids)?;
            for item in Arc::make_mut(&mut board.footprints) {
                if ids.contains(&item.id) {
                    item.bottom = !item.bottom;
                    item.reference_at = None;
                }
            }
        }
        PcbCommand::Delete { ids } => {
            let ids: HashSet<ElementId> = ids.into_iter().collect();
            Arc::make_mut(&mut board.tracks).retain(|e| !ids.contains(&e.id));
            Arc::make_mut(&mut board.vias).retain(|e| !ids.contains(&e.id));
            Arc::make_mut(&mut board.zones).retain(|e| !ids.contains(&e.id));
            Arc::make_mut(&mut board.drawings).retain(|e| !ids.contains(&e.id));
            // Parts come from the schematic and stay until it drops them.
            // Holes and marks belong to the board alone and can go, unless locked.
            refuse_locked(board, &ids)?;
            let defs = board.footprint_defs.clone();
            Arc::make_mut(&mut board.footprints).retain(|e| {
                !ids.contains(&e.id) || !defs.get(&e.footprint).is_some_and(|d| d.is_mechanical())
            });
        }
        PcbCommand::SetRules { rules } => {
            check_rules(&rules)?;
            board.rules = rules;
        }
        PcbCommand::ApplyProfile {
            rules,
            layers,
            thickness,
            profile,
        } => {
            check_rules(&rules)?;
            if let Some(layers) = layers {
                if layers != board.copper_layers {
                    set_layer_count(board, layers)?;
                }
            }
            if let Some(thickness) = thickness {
                if thickness <= 0 {
                    return Err(PcbError::InvalidSize);
                }
                board.mechanics.thickness = thickness;
            }
            board.rules = rules;
            board.profile = profile.map(|profile| *profile);
        }
        PcbCommand::SetLayerCount { layers } => set_layer_count(board, layers)?,
        PcbCommand::SetMechanics { mechanics } => {
            if mechanics.thickness <= 0 || mechanics.part_clearance < 0 {
                return Err(PcbError::InvalidSize);
            }
            board.mechanics = mechanics;
        }
        PcbCommand::SetFootprintModel { footprint, model } => {
            let definition = board
                .footprint_defs
                .get_mut(&footprint)
                .ok_or(PcbError::UnknownFootprint)?;
            Arc::make_mut(definition).model = model.map(Arc::new);
        }
        PcbCommand::MoveReference { id, offset } => {
            if let Some(offset) = offset {
                if offset.x.abs() > MAX_TEXT_OFFSET || offset.y.abs() > MAX_TEXT_OFFSET {
                    return Err(PcbError::TextTooFar);
                }
            }
            let item = Arc::make_mut(&mut board.footprints)
                .iter_mut()
                .find(|item| item.id == id)
                .ok_or(PcbError::UnknownFootprint)?;
            item.reference_at = offset;
        }
        PcbCommand::SetLocked { ids, locked } => {
            let ids: HashSet<ElementId> = ids.into_iter().collect();
            if !board.footprints.iter().any(|item| ids.contains(&item.id)) {
                return Err(PcbError::UnknownFootprint);
            }
            for item in Arc::make_mut(&mut board.footprints) {
                if ids.contains(&item.id) {
                    item.locked = locked;
                }
            }
        }
        PcbCommand::RenamePart { from, to } => {
            let to = to.trim().to_owned();
            if to.is_empty() {
                return Err(PcbError::InvalidText);
            }
            if from != to && board.footprints.iter().any(|item| item.reference == to) {
                return Err(PcbError::ReferenceTaken(to));
            }
            let item = Arc::make_mut(&mut board.footprints)
                .iter_mut()
                .find(|item| item.reference == from)
                .ok_or(PcbError::UnknownFootprint)?;
            item.reference = to;
        }
        PcbCommand::EditText {
            id,
            text,
            height,
            mask_open,
        } => {
            let Some(index) = board.drawings.iter().position(|item| item.id == id) else {
                return Err(PcbError::UnknownText);
            };
            let old = &board.drawings[index];
            let DrawShape::Text {
                at, height: before, ..
            } = &old.shape
            else {
                return Err(PcbError::UnknownText);
            };
            // The stroke grows and shrinks with the text.
            let width = if *before > 0 && height > 0 {
                ((old.width as i128 * height as i128) / *before as i128).clamp(1, i64::MAX as i128)
                    as i64
            } else {
                old.width
            };
            let (layer, filled) = (old.layer, old.filled);
            let shape = check_drawing(
                board,
                layer,
                DrawShape::Text {
                    at: *at,
                    text,
                    height,
                },
                width,
                filled,
            )?;
            let drawing = &mut Arc::make_mut(&mut board.drawings)[index];
            drawing.shape = shape;
            drawing.width = width;
            drawing.mask_open = mask_open && layer.is_copper();
        }
    }
    Ok(applied)
}

/// The bottom layer stays the bottom layer, inner layers keep their index.
fn check_rules(rules: &DesignRules) -> Result<(), PcbError> {
    let sizes = [
        rules.min_clearance,
        rules.min_track_width,
        rules.track_width,
        rules.via_drill,
        rules.via_diameter,
        rules.min_drill,
        rules.max_drill,
    ];
    let optional = [rules.min_via_drill, rules.min_via_annular_ring];
    if sizes.iter().any(|size| *size <= 0)
        || optional.iter().flatten().any(|size| *size <= 0)
        || rules.via_diameter <= rules.via_drill
    {
        return Err(PcbError::InvalidSize);
    }
    Ok(())
}

fn set_layer_count(board: &mut Board, layers: u8) -> Result<(), PcbError> {
    if !ALLOWED_LAYER_COUNTS.contains(&layers) {
        return Err(PcbError::UnsupportedLayerCount(layers));
    }
    let old_bottom = board.bottom_layer();
    let new_bottom = layers - 1;
    let map = |layer: u8| -> Result<u8, PcbError> {
        if layer == old_bottom {
            Ok(new_bottom)
        } else if layer < new_bottom {
            Ok(layer)
        } else {
            Err(PcbError::LayerInUse(layer))
        }
    };
    // Going to one layer, bottom copper would land on the top side.
    if layers == 1 && old_bottom != 0 {
        if let Some(track) = board.tracks.iter().find(|t| t.layer != 0) {
            return Err(PcbError::LayerInUse(track.layer));
        }
        if let Some(zone) = board.zones.iter().find(|z| z.layer != 0) {
            return Err(PcbError::LayerInUse(zone.layer));
        }
        let bottom_copper = board
            .drawings
            .iter()
            .any(|d| d.layer == DrawLayer::CopperBottom);
        if bottom_copper || board.footprints.iter().any(|f| f.bottom) {
            return Err(PcbError::LayerInUse(old_bottom));
        }
    }
    let tracks: Vec<u8> = board
        .tracks
        .iter()
        .map(|t| map(t.layer))
        .collect::<Result<_, _>>()?;
    let zones: Vec<u8> = board
        .zones
        .iter()
        .map(|z| map(z.layer))
        .collect::<Result<_, _>>()?;
    for (track, layer) in Arc::make_mut(&mut board.tracks).iter_mut().zip(tracks) {
        track.layer = layer;
    }
    for (zone, layer) in Arc::make_mut(&mut board.zones).iter_mut().zip(zones) {
        zone.layer = layer;
    }
    board.copper_layers = layers;
    Ok(())
}

impl PcbEditor {
    pub fn new(board: Board) -> Self {
        Self {
            board,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn remember(&mut self, before: Board) -> bool {
        if self.board == before {
            return false;
        }
        self.undo.push(before);
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
        true
    }

    /// Runs a command. On error the board is unchanged. Returns whether it changed.
    pub fn apply(&mut self, command: PcbCommand) -> Result<(Applied, bool), PcbError> {
        let before = self.board.clone();
        match run(&mut self.board, command) {
            Ok(applied) => {
                let changed = self.remember(before);
                Ok((applied, changed))
            }
            Err(error) => {
                self.board = before;
                Err(error)
            }
        }
    }

    /// Takes over a whole board, such as an imported one, as one undo step.
    pub fn commit(&mut self, board: Board) -> bool {
        let before = std::mem::replace(&mut self.board, board);
        self.remember(before)
    }

    /// Applies the netlist as one undo step.
    pub fn sync(
        &mut self,
        netlist: &Netlist,
        find_footprint: &dyn Fn(&str) -> Option<FootprintDef>,
    ) -> (SyncReport, bool) {
        let before = self.board.clone();
        let report = sync_board(&mut self.board, netlist, find_footprint);
        let changed = self.remember(before);
        (report, changed)
    }

    pub fn undo(&mut self) -> Result<(), PcbError> {
        let state = self.undo.pop().ok_or(PcbError::NothingToRestore)?;
        self.redo.push(std::mem::replace(&mut self.board, state));
        Ok(())
    }

    pub fn redo(&mut self) -> Result<(), PcbError> {
        let state = self.redo.pop().ok_or(PcbError::NothingToRestore)?;
        self.undo.push(std::mem::replace(&mut self.board, state));
        Ok(())
    }
}
