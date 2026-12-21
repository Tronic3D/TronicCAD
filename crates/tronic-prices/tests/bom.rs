//! The bill of materials from a schematic: grouping, own part numbers,
//! supply symbols left out.
#![allow(clippy::unwrap_used, clippy::panic)]

use tronic_prices::bill_of_materials;
use tronic_schematic::{EditCommand, Editor, Point, Rotation};

const SHEET: u64 = 1;

fn place(editor: &mut Editor, symbol: &str, x: i64) -> u64 {
    editor
        .apply(EditCommand::PlaceComponent {
            sheet: SHEET,
            symbol: symbol.to_owned(),
            at: Point::grid(x, 0),
            rotation: Rotation::R0,
            mirror: false,
            footprint: None,
            slot: None,
        })
        .unwrap()
        .created[0]
}

#[test]
fn parts_are_grouped_by_part_number_or_value_and_footprint() {
    let mut editor = Editor::default();
    editor.add_symbols(tronic_library::builtin());
    let ids: Vec<u64> = (0..12)
        .map(|i| place(&mut editor, "device:resistor", i * 4))
        .collect();
    place(&mut editor, "supply:gnd", 60);
    // Two of them get a part number of their own, written differently.
    for (id, number) in [(ids[0], "RC0805FR-0710KL"), (ids[1], " rc0805fr-0710kl ")] {
        editor
            .apply(EditCommand::SetPartNumber {
                sheet: SHEET,
                id,
                manufacturer: Some("Yageo".into()),
                part_number: Some(number.into()),
            })
            .unwrap();
    }
    let lines = bill_of_materials(editor.doc());
    assert_eq!(lines.len(), 2, "{lines:#?}");
    let with_number = lines.iter().find(|l| l.part_number.is_some()).unwrap();
    assert_eq!(with_number.quantity, 2);
    assert_eq!(with_number.manufacturer.as_deref(), Some("Yageo"));
    assert_eq!(with_number.references, ["R1", "R2"]);
    let rest = lines.iter().find(|l| l.part_number.is_none()).unwrap();
    assert_eq!(rest.quantity, 10);
    // R10 after R9.
    assert_eq!(rest.references.last().map(String::as_str), Some("R12"));
    assert_eq!(rest.references[7], "R10");
    // Empty text removes the part number again.
    editor
        .apply(EditCommand::SetPartNumber {
            sheet: SHEET,
            id: ids[0],
            manufacturer: None,
            part_number: Some("  ".into()),
        })
        .unwrap();
    assert_eq!(
        bill_of_materials(editor.doc())
            .iter()
            .map(|l| l.quantity)
            .sum::<u32>(),
        12
    );
}
