//! Package types: surface mount in the usual chip sizes or through hole, and
//! which footprints can replace each other.

use std::collections::BTreeSet;

use serde::Serialize;
use tronic_pcb::FootprintDef;
use tronic_schematic::SymbolDef;

/// How a part is mounted on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mount {
    /// Surface mount.
    Smd,
    /// Through hole.
    Tht,
    /// Neither, such as a mounting hole.
    Mechanical,
}

/// Chip sizes in imperial code, largest first.
pub const CHIP_SIZES: [&str; 5] = ["1206", "0805", "0603", "0402", "0201"];

/// How a footprint is mounted, and its chip size if it is a chip part.
pub fn mount_of(footprint: &FootprintDef) -> Mount {
    let numbered = footprint.pads.iter().filter(|pad| !pad.number.is_empty());
    let mut drilled = false;
    let mut any = false;
    for pad in numbered {
        any = true;
        drilled |= pad.drill.is_some();
    }
    match (any, drilled) {
        (false, _) => Mount::Mechanical,
        (true, true) => Mount::Tht,
        (true, false) => Mount::Smd,
    }
}

/// "0805" for "chip:0805", nothing for other packages.
pub fn chip_size(footprint_id: &str) -> Option<&str> {
    footprint_id
        .strip_prefix("chip:")
        .filter(|size| CHIP_SIZES.contains(size))
}

/// A package a symbol can be placed in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackageChoice {
    /// "1206" … "0201" or "tht".
    pub variant: String,
    pub footprint: String,
}

/// The chip sizes and the through-hole package offered for simple two-pin
/// parts. Other symbols have none, their package is chosen as a footprint.
pub fn package_choices(symbol_id: &str) -> Vec<PackageChoice> {
    let tht = match symbol_id {
        "device:resistor" => crate::footprints::METAL_FILM.id,
        "device:inductor" => "axial:p10.16",
        "device:capacitor" => "radial:disc_p5.08",
        "device:capacitor_polarized" => "radial:elko_d5_p2.0",
        "device:diode" | "device:diode_zener" | "device:diode_schottky" => "axial:do41",
        "device:led" => "led:5mm",
        _ => return Vec::new(),
    };
    CHIP_SIZES
        .iter()
        .map(|size| PackageChoice {
            variant: (*size).to_owned(),
            footprint: format!("chip:{size}"),
        })
        .chain(std::iter::once(PackageChoice {
            variant: "tht".to_owned(),
            footprint: tht.to_owned(),
        }))
        .collect()
}

fn pad_numbers(footprint: &FootprintDef) -> BTreeSet<&str> {
    footprint
        .pads
        .iter()
        .map(|pad| pad.number.as_str())
        .filter(|number| !number.is_empty())
        .collect()
}

/// Whether `footprint` has a pad for every pin of the symbol.
pub fn fits(symbol: &SymbolDef, footprint: &FootprintDef) -> bool {
    let pads = pad_numbers(footprint);
    !symbol.pins.is_empty()
        && symbol
            .pins
            .iter()
            .all(|pin| pads.contains(pin.number.as_str()))
}

/// The footprints a placed part can be switched to: a pad for every pin and
/// as many pads as the current footprint, sorted by name. An op amp in SOIC-8
/// can become DIP-8, but not a two-pad chip.
pub fn alternatives<'a>(
    symbol: &SymbolDef,
    current: &FootprintDef,
    footprints: &'a [FootprintDef],
) -> Vec<&'a FootprintDef> {
    let count = pad_numbers(current).len();
    let mut found: Vec<&FootprintDef> = footprints
        .iter()
        .filter(|footprint| fits(symbol, footprint) && pad_numbers(footprint).len() == count)
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::{builtin, find_footprint, footprints};

    fn symbol(id: &str) -> SymbolDef {
        builtin()
            .into_iter()
            .find(|symbol| symbol.id == id)
            .unwrap()
    }

    #[test]
    fn every_offered_package_exists_and_fits() {
        for symbol in builtin() {
            for choice in package_choices(&symbol.id) {
                let footprint = find_footprint(&choice.footprint)
                    .unwrap_or_else(|| panic!("{}: {} missing", symbol.id, choice.footprint));
                assert!(
                    fits(&symbol, &footprint),
                    "{} in {}",
                    symbol.id,
                    choice.footprint
                );
                let mount = mount_of(&footprint);
                if choice.variant == "tht" {
                    assert_eq!(mount, Mount::Tht, "{}", choice.footprint);
                } else {
                    assert_eq!(mount, Mount::Smd, "{}", choice.footprint);
                    assert_eq!(chip_size(&choice.footprint), Some(choice.variant.as_str()));
                }
            }
        }
    }

    #[test]
    fn passive_two_pin_parts_come_in_all_chip_sizes_and_through_hole() {
        for id in [
            "device:resistor",
            "device:capacitor",
            "device:inductor",
            "device:led",
        ] {
            let variants: Vec<String> = package_choices(id)
                .into_iter()
                .map(|choice| choice.variant)
                .collect();
            assert_eq!(
                variants,
                ["1206", "0805", "0603", "0402", "0201", "tht"],
                "{id}"
            );
        }
        assert!(package_choices("analog:opamp").is_empty());
    }

    #[test]
    fn mounting_is_read_from_the_pads() {
        assert_eq!(mount_of(&find_footprint("chip:0402").unwrap()), Mount::Smd);
        assert_eq!(mount_of(&find_footprint("dip:8").unwrap()), Mount::Tht);
        assert_eq!(
            mount_of(&find_footprint("hole:m3").unwrap()),
            Mount::Mechanical
        );
        assert_eq!(chip_size("chip:0201"), Some("0201"));
        assert_eq!(chip_size("soic:8"), None);
    }

    #[test]
    fn alternatives_keep_the_pin_numbers() {
        let all = footprints();
        let chip = find_footprint("chip:0805").unwrap();
        let soic = find_footprint("soic:8").unwrap();
        let resistor: Vec<&str> = alternatives(&symbol("device:resistor"), &chip, &all)
            .iter()
            .map(|f| f.id.as_str())
            .collect();
        for id in [
            "chip:0201",
            "chip:1206",
            "axial:p10.16",
            "led:5mm",
            "header:1x02",
        ] {
            assert!(resistor.contains(&id), "{id} missing in {resistor:?}");
        }
        assert!(!resistor.contains(&"soic:8"));
        let opamp: Vec<&str> = alternatives(&symbol("analog:opamp"), &soic, &all)
            .iter()
            .map(|f| f.id.as_str())
            .collect();
        assert!(
            opamp.contains(&"soic:8") && opamp.contains(&"dip:8"),
            "{opamp:?}"
        );
        assert!(!opamp.contains(&"chip:0805"));
    }
}
