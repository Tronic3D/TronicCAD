//! Which simulation model a symbol stands for, and which of its pins plays
//! which part. The built-in symbols are known by their id. Parts of the
//! TronicCAD library converted from KiCad's libraries are recognised by their
//! origin, name, description and pin names, so that a resistor, diode,
//! transistor or op-amp from there simulates like the built-in one.

use std::collections::BTreeMap;
use tronic_schematic::SymbolDef;

/// The kinds the simulator models, named by the built-in symbol's id.
pub const RESISTOR: &str = "device:resistor";
pub const CAPACITOR: &str = "device:capacitor";
pub const CAPACITOR_POLARIZED: &str = "device:capacitor_polarized";
pub const INDUCTOR: &str = "device:inductor";
pub const POTENTIOMETER: &str = "device:potentiometer";
pub const DIODE: &str = "device:diode";
pub const SCHOTTKY: &str = "device:diode_schottky";
pub const ZENER: &str = "device:diode_zener";
pub const LED: &str = "device:led";
pub const NPN: &str = "device:npn";
pub const PNP: &str = "device:pnp";
pub const NMOS: &str = "device:nmos";
pub const PMOS: &str = "device:pmos";
pub const OPAMP: &str = "analog:opamp";

const KNOWN: [&str; 14] = [
    RESISTOR,
    CAPACITOR,
    CAPACITOR_POLARIZED,
    INDUCTOR,
    POTENTIOMETER,
    DIODE,
    SCHOTTKY,
    ZENER,
    LED,
    NPN,
    PNP,
    NMOS,
    PMOS,
    OPAMP,
];

/// A symbol's model and how the built-in symbol's pin numbers translate to
/// its own. Numbers missing in `pins` are the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kind {
    pub id: &'static str,
    pub pins: BTreeMap<&'static str, String>,
}

impl Kind {
    fn same(id: &'static str) -> Self {
        Self {
            id,
            pins: BTreeMap::new(),
        }
    }

    /// The symbol's pin number for the built-in symbol's `number`.
    pub fn pin<'a>(&'a self, number: &'a str) -> &'a str {
        self.pins.get(number).map_or(number, String::as_str)
    }
}

/// KiCad's library and name of a converted part, from its origin, such as
/// ("Device", "R") from "KiCad-Bibliothek Device:R, Tag 9.0.9, umgewandelt".
fn origin(symbol: &SymbolDef) -> Option<(&str, &str)> {
    let source = symbol.provenance.source.strip_prefix("KiCad-Bibliothek ")?;
    let reference = source.split([',', ' ']).next()?;
    reference.split_once(':')
}

/// The number of the only pin with one of these names.
fn only(symbol: &SymbolDef, names: &[&str]) -> Option<String> {
    let mut found = symbol
        .pins
        .iter()
        .filter(|pin| names.contains(&pin.name.trim()));
    let first = found.next()?;
    found.next().is_none().then(|| first.number.clone())
}

fn mapped(id: &'static str, roles: &[(&'static str, Option<String>)]) -> Option<Kind> {
    let mut pins = BTreeMap::new();
    for (role, number) in roles {
        pins.insert(*role, number.clone()?);
    }
    Some(Kind { id, pins })
}

fn words(symbol: &SymbolDef) -> String {
    format!("{} {}", symbol.name, symbol.description).to_uppercase()
}

/// The two-pin parts of KiCad's "Device" library, by name.
fn device(name: &str) -> Option<&'static str> {
    let base = name
        .trim_end_matches("_US")
        .trim_end_matches("_Small")
        .trim_end_matches("_US");
    match base {
        "R" => Some(RESISTOR),
        "C" => Some(CAPACITOR),
        "C_Polarized" | "CP" => Some(CAPACITOR_POLARIZED),
        "L" => Some(INDUCTOR),
        "R_Potentiometer" | "R_Potentiometer_Trim" => Some(POTENTIOMETER),
        _ => None,
    }
}

/// The model of a symbol, if the simulator has one.
pub fn kind_of(symbol: &SymbolDef) -> Option<Kind> {
    if let Some(known) = KNOWN.iter().find(|known| **known == symbol.id) {
        return Some(Kind::same(known));
    }
    let (library, name) = origin(symbol)?;
    if library == "Device" {
        if let Some(id) = device(name) {
            return Some(Kind::same(id));
        }
    }
    let prefix = symbol.reference_prefix.trim();
    let text = words(symbol);
    match prefix {
        // Built-in diodes: pin 1 anode, pin 2 cathode.
        "D" if symbol.pins.len() == 2 => {
            let id = if text.contains("LED") || library.starts_with("LED") {
                LED
            } else if text.contains("ZENER") {
                ZENER
            } else if text.contains("SCHOTTKY") {
                SCHOTTKY
            } else {
                DIODE
            };
            mapped(
                id,
                &[("1", only(symbol, &["A"])), ("2", only(symbol, &["K"]))],
            )
        }
        // Built-in transistors: 1 base, 2 emitter, 3 collector; 1 gate,
        // 2 source, 3 drain.
        "Q" => {
            let bjt = only(symbol, &["B"]).zip(only(symbol, &["E"]));
            let fet = only(symbol, &["G"]).zip(only(symbol, &["S"]));
            let npn = text.contains("NPN");
            let pnp = text.contains("PNP");
            let n_channel =
                text.contains("NMOS") || text.contains("N-CHANNEL") || text.contains("N-MOS");
            let p_channel =
                text.contains("PMOS") || text.contains("P-CHANNEL") || text.contains("P-MOS");
            if let Some((base, emitter)) = bjt.filter(|_| npn != pnp) {
                let id = if npn { NPN } else { PNP };
                return mapped(
                    id,
                    &[
                        ("1", Some(base)),
                        ("2", Some(emitter)),
                        ("3", only(symbol, &["C"])),
                    ],
                );
            }
            if let Some((gate, source)) = fet.filter(|_| n_channel != p_channel) {
                let id = if n_channel { NMOS } else { PMOS };
                return mapped(
                    id,
                    &[
                        ("1", Some(gate)),
                        ("2", Some(source)),
                        ("3", only(symbol, &["D"])),
                    ],
                );
            }
            None
        }
        // A single op-amp: one "+", one "-" and one unnamed output. Built-in:
        // 1 output, 2 minus, 3 plus.
        "U" if library.contains("Amplifier_Operational") || name.starts_with("Opamp") => mapped(
            OPAMP,
            &[
                ("1", only(symbol, &["", "~", "OUT"])),
                ("2", only(symbol, &["-"])),
                ("3", only(symbol, &["+"])),
            ],
        ),
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use tronic_schematic::PinDef;

    fn part(
        library: &str,
        name: &str,
        prefix: &str,
        description: &str,
        pins: &[(&str, &str)],
    ) -> SymbolDef {
        let mut symbol = tronic_library::builtin()
            .into_iter()
            .find(|symbol| symbol.id == "device:resistor")
            .unwrap();
        symbol.id = format!("lib:{name}");
        symbol.name = name.to_owned();
        symbol.reference_prefix = prefix.to_owned();
        symbol.description = description.to_owned();
        symbol.provenance.source =
            format!("KiCad-Bibliothek {library}:{name}, Tag 9.0.9, umgewandelt");
        symbol.pins = pins
            .iter()
            .map(|(number, name)| PinDef {
                number: (*number).to_owned(),
                name: (*name).to_owned(),
                ..symbol.pins[0].clone()
            })
            .collect();
        symbol
    }

    #[test]
    fn built_in_symbols_keep_their_pins() {
        let resistor = tronic_library::builtin()
            .into_iter()
            .find(|symbol| symbol.id == RESISTOR)
            .unwrap();
        assert_eq!(kind_of(&resistor), Some(Kind::same(RESISTOR)));
    }

    #[test]
    fn device_parts_are_known_by_name() {
        for (name, id) in [
            ("R", RESISTOR),
            ("R_Small_US", RESISTOR),
            ("C_Polarized_Small", CAPACITOR_POLARIZED),
            ("L", INDUCTOR),
            ("R_Potentiometer", POTENTIOMETER),
        ] {
            let symbol = part("Device", name, "R", "", &[("1", ""), ("2", "")]);
            assert_eq!(kind_of(&symbol).map(|kind| kind.id), Some(id), "{name}");
        }
        assert!(kind_of(&part("Device", "R_Pack04", "RN", "", &[("1", "")])).is_none());
    }

    #[test]
    fn diodes_are_turned_by_their_pin_names() {
        let led = part(
            "Device",
            "LED",
            "D",
            "Light emitting diode",
            &[("1", "K"), ("2", "A")],
        );
        let kind = kind_of(&led).unwrap();
        assert_eq!(kind.id, LED);
        // The built-in pin 1 is the anode, KiCad's pin 2.
        assert_eq!((kind.pin("1"), kind.pin("2")), ("2", "1"));
        let zener = part(
            "Diode",
            "BZX84Cxx",
            "D",
            "Zener diode",
            &[("1", "K"), ("2", "A")],
        );
        assert_eq!(kind_of(&zener).unwrap().id, ZENER);
    }

    #[test]
    fn transistors_need_their_type_and_each_pin_once() {
        let npn = part(
            "Transistor_BJT",
            "BC547",
            "Q",
            "NPN transistor",
            &[("1", "C"), ("2", "B"), ("3", "E")],
        );
        let kind = kind_of(&npn).unwrap();
        assert_eq!(kind.id, NPN);
        assert_eq!(
            (kind.pin("1"), kind.pin("2"), kind.pin("3")),
            ("2", "3", "1")
        );
        let fet = part(
            "Transistor_FET",
            "2N7002",
            "Q",
            "N-Channel MOSFET",
            &[("1", "G"), ("2", "S"), ("3", "D")],
        );
        assert_eq!(kind_of(&fet).unwrap().id, NMOS);
        let dual = part(
            "Transistor_BJT",
            "BC847BS",
            "Q",
            "Dual NPN",
            &[
                ("1", "E"),
                ("2", "B"),
                ("3", "C"),
                ("4", "E"),
                ("5", "B"),
                ("6", "C"),
            ],
        );
        assert!(kind_of(&dual).is_none());
    }

    #[test]
    fn single_op_amps_are_known_and_dual_ones_not() {
        let single = part(
            "Amplifier_Operational",
            "TL071",
            "U",
            "",
            &[
                ("3", "+"),
                ("2", "-"),
                ("6", ""),
                ("7", "V+"),
                ("4", "V-"),
                ("1", "NULL"),
                ("5", "NULL"),
                ("8", "NC"),
            ],
        );
        let kind = kind_of(&single).unwrap();
        assert_eq!(
            (kind.pin("1"), kind.pin("2"), kind.pin("3")),
            ("6", "2", "3")
        );
        let dual = part(
            "Amplifier_Operational",
            "LM358",
            "U",
            "",
            &[
                ("3", "+"),
                ("2", "-"),
                ("1", ""),
                ("5", "+"),
                ("6", "-"),
                ("7", ""),
                ("8", "V+"),
                ("4", "V-"),
            ],
        );
        assert!(kind_of(&dual).is_none());
    }
}
