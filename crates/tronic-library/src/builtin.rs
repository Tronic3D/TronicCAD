//! The built-in symbols. All drawings are original to this project.

use tronic_schematic::PinDirection::{Down, Left, Right, Up};
use tronic_schematic::PinKind::{
    self, Bidirectional, Input, NotConnected, OpenCollector, Output, Passive, PowerIn, PowerOut,
    SupplyPort,
};
use tronic_schematic::{SymbolDef, SymbolKind};

use crate::draw::*;

/// All categories demanded by the product specification, in display order.
pub const CATEGORIES: [&str; 34] = [
    "resistors",
    "capacitors",
    "inductors",
    "diodes",
    "leds",
    "transistors",
    "mosfets",
    "opamps",
    "microcontrollers",
    "processors",
    "regulators",
    "relays",
    "sensors",
    "displays",
    "connectors",
    "logic",
    "supply",
    "simulation",
    "thyristors",
    "crystals",
    "comparators",
    "drivers",
    "switches",
    "fuses",
    "acoustics",
    "motors",
    "devboards",
    "sources",
    "filters",
    "protection",
    "lamps",
    "optoelectronics",
    "flipflops",
    "antennas",
];

fn two_pin_v(
    id: &str,
    name: &str,
    category: &str,
    prefix: &str,
    value: &str,
    graphics: Vec<tronic_schematic::Graphic>,
) -> SymbolDef {
    symbol(
        Meta {
            id,
            name,
            category,
            prefix,
            value,
        },
        graphics,
        vec![
            pin("1", "1", Passive, (0, -4), Down, 2),
            pin("2", "2", Passive, (0, 4), Up, 2),
        ],
    )
}

fn diode_graphics() -> Vec<tronic_schematic::Graphic> {
    vec![
        polygon(&[(-1.5, -1.0), (1.5, -1.0), (0.0, 1.0)], false),
        line(&[(-1.5, 1.0), (1.5, 1.0)]),
        line(&[(0.0, -2.0), (0.0, -1.0)]),
        line(&[(0.0, 1.0), (0.0, 2.0)]),
    ]
}

fn diode(id: &str, name: &str, category: &str, value: &str, extra: &[(f64, f64)]) -> SymbolDef {
    let mut graphics = diode_graphics();
    if !extra.is_empty() {
        graphics.push(line(extra));
    }
    symbol(
        Meta {
            id,
            name,
            category,
            prefix: "D",
            value,
        },
        graphics,
        vec![
            pin("1", "A", Passive, (0, -4), Down, 2),
            pin("2", "K", Passive, (0, 4), Up, 2),
        ],
    )
}

fn bjt(id: &str, name: &str, value: &str, npn: bool) -> SymbolDef {
    let arrow = if npn {
        polygon(&[(2.2, 2.2), (1.0, 2.0), (1.8, 1.2)], true)
    } else {
        polygon(&[(0.0, 0.8), (1.2, 0.9), (0.5, 1.8)], true)
    };
    symbol(
        Meta {
            id,
            name,
            category: "transistors",
            prefix: "Q",
            value,
        },
        vec![
            circle((1.0, 0.0), 3.0, false),
            line(&[(0.0, -2.0), (0.0, 2.0)]),
            line(&[(0.0, -0.8), (2.0, -2.0)]),
            line(&[(0.0, 0.8), (2.0, 2.0)]),
            arrow,
        ],
        vec![
            pin("1", "B", Input, (-4, 0), Right, 4),
            pin("2", "E", Passive, (2, 4), Up, 2),
            pin("3", "C", Passive, (2, -4), Down, 2),
        ],
    )
}

fn mosfet(id: &str, name: &str, value: &str, n_channel: bool) -> SymbolDef {
    let arrow = if n_channel {
        polygon(&[(0.6, 0.0), (1.6, -0.5), (1.6, 0.5)], true)
    } else {
        polygon(&[(1.6, 0.0), (0.6, -0.5), (0.6, 0.5)], true)
    };
    symbol(
        Meta {
            id,
            name,
            category: "mosfets",
            prefix: "Q",
            value,
        },
        vec![
            circle((1.0, 0.0), 3.0, false),
            line(&[(-0.4, -1.5), (-0.4, 1.5)]),
            line(&[(0.3, -1.8), (0.3, -0.8)]),
            line(&[(0.3, -0.5), (0.3, 0.5)]),
            line(&[(0.3, 0.8), (0.3, 1.8)]),
            line(&[(0.3, -1.3), (2.0, -1.3), (2.0, -2.0)]),
            line(&[(0.3, 0.0), (2.0, 0.0), (2.0, 1.3), (0.3, 1.3)]),
            line(&[(2.0, 1.3), (2.0, 2.0)]),
            arrow,
        ],
        vec![
            pin("1", "G", Input, (-4, 0), Right, 4),
            pin("2", "S", Passive, (2, 4), Up, 2),
            pin("3", "D", Passive, (2, -4), Down, 2),
        ],
    )
}

fn logic_gate(id: &str, name: &str, sign: &str, inverted: bool, inputs: usize) -> SymbolDef {
    let mut graphics = vec![rect((-3.0, -4.0), (3.0, 4.0)), text((-1.0, 0.4), sign)];
    if inverted {
        graphics.push(circle((3.5, 0.0), 0.5, false));
    }
    let mut pins = Vec::new();
    let rows: &[i64] = if inputs == 1 { &[0] } else { &[-2, 2] };
    for (index, row) in rows.iter().enumerate() {
        let number = (index + 1).to_string();
        let label = ["A", "B"][index];
        pins.push(pin(&number, label, Input, (-6, *row), Right, 3));
    }
    let output = (rows.len() + 1).to_string();
    pins.push(pin(&output, "Y", Output, (6, 0), Left, 2));
    let vcc = (rows.len() + 2).to_string();
    let gnd = (rows.len() + 3).to_string();
    pins.push(pin(&vcc, "VCC", PowerIn, (0, -6), Down, 2));
    pins.push(pin(&gnd, "GND", PowerIn, (0, 6), Up, 2));
    symbol(
        Meta {
            id,
            name,
            category: "logic",
            prefix: "U",
            value: name,
        },
        graphics,
        pins,
    )
}

fn supply(id: &str, name: &str, value: &str, ground: bool) -> SymbolDef {
    let (graphics, pin_at, direction) = if ground {
        (
            vec![
                line(&[(0.0, 1.0), (0.0, 2.0)]),
                line(&[(-1.5, 2.0), (1.5, 2.0)]),
                line(&[(-1.0, 2.6), (1.0, 2.6)]),
                line(&[(-0.5, 3.2), (0.5, 3.2)]),
            ],
            (0, 0),
            Down,
        )
    } else {
        (
            vec![
                line(&[(0.0, -1.0), (0.0, -2.0)]),
                line(&[(-1.5, -2.0), (1.5, -2.0)]),
            ],
            (0, 0),
            Up,
        )
    };
    let mut definition = symbol(
        Meta {
            id,
            name,
            category: "supply",
            prefix: "#PWR",
            value,
        },
        graphics,
        vec![pin("1", value, SupplyPort, pin_at, direction, 1)],
    );
    definition.pins[0].hide_number = true;
    definition.kind = SymbolKind::SupplyPort;
    definition
}

fn part(
    id: &str,
    name: &str,
    category: &str,
    prefix: &str,
    pins: &[(&str, &str, PinKind, PinSide)],
) -> SymbolDef {
    rectangular_part(&CustomPartSpec {
        id: id.to_owned(),
        name: name.to_owned(),
        category: category.to_owned(),
        reference_prefix: prefix.to_owned(),
        value: name.to_owned(),
        pins: pins
            .iter()
            .map(|&(number, name, kind, side)| SpecPin {
                number: number.to_owned(),
                name: name.to_owned(),
                kind,
                side,
            })
            .collect(),
        provenance: None,
    })
}

fn connector(count: usize) -> SymbolDef {
    let id = format!("connector:1x{count:02}");
    let name = format!("Conn 1x{count:02}");
    let pins: Vec<SpecPin> = (1..=count)
        .map(|n| SpecPin {
            number: n.to_string(),
            name: n.to_string(),
            kind: Passive,
            side: PinSide::Right,
        })
        .collect();
    rectangular_part(&CustomPartSpec {
        id,
        name: name.clone(),
        category: "connectors".to_owned(),
        reference_prefix: "J".to_owned(),
        value: name,
        pins,
        provenance: None,
    })
}

const L: PinSide = PinSide::Left;
const R: PinSide = PinSide::Right;

/// Categories of the built-in symbols the program itself needs: supply
/// symbols and the sources of the simulation.
pub const TECHNICAL_CATEGORIES: [&str; 2] = ["supply", "simulation"];

/// The built-in symbols still offered for placing. The other built-in parts
/// are kept for examples, snippets and older projects, but the TronicCAD
/// library offers the parts of the base library instead.
pub fn technical() -> Vec<SymbolDef> {
    builtin()
        .into_iter()
        .filter(|symbol| TECHNICAL_CATEGORIES.contains(&symbol.category.as_str()))
        .collect()
}

/// All built-in symbols.
pub fn builtin() -> Vec<SymbolDef> {
    let resistor_body = || vec![rect((-1.0, -2.0), (1.0, 2.0))];
    let mut pot = symbol(
        Meta {
            id: "device:potentiometer",
            name: "Potentiometer",
            category: "resistors",
            prefix: "RV",
            value: "10k",
        },
        vec![
            rect((-1.0, -2.0), (1.0, 2.0)),
            polygon(&[(1.0, 0.0), (2.0, -0.5), (2.0, 0.5)], true),
        ],
        vec![
            pin("1", "1", Passive, (0, -4), Down, 2),
            pin("2", "W", Passive, (4, 0), Left, 2),
            pin("3", "3", Passive, (0, 4), Up, 2),
        ],
    );
    pot.description = "Variable resistor with wiper".to_owned();
    let trimmer_base = pot.clone();

    let opamp = symbol(
        Meta {
            id: "analog:opamp",
            name: "Op-amp",
            category: "opamps",
            prefix: "U",
            value: "OpAmp",
        },
        vec![
            polygon(&[(-4.0, -4.0), (4.0, 0.0), (-4.0, 4.0)], false),
            text((-3.4, -1.5), "+"),
            text((-3.4, 2.5), "−"),
        ],
        vec![
            pin("1", "OUT", Output, (6, 0), Left, 2),
            pin("2", "IN-", Input, (-6, 2), Right, 2),
            pin("3", "IN+", Input, (-6, -2), Right, 2),
            pin("4", "V-", PowerIn, (0, 4), Up, 2),
            pin("8", "V+", PowerIn, (0, -4), Down, 2),
        ],
    );

    let regulator = symbol(
        Meta {
            id: "power:regulator_linear",
            name: "Linear regulator",
            category: "regulators",
            prefix: "U",
            value: "Regulator",
        },
        vec![rect((-4.0, -3.0), (4.0, 3.0))],
        vec![
            pin("1", "IN", PowerIn, (-6, 0), Right, 2),
            pin("2", "GND", PowerIn, (0, 5), Up, 2),
            pin("3", "OUT", PowerOut, (6, 0), Left, 2),
        ],
    );
    let mut regulator_7805 = regulator.clone();
    regulator_7805.id = "power:7805".to_owned();
    regulator_7805.name = "7805".to_owned();
    regulator_7805.default_value = "7805".to_owned();

    let relay = symbol(
        Meta {
            id: "relay:spdt",
            name: "Relay SPDT",
            category: "relays",
            prefix: "K",
            value: "Relay",
        },
        vec![
            rect((-7.0, -2.0), (-3.0, 2.0)),
            line(&[(-7.0, 2.0), (-3.0, -2.0)]),
            line(&[(4.0, 2.0), (6.5, -1.5)]),
        ],
        vec![
            pin("1", "A1", Passive, (-5, -4), Down, 2),
            pin("2", "A2", Passive, (-5, 4), Up, 2),
            pin("3", "COM", Passive, (4, 4), Up, 2),
            pin("4", "NO", Passive, (8, -4), Down, 2),
            pin("5", "NC", Passive, (2, -4), Down, 2),
        ],
    );

    let mut mcu_pins: Vec<(String, String, PinKind, PinSide)> = vec![
        ("1".into(), "VDD".into(), PowerIn, L),
        ("2".into(), "VSS".into(), PowerIn, L),
        ("3".into(), "RESET".into(), Input, L),
        ("4".into(), "NC".into(), NotConnected, L),
    ];
    for bit in 0..8 {
        mcu_pins.push((format!("{}", 5 + bit), format!("PA{bit}"), Bidirectional, L));
    }
    for bit in 0..12 {
        mcu_pins.push((
            format!("{}", 13 + bit),
            format!("PB{bit}"),
            Bidirectional,
            R,
        ));
    }
    let mcu_spec: Vec<(&str, &str, PinKind, PinSide)> = mcu_pins
        .iter()
        .map(|(n, a, k, s)| (n.as_str(), a.as_str(), *k, *s))
        .collect();

    let mut cpu_pins: Vec<(String, String, PinKind, PinSide)> = vec![
        ("1".into(), "VDD".into(), PowerIn, L),
        ("2".into(), "VSS".into(), PowerIn, L),
        ("3".into(), "CLK".into(), Input, L),
        ("4".into(), "RESET".into(), Input, L),
        ("5".into(), "RD".into(), Output, L),
        ("6".into(), "WR".into(), Output, L),
    ];
    for bit in 0..16 {
        cpu_pins.push((format!("{}", 7 + bit), format!("A{bit}"), Output, R));
    }
    for bit in 0..8 {
        cpu_pins.push((format!("{}", 23 + bit), format!("D{bit}"), Bidirectional, L));
    }
    let cpu_spec: Vec<(&str, &str, PinKind, PinSide)> = cpu_pins
        .iter()
        .map(|(n, a, k, s)| (n.as_str(), a.as_str(), *k, *s))
        .collect();

    let mut lcd_pins: Vec<(String, String, PinKind, PinSide)> = vec![
        ("1".into(), "VSS".into(), PowerIn, L),
        ("2".into(), "VDD".into(), PowerIn, L),
        ("3".into(), "V0".into(), Input, L),
        ("4".into(), "RS".into(), Input, L),
        ("5".into(), "RW".into(), Input, L),
        ("6".into(), "E".into(), Input, L),
        ("15".into(), "LED+".into(), Passive, L),
        ("16".into(), "LED-".into(), Passive, L),
    ];
    for bit in 0..8 {
        lcd_pins.push((format!("{}", 7 + bit), format!("D{bit}"), Bidirectional, R));
    }
    let lcd_spec: Vec<(&str, &str, PinKind, PinSide)> = lcd_pins
        .iter()
        .map(|(n, a, k, s)| (n.as_str(), a.as_str(), *k, *s))
        .collect();

    let mut symbols = vec![
        two_pin_v(
            "device:resistor",
            "Resistor",
            "resistors",
            "R",
            "10k",
            resistor_body(),
        ),
        pot,
        two_pin_v(
            "device:capacitor",
            "Capacitor",
            "capacitors",
            "C",
            "100n",
            vec![
                line(&[(-2.0, -0.5), (2.0, -0.5)]),
                line(&[(-2.0, 0.5), (2.0, 0.5)]),
                line(&[(0.0, -2.0), (0.0, -0.5)]),
                line(&[(0.0, 0.5), (0.0, 2.0)]),
            ],
        ),
        two_pin_v(
            "device:capacitor_polarized",
            "Capacitor, polarized",
            "capacitors",
            "C",
            "10u",
            vec![
                line(&[(-2.0, -0.5), (2.0, -0.5)]),
                rect((-2.0, 0.5), (2.0, 1.0)),
                text((-1.8, -1.0), "+"),
                line(&[(0.0, -2.0), (0.0, -0.5)]),
                line(&[(0.0, 1.0), (0.0, 2.0)]),
            ],
        ),
        two_pin_v(
            "device:inductor",
            "Inductor",
            "inductors",
            "L",
            "10u",
            vec![
                arc((0.0, -1.5), 0.5, -90, 90),
                arc((0.0, -0.5), 0.5, -90, 90),
                arc((0.0, 0.5), 0.5, -90, 90),
                arc((0.0, 1.5), 0.5, -90, 90),
            ],
        ),
        diode("device:diode", "Diode", "diodes", "1N4148", &[]),
        diode(
            "device:diode_zener",
            "Zener diode",
            "diodes",
            "Zener",
            &[(-1.5, 1.0), (-1.5, 0.6)],
        ),
        diode(
            "device:diode_schottky",
            "Schottky diode",
            "diodes",
            "Schottky",
            &[(-1.5, 0.6), (-1.5, 1.0), (1.5, 1.0), (1.5, 1.4)],
        ),
        {
            let mut led = diode(
                "device:led",
                "LED",
                "leds",
                "LED",
                &[(2.0, -0.5), (3.2, -1.5)],
            );
            led.graphics.push(line(&[(2.0, 0.5), (3.2, -0.5)]));
            led
        },
        bjt("device:npn", "NPN transistor", "NPN", true),
        bjt("device:pnp", "PNP transistor", "PNP", false),
        mosfet("device:nmos", "N-channel MOSFET", "NMOS", true),
        mosfet("device:pmos", "P-channel MOSFET", "PMOS", false),
        opamp,
        part(
            "analog:lm358",
            "LM358",
            "opamps",
            "U",
            &[
                ("1", "OUT1", Output, R),
                ("2", "IN1-", Input, L),
                ("3", "IN1+", Input, L),
                ("4", "V-", PowerIn, L),
                ("5", "IN2+", Input, L),
                ("6", "IN2-", Input, L),
                ("7", "OUT2", Output, R),
                ("8", "V+", PowerIn, R),
            ],
        ),
        part(
            "mcu:generic_24",
            "Microcontroller, generic 24 pin",
            "microcontrollers",
            "U",
            &mcu_spec,
        ),
        part(
            "cpu:generic_30",
            "Processor, generic 30 pin",
            "processors",
            "U",
            &cpu_spec,
        ),
        regulator,
        regulator_7805,
        relay,
        part(
            "sensor:analog",
            "Sensor, analog output",
            "sensors",
            "U",
            &[
                ("1", "VCC", PowerIn, L),
                ("2", "GND", PowerIn, L),
                ("3", "OUT", Output, R),
            ],
        ),
        part(
            "sensor:i2c",
            "Sensor, I2C",
            "sensors",
            "U",
            &[
                ("1", "VCC", PowerIn, L),
                ("2", "GND", PowerIn, L),
                ("3", "SDA", Bidirectional, R),
                ("4", "SCL", Input, R),
            ],
        ),
        part(
            "display:i2c",
            "Display, I2C",
            "displays",
            "DS",
            &[
                ("1", "VCC", PowerIn, L),
                ("2", "GND", PowerIn, L),
                ("3", "SDA", Bidirectional, R),
                ("4", "SCL", Input, R),
            ],
        ),
        part(
            "display:char_16x2",
            "Character LCD 16x2",
            "displays",
            "DS",
            &lcd_spec,
        ),
        part(
            "timer:ne555",
            "NE555",
            "logic",
            "U",
            &[
                ("1", "GND", PowerIn, L),
                ("2", "TRIG", Input, L),
                ("4", "RESET", Input, L),
                ("5", "CTRL", Input, L),
                ("8", "VCC", PowerIn, R),
                ("3", "OUT", Output, R),
                ("6", "THR", Input, R),
                ("7", "DIS", OpenCollector, R),
            ],
        ),
        logic_gate("logic:not", "Inverter", "1", true, 1),
        logic_gate("logic:and2", "AND 2", "&", false, 2),
        logic_gate("logic:nand2", "NAND 2", "&", true, 2),
        logic_gate("logic:or2", "OR 2", "≥1", false, 2),
        logic_gate("logic:nor2", "NOR 2", "≥1", true, 2),
        logic_gate("logic:xor2", "XOR 2", "=1", false, 2),
        supply("supply:gnd", "GND", "GND", true),
        supply("supply:vcc", "VCC", "VCC", false),
        supply("supply:5v", "+5V", "+5V", false),
        supply("supply:3v3", "+3V3", "+3V3", false),
        supply("supply:12v", "+12V", "+12V", false),
    ];
    // Parts of common overviews: passive, active, electromechanical, and
    // development boards.
    let mut trimmer = trimmer_base;
    trimmer.id = "device:trimmer".to_owned();
    trimmer.name = "Trimmer".to_owned();
    trimmer.graphics.push(line(&[(2.0, -0.8), (2.0, 0.8)]));
    trimmer.description = "Adjustable resistor, set once".to_owned();
    symbols.push(trimmer);
    symbols.push(two_pin_v(
        "device:thermistor_ntc",
        "Thermistor NTC",
        "resistors",
        "TH",
        "10k",
        vec![
            rect((-1.0, -2.0), (1.0, 2.0)),
            line(&[(-2.0, 2.0), (-1.4, 2.0), (1.6, -1.6)]),
        ],
    ));
    symbols.push(two_pin_v(
        "device:varistor",
        "Varistor",
        "resistors",
        "RV",
        "275V",
        vec![
            rect((-1.0, -2.0), (1.0, 2.0)),
            line(&[(-2.0, 1.6), (-1.4, 1.6), (1.6, -1.6)]),
            text((2.2, 0.4), "U"),
        ],
    ));
    symbols.push(two_pin_v(
        "device:ferrite_bead",
        "Ferrite bead",
        "inductors",
        "FB",
        "600R",
        vec![
            polygon(&[(-0.6, -2.0), (1.2, -1.2), (0.6, 2.0), (-1.2, 1.2)], true),
            line(&[(0.0, -2.0), (0.0, -1.6)]),
            line(&[(0.0, 1.6), (0.0, 2.0)]),
        ],
    ));
    {
        let mut photodiode = diode(
            "device:photodiode",
            "Photodiode",
            "diodes",
            "Photodiode",
            &[(3.2, -1.5), (2.0, -0.5)],
        );
        photodiode.graphics.push(line(&[(3.2, -0.5), (2.0, 0.5)]));
        symbols.push(photodiode);
    }
    symbols.push(two_pin_v(
        "device:diac",
        "Diac",
        "diodes",
        "D",
        "DB3",
        vec![
            line(&[(-1.5, -1.0), (1.5, -1.0)]),
            line(&[(-1.5, 1.0), (1.5, 1.0)]),
            polygon(&[(-1.5, -1.0), (0.0, 1.0), (-1.5, 1.0)], false),
            polygon(&[(1.5, 1.0), (0.0, -1.0), (1.5, -1.0)], false),
            line(&[(0.0, -2.0), (0.0, -1.0)]),
            line(&[(0.0, 1.0), (0.0, 2.0)]),
        ],
    ));
    // Thyristor and triac: pin numbers as on the usual TO-220 parts
    // (BT151: K A G; BT136: MT1 MT2 G).
    let mut thyristor_graphics = diode_graphics();
    thyristor_graphics.push(line(&[(-2.0, 2.0), (-0.8, 1.0)]));
    symbols.push(symbol(
        Meta {
            id: "device:thyristor",
            name: "Thyristor",
            category: "thyristors",
            prefix: "Q",
            value: "BT151",
        },
        thyristor_graphics,
        vec![
            pin("1", "K", Passive, (0, 4), Up, 2),
            pin("2", "A", Passive, (0, -4), Down, 2),
            pin("3", "G", Input, (-4, 2), Right, 2),
        ],
    ));
    symbols.push(symbol(
        Meta {
            id: "device:triac",
            name: "Triac",
            category: "thyristors",
            prefix: "Q",
            value: "BT136",
        },
        vec![
            line(&[(-1.8, -1.0), (1.8, -1.0)]),
            line(&[(-1.8, 1.0), (1.8, 1.0)]),
            polygon(&[(-1.8, -1.0), (0.0, -1.0), (-0.9, 1.0)], false),
            polygon(&[(0.0, 1.0), (1.8, 1.0), (0.9, -1.0)], false),
            line(&[(0.0, -2.0), (0.0, -1.0)]),
            line(&[(0.0, 1.0), (0.0, 2.0)]),
            line(&[(-2.0, 2.0), (-1.2, 1.0)]),
        ],
        vec![
            pin("1", "MT1", Passive, (0, 4), Up, 2),
            pin("2", "MT2", Passive, (0, -4), Down, 2),
            pin("3", "G", Input, (-4, 2), Right, 2),
        ],
    ));
    symbols.push(symbol(
        Meta {
            id: "device:bridge_rectifier",
            name: "Bridge rectifier",
            category: "diodes",
            prefix: "D",
            value: "Bridge",
        },
        vec![
            polygon(&[(0.0, -3.0), (3.0, 0.0), (0.0, 3.0), (-3.0, 0.0)], false),
            polygon(&[(-0.6, -0.4), (0.6, -0.4), (0.0, 0.4)], false),
            line(&[(-0.6, 0.4), (0.6, 0.4)]),
        ],
        vec![
            pin("1", "+", Passive, (0, -5), Down, 2),
            pin("2", "AC1", Passive, (-5, 0), Right, 2),
            pin("3", "AC2", Passive, (5, 0), Left, 2),
            pin("4", "-", Passive, (0, 5), Up, 2),
        ],
    ));
    symbols.push(two_pin_v(
        "device:crystal",
        "Crystal",
        "crystals",
        "Y",
        "16MHz",
        vec![
            rect((-1.2, -0.7), (1.2, 0.7)),
            line(&[(-2.0, -1.3), (2.0, -1.3)]),
            line(&[(-2.0, 1.3), (2.0, 1.3)]),
            line(&[(0.0, -2.0), (0.0, -1.3)]),
            line(&[(0.0, 1.3), (0.0, 2.0)]),
        ],
    ));
    // Switches, drawn lying: contacts left and right.
    let contacts = || {
        vec![
            circle((-1.5, 0.0), 0.3, false),
            circle((1.5, 0.0), 0.3, false),
            line(&[(-2.0, 0.0), (-1.8, 0.0)]),
            line(&[(1.8, 0.0), (2.0, 0.0)]),
        ]
    };
    let two_contacts =
        |id: &str, name: &str, value: &str, extra: Vec<tronic_schematic::Graphic>| {
            let mut graphics = contacts();
            graphics.extend(extra);
            symbol(
                Meta {
                    id,
                    name,
                    category: "switches",
                    prefix: "SW",
                    value,
                },
                graphics,
                vec![
                    pin("1", "1", Passive, (-4, 0), Right, 2),
                    pin("2", "2", Passive, (4, 0), Left, 2),
                ],
            )
        };
    symbols.push(two_contacts(
        "switch:push",
        "Push button",
        "Push",
        vec![
            line(&[(-1.8, -1.0), (1.8, -1.0)]),
            line(&[(0.0, -1.0), (0.0, -2.0)]),
            line(&[(-0.6, -2.0), (0.6, -2.0)]),
        ],
    ));
    symbols.push(two_contacts(
        "switch:spst",
        "Switch",
        "SPST",
        vec![line(&[(-1.3, -0.2), (1.6, -1.4)])],
    ));
    symbols.push(two_contacts(
        "switch:reed",
        "Reed switch",
        "Reed",
        vec![
            line(&[(-1.3, -0.2), (1.6, -1.0)]),
            rect((-2.6, -1.6), (2.6, 1.0)),
        ],
    ));
    symbols.push(symbol(
        Meta {
            id: "switch:spdt",
            name: "Changeover switch",
            category: "switches",
            prefix: "SW",
            value: "SPDT",
        },
        vec![
            circle((-1.5, 0.0), 0.3, false),
            circle((1.5, -2.0), 0.3, false),
            circle((1.5, 2.0), 0.3, false),
            line(&[(-2.0, 0.0), (-1.8, 0.0)]),
            line(&[(1.8, -2.0), (2.0, -2.0)]),
            line(&[(1.8, 2.0), (2.0, 2.0)]),
            line(&[(-1.3, -0.1), (1.4, -1.6)]),
        ],
        // The middle pin of a toggle switch is the common one.
        vec![
            pin("2", "COM", Passive, (-4, 0), Right, 2),
            pin("1", "A", Passive, (4, -2), Left, 2),
            pin("3", "B", Passive, (4, 2), Left, 2),
        ],
    ));
    symbols.push(two_pin_v(
        "device:fuse",
        "Fuse",
        "fuses",
        "F",
        "1A",
        vec![
            rect((-0.8, -2.0), (0.8, 2.0)),
            line(&[(0.0, -2.0), (0.0, 2.0)]),
        ],
    ));
    let polar_two = |id: &str, name: &str, category: &str, prefix: &str, value: &str, graphics| {
        symbol(
            Meta {
                id,
                name,
                category,
                prefix,
                value,
            },
            graphics,
            vec![
                pin("1", "+", Passive, (0, -4), Down, 2),
                pin("2", "-", Passive, (0, 4), Up, 2),
            ],
        )
    };
    symbols.push(polar_two(
        "device:buzzer",
        "Buzzer",
        "acoustics",
        "BZ",
        "Buzzer",
        vec![
            rect((-1.6, -2.0), (1.6, 2.0)),
            arc((0.0, 0.0), 1.0, -90, 90),
            text((-1.4, -2.4), "+"),
        ],
    ));
    symbols.push(polar_two(
        "device:speaker",
        "Speaker",
        "acoustics",
        "LS",
        "8R",
        vec![
            rect((-0.6, -1.2), (0.6, 1.2)),
            polygon(&[(0.6, -1.2), (2.4, -2.6), (2.4, 2.6), (0.6, 1.2)], false),
            line(&[(0.0, -2.0), (0.0, -1.2)]),
            line(&[(0.0, 1.2), (0.0, 2.0)]),
        ],
    ));
    symbols.push(polar_two(
        "device:motor_dc",
        "DC motor",
        "motors",
        "M",
        "Motor",
        vec![circle((0.0, 0.0), 2.0, false), text((0.0, 0.4), "M")],
    ));
    // Integrated circuits named in common overviews, as DIP pinouts.
    let mut uln: Vec<(String, String, PinKind, PinSide)> = Vec::new();
    for n in 1..=7 {
        uln.push((n.to_string(), format!("IN{n}"), Input, L));
    }
    uln.push(("8".into(), "GND".into(), PowerIn, L));
    uln.push(("9".into(), "COM".into(), Passive, R));
    for n in 1..=7 {
        uln.push(((17 - n).to_string(), format!("OUT{n}"), OpenCollector, R));
    }
    symbols.push(part(
        "driver:uln2003",
        "ULN2003",
        "drivers",
        "U",
        &uln.iter()
            .map(|(n, a, k, s)| (n.as_str(), a.as_str(), *k, *s))
            .collect::<Vec<_>>(),
    ));
    symbols.push(part(
        "logic:74hc595",
        "74HC595",
        "logic",
        "U",
        &[
            ("14", "SER", Input, L),
            ("11", "SRCLK", Input, L),
            ("12", "RCLK", Input, L),
            ("10", "SRCLR", Input, L),
            ("13", "OE", Input, L),
            ("16", "VCC", PowerIn, L),
            ("8", "GND", PowerIn, L),
            ("15", "QA", Output, R),
            ("1", "QB", Output, R),
            ("2", "QC", Output, R),
            ("3", "QD", Output, R),
            ("4", "QE", Output, R),
            ("5", "QF", Output, R),
            ("6", "QG", Output, R),
            ("7", "QH", Output, R),
            ("9", "QH'", Output, R),
        ],
    ));
    symbols.push(part(
        "logic:cd4060",
        "CD4060",
        "logic",
        "U",
        &[
            ("11", "RS", Input, L),
            ("10", "RTC", Output, L),
            ("9", "CTC", Output, L),
            ("12", "RESET", Input, L),
            ("16", "VDD", PowerIn, L),
            ("8", "VSS", PowerIn, L),
            ("7", "Q4", Output, R),
            ("5", "Q5", Output, R),
            ("4", "Q6", Output, R),
            ("6", "Q7", Output, R),
            ("14", "Q8", Output, R),
            ("13", "Q9", Output, R),
            ("15", "Q10", Output, R),
            ("1", "Q12", Output, R),
            ("2", "Q13", Output, R),
            ("3", "Q14", Output, R),
        ],
    ));
    symbols.push(part(
        "analog:lm324",
        "LM324",
        "opamps",
        "U",
        &[
            ("3", "IN1+", Input, L),
            ("2", "IN1-", Input, L),
            ("5", "IN2+", Input, L),
            ("6", "IN2-", Input, L),
            ("10", "IN3+", Input, L),
            ("9", "IN3-", Input, L),
            ("12", "IN4+", Input, L),
            ("13", "IN4-", Input, L),
            ("4", "V+", PowerIn, R),
            ("11", "V-", PowerIn, R),
            ("1", "OUT1", Output, R),
            ("7", "OUT2", Output, R),
            ("8", "OUT3", Output, R),
            ("14", "OUT4", Output, R),
        ],
    ));
    symbols.push(part(
        "analog:lm386",
        "LM386",
        "opamps",
        "U",
        &[
            ("3", "+IN", Input, L),
            ("2", "-IN", Input, L),
            ("1", "GAIN1", Passive, L),
            ("8", "GAIN8", Passive, L),
            ("7", "BYPASS", Passive, L),
            ("6", "VS", PowerIn, R),
            ("4", "GND", PowerIn, R),
            ("5", "VOUT", Output, R),
        ],
    ));
    symbols.push(part(
        "analog:lm393",
        "LM393",
        "comparators",
        "U",
        &[
            ("3", "IN1+", Input, L),
            ("2", "IN1-", Input, L),
            ("5", "IN2+", Input, L),
            ("6", "IN2-", Input, L),
            ("8", "V+", PowerIn, R),
            ("4", "GND", PowerIn, R),
            ("1", "OUT1", OpenCollector, R),
            ("7", "OUT2", OpenCollector, R),
        ],
    ));
    // Development boards. Pins counted as their headers are, down one row and
    // up the other.
    let nano: Vec<(&str, PinKind)> = vec![
        ("D1/TX", Bidirectional),
        ("D0/RX", Bidirectional),
        ("RESET", Input),
        ("GND", PowerIn),
        ("D2", Bidirectional),
        ("D3", Bidirectional),
        ("D4", Bidirectional),
        ("D5", Bidirectional),
        ("D6", Bidirectional),
        ("D7", Bidirectional),
        ("D8", Bidirectional),
        ("D9", Bidirectional),
        ("D10", Bidirectional),
        ("D11", Bidirectional),
        ("D12", Bidirectional),
        ("D13", Bidirectional),
        ("3V3", PowerOut),
        ("AREF", Input),
        ("A0", Bidirectional),
        ("A1", Bidirectional),
        ("A2", Bidirectional),
        ("A3", Bidirectional),
        ("A4", Bidirectional),
        ("A5", Bidirectional),
        ("A6", Input),
        ("A7", Input),
        ("+5V", PowerOut),
        ("RESET", Input),
        ("GND", PowerIn),
        ("VIN", PowerIn),
    ];
    let pico_names = [
        "GP0", "GP1", "GND", "GP2", "GP3", "GP4", "GP5", "GND", "GP6", "GP7", "GP8", "GP9", "GND",
        "GP10", "GP11", "GP12", "GP13", "GND", "GP14", "GP15", "GP16", "GP17", "GND", "GP18",
        "GP19", "GP20", "GP21", "GND", "GP22", "RUN", "GP26_A0", "GP27_A1", "AGND", "GP28_A2",
        "ADC_VREF", "3V3_OUT", "3V3_EN", "GND", "VSYS", "VBUS",
    ];
    let gpio_names = [
        "3V3",
        "5V",
        "GPIO2/SDA",
        "5V",
        "GPIO3/SCL",
        "GND",
        "GPIO4",
        "GPIO14/TXD",
        "GND",
        "GPIO15/RXD",
        "GPIO17",
        "GPIO18",
        "GPIO27",
        "GND",
        "GPIO22",
        "GPIO23",
        "3V3",
        "GPIO24",
        "GPIO10/MOSI",
        "GND",
        "GPIO9/MISO",
        "GPIO25",
        "GPIO11/SCLK",
        "GPIO8/CE0",
        "GND",
        "GPIO7/CE1",
        "ID_SD",
        "ID_SC",
        "GPIO5",
        "GND",
        "GPIO6",
        "GPIO12",
        "GPIO13",
        "GND",
        "GPIO19",
        "GPIO16",
        "GPIO26",
        "GPIO20",
        "GND",
        "GPIO21",
    ];
    let power_kind = |name: &str| {
        if name.contains("GND") {
            PowerIn
        } else if matches!(name, "3V3" | "5V" | "3V3_OUT" | "VSYS" | "VBUS") {
            PowerOut
        } else if matches!(name, "RUN" | "3V3_EN" | "ADC_VREF") {
            Input
        } else {
            Bidirectional
        }
    };
    let board = |id: &str, name: &str, pins: Vec<(String, String, PinKind)>| {
        let half = pins.len() / 2;
        let spec: Vec<(String, String, PinKind, PinSide)> = pins
            .into_iter()
            .enumerate()
            .map(|(i, (n, a, k))| (n, a, k, if i < half { L } else { R }))
            .collect();
        part(
            id,
            name,
            "devboards",
            "A",
            &spec
                .iter()
                .map(|(n, a, k, s)| (n.as_str(), a.as_str(), *k, *s))
                .collect::<Vec<_>>(),
        )
    };
    symbols.push(board(
        "devboard:arduino_nano",
        "Arduino Nano",
        nano.iter()
            .enumerate()
            .map(|(i, (name, kind))| ((i + 1).to_string(), (*name).to_owned(), *kind))
            .collect(),
    ));
    symbols.push(board(
        "devboard:rpi_pico",
        "Raspberry Pi Pico",
        pico_names
            .iter()
            .enumerate()
            .map(|(i, name)| ((i + 1).to_string(), (*name).to_owned(), power_kind(name)))
            .collect(),
    ));
    let uno = [
        "NC", "IOREF", "RESET", "3V3", "+5V", "GND", "GND", "VIN", "A0", "A1", "A2", "A3",
        "SDA/A4", "SCL/A5", "D0/RX", "D1/TX", "D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9",
        "D10", "D11", "D12", "D13", "GND", "AREF", "SDA/A4", "SCL/A5",
    ];
    let uno_kind = |name: &str| match name {
        "GND" => PowerIn,
        "+5V" | "3V3" | "IOREF" => PowerOut,
        "VIN" => PowerIn,
        "NC" => NotConnected,
        "RESET" | "AREF" => Input,
        _ => Bidirectional,
    };
    symbols.push(board(
        "devboard:arduino_uno",
        "Arduino Uno R3 (shield)",
        uno.iter()
            .enumerate()
            .map(|(i, name)| ((i + 1).to_string(), (*name).to_owned(), uno_kind(name)))
            .collect(),
    ));
    symbols.push(board(
        "devboard:rpi_gpio",
        "Raspberry Pi GPIO header",
        gpio_names
            .iter()
            .enumerate()
            .map(|(i, name)| ((i + 1).to_string(), (*name).to_owned(), power_kind(name)))
            .collect(),
    ));
    for count in [2, 3, 4, 6, 8, 10] {
        symbols.push(connector(count));
    }
    for (id, name, value, sign) in [
        ("sim:vsource", "Voltage source", "SIN(0 1 1k)", "V"),
        ("sim:isource", "Current source", "1m", "I"),
    ] {
        symbols.push(symbol(
            Meta {
                id,
                name,
                category: "simulation",
                prefix: sign,
                value,
            },
            vec![circle((0.0, 0.0), 2.0, false), text((0.0, 0.0), sign)],
            vec![
                pin("1", "+", Passive, (0, -4), Down, 2),
                pin("2", "-", Passive, (0, 4), Up, 2),
            ],
        ));
    }
    // Circuit symbols after DIN EN 60617.
    symbols.extend(crate::iec::iec_symbols());
    // Default footprints. The pin numbers of these symbols match the pad
    // numbers. Symbols without a matching package stay unassigned.
    for symbol in &mut symbols {
        let footprint = match symbol.id.as_str() {
            "device:resistor"
            | "device:capacitor"
            | "device:inductor"
            | "device:diode"
            | "device:diode_zener"
            | "device:diode_schottky"
            | "device:led" => Some("chip:0805".to_owned()),
            "device:capacitor_polarized" => Some("chip:1206".to_owned()),
            "device:potentiometer" | "sensor:analog" => Some("header:1x03".to_owned()),
            "device:npn" | "device:pnp" | "device:nmos" | "device:pmos" => {
                Some("sot:23".to_owned())
            }
            "analog:opamp" | "analog:lm358" | "timer:ne555" => Some("soic:8".to_owned()),
            "power:7805" | "power:regulator_linear" => Some("to:220_vertical".to_owned()),
            "mcu:generic_24" => Some("soic:24w".to_owned()),
            "sensor:i2c" | "display:i2c" => Some("header:1x04".to_owned()),
            "display:char_16x2" => Some("header:1x16".to_owned()),
            "device:trimmer" => Some("header:1x03".to_owned()),
            "device:thermistor_ntc" | "device:ferrite_bead" | "device:photodiode" => {
                Some("chip:0805".to_owned())
            }
            "device:fuse" => Some("chip:1206".to_owned()),
            "device:varistor" => Some("radial:disc_p5.08".to_owned()),
            "device:diac" => Some("axial:do41".to_owned()),
            "device:thyristor" | "device:triac" => Some("to:220_vertical".to_owned()),
            "switch:spdt" => Some("header:1x03".to_owned()),
            "device:speaker" | "device:motor_dc" => Some("header:1x02".to_owned()),
            "analog:lm386" | "analog:lm393" => Some("soic:8".to_owned()),
            "analog:lm324" => Some("soic:14".to_owned()),
            "driver:uln2003" | "logic:74hc595" | "logic:cd4060" => Some("soic:16".to_owned()),
            "devboard:arduino_nano" => Some("module:arduino_nano".to_owned()),
            "devboard:rpi_pico" => Some("module:rpi_pico".to_owned()),
            "devboard:rpi_gpio" => Some("header:2x20".to_owned()),
            "devboard:arduino_uno" => Some("board:arduino_uno".to_owned()),
            id => id
                .strip_prefix("connector:1x")
                .map(|count| format!("header:1x{count}")),
        };
        symbol.part.footprint = footprint;
    }
    symbols
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashSet};
    use tronic_schematic::{validate_symbol, GRID};

    #[test]
    fn every_required_category_has_a_symbol() {
        let symbols = builtin();
        for category in CATEGORIES {
            assert!(
                symbols.iter().any(|symbol| symbol.category == category),
                "{category}"
            );
        }
    }

    #[test]
    fn categories_are_all_known() {
        let known: BTreeSet<_> = CATEGORIES.iter().copied().collect();
        for symbol in builtin() {
            assert!(known.contains(symbol.category.as_str()), "{}", symbol.id);
        }
    }

    #[test]
    fn symbols_pass_validation_with_unique_ids() {
        let mut ids = HashSet::new();
        for symbol in builtin() {
            validate_symbol(&symbol).unwrap_or_else(|error| {
                assert!(error.is_empty(), "{error}");
            });
            assert!(ids.insert(symbol.id.clone()), "duplicate id {}", symbol.id);
        }
    }

    #[test]
    fn pins_lie_on_the_grid_so_that_wires_can_reach_them() {
        for symbol in builtin() {
            for pin in &symbol.pins {
                assert_eq!(pin.at.x % GRID, 0, "{} pin {}", symbol.id, pin.number);
                assert_eq!(pin.at.y % GRID, 0, "{} pin {}", symbol.id, pin.number);
            }
        }
    }

    #[test]
    fn pins_of_one_symbol_do_not_overlap() {
        for symbol in builtin() {
            let mut points = HashSet::new();
            for pin in &symbol.pins {
                assert!(points.insert(pin.at), "{} pin {}", symbol.id, pin.number);
            }
        }
    }

    #[test]
    fn every_symbol_has_provenance_and_none_claims_a_review() {
        for symbol in builtin() {
            assert_eq!(symbol.provenance.source, SOURCE);
            assert!(!symbol.provenance.license.is_empty());
            assert!(!symbol.provenance.reviewed, "{}", symbol.id);
        }
    }

    #[test]
    fn known_pinouts_match_their_common_assignment() {
        let symbols = builtin();
        let name_of = |id: &str, number: &str| -> String {
            symbols
                .iter()
                .find(|symbol| symbol.id == id)
                .and_then(|symbol| symbol.pins.iter().find(|pin| pin.number == number))
                .map(|pin| pin.name.clone())
                .unwrap_or_default()
        };
        assert_eq!(name_of("timer:ne555", "1"), "GND");
        assert_eq!(name_of("timer:ne555", "3"), "OUT");
        assert_eq!(name_of("timer:ne555", "8"), "VCC");
        assert_eq!(name_of("analog:lm358", "4"), "V-");
        assert_eq!(name_of("analog:lm358", "8"), "V+");
        assert_eq!(name_of("power:7805", "1"), "IN");
        assert_eq!(name_of("power:7805", "3"), "OUT");
        // Parts named in common part overviews, with their usual pinout.
        assert_eq!(name_of("driver:uln2003", "8"), "GND");
        assert_eq!(name_of("driver:uln2003", "9"), "COM");
        assert_eq!(name_of("driver:uln2003", "1"), "IN1");
        assert_eq!(name_of("driver:uln2003", "16"), "OUT1");
        assert_eq!(name_of("logic:74hc595", "14"), "SER");
        assert_eq!(name_of("logic:74hc595", "15"), "QA");
        assert_eq!(name_of("logic:74hc595", "16"), "VCC");
        assert_eq!(name_of("logic:cd4060", "12"), "RESET");
        assert_eq!(name_of("logic:cd4060", "16"), "VDD");
        assert_eq!(name_of("analog:lm324", "4"), "V+");
        assert_eq!(name_of("analog:lm324", "11"), "V-");
        assert_eq!(name_of("analog:lm386", "5"), "VOUT");
        assert_eq!(name_of("analog:lm386", "6"), "VS");
        assert_eq!(name_of("analog:lm393", "1"), "OUT1");
        assert_eq!(name_of("analog:lm393", "8"), "V+");
        assert_eq!(name_of("device:thyristor", "1"), "K");
        assert_eq!(name_of("device:thyristor", "3"), "G");
        assert_eq!(name_of("device:triac", "2"), "MT2");
        // Development boards.
        assert_eq!(name_of("devboard:arduino_nano", "1"), "D1/TX");
        assert_eq!(name_of("devboard:arduino_nano", "16"), "D13");
        assert_eq!(name_of("devboard:arduino_nano", "30"), "VIN");
        assert_eq!(name_of("devboard:rpi_pico", "1"), "GP0");
        assert_eq!(name_of("devboard:rpi_pico", "36"), "3V3_OUT");
        assert_eq!(name_of("devboard:rpi_pico", "40"), "VBUS");
        assert_eq!(name_of("devboard:rpi_gpio", "1"), "3V3");
        assert_eq!(name_of("devboard:rpi_gpio", "2"), "5V");
        assert_eq!(name_of("devboard:rpi_gpio", "8"), "GPIO14/TXD");
        assert_eq!(name_of("devboard:rpi_gpio", "40"), "GPIO21");
    }

    #[test]
    fn the_part_groups_of_common_overviews_are_there() {
        let symbols = builtin();
        let has = |id: &str| symbols.iter().any(|symbol| symbol.id == id);
        for id in [
            // Passive.
            "device:trimmer",
            "device:thermistor_ntc",
            "device:varistor",
            "device:ferrite_bead",
            // Active.
            "device:thyristor",
            "device:triac",
            "device:diac",
            "device:photodiode",
            "device:bridge_rectifier",
            "device:crystal",
            // Electromechanical.
            "switch:push",
            "switch:spst",
            "switch:spdt",
            "switch:reed",
            "device:fuse",
            "device:buzzer",
            "device:speaker",
            "device:motor_dc",
            // Development kits.
            "devboard:arduino_nano",
            "devboard:rpi_pico",
            "devboard:rpi_gpio",
        ] {
            assert!(has(id), "{id}");
        }
    }
}

#[cfg(test)]
mod technical_tests {
    use super::*;

    #[test]
    fn only_supply_symbols_and_simulation_sources_are_offered() {
        let offered = technical();
        assert!(offered
            .iter()
            .all(|symbol| TECHNICAL_CATEGORIES.contains(&symbol.category.as_str())));
        assert!(offered.iter().any(|symbol| symbol.id == "sim:vsource"));
        assert!(offered.iter().any(|symbol| symbol.category == "supply"));
        assert!(!offered.iter().any(|symbol| symbol.id == "device:resistor"));
        // The others stay for examples and older projects.
        assert!(builtin()
            .iter()
            .any(|symbol| symbol.id == "device:resistor"));
    }
}
