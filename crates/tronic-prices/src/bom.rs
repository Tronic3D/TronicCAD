//! The bill of materials from the schematic, and what it costs at one
//! distributor for a number of boards.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use tronic_schematic::{Schematic, SymbolKind};

use crate::{Lookup, Offer};

/// Parts that are ordered together: the same part number, or without one
/// the same value and footprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BomLine {
    pub references: Vec<String>,
    pub value: String,
    pub footprint: Option<String>,
    pub manufacturer: Option<String>,
    pub part_number: Option<String>,
    /// For one board.
    pub quantity: u32,
    /// The parts' (sheet, id), to set a part number on all of them.
    pub parts: Vec<(u64, u64)>,
}

fn clean(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}

/// Every part of every sheet once, supply symbols left out, as the netlist
/// counts them. A part's own part number wins over its symbol's.
pub fn bill_of_materials(doc: &Schematic) -> Vec<BomLine> {
    let mut lines: BTreeMap<(String, String, String), BomLine> = BTreeMap::new();
    // The units of one part are ordered once.
    let mut seen = BTreeSet::new();
    for sheet in &doc.sheets {
        for component in &sheet.components {
            let symbol = doc.symbols.get(&component.symbol);
            if symbol.is_some_and(|symbol| symbol.kind == SymbolKind::SupplyPort) {
                continue;
            }
            if component.unit.is_some() && !seen.insert((&component.reference, &component.symbol)) {
                continue;
            }
            let part = symbol.map(|symbol| &symbol.part);
            let part_number = clean(component.part_number.as_deref())
                .or_else(|| clean(part.and_then(|p| p.part_number.as_deref())));
            let manufacturer = clean(component.manufacturer.as_deref())
                .or_else(|| clean(part.and_then(|p| p.manufacturer.as_deref())));
            let footprint = clean(component.footprint.as_deref())
                .or_else(|| clean(part.and_then(|p| p.footprint.as_deref())));
            let key = match &part_number {
                Some(number) => (number.to_uppercase(), String::new(), String::new()),
                None => (
                    String::new(),
                    component.value.clone(),
                    footprint.clone().unwrap_or_default(),
                ),
            };
            let line = lines.entry(key).or_insert_with(|| BomLine {
                references: Vec::new(),
                value: component.value.clone(),
                footprint: footprint.clone(),
                manufacturer: manufacturer.clone(),
                part_number: part_number.clone(),
                quantity: 0,
                parts: Vec::new(),
            });
            line.references.push(component.reference.clone());
            line.parts.push((sheet.id, component.id));
            line.quantity += 1;
        }
    }
    let mut out: Vec<BomLine> = lines.into_values().collect();
    for line in &mut out {
        line.references.sort_by_key(|reference| natural(reference));
    }
    out.sort_by_key(|line| natural(&line.references[0]));
    out
}

/// "R10" after "R9".
fn natural(reference: &str) -> (String, u64) {
    let split = reference
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(reference.len());
    let (prefix, number) = reference.split_at(split);
    (prefix.to_owned(), number.parse().unwrap_or(0))
}

/// What one line costs with one offer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LineCost {
    /// Quantity actually ordered: at least the minimum, a multiple where asked.
    pub ordered: u32,
    pub unit_price: f64,
    pub total: f64,
    pub currency: String,
    /// The stock covers the ordered quantity.
    pub in_stock: Option<bool>,
}

/// The cheapest way to order `needed` pieces from one offer.
fn offer_cost(offer: &Offer, needed: u32) -> Option<LineCost> {
    let minimum = offer.minimum.unwrap_or(1).max(1);
    let multiple = offer.multiple.unwrap_or(1).max(1);
    let mut ordered = needed.max(minimum);
    if !ordered.is_multiple_of(multiple) {
        ordered += multiple - ordered % multiple;
    }
    // Ordering up to a cheaper break can cost less than the exact quantity.
    let mut candidates: Vec<u32> = vec![ordered];
    candidates.extend(
        offer
            .breaks
            .iter()
            .map(|b| b.quantity)
            .filter(|q| *q > ordered),
    );
    candidates
        .into_iter()
        .filter_map(|quantity| {
            let unit = offer
                .breaks
                .iter()
                .filter(|b| b.quantity <= quantity)
                .max_by_key(|b| b.quantity)?
                .unit_price;
            Some(LineCost {
                ordered: quantity,
                unit_price: unit,
                total: unit * f64::from(quantity),
                currency: offer.currency.clone(),
                in_stock: offer.stock.map(|stock| stock >= u64::from(quantity)),
            })
        })
        .min_by(|a, b| a.total.total_cmp(&b.total))
}

/// The cheapest offer of one distributor for a line, for `boards` boards.
pub fn cost(line: &BomLine, lookup: &Lookup, boards: u32) -> Option<LineCost> {
    let Lookup::Found(offers) = lookup else {
        return None;
    };
    let needed = line.quantity.saturating_mul(boards.max(1));
    offers
        .iter()
        .filter_map(|offer| offer_cost(offer, needed))
        .min_by(|a, b| a.total.total_cmp(&b.total))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PriceBreak;

    fn offer(breaks: &[(u32, f64)], minimum: Option<u32>, multiple: Option<u32>) -> Offer {
        Offer {
            part_number: "X".into(),
            manufacturer: None,
            sku: None,
            stock: Some(1000),
            lead_time: None,
            currency: "EUR".into(),
            breaks: breaks
                .iter()
                .map(|(quantity, unit_price)| PriceBreak {
                    quantity: *quantity,
                    unit_price: *unit_price,
                })
                .collect(),
            minimum,
            multiple,
            url: None,
        }
    }

    #[test]
    fn the_break_for_the_quantity_applies() {
        let o = offer(&[(1, 0.10), (10, 0.05), (100, 0.02)], None, None);
        let c = offer_cost(&o, 25).unwrap_or_else(|| unreachable!());
        assert_eq!((c.ordered, c.unit_price), (25, 0.05));
        assert!((c.total - 1.25).abs() < 1e-9);
    }

    #[test]
    fn ordering_up_to_a_cheaper_break_can_pay_off() {
        // 90 × 0.05 = 4.50, but 100 × 0.02 = 2.00.
        let o = offer(&[(1, 0.10), (10, 0.05), (100, 0.02)], None, None);
        let c = offer_cost(&o, 90).unwrap_or_else(|| unreachable!());
        assert_eq!(c.ordered, 100);
        assert!((c.total - 2.0).abs() < 1e-9);
    }

    #[test]
    fn minimum_and_multiple_are_kept() {
        let o = offer(&[(1, 1.0)], Some(5), Some(5));
        assert_eq!(offer_cost(&o, 3).map(|c| c.ordered), Some(5));
        assert_eq!(offer_cost(&o, 7).map(|c| c.ordered), Some(10));
        // Prices only from 100 pieces: that is what can be ordered.
        assert_eq!(
            offer_cost(&offer(&[(100, 0.1)], None, None), 5).map(|c| c.ordered),
            Some(100)
        );
        // No prices at all: nothing to say.
        assert!(offer_cost(&offer(&[], None, None), 5).is_none());
    }
}
