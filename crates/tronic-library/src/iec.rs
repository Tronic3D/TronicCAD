//! Circuit symbols after DIN EN 60617, as the German Wikipedia lists them
//! (Liste der Schaltzeichen (Elektrik/Elektronik)), limited to electronics:
//! no building installation, household appliances, telephone exchanges,
//! cable routes or valves. Every drawing is original to this project.
//! Coordinates are in grid units (1.27 mm), Y down.

use tronic_schematic::PinDirection::{Down, Left, Right, Up};
use tronic_schematic::PinKind::{self, Input, Output, Passive, PowerIn, SupplyPort};
use tronic_schematic::{Graphic, PinDef, SymbolDef, SymbolKind};

use crate::draw::*;

fn meta<'a>(
    id: &'a str,
    name: &'a str,
    category: &'a str,
    prefix: &'a str,
    value: &'a str,
) -> Meta<'a> {
    Meta {
        id,
        name,
        category,
        prefix,
        value,
    }
}

/// Two terminals above and below a body between y = -2 and 2.
fn two(
    id: &str,
    name: &str,
    category: &str,
    prefix: &str,
    value: &str,
    graphics: Vec<Graphic>,
) -> SymbolDef {
    symbol(
        meta(id, name, category, prefix, value),
        graphics,
        vec![
            pin("1", "1", Passive, (0, -4), Down, 2),
            pin("2", "2", Passive, (0, 4), Up, 2),
        ],
    )
}

/// A polarized two terminal part: anode or plus above.
// Id, name, category, prefix and value as everywhere, plus the two pin names.
#[allow(clippy::too_many_arguments)]
fn two_named(
    id: &str,
    name: &str,
    category: &str,
    prefix: &str,
    value: &str,
    a: &str,
    b: &str,
    graphics: Vec<Graphic>,
) -> SymbolDef {
    symbol(
        meta(id, name, category, prefix, value),
        graphics,
        vec![
            pin("1", a, Passive, (0, -4), Down, 2),
            pin("2", b, Passive, (0, 4), Up, 2),
        ],
    )
}

/// A block with an input on the left and an output on the right, body between x = -4 and 4.
fn block(
    id: &str,
    name: &str,
    category: &str,
    prefix: &str,
    value: &str,
    graphics: Vec<Graphic>,
) -> SymbolDef {
    symbol(
        meta(id, name, category, prefix, value),
        graphics,
        vec![
            pin("1", "IN", Input, (-6, 0), Right, 2),
            pin("2", "OUT", Output, (6, 0), Left, 2),
        ],
    )
}

fn pins(
    id: &str,
    name: &str,
    category: &str,
    prefix: &str,
    value: &str,
    graphics: Vec<Graphic>,
    pins: Vec<PinDef>,
) -> SymbolDef {
    symbol(meta(id, name, category, prefix, value), graphics, pins)
}

/// A net symbol such as earth or chassis: the value names the net.
fn port(id: &str, name: &str, value: &str, graphics: Vec<Graphic>) -> SymbolDef {
    let mut definition = symbol(
        meta(id, name, "supply", "#PWR", value),
        graphics,
        vec![pin("1", value, SupplyPort, (0, 0), Down, 1)],
    );
    definition.pins[0].hide_number = true;
    definition.kind = SymbolKind::SupplyPort;
    definition
}

fn lead(y0: f64, y1: f64) -> Graphic {
    line(&[(0.0, y0), (0.0, y1)])
}

/// The diagonal arrow of an adjustable part, from lower left to upper right.
fn adjust() -> Graphic {
    line(&[(-1.8, 1.8), (1.8, -1.8)])
}

fn adjust_head() -> Graphic {
    polygon(&[(1.8, -1.8), (1.0, -1.6), (1.6, -1.0)], true)
}

/// Two arrows pointing in at the upper left: the part reacts to light.
fn light_in(x: f64, y: f64) -> Vec<Graphic> {
    vec![
        line(&[(x - 1.6, y - 1.6), (x - 0.4, y - 0.4)]),
        polygon(
            &[(x - 0.4, y - 0.4), (x - 1.0, y - 0.6), (x - 0.6, y - 1.0)],
            true,
        ),
        line(&[(x - 1.0, y - 2.2), (x + 0.2, y - 1.0)]),
        polygon(
            &[(x + 0.2, y - 1.0), (x - 0.4, y - 1.2), (x, y - 1.6)],
            true,
        ),
    ]
}

/// A diode body between y = -1 and 1 pointing down, with leads to y = ±2.
fn diode_body(filled: bool) -> Vec<Graphic> {
    vec![
        polygon(&[(-1.5, -1.0), (1.5, -1.0), (0.0, 1.0)], filled),
        line(&[(-1.5, 1.0), (1.5, 1.0)]),
        lead(-2.0, -1.0),
        lead(1.0, 2.0),
    ]
}

fn vertical_coil() -> Vec<Graphic> {
    // Four bumps down the right side, between y = -2 and 2.
    (0..4)
        .map(|i| arc((0.0, -1.5 + i as f64), 0.5, 270, 450))
        .collect()
}

fn contact(open: bool) -> Vec<Graphic> {
    // A blade from the lower terminal; open it leans away, closed it rests on the upper one.
    let mut graphics = vec![lead(-2.0, -1.0), lead(1.2, 2.0)];
    if open {
        graphics.push(line(&[(0.0, 1.2), (-1.2, -1.0)]));
    } else {
        graphics.push(line(&[(0.0, 1.2), (0.8, -1.2)]));
        graphics.push(line(&[(0.0, -1.0), (1.0, -1.0)]));
    }
    graphics
}

fn gate_box(sign: &str) -> Vec<Graphic> {
    vec![rect((-2.0, -3.0), (2.0, 3.0)), text((0.0, -2.0), sign)]
}

fn gate(
    id: &str,
    name: &str,
    sign: &str,
    inverted: bool,
    inputs: usize,
    input_kind: PinKind,
) -> SymbolDef {
    let mut graphics = gate_box(sign);
    if inverted {
        graphics.push(circle((2.5, 0.0), 0.5, false));
    }
    let mut list: Vec<PinDef> = (0..inputs)
        .map(|i| {
            let y = if inputs == 1 {
                0
            } else {
                -2 + (4 * i as i64) / (inputs as i64 - 1)
            };
            pin(
                &(i + 1).to_string(),
                &format!("I{}", i + 1),
                input_kind,
                (-4, y),
                Right,
                2,
            )
        })
        .collect();
    // The output starts at the box, or at the bubble of an inverted gate.
    let reach = if inverted { 5 } else { 4 };
    list.push(pin(
        &(inputs + 1).to_string(),
        "O",
        Output,
        (reach, 0),
        Left,
        2,
    ));
    pins(id, name, "logic", "U", name, graphics, list)
}

/// A clocked block: inputs on the left, outputs on the right.
fn sequential(id: &str, name: &str, sign: &str, inputs: &[&str], outputs: &[&str]) -> SymbolDef {
    let rows = inputs.len().max(outputs.len()) as i64;
    let top = -rows + 1;
    let mut list = Vec::new();
    for (i, input) in inputs.iter().enumerate() {
        let kind = Input;
        list.push(pin(
            &(i + 1).to_string(),
            input,
            kind,
            (-6, top + 2 * i as i64),
            Right,
            2,
        ));
    }
    for (i, output) in outputs.iter().enumerate() {
        list.push(pin(
            &(inputs.len() + i + 1).to_string(),
            output,
            Output,
            (6, top + 2 * i as i64),
            Left,
            2,
        ));
    }
    for pin in &mut list {
        pin.hide_name = false;
    }
    let bottom = top + 2 * (rows - 1);
    pins(
        id,
        name,
        "flipflops",
        "U",
        name,
        vec![
            rect((-4.0, (top - 2) as f64), (4.0, (bottom + 2) as f64)),
            text((0.0, (top - 1) as f64), sign),
        ],
        list,
    )
}

fn transistor_frame() -> Vec<Graphic> {
    vec![
        line(&[(-3.0, 0.0), (-0.6, 0.0)]),
        line(&[(-0.6, -1.6), (-0.6, 1.6)]),
    ]
}

fn bjt_pins() -> Vec<PinDef> {
    vec![
        pin("1", "B", Input, (-4, 0), Right, 1),
        pin("2", "C", Passive, (2, -4), Down, 2),
        pin("3", "E", Passive, (2, 4), Up, 2),
    ]
}

fn fet_pins() -> Vec<PinDef> {
    vec![
        pin("1", "G", Input, (-4, 0), Right, 1),
        pin("2", "D", Passive, (2, -4), Down, 2),
        pin("3", "S", Passive, (2, 4), Up, 2),
    ]
}

/// All circuit symbols of this module, one push each so that every symbol
/// stands on its own.
#[allow(clippy::vec_init_then_push)]
pub fn iec_symbols() -> Vec<SymbolDef> {
    let mut all = Vec::new();

    // Earth, chassis and equipotential (EN 60617 02-15).
    all.push(port(
        "supply:earth",
        "Earth",
        "EARTH",
        vec![
            lead(0.0, 1.0),
            line(&[(-1.5, 1.0), (1.5, 1.0)]),
            line(&[(-1.0, 1.6), (1.0, 1.6)]),
            line(&[(-0.5, 2.2), (0.5, 2.2)]),
        ],
    ));
    all.push(port(
        "supply:earth_protective",
        "Protective earth",
        "PE",
        vec![
            circle((0.0, 1.8), 1.8, false),
            lead(0.0, 1.0),
            line(&[(-1.2, 1.0), (1.2, 1.0)]),
            line(&[(-0.8, 1.6), (0.8, 1.6)]),
            line(&[(-0.4, 2.2), (0.4, 2.2)]),
        ],
    ));
    all.push(port(
        "supply:earth_functional",
        "Functional earth",
        "FE",
        vec![
            lead(0.0, 1.0),
            line(&[(-1.5, 1.0), (1.5, 1.0)]),
            line(&[(-1.0, 1.6), (1.0, 1.6)]),
            text((2.4, 1.2), "FE"),
        ],
    ));
    all.push(port(
        "supply:chassis",
        "Chassis",
        "CHASSIS",
        vec![
            lead(0.0, 1.0),
            line(&[(-1.5, 1.0), (1.5, 1.0)]),
            line(&[(-1.5, 1.0), (-2.1, 2.0)]),
            line(&[(0.0, 1.0), (-0.6, 2.0)]),
            line(&[(1.5, 1.0), (0.9, 2.0)]),
        ],
    ));
    all.push(port(
        "supply:equipotential",
        "Equipotential bonding",
        "PA",
        vec![
            lead(0.0, 0.6),
            polygon(&[(-1.2, 0.6), (1.2, 0.6), (0.0, 2.4)], false),
        ],
    ));

    // Ideal sources, cells and generators.
    all.push(two_named(
        "device:source_voltage",
        "Voltage source",
        "sources",
        "V",
        "5V",
        "+",
        "-",
        vec![circle((0.0, 0.0), 2.0, false), lead(-2.0, 2.0)],
    ));
    all.push(two_named(
        "device:source_current",
        "Current source",
        "sources",
        "I",
        "1mA",
        "+",
        "-",
        vec![
            circle((0.0, 0.0), 2.0, false),
            line(&[(-2.0, 0.0), (2.0, 0.0)]),
            polygon(&[(0.0, -1.2), (-0.5, -0.2), (0.5, -0.2)], true),
        ],
    ));
    all.push(two_named(
        "device:cell",
        "Cell",
        "sources",
        "BT",
        "1.5V",
        "+",
        "-",
        vec![
            line(&[(-1.6, -0.4), (1.6, -0.4)]),
            line(&[(-0.8, 0.4), (0.8, 0.4)]),
            lead(-2.0, -0.4),
            lead(0.4, 2.0),
            text((1.6, -1.3), "+"),
        ],
    ));
    all.push(two_named(
        "device:battery",
        "Battery",
        "sources",
        "BT",
        "9V",
        "+",
        "-",
        vec![
            line(&[(-1.6, -1.2), (1.6, -1.2)]),
            line(&[(-0.8, -0.5), (0.8, -0.5)]),
            line(&[(-1.6, 0.5), (1.6, 0.5)]),
            line(&[(-0.8, 1.2), (0.8, 1.2)]),
            lead(-2.0, -1.2),
            lead(1.2, 2.0),
            text((1.6, -2.0), "+"),
        ],
    ));
    all.push(two_named(
        "device:signal_generator",
        "Signal generator",
        "sources",
        "G",
        "Generator",
        "OUT",
        "GND",
        vec![
            circle((0.0, 0.0), 2.0, false),
            text((0.0, 0.0), "G"),
            lead(-2.0, -2.0),
        ],
    ));
    all.push(two_named(
        "device:sine_generator",
        "Sine generator",
        "sources",
        "G",
        "Sine",
        "OUT",
        "GND",
        vec![
            circle((0.0, 0.0), 2.0, false),
            arc((-0.5, 0.0), 0.5, 180, 360),
            arc((0.5, 0.0), 0.5, 0, 180),
        ],
    ));
    all.push(two_named(
        "device:square_generator",
        "Square wave generator",
        "sources",
        "G",
        "Square",
        "OUT",
        "GND",
        vec![
            circle((0.0, 0.0), 2.0, false),
            line(&[
                (-1.2, 0.5),
                (-0.6, 0.5),
                (-0.6, -0.5),
                (0.6, -0.5),
                (0.6, 0.5),
                (1.2, 0.5),
            ]),
        ],
    ));

    // Transformers.
    let mut transformer = vec![
        line(&[(-0.2, -2.0), (-0.2, 2.0)]),
        line(&[(0.2, -2.0), (0.2, 2.0)]),
    ];
    for i in 0..4 {
        transformer.push(arc((-1.4, -1.5 + i as f64), 0.5, 270, 450));
        transformer.push(arc((1.4, -1.5 + i as f64), 0.5, 90, 270));
    }
    all.push(pins(
        "device:transformer",
        "Transformer",
        "inductors",
        "T",
        "Transformer",
        transformer,
        vec![
            pin("1", "P1", Passive, (-2, -4), Down, 2),
            pin("2", "P2", Passive, (-2, 4), Up, 2),
            pin("3", "S1", Passive, (2, -4), Down, 2),
            pin("4", "S2", Passive, (2, 4), Up, 2),
        ],
    ));
    all.push(pins(
        "device:current_transformer",
        "Current transformer",
        "inductors",
        "T",
        "CT",
        vec![
            line(&[(-4.0, 0.0), (4.0, 0.0)]),
            circle((0.0, 0.0), 1.4, false),
            line(&[(-0.6, 1.3), (-1.0, 2.0)]),
            line(&[(0.6, 1.3), (1.0, 2.0)]),
        ],
        vec![
            pin("1", "P1", Passive, (-6, 0), Right, 2),
            pin("2", "P2", Passive, (6, 0), Left, 2),
            pin("3", "S1", Passive, (-1, 4), Up, 2),
            pin("4", "S2", Passive, (1, 4), Up, 2),
        ],
    ));

    // Filters: a box with waves, the crossed one is blocked.
    let waves = |rows: &[f64], crossed: &[bool]| {
        let mut graphics = vec![rect((-4.0, -3.0), (4.0, 3.0))];
        for (y, cross) in rows.iter().zip(crossed) {
            graphics.push(arc((-1.0, *y), 0.6, 180, 360));
            graphics.push(arc((0.2, *y), 0.6, 0, 180));
            if *cross {
                graphics.push(line(&[(-1.4, y + 0.8), (0.6, y - 0.8)]));
            }
        }
        graphics
    };
    all.push(block(
        "device:filter_highpass",
        "High-pass filter",
        "filters",
        "FL",
        "HP",
        waves(&[-1.4, 0.0, 1.4], &[true, false, false]),
    ));
    all.push(block(
        "device:filter_lowpass",
        "Low-pass filter",
        "filters",
        "FL",
        "LP",
        waves(&[-1.4, 0.0, 1.4], &[false, false, true]),
    ));
    all.push(block(
        "device:filter_bandpass",
        "Band-pass filter",
        "filters",
        "FL",
        "BP",
        waves(&[-1.4, 0.0, 1.4], &[true, false, true]),
    ));
    all.push(block(
        "device:filter_bandstop",
        "Band-stop filter",
        "filters",
        "FL",
        "BS",
        waves(&[-1.4, 0.0, 1.4], &[false, true, false]),
    ));
    all.push(block(
        "device:filter_allpass",
        "All-pass filter",
        "filters",
        "FL",
        "AP",
        waves(&[-1.4, 0.0, 1.4], &[false, false, false]),
    ));

    // Protection.
    all.push(two(
        "device:surge_arrester",
        "Surge arrester",
        "protection",
        "F",
        "Arrester",
        vec![
            rect((-1.0, -2.0), (1.0, 2.0)),
            lead(-2.0, 0.6),
            polygon(&[(0.0, 0.6), (-0.5, -0.4), (0.5, -0.4)], true),
        ],
    ));
    all.push(two(
        "device:spark_gap",
        "Spark gap",
        "protection",
        "F",
        "Gap",
        vec![
            lead(-2.0, -0.4),
            lead(0.4, 2.0),
            polygon(&[(-0.6, -1.2), (0.6, -1.2), (0.0, -0.4)], true),
            polygon(&[(-0.6, 1.2), (0.6, 1.2), (0.0, 0.4)], true),
        ],
    ));
    all.push(two(
        "device:gas_discharge_tube",
        "Gas discharge tube",
        "protection",
        "F",
        "GDT",
        vec![
            circle((0.0, 0.0), 2.0, false),
            line(&[(-1.2, -0.5), (1.2, -0.5)]),
            line(&[(-1.2, 0.5), (1.2, 0.5)]),
            lead(-2.0, -0.5),
            lead(0.5, 2.0),
            circle((1.2, 1.0), 0.15, true),
        ],
    ));
    all.push(two(
        "device:circuit_breaker",
        "Circuit breaker",
        "fuses",
        "F",
        "MCB",
        vec![
            lead(-2.0, -1.0),
            lead(1.2, 2.0),
            line(&[(0.0, 1.2), (-1.2, -1.0)]),
            line(&[(-0.4, -1.4), (0.4, -0.6)]),
            line(&[(-0.4, -0.6), (0.4, -1.4)]),
        ],
    ));

    // Contacts and switches (EN 60617 07).
    all.push(two(
        "device:switch_nc",
        "Switch, normally closed",
        "switches",
        "SW",
        "NC",
        contact(false),
    ));
    let mut pushbutton_nc = contact(false);
    pushbutton_nc.push(line(&[(0.4, 0.0), (2.0, 0.0)]));
    pushbutton_nc.push(line(&[(2.0, -0.6), (2.0, 0.6)]));
    all.push(two(
        "device:pushbutton_nc",
        "Push button, normally closed",
        "switches",
        "SW",
        "Push NC",
        pushbutton_nc,
    ));
    let mut limit_no = contact(true);
    limit_no.push(polygon(&[(-0.6, 0.2), (-1.6, 0.2), (-1.1, -0.6)], false));
    all.push(two(
        "device:limit_switch_no",
        "Limit switch, normally open",
        "switches",
        "SW",
        "Limit NO",
        limit_no,
    ));
    let mut limit_nc = contact(false);
    limit_nc.push(polygon(&[(0.8, 0.4), (1.8, 0.4), (1.3, -0.4)], false));
    all.push(two(
        "device:limit_switch_nc",
        "Limit switch, normally closed",
        "switches",
        "SW",
        "Limit NC",
        limit_nc,
    ));
    let mut delayed = contact(true);
    delayed.push(arc((-1.6, -0.2), 0.6, 270, 450));
    all.push(two(
        "device:switch_delayed",
        "Make contact, delayed on operation",
        "switches",
        "K",
        "Delayed",
        delayed,
    ));
    all.push(pins(
        "device:switch_center_off",
        "Two-way switch with centre off",
        "switches",
        "SW",
        "ON-OFF-ON",
        vec![
            line(&[(0.0, 1.2), (0.0, -0.8)]),
            circle((0.0, 1.2), 0.2, true),
            line(&[(-2.0, -1.4), (-2.0, -2.0)]),
            line(&[(2.0, -1.4), (2.0, -2.0)]),
        ],
        vec![
            pin("1", "A", Passive, (-2, -4), Down, 2),
            pin("2", "COM", Passive, (0, 4), Up, 3),
            pin("3", "B", Passive, (2, -4), Down, 2),
        ],
    ));
    all.push(pins(
        "device:switch_changeover_mbb",
        "Changeover contact without interruption",
        "switches",
        "SW",
        "MBB",
        vec![
            line(&[(0.0, 1.2), (-1.6, -1.2)]),
            line(&[(0.0, 1.2), (1.6, -1.2)]),
            circle((0.0, 1.2), 0.2, true),
        ],
        vec![
            pin("1", "A", Passive, (-2, -4), Down, 2),
            pin("2", "COM", Passive, (0, 4), Up, 3),
            pin("3", "B", Passive, (2, -4), Down, 2),
        ],
    ));
    all.push(pins(
        "device:switch_rotary4",
        "Rotary switch, 4 positions",
        "switches",
        "SW",
        "4 positions",
        vec![
            circle((0.0, 1.0), 0.25, true),
            line(&[(0.0, 1.0), (-1.6, -1.2)]),
            arc((0.0, 1.0), 2.6, 225, 315),
        ],
        vec![
            pin("1", "1", Passive, (-3, -4), Down, 2),
            pin("2", "2", Passive, (-1, -4), Down, 2),
            pin("3", "3", Passive, (1, -4), Down, 2),
            pin("4", "4", Passive, (3, -4), Down, 2),
            pin("5", "COM", Passive, (0, 4), Up, 3),
        ],
    ));

    // Relay coils (EN 60617 07-15).
    let coil_box = |extra: Vec<Graphic>| {
        let mut graphics = vec![rect((-1.4, -2.0), (1.4, 2.0))];
        graphics.extend(extra);
        graphics
    };
    all.push(two_named(
        "relay:coil",
        "Relay coil",
        "relays",
        "K",
        "Coil",
        "A1",
        "A2",
        coil_box(vec![]),
    ));
    all.push(two_named(
        "relay:coil_slow_release",
        "Relay coil, slow release",
        "relays",
        "K",
        "Coil",
        "A1",
        "A2",
        coil_box(vec![
            rect((-2.6, -2.0), (-1.4, 2.0)),
            line(&[(-2.6, -2.0), (-1.4, 2.0)]),
        ]),
    ));
    all.push(two_named(
        "relay:coil_slow_operate",
        "Relay coil, slow operate",
        "relays",
        "K",
        "Coil",
        "A1",
        "A2",
        coil_box(vec![
            rect((-2.6, -2.0), (-1.4, 2.0)),
            line(&[(-2.6, -2.0), (-1.4, 2.0)]),
            line(&[(-2.6, 2.0), (-1.4, -2.0)]),
        ]),
    ));
    all.push(two_named(
        "relay:thermal",
        "Thermal relay",
        "relays",
        "F",
        "Thermal",
        "1",
        "2",
        coil_box(vec![line(&[
            (-0.8, -1.2),
            (-0.8, 0.0),
            (0.8, 0.0),
            (0.8, 1.2),
        ])]),
    ));
    all.push(two_named(
        "relay:latching",
        "Latching relay coil",
        "relays",
        "K",
        "Latching",
        "A1",
        "A2",
        coil_box(vec![
            rect((-0.8, -1.4), (0.8, 1.4)),
            polygon(&[(-0.8, -1.4), (0.8, -1.4), (0.8, 1.4)], true),
        ]),
    ));

    // Resistors (EN 60617 04-01).
    let body = || rect((-1.0, -2.0), (1.0, 2.0));
    all.push(pins(
        "device:resistor_tapped",
        "Resistor with tap",
        "resistors",
        "R",
        "10k",
        vec![body(), line(&[(1.0, 0.0), (2.0, 0.0)])],
        vec![
            pin("1", "1", Passive, (0, -4), Down, 2),
            pin("2", "T", Passive, (4, 0), Left, 2),
            pin("3", "3", Passive, (0, 4), Up, 2),
        ],
    ));
    all.push(pins(
        "device:shunt",
        "Shunt",
        "resistors",
        "R",
        "0R1",
        vec![
            body(),
            line(&[(1.0, -1.0), (2.0, -1.0)]),
            line(&[(1.0, 1.0), (2.0, 1.0)]),
        ],
        vec![
            pin("1", "I1", Passive, (0, -4), Down, 2),
            pin("2", "S1", Passive, (4, -1), Left, 2),
            pin("3", "S2", Passive, (4, 1), Left, 2),
            pin("4", "I2", Passive, (0, 4), Up, 2),
        ],
    ));
    all.push(two(
        "device:resistor_variable",
        "Variable resistor",
        "resistors",
        "R",
        "10k",
        vec![body(), adjust(), adjust_head()],
    ));
    all.push(two(
        "device:thermistor_ptc",
        "PTC thermistor",
        "resistors",
        "TH",
        "PTC",
        vec![
            body(),
            line(&[(-1.8, 1.8), (-1.0, 1.8), (1.8, -1.8)]),
            text((2.2, 1.4), "+ϑ"),
        ],
    ));
    all.push(two(
        "device:heater",
        "Heating element",
        "resistors",
        "R",
        "Heater",
        vec![
            body(),
            line(&[(-1.0, -1.0), (1.0, -1.0)]),
            line(&[(-1.0, 0.0), (1.0, 0.0)]),
            line(&[(-1.0, 1.0), (1.0, 1.0)]),
        ],
    ));
    let mut ldr = vec![body()];
    ldr.extend(light_in(-1.2, -0.6));
    all.push(two(
        "device:photoresistor",
        "Photoresistor",
        "optoelectronics",
        "R",
        "LDR",
        ldr,
    ));

    // Capacitors (EN 60617 04-02).
    let plates = || {
        vec![
            line(&[(-1.6, -0.4), (1.6, -0.4)]),
            line(&[(-1.6, 0.4), (1.6, 0.4)]),
            lead(-2.0, -0.4),
            lead(0.4, 2.0),
        ]
    };
    let mut variable = plates();
    variable.push(adjust());
    variable.push(adjust_head());
    all.push(two(
        "device:capacitor_variable",
        "Variable capacitor",
        "capacitors",
        "C",
        "VC",
        variable,
    ));
    let mut trimmer = plates();
    trimmer.push(adjust());
    trimmer.push(line(&[(1.4, -2.2), (2.2, -1.4)]));
    all.push(two(
        "device:capacitor_trimmer",
        "Trimmer capacitor",
        "capacitors",
        "C",
        "Trimmer",
        trimmer,
    ));
    all.push(pins(
        "device:capacitor_feedthrough",
        "Feed-through capacitor",
        "capacitors",
        "C",
        "1n",
        vec![
            line(&[(-4.0, 0.0), (4.0, 0.0)]),
            line(&[(-1.6, 0.8), (1.6, 0.8)]),
            lead(0.8, 2.0),
        ],
        vec![
            pin("1", "1", Passive, (-6, 0), Right, 2),
            pin("2", "2", Passive, (6, 0), Left, 2),
            pin("3", "GND", Passive, (0, 4), Up, 2),
        ],
    ));

    // Light sources.
    all.push(two(
        "device:lamp",
        "Lamp",
        "lamps",
        "L",
        "Lamp",
        vec![
            circle((0.0, 0.0), 1.6, false),
            line(&[(-1.1, -1.1), (1.1, 1.1)]),
            line(&[(-1.1, 1.1), (1.1, -1.1)]),
            lead(-2.0, -1.6),
            lead(1.6, 2.0),
        ],
    ));
    all.push(two(
        "device:glow_lamp",
        "Glow lamp",
        "lamps",
        "L",
        "Neon",
        vec![
            circle((0.0, 0.0), 1.8, false),
            line(&[(-1.0, -0.5), (1.0, -0.5)]),
            line(&[(-1.0, 0.5), (1.0, 0.5)]),
            lead(-2.0, -0.5),
            lead(0.5, 2.0),
            circle((1.0, 1.0), 0.15, true),
        ],
    ));
    all.push(two(
        "device:fluorescent_lamp",
        "Fluorescent lamp",
        "lamps",
        "L",
        "Tube",
        vec![
            rect((-0.8, -2.0), (0.8, 2.0)),
            line(&[(-0.5, -1.6), (0.5, -1.6)]),
            line(&[(-0.5, 1.6), (0.5, 1.6)]),
        ],
    ));

    // Inductors (EN 60617 04-03).
    let mut tapped = vertical_coil();
    tapped.push(line(&[(0.5, 0.0), (1.0, 0.0)]));
    all.push(pins(
        "device:inductor_tapped",
        "Inductor with tap",
        "inductors",
        "L",
        "10uH",
        tapped,
        vec![
            pin("1", "1", Passive, (0, -4), Down, 2),
            pin("2", "T", Passive, (3, 0), Left, 2),
            pin("3", "3", Passive, (0, 4), Up, 2),
        ],
    ));
    let mut core = vertical_coil();
    core.push(line(&[(-0.6, -2.0), (-0.6, 2.0)]));
    all.push(two(
        "device:inductor_core",
        "Inductor with magnetic core",
        "inductors",
        "L",
        "100uH",
        core,
    ));
    let mut gap = vertical_coil();
    gap.push(line(&[(-0.6, -2.0), (-0.6, -0.3)]));
    gap.push(line(&[(-0.6, 0.3), (-0.6, 2.0)]));
    all.push(two(
        "device:inductor_core_gap",
        "Inductor, core with air gap",
        "inductors",
        "L",
        "100uH",
        gap,
    ));
    let mut adjustable = vertical_coil();
    adjustable.push(adjust());
    adjustable.push(adjust_head());
    all.push(two(
        "device:inductor_variable",
        "Variable inductor",
        "inductors",
        "L",
        "10uH",
        adjustable,
    ));

    // Piezoelectric crystal with three electrodes, as a resonator with ground.
    all.push(pins(
        "device:crystal_3pin",
        "Crystal, three electrodes",
        "crystals",
        "Y",
        "16MHz",
        vec![
            rect((-0.8, -1.4), (0.8, 1.4)),
            line(&[(-1.6, -2.0), (1.6, -2.0)]),
            line(&[(-1.6, 2.0), (1.6, 2.0)]),
            lead(-2.4, -2.0),
            lead(2.0, 2.4),
            line(&[(0.8, 0.0), (2.0, 0.0)]),
        ],
        vec![
            pin("1", "1", Passive, (0, -4), Down, 2),
            pin("2", "GND", Passive, (4, 0), Left, 2),
            pin("3", "3", Passive, (0, 4), Up, 2),
        ],
    ));

    // Diodes (EN 60617 05-03).
    let mut tunnel = diode_body(false);
    tunnel.push(line(&[(-1.5, 1.0), (-1.5, 0.5)]));
    tunnel.push(line(&[(1.5, 1.0), (1.5, 0.5)]));
    all.push(two_named(
        "device:diode_tunnel",
        "Tunnel diode",
        "diodes",
        "D",
        "Tunnel",
        "A",
        "K",
        tunnel,
    ));
    all.push(two_named(
        "device:diode_tvs",
        "Suppressor diode, bidirectional",
        "diodes",
        "D",
        "TVS",
        "A1",
        "A2",
        vec![
            polygon(&[(-1.5, -1.6), (1.5, -1.6), (0.0, 0.0)], false),
            polygon(&[(-1.5, 1.6), (1.5, 1.6), (0.0, 0.0)], false),
            line(&[(-1.5, 0.0), (1.5, 0.0)]),
            line(&[(-1.5, 0.0), (-1.9, -0.4)]),
            line(&[(1.5, 0.0), (1.9, 0.4)]),
            lead(-2.0, -1.6),
            lead(1.6, 2.0),
        ],
    ));
    let mut varactor = diode_body(false);
    varactor.push(line(&[(-1.5, 1.5), (1.5, 1.5)]));
    all.push(two_named(
        "device:diode_varactor",
        "Varactor diode",
        "diodes",
        "D",
        "BB",
        "A",
        "K",
        varactor,
    ));
    let mut backward = diode_body(false);
    backward.push(line(&[(-1.5, 1.0), (-1.5, 1.4)]));
    backward.push(line(&[(1.5, 1.0), (1.5, 1.4)]));
    all.push(two_named(
        "device:diode_backward",
        "Backward diode",
        "diodes",
        "D",
        "Backward",
        "A",
        "K",
        backward,
    ));
    let mut temperature = diode_body(false);
    temperature.push(text((2.2, 0.0), "ϑ"));
    all.push(two_named(
        "device:diode_temperature",
        "Temperature-sensing diode",
        "diodes",
        "D",
        "Temp",
        "A",
        "K",
        temperature,
    ));
    let mut shockley = diode_body(false);
    shockley.push(line(&[(1.5, 1.0), (1.5, 0.0)]));
    all.push(two_named(
        "device:diode_shockley",
        "Shockley diode",
        "thyristors",
        "D",
        "4-layer",
        "A",
        "K",
        shockley,
    ));

    // Thyristors (EN 60617 05-04).
    let mut ngate = diode_body(false);
    ngate.push(line(&[(1.0, -0.6), (2.0, -2.0)]));
    all.push(pins(
        "device:thyristor_ngate",
        "Thyristor, anode gate",
        "thyristors",
        "Q",
        "SCR",
        ngate,
        vec![
            pin("1", "K", Passive, (0, 4), Up, 2),
            pin("2", "A", Passive, (0, -4), Down, 2),
            pin("3", "G", Input, (4, -2), Left, 2),
        ],
    ));
    let mut gto = diode_body(false);
    gto.push(line(&[(1.0, 0.6), (2.0, 2.0)]));
    gto.push(line(&[(1.2, 1.6), (1.8, 1.0)]));
    all.push(pins(
        "device:thyristor_gto",
        "Gate turn-off thyristor (GTO)",
        "thyristors",
        "Q",
        "GTO",
        gto,
        vec![
            pin("1", "K", Passive, (0, 4), Up, 2),
            pin("2", "A", Passive, (0, -4), Down, 2),
            pin("3", "G", Input, (4, 2), Left, 2),
        ],
    ));
    let mut tetrode = diode_body(false);
    tetrode.push(line(&[(1.0, 0.6), (2.0, 2.0)]));
    tetrode.push(line(&[(1.0, -0.6), (2.0, -2.0)]));
    all.push(pins(
        "device:thyristor_tetrode",
        "Thyristor tetrode",
        "thyristors",
        "Q",
        "SCS",
        tetrode,
        vec![
            pin("1", "K", Passive, (0, 4), Up, 2),
            pin("2", "A", Passive, (0, -4), Down, 2),
            pin("3", "GK", Input, (4, 2), Left, 2),
            pin("4", "GA", Input, (4, -2), Left, 2),
        ],
    ));

    // Optoelectronics (EN 60617 05-06).
    let mut phototransistor = vec![
        line(&[(-0.6, -1.6), (-0.6, 1.6)]),
        line(&[(-0.6, -0.6), (2.0, -2.0)]),
        line(&[(-0.6, 0.6), (2.0, 2.0)]),
        polygon(&[(2.0, 2.0), (1.0, 1.9), (1.6, 1.2)], true),
        circle((0.4, 0.0), 2.4, false),
    ];
    phototransistor.extend(light_in(-1.4, -1.0));
    all.push(pins(
        "device:phototransistor",
        "Phototransistor",
        "optoelectronics",
        "Q",
        "Photo NPN",
        phototransistor,
        vec![
            pin("1", "C", Passive, (2, -4), Down, 2),
            pin("2", "E", Passive, (2, 4), Up, 2),
        ],
    ));
    let mut opto = vec![rect((-5.0, -3.0), (5.0, 3.0))];
    opto.extend([
        polygon(&[(-4.0, -1.0), (-2.0, -1.0), (-3.0, 0.6)], false),
        line(&[(-4.0, 0.6), (-2.0, 0.6)]),
        line(&[(-3.0, -2.0), (-3.0, -1.0)]),
        line(&[(-3.0, 0.6), (-3.0, 2.0)]),
        line(&[(1.6, -1.4), (1.6, 1.4)]),
        line(&[(1.6, -0.6), (3.0, -2.0)]),
        line(&[(1.6, 0.6), (3.0, 2.0)]),
        polygon(&[(3.0, 2.0), (2.2, 1.9), (2.6, 1.3)], true),
        line(&[(-1.4, -0.4), (0.6, -0.4)]),
        polygon(&[(0.6, -0.4), (0.0, -0.8), (0.0, 0.0)], true),
        line(&[(-1.4, 0.6), (0.6, 0.6)]),
        polygon(&[(0.6, 0.6), (0.0, 0.2), (0.0, 1.0)], true),
    ]);
    all.push(pins(
        "device:optocoupler",
        "Optocoupler",
        "optoelectronics",
        "U",
        "PC817",
        opto,
        vec![
            pin("1", "A", Passive, (-3, -5), Down, 2),
            pin("2", "K", Passive, (-3, 5), Up, 2),
            pin("3", "E", Passive, (3, 5), Up, 2),
            pin("4", "C", Passive, (3, -5), Down, 2),
        ],
    ));

    // Transistors (EN 60617 05-05).
    let mut darlington = transistor_frame();
    darlington.extend([
        line(&[(-0.6, -0.6), (2.0, -2.0)]),
        line(&[(-0.6, 0.6), (0.6, 1.2)]),
        line(&[(0.6, 0.4), (0.6, 2.0)]),
        line(&[(0.6, 1.4), (2.0, 2.0)]),
        polygon(&[(2.0, 2.0), (1.2, 2.0), (1.6, 1.4)], true),
    ]);
    all.push(pins(
        "device:npn_darlington",
        "NPN Darlington transistor",
        "transistors",
        "Q",
        "Darlington",
        darlington,
        bjt_pins(),
    ));
    all.push(pins(
        "device:ujt_n",
        "Unijunction transistor",
        "transistors",
        "Q",
        "UJT",
        vec![
            line(&[(0.0, -2.0), (0.0, 2.0)]),
            line(&[(-3.0, 1.0), (0.0, 0.4)]),
            polygon(&[(0.0, 0.4), (-0.8, 0.5), (-0.6, 1.0)], true),
            line(&[(0.0, -1.4), (2.0, -1.4), (2.0, -2.0)]),
            line(&[(0.0, 1.4), (2.0, 1.4), (2.0, 2.0)]),
        ],
        vec![
            pin("1", "E", Input, (-4, 1), Right, 1),
            pin("2", "B2", Passive, (2, -4), Down, 2),
            pin("3", "B1", Passive, (2, 4), Up, 2),
        ],
    ));
    let jfet = |n_channel: bool| {
        let arrow = if n_channel {
            polygon(&[(-0.6, 0.0), (-1.4, -0.4), (-1.4, 0.4)], true)
        } else {
            polygon(&[(-1.6, 0.0), (-0.8, -0.4), (-0.8, 0.4)], true)
        };
        vec![
            line(&[(-3.0, 0.0), (-0.6, 0.0)]),
            line(&[(-0.6, -1.6), (-0.6, 1.6)]),
            line(&[(-0.6, -1.2), (2.0, -1.2), (2.0, -2.0)]),
            line(&[(-0.6, 1.2), (2.0, 1.2), (2.0, 2.0)]),
            arrow,
        ]
    };
    all.push(pins(
        "device:jfet_n",
        "N-channel JFET",
        "transistors",
        "Q",
        "JFET N",
        jfet(true),
        fet_pins(),
    ));
    all.push(pins(
        "device:jfet_p",
        "P-channel JFET",
        "transistors",
        "Q",
        "JFET P",
        jfet(false),
        fet_pins(),
    ));
    let depletion = |n_channel: bool| {
        let arrow = if n_channel {
            polygon(&[(0.0, 0.0), (0.8, -0.4), (0.8, 0.4)], true)
        } else {
            polygon(&[(0.8, 0.0), (0.0, -0.4), (0.0, 0.4)], true)
        };
        vec![
            line(&[(-3.0, 0.0), (-1.2, 0.0)]),
            line(&[(-1.2, -1.6), (-1.2, 1.6)]),
            line(&[(-0.6, -1.8), (-0.6, 1.8)]),
            line(&[(-0.6, -1.2), (2.0, -1.2), (2.0, -2.0)]),
            line(&[(-0.6, 1.2), (2.0, 1.2), (2.0, 2.0)]),
            line(&[(-0.6, 0.0), (2.0, 0.0), (2.0, 1.2)]),
            arrow,
        ]
    };
    all.push(pins(
        "device:nmos_depletion",
        "N-channel MOSFET, depletion",
        "mosfets",
        "Q",
        "NMOS-D",
        depletion(true),
        fet_pins(),
    ));
    all.push(pins(
        "device:pmos_depletion",
        "P-channel MOSFET, depletion",
        "mosfets",
        "Q",
        "PMOS-D",
        depletion(false),
        fet_pins(),
    ));
    all.push(pins(
        "device:igbt_n",
        "IGBT, N-channel",
        "transistors",
        "Q",
        "IGBT",
        vec![
            line(&[(-3.0, 0.0), (-1.2, 0.0)]),
            line(&[(-1.2, -1.6), (-1.2, 1.6)]),
            line(&[(-0.6, -1.8), (-0.6, 1.8)]),
            line(&[(-0.6, -1.0), (2.0, -2.0)]),
            line(&[(-0.6, 1.0), (2.0, 2.0)]),
            polygon(&[(2.0, 2.0), (1.2, 2.0), (1.6, 1.4)], true),
        ],
        vec![
            pin("1", "G", Input, (-4, 0), Right, 1),
            pin("2", "C", Passive, (2, -4), Down, 2),
            pin("3", "E", Passive, (2, 4), Up, 2),
        ],
    ));

    // Logic elements (EN 60617 12): further gates and inputs.
    all.push(gate("logic:xnor2", "XNOR 2", "=", true, 2, Input));
    all.push(gate("logic:buffer", "Buffer", "1", false, 1, Input));
    all.push(gate(
        "logic:schmitt_inverter",
        "Schmitt trigger inverter",
        "⎍",
        true,
        1,
        Input,
    ));
    all.push(gate("logic:and3", "AND 3", "&", false, 3, Input));
    all.push(gate("logic:nand3", "NAND 3", "&", true, 3, Input));
    all.push(gate("logic:or3", "OR 3", "≥1", false, 3, Input));

    // Flip-flops and counters (EN 60617 12-42 ff.).
    all.push(sequential(
        "logic:monoflop",
        "Monostable",
        "1⎍",
        &["TR", "R"],
        &["Q", "/Q"],
    ));
    all.push(sequential(
        "logic:astable",
        "Astable multivibrator",
        "G",
        &["EN"],
        &["Q", "/Q"],
    ));
    all.push(sequential(
        "logic:rs_flipflop",
        "RS flip-flop",
        "RS",
        &["S", "R"],
        &["Q", "/Q"],
    ));
    all.push(sequential(
        "logic:d_flipflop",
        "D flip-flop",
        "D",
        &["D", "C", "S", "R"],
        &["Q", "/Q"],
    ));
    all.push(sequential(
        "logic:jk_flipflop",
        "JK flip-flop",
        "JK",
        &["J", "C", "K", "R"],
        &["Q", "/Q"],
    ));
    all.push(sequential(
        "logic:counter4",
        "Binary counter, 4 bits",
        "CTR4",
        &["C", "R", "EN"],
        &["Q0", "Q1", "Q2", "Q3"],
    ));
    all.push(sequential(
        "logic:shift_register4",
        "Shift register, 4 bits",
        "SRG4",
        &["D", "C", "R"],
        &["Q0", "Q1", "Q2", "Q3"],
    ));

    // Amplifiers (EN 60617 13).
    all.push(pins(
        "analog:opamp_din",
        "Op-amp, DIN symbol",
        "opamps",
        "U",
        "OpAmp",
        vec![
            rect((-3.0, -3.0), (3.0, 3.0)),
            text((0.6, -2.0), "▷ ∞"),
            text((-2.2, -1.0), "−"),
            text((-2.2, 1.2), "+"),
        ],
        vec![
            pin("1", "OUT", Output, (5, 0), Left, 2),
            pin("2", "IN-", Input, (-5, -1), Right, 2),
            pin("3", "IN+", Input, (-5, 1), Right, 2),
            pin("4", "V-", PowerIn, (0, 5), Up, 2),
            pin("8", "V+", PowerIn, (0, -5), Down, 2),
        ],
    ));
    all.push(block(
        "analog:amplifier",
        "Amplifier",
        "opamps",
        "U",
        "Amp",
        vec![polygon(&[(-4.0, -3.0), (4.0, 0.0), (-4.0, 3.0)], false)],
    ));
    all.push(pins(
        "analog:ota",
        "Transconductance amplifier",
        "opamps",
        "U",
        "OTA",
        vec![
            polygon(&[(-4.0, -4.0), (4.0, 0.0), (-4.0, 4.0)], false),
            text((-3.0, -1.5), "+"),
            text((-3.0, 2.5), "−"),
            circle((4.6, 0.0), 0.6, false),
        ],
        vec![
            pin("1", "OUT", Output, (7, 0), Left, 2),
            pin("2", "IN-", Input, (-6, 2), Right, 2),
            pin("3", "IN+", Input, (-6, -2), Right, 2),
            pin("4", "IABC", Input, (0, 5), Up, 3),
            pin("5", "V+", PowerIn, (0, -5), Down, 3),
        ],
    ));

    // Sound (EN 60617 09-09).
    all.push(two_named(
        "device:microphone",
        "Microphone",
        "acoustics",
        "MK",
        "Mic",
        "+",
        "-",
        vec![
            circle((0.0, 0.0), 1.6, false),
            line(&[(-1.6, -1.6), (-1.6, 1.6)]),
            lead(-2.0, -1.6),
            lead(1.6, 2.0),
        ],
    ));
    all.push(two_named(
        "device:microphone_electret",
        "Electret microphone",
        "acoustics",
        "MK",
        "Electret",
        "+",
        "-",
        vec![
            circle((0.0, 0.0), 1.6, false),
            line(&[(-1.6, -1.6), (-1.6, 1.6)]),
            line(&[(-0.6, -0.6), (0.6, -0.6)]),
            line(&[(-0.6, 0.6), (0.6, 0.6)]),
            lead(-2.0, -1.6),
            lead(1.6, 2.0),
        ],
    ));
    all.push(two_named(
        "device:headphone",
        "Headphone",
        "acoustics",
        "LS",
        "Headphone",
        "1",
        "2",
        vec![
            arc((0.0, 0.6), 1.6, 180, 360),
            rect((-2.0, 0.4), (-1.2, 1.6)),
            rect((1.2, 0.4), (2.0, 1.6)),
            line(&[(0.0, -2.0), (0.0, -1.0)]),
            line(&[(0.0, 2.0), (0.0, 1.6)]),
        ],
    ));

    // Antennas (IEC 60417-5039).
    all.push(pins(
        "device:antenna",
        "Antenna",
        "antennas",
        "AE",
        "Antenna",
        vec![
            lead(-2.0, 2.0),
            line(&[(-1.6, -2.0), (0.0, 0.0), (1.6, -2.0)]),
            line(&[(-1.6, -2.0), (1.6, -2.0)]),
        ],
        vec![pin("1", "A", Passive, (0, 4), Up, 2)],
    ));
    all.push(pins(
        "device:antenna_dipole",
        "Dipole antenna",
        "antennas",
        "AE",
        "Dipole",
        vec![
            line(&[(-3.0, -2.0), (-1.0, -2.0), (-1.0, 2.0)]),
            line(&[(3.0, -2.0), (1.0, -2.0), (1.0, 2.0)]),
        ],
        vec![
            pin("1", "1", Passive, (-1, 4), Up, 2),
            pin("2", "2", Passive, (1, 4), Up, 2),
        ],
    ));

    all
}
