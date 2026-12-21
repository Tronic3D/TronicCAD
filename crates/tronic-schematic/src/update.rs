//! Bringing a project's copies of library symbols up to date: what changed
//! since the symbol was placed, and taking the new one over where every
//! connection stays (docs/specs/library-care.md).

use std::collections::BTreeSet;
use std::sync::Arc;

use serde::Serialize;

use crate::editor::{EditCommand, Editor};
use crate::model::*;
use crate::replace::{changed_connections, pin_map, unit_fits, SymbolReplacement};

/// What differs between a project's symbol and the library's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SymbolChange {
    /// The graphics, or where and how the pins are drawn.
    Drawing,
    /// Pins added or removed, or with another number, name or kind.
    Pins,
    /// The parts it is drawn in, or their second drawing.
    Units,
    /// Name, description, datasheet and the like.
    Details,
}

/// Whether a project can take a symbol over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SymbolFit {
    Fits,
    /// Connections follow the pin names; the pins have other numbers now.
    Renumbered,
    /// A pin the project has is gone.
    Pins,
    /// A placed unit is gone or has other pins.
    Units,
    /// A pin would be on another net.
    Connections,
}

impl SymbolFit {
    pub fn possible(self) -> bool {
        matches!(self, Self::Fits | Self::Renumbered)
    }
}

/// What a pin is, without where it is drawn. In the order of the numbers.
fn electrical(pins: &[PinDef]) -> Vec<(&str, &str, PinKind)> {
    let mut list: Vec<_> = pins
        .iter()
        .map(|pin| (pin.number.as_str(), pin.name.as_str(), pin.kind))
        .collect();
    list.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    list
}

/// The pins as drawn, in the order of the numbers.
fn drawn(pins: &[PinDef]) -> Vec<PinDef> {
    let mut list: Vec<PinDef> = pins.to_vec();
    list.sort_by(|a, b| (&a.number, a.at.x, a.at.y).cmp(&(&b.number, b.at.x, b.at.y)));
    list
}

/// The differences; empty when the copy is up to date. Where the symbol comes
/// from, its category and its default footprint do not count: placed parts
/// have their own footprint.
pub fn symbol_changes(old: &SymbolDef, new: &SymbolDef) -> Vec<SymbolChange> {
    let mut changes = Vec::new();
    let pins = electrical(&old.pins) != electrical(&new.pins) || old.kind != new.kind;
    let structure = |symbol: &SymbolDef| {
        symbol
            .units
            .iter()
            .map(|unit| {
                (
                    unit.name.clone(),
                    unit.swap_group,
                    unit.alternate.is_some(),
                    unit.pins
                        .iter()
                        .map(|pin| pin.number.clone())
                        .collect::<BTreeSet<_>>(),
                )
            })
            .collect::<Vec<_>>()
    };
    let units = structure(old) != structure(new);
    let unit_drawings = || {
        old.units.iter().zip(&new.units).any(|(a, b)| {
            let alternate = match (&a.alternate, &b.alternate) {
                (Some(a), Some(b)) => a.graphics != b.graphics || drawn(&a.pins) != drawn(&b.pins),
                _ => false,
            };
            a.graphics != b.graphics || drawn(&a.pins) != drawn(&b.pins) || alternate
        })
    };
    let drawing = old.graphics != new.graphics
        || (!pins && drawn(&old.pins) != drawn(&new.pins))
        || (!units && !pins && unit_drawings());
    if drawing {
        changes.push(SymbolChange::Drawing);
    }
    if pins {
        changes.push(SymbolChange::Pins);
    }
    if units {
        changes.push(SymbolChange::Units);
    }
    let details = |symbol: &SymbolDef| {
        let part = &symbol.part;
        (
            symbol.name.clone(),
            symbol.reference_prefix.clone(),
            symbol.description.clone(),
            (
                part.manufacturer.clone().filter(|text| !text.is_empty()),
                part.part_number.clone().filter(|text| !text.is_empty()),
                part.datasheet.clone().filter(|text| !text.is_empty()),
                part.limits.clone(),
            ),
        )
    };
    if details(old) != details(new) {
        changes.push(SymbolChange::Details);
    }
    changes
}

/// The id the new symbol has while both are in the schematic. No library
/// makes such an id, as names hold no control characters.
fn passing_id(id: &str) -> String {
    format!("\u{1}{id}")
}

/// Takes the symbol over for every part that uses its id, or says why not.
/// The project has one copy of a symbol, so all its parts change or none.
fn update_one(doc: &Schematic, new: &SymbolDef) -> Result<(Schematic, SymbolFit), SymbolFit> {
    let old = doc.symbols.get(&new.id).ok_or(SymbolFit::Pins)?;
    let pins = pin_map(old, new).ok_or(SymbolFit::Pins)?;
    let renumbered = pins.iter().any(|(from, to)| from != to);
    let passing = passing_id(&new.id);
    let mut replacements = Vec::new();
    for sheet in &doc.sheets {
        for component in sheet.components.iter().filter(|c| c.symbol == new.id) {
            if !unit_fits(component, old, new, &pins) {
                return Err(SymbolFit::Units);
            }
            replacements.push(SymbolReplacement {
                sheet: sheet.id,
                id: component.id,
                symbol: passing.clone(),
                pins: pins.clone(),
                footprint: component.footprint.clone(),
                any_turn: false,
            });
        }
    }
    let mut changed = if replacements.is_empty() {
        doc.clone()
    } else {
        let mut editor = Editor::new(doc.clone());
        editor.add_symbols([SymbolDef {
            id: passing.clone(),
            ..new.clone()
        }]);
        editor
            .apply(EditCommand::ReplaceSymbols {
                replacements: replacements.clone(),
            })
            .map_err(|_| SymbolFit::Connections)?;
        if !changed_connections(doc, editor.doc(), &replacements).is_empty() {
            return Err(SymbolFit::Connections);
        }
        editor.doc().clone()
    };
    changed.symbols.remove(&passing);
    changed
        .symbols
        .insert(new.id.clone(), Arc::new(new.clone()));
    for (sheet, before) in changed.sheets.iter_mut().zip(&doc.sheets) {
        if !sheet.components.iter().any(|c| c.symbol == passing) {
            continue;
        }
        for component in &mut Arc::make_mut(sheet).components {
            if component.symbol != passing {
                continue;
            }
            component.symbol.clone_from(&new.id);
            // It is still the same part: labels the user moved stay.
            if let Some(was) = before.components.iter().find(|c| {
                c.id == component.id
                    && c.rotation == component.rotation
                    && c.mirror == component.mirror
            }) {
                component.reference_at = was.reference_at;
                component.value_at = was.value_at;
            }
        }
    }
    let fit = if renumbered {
        SymbolFit::Renumbered
    } else {
        SymbolFit::Fits
    };
    Ok((changed, fit))
}

/// Whether the schematic can take this symbol over in place of its copy.
pub fn symbol_fit(doc: &Schematic, new: &SymbolDef) -> SymbolFit {
    match update_one(doc, new) {
        Ok((_, fit)) | Err(fit) => fit,
    }
}

/// The schematic with the new symbols, and those that could not be taken
/// over, with the reason; for these everything stays as it was.
pub fn update_symbols(
    doc: &Schematic,
    symbols: &[SymbolDef],
) -> (Schematic, Vec<(String, SymbolFit)>) {
    let mut current = doc.clone();
    let mut kept = Vec::new();
    for symbol in symbols {
        match update_one(&current, symbol) {
            Ok((changed, _)) => current = changed,
            Err(reason) => kept.push((symbol.id.clone(), reason)),
        }
    }
    (current, kept)
}
