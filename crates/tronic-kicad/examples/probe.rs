//! Shows where the pins of one part landed and what touches them.
#![allow(clippy::print_stdout)]

use tronic_schematic::geometry::place;

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(file), Some(reference)) = (args.next(), args.next()) else {
        return;
    };
    let Ok(import) = tronic_kicad::import_schematic(std::path::Path::new(&file)) else {
        return;
    };
    let doc = &import.schematic;
    for sheet in &doc.sheets {
        for component in sheet.components.iter().filter(|c| c.reference == reference) {
            println!(
                "{} on sheet {} at {:?} {:?} mirror {}",
                component.symbol, sheet.name, component.at, component.rotation, component.mirror
            );
            let Some(symbol) = doc.symbols.get(&component.symbol) else {
                continue;
            };
            for pin in &symbol.pins {
                let at = place(pin.at, component.at, component.rotation, component.mirror);
                let wires: Vec<_> = sheet
                    .wires
                    .iter()
                    .filter(|w| w.contains(at))
                    .map(|w| (w.a, w.b))
                    .collect();
                let near: Vec<_> = sheet
                    .wires
                    .iter()
                    .filter(|w| {
                        (w.a.x - at.x).abs() < 3_000_000 && (w.a.y - at.y).abs() < 3_000_000
                    })
                    .map(|w| (w.a, w.b))
                    .collect();
                println!(
                    "  pin {} at {:?} on wires {:?} near {:?}",
                    pin.number, at, wires, near
                );
            }
        }
    }
}
