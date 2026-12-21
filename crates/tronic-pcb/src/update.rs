//! Bringing a board's copies of library footprints up to date
//! (docs/specs/library-care.md).

use std::sync::Arc;

use serde::Serialize;

use crate::model::*;

/// What differs between a board's footprint and the library's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FootprintChange {
    Pads,
    /// The print, the outline or the area the part needs.
    Print,
    /// The 3D model or body.
    Model,
}

/// Whether a board can take a footprint over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FootprintFit {
    Fits,
    /// Pads lie elsewhere or have another shape; tracks stay where they are.
    Moved,
    /// A pad with a net is gone.
    Pads,
}

impl FootprintFit {
    pub fn possible(self) -> bool {
        self != Self::Pads
    }
}

fn same_pads(a: &[PadDef], b: &[PadDef]) -> bool {
    a == b
        || (a.len() == b.len()
            && a.iter().all(|pad| b.contains(pad))
            && b.iter().all(|pad| a.contains(pad)))
}

/// The differences; empty when the copy is up to date. Name and origin do not
/// count. A copy from before footprints kept their drawing has none; then the
/// print alone decides.
pub fn footprint_changes(old: &FootprintDef, new: &FootprintDef) -> Vec<FootprintChange> {
    let mut changes = Vec::new();
    if !same_pads(&old.pads, &new.pads) || old.openings != new.openings {
        changes.push(FootprintChange::Pads);
    }
    if old.silk != new.silk
        || old.courtyard != new.courtyard
        || (!old.graphics.is_empty() && old.graphics != new.graphics)
    {
        changes.push(FootprintChange::Print);
    }
    if old.solids() != new.solids() || old.model != new.model {
        changes.push(FootprintChange::Model);
    }
    changes
}

/// Whether the board can take this footprint over in place of its copy.
pub fn footprint_fit(board: &Board, new: &FootprintDef) -> FootprintFit {
    let has = |number: &String| new.pads.iter().any(|pad| pad.number == *number);
    let gone = board
        .footprints
        .iter()
        .filter(|instance| instance.footprint == new.id)
        .any(|instance| !instance.pad_nets.keys().all(has));
    if gone {
        return FootprintFit::Pads;
    }
    match board.footprint_defs.get(&new.id) {
        Some(old) if !same_pads(&old.pads, &new.pads) => FootprintFit::Moved,
        _ => FootprintFit::Fits,
    }
}

/// The board with the new footprints, and the ids of those that could not be
/// taken over. Parts keep their place, side and nets; tracks stay.
pub fn update_footprints(board: &Board, footprints: Vec<FootprintDef>) -> (Board, Vec<String>) {
    let mut changed = board.clone();
    let mut kept = Vec::new();
    for footprint in footprints {
        if !board.footprint_defs.contains_key(&footprint.id)
            || !footprint_fit(board, &footprint).possible()
        {
            kept.push(footprint.id);
            continue;
        }
        changed
            .footprint_defs
            .insert(footprint.id.clone(), Arc::new(footprint));
    }
    (changed, kept)
}
