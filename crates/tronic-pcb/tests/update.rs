//! Library footprints that changed since a board took its copy.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use serde_json::json;
use tronic_pcb::update::{
    footprint_changes, footprint_fit, update_footprints, FootprintChange, FootprintFit,
};
use tronic_pcb::{Board, FootprintDef, FootprintInstance, ImportedModel};

fn footprint(pads: &[(&str, i64)]) -> FootprintDef {
    let pads: Vec<_> = pads
        .iter()
        .map(|(number, x)| {
            json!({"number": number, "at": {"x": x * 1_000_000, "y": 0},
                "size": {"x": 800_000, "y": 800_000}, "shape": "rect", "drill": null})
        })
        .collect();
    serde_json::from_value(json!({
        "id": "own:F", "name": "F", "pads": pads, "silk": [],
        "courtyard": [{"x": -1, "y": -1}, {"x": 1, "y": 1}],
        "provenance": {"source": "", "author": "", "license": "", "reviewed": false}
    }))
    .unwrap()
}

fn board() -> Board {
    let instance: FootprintInstance = serde_json::from_value(json!({
        "id": 1, "reference": "R1", "value": "", "footprint": "own:F", "at": {"x": 5, "y": 7},
        "rotation": 0, "bottom": false, "pad_nets": {"1": "A", "2": "B"}, "locked": false
    }))
    .unwrap();
    let mut board = Board {
        footprints: Arc::new(vec![instance]),
        ..Board::default()
    };
    board.footprint_defs.insert(
        "own:F".to_owned(),
        Arc::new(footprint(&[("1", -1), ("2", 1)])),
    );
    board
}

fn model(colour: bool) -> Option<Arc<ImportedModel>> {
    Some(Arc::new(
        serde_json::from_value(json!({
            "name": "a.step", "positions": [0.0, 0.0, 0.1], "scale": 1.0, "z_offset": 0.0,
            "colors": if colour { json!([{"first": 0, "color": [1, 2, 3]}]) } else { json!([]) }
        }))
        .unwrap(),
    ))
}

#[test]
fn only_real_differences_count() {
    let old = footprint(&[("1", -1), ("2", 1)]);
    let mut same = footprint(&[("2", 1), ("1", -1)]);
    same.name = "Anders".to_owned();
    same.provenance.author = "x".to_owned();
    assert!(footprint_changes(&old, &same).is_empty());

    let mut new = footprint(&[("1", -2), ("2", 1)]);
    new.silk = vec![[new.courtyard[0], new.courtyard[1]]];
    new.model = model(true);
    use FootprintChange::*;
    assert_eq!(footprint_changes(&old, &new), vec![Pads, Print, Model]);
    let mut grey = old.clone();
    grey.model = model(false);
    let mut coloured = old.clone();
    coloured.model = model(true);
    assert_eq!(footprint_changes(&grey, &coloured), vec![Model]);
}

#[test]
fn parts_keep_place_and_nets() {
    let before = board();
    let moved = footprint(&[("1", -2), ("2", 2)]);
    assert_eq!(footprint_fit(&before, &moved), FootprintFit::Moved);
    let (after, kept) = update_footprints(&before, vec![moved.clone()]);
    assert!(kept.is_empty());
    assert_eq!(after.footprints, before.footprints);
    assert_eq!(*after.footprint_defs["own:F"], moved);
    let mut drawn = footprint(&[("1", -1), ("2", 1)]);
    drawn.model = model(true);
    assert_eq!(footprint_fit(&before, &drawn), FootprintFit::Fits);
}

#[test]
fn a_footprint_without_a_used_pad_is_refused() {
    let before = board();
    let without = footprint(&[("1", -1), ("3", 1)]);
    assert_eq!(footprint_fit(&before, &without), FootprintFit::Pads);
    let (after, kept) = update_footprints(&before, vec![without]);
    assert_eq!(kept, vec!["own:F"]);
    assert_eq!(after, before);
}
