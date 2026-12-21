//! Everything the editor draws, in board coordinates. The interface holds no
//! placement logic of its own, so it cannot disagree with the backend.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use tronic_schematic::{ElementId, Point, Rotation};

use crate::copper::{analyze, Airwire};
use crate::model::*;
use crate::zones::ZoneFill;

#[derive(Debug, Serialize)]
pub struct FootprintView {
    pub id: ElementId,
    pub reference: String,
    pub value: String,
    /// The footprint's name, for showing.
    pub footprint: String,
    /// Its id (`lib:…`, `own:…`), for opening it in the footprint editor.
    pub footprint_id: String,
    pub at: Point,
    pub rotation: Rotation,
    pub bottom: bool,
    /// Fixed in place; see `FootprintInstance::locked`.
    pub locked: bool,
    /// The reference where the user moved it, from `at`; see
    /// `FootprintInstance::reference_at`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_at: Option<Point>,
    pub silk: Vec<[Point; 2]>,
    pub courtyard: [Point; 2],
    /// The part's bodies seen from above, lowest first, for a realistic view.
    pub bodies: Vec<BodyView>,
}

/// A body seen from above: four corners of a box, the centre of a
/// standing cylinder with its radius, or the outline of a piece of a 3D
/// model with its holes.
#[derive(Debug, Serialize)]
pub struct BodyView {
    pub corners: Vec<Point>,
    pub radius: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<Point>>,
    pub color: [u8; 3],
    /// Height of its top above the board, for the drawing order.
    pub top: i64,
}

fn body_views(definition: &FootprintDef, instance: &FootprintInstance) -> Vec<BodyView> {
    let place = |p: Point| place_on_board(p, instance.at, instance.rotation, instance.bottom);
    // A 3D model shows as it looks from above, in its own colours.
    if let Some(model) = &definition.model {
        let view = crate::model_view::cached_top_view(model);
        if !view.is_empty() {
            return view
                .iter()
                .flat_map(|piece| piece.shapes.iter().map(move |shape| (piece, shape)))
                .filter_map(|(piece, shape)| {
                    let (outline, holes) = shape.split_first()?;
                    Some(BodyView {
                        corners: outline.iter().map(|p| place(*p)).collect(),
                        radius: None,
                        holes: holes
                            .iter()
                            .map(|hole| hole.iter().map(|p| place(*p)).collect())
                            .collect(),
                        color: piece.color,
                        top: piece.top,
                    })
                })
                .collect();
        }
    }
    let mut bodies: Vec<BodyView> = definition
        .solids()
        .iter()
        .filter(|part| part.z + part.height > 0)
        .map(|part| {
            let (hx, hy) = (part.size.x / 2, part.size.y / 2);
            let c = part.center;
            match part.kind {
                BodyKind::Cylinder => BodyView {
                    corners: vec![place(c)],
                    radius: Some(hx),
                    holes: Vec::new(),
                    color: part.color,
                    top: part.z + part.height,
                },
                BodyKind::Box | BodyKind::Rod | BodyKind::ColorCode { .. } => BodyView {
                    corners: [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)]
                        .into_iter()
                        .map(|(dx, dy)| place(Point::new(c.x + dx, c.y + dy)))
                        .collect(),
                    radius: None,
                    holes: Vec::new(),
                    color: part.color,
                    top: part.z + part.height,
                },
            }
        })
        .collect();
    bodies.sort_by_key(|body| body.top);
    bodies
}

/// An opening with the drawing layer it shows on.
#[derive(Debug, Serialize)]
pub struct OpeningView {
    pub on: DrawLayer,
    #[serde(flatten)]
    pub area: ResolvedPad,
}

#[derive(Debug, Serialize)]
pub struct BoardView {
    pub copper_layers: u8,
    pub rules: DesignRules,
    pub outline: Vec<Point>,
    pub footprints: Vec<FootprintView>,
    pub pads: Vec<ResolvedPad>,
    /// Openings in solder mask and paste the parts bring along.
    pub openings: Vec<OpeningView>,
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    pub zones: Vec<Zone>,
    pub drawings: Vec<Drawing>,
    pub fills: Vec<ZoneFill>,
    pub airwires: Vec<Airwire>,
    pub net_lengths: BTreeMap<String, i64>,
    pub nets: Vec<String>,
}

pub fn board_view(board: &Board) -> BoardView {
    let analysis = analyze(board);
    let pads = board.resolved_pads();
    let footprints = board
        .footprints
        .iter()
        .filter_map(|instance| {
            let definition = board.footprint_defs.get(&instance.footprint)?;
            let (min, max) = board.courtyard(instance)?;
            Some(FootprintView {
                id: instance.id,
                reference: instance.reference.clone(),
                value: instance.value.clone(),
                footprint: definition.name.clone(),
                footprint_id: instance.footprint.clone(),
                at: instance.at,
                rotation: instance.rotation,
                bottom: instance.bottom,
                locked: instance.locked,
                reference_at: instance.reference_at,
                silk: definition
                    .silk_strokes()
                    .iter()
                    .map(|stroke| {
                        stroke.map(|p| {
                            place_on_board(p, instance.at, instance.rotation, instance.bottom)
                        })
                    })
                    .collect(),
                courtyard: [min, max],
                bodies: body_views(definition, instance),
            })
        })
        .collect();
    let nets: BTreeSet<String> = pads
        .iter()
        .filter_map(|pad| pad.net.clone())
        .chain(board.tracks.iter().map(|track| track.net.clone()))
        .collect();
    BoardView {
        copper_layers: board.copper_layers,
        rules: board.rules.clone(),
        outline: board.outline.clone(),
        footprints,
        pads,
        openings: board
            .resolved_openings()
            .into_iter()
            .map(|(layer, area)| OpeningView {
                on: match (layer, area.bottom) {
                    (OpeningLayer::Mask, false) => DrawLayer::MaskTop,
                    (OpeningLayer::Mask, true) => DrawLayer::MaskBottom,
                    (OpeningLayer::Paste, false) => DrawLayer::PasteTop,
                    (OpeningLayer::Paste, true) => DrawLayer::PasteBottom,
                },
                area,
            })
            .collect(),
        tracks: (*board.tracks).clone(),
        vias: (*board.vias).clone(),
        zones: (*board.zones).clone(),
        drawings: (*board.drawings).clone(),
        fills: analysis.fills,
        airwires: analysis.airwires,
        net_lengths: analysis.net_lengths,
        nets: nets.into_iter().collect(),
    }
}
