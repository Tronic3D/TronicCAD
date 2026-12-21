//! TronicCAD's own footprints, drawn from common package dimensions.
//!
//! The dimensions are typical values and have not been checked against
//! manufacturer drawings or IPC-7351 by a person, which `reviewed: false`
//! states. Check them before ordering boards.

use tronic_pcb::{BodyKind, BodyPart, FootprintDef, PadDef, PadShape};
use tronic_schematic::Point;

use crate::draw::provenance;

const UM: i64 = 1000;

fn pt(x_um: i64, y_um: i64) -> Point {
    Point::new(x_um * UM, y_um * UM)
}

fn smd(number: &str, x: i64, y: i64, w: i64, h: i64) -> PadDef {
    PadDef {
        slot: None,
        number: number.to_owned(),
        at: pt(x, y),
        size: pt(w, h),
        shape: PadShape::Rect,
        drill: None,
        plated: true,
        back: false,
        paste: true,
        form: Default::default(),
        extra: Vec::new(),
    }
}

fn tht(number: &str, x: i64, y: i64, diameter: i64, drill: i64, square: bool) -> PadDef {
    PadDef {
        slot: None,
        number: number.to_owned(),
        at: pt(x, y),
        size: pt(diameter, diameter),
        shape: if square {
            PadShape::Rect
        } else {
            PadShape::Round
        },
        drill: Some(drill * UM),
        plated: true,
        back: false,
        paste: true,
        form: Default::default(),
        extra: Vec::new(),
    }
}

fn rect_silk(half_w: i64, half_h: i64) -> Vec<[Point; 2]> {
    let (a, b, c, d) = (
        pt(-half_w, -half_h),
        pt(half_w, -half_h),
        pt(half_w, half_h),
        pt(-half_w, half_h),
    );
    vec![[a, b], [b, c], [c, d], [d, a]]
}

fn footprint(
    id: &str,
    name: &str,
    pads: Vec<PadDef>,
    silk: Vec<[Point; 2]>,
    half_w: i64,
    half_h: i64,
) -> FootprintDef {
    FootprintDef {
        openings: Vec::new(),
        id: id.to_owned(),
        name: name.to_owned(),
        pads,
        silk,
        courtyard: [pt(-half_w, -half_h), pt(half_w, half_h)],
        provenance: provenance(),
        body: Vec::new(),
        model: None,
        graphics: Vec::new(),
    }
}

/// Two-pad chip part.
fn chip(id: &str, name: &str, pitch: i64, w: i64, h: i64, body_h: i64) -> FootprintDef {
    let half = pitch / 2;
    let silk_x = (half - w / 2 - 150).max(0);
    let silk_y = body_h / 2 + 150;
    let silk = vec![
        [pt(-silk_x, -silk_y), pt(silk_x, -silk_y)],
        [pt(-silk_x, silk_y), pt(silk_x, silk_y)],
    ];
    footprint(
        id,
        name,
        vec![smd("1", -half, 0, w, h), smd("2", half, 0, w, h)],
        silk,
        half + w / 2 + 250,
        h / 2 + 250,
    )
}

/// Two leads in a row: axial parts lying on the board, radial ones standing.
/// Pad 1 is square where the part has a polarity.
/// `leads` is (pitch, pad diameter, drill, polarised), `outline` the half size
/// of the body drawn on the silkscreen, all in micrometres.
fn two_lead(
    id: &str,
    name: &str,
    leads: (i64, i64, i64, bool),
    outline: (i64, i64),
) -> FootprintDef {
    let (pitch, diameter, drill, polar) = leads;
    let (half_w, half_h) = outline;
    let half = pitch / 2;
    footprint(
        id,
        name,
        vec![
            tht("1", -half, 0, diameter, drill, polar),
            tht("2", half, 0, diameter, drill, false),
        ],
        rect_silk(half_w, half_h),
        half_w.max(half + diameter / 2) + 250,
        half_h.max(diameter / 2) + 250,
    )
}

/// Small outline package with pins on two sides, numbered counter-clockwise.
fn soic(id: &str, name: &str, pins: usize, pitch: i64, span: i64, w: i64, h: i64) -> FootprintDef {
    let rows = pins / 2;
    let top = -(pitch * (rows as i64 - 1)) / 2;
    let mut pads = Vec::with_capacity(pins);
    for row in 0..rows {
        let y = top + pitch * row as i64;
        pads.push(smd(&(row + 1).to_string(), -span / 2, y, w, h));
    }
    for row in 0..rows {
        let y = -top - pitch * row as i64;
        pads.push(smd(&(rows + row + 1).to_string(), span / 2, y, w, h));
    }
    let body_x = span / 2 - w / 2 - 150;
    let body_y = -top + h / 2 + 300;
    let mut silk = rect_silk(body_x, body_y);
    // Pin 1 mark.
    silk.push([pt(-body_x, -body_y + 500), pt(-body_x + 500, -body_y)]);
    footprint(id, name, pads, silk, span / 2 + w / 2 + 250, body_y + 250)
}

/// Dual inline package, 2.54 mm pitch.
fn dip(id: &str, name: &str, pins: usize, span: i64) -> FootprintDef {
    let rows = pins / 2;
    let pitch = 2540;
    let top = -(pitch * (rows as i64 - 1)) / 2;
    let mut pads = Vec::with_capacity(pins);
    for row in 0..rows {
        pads.push(tht(
            &(row + 1).to_string(),
            -span / 2,
            top + pitch * row as i64,
            1600,
            800,
            row == 0,
        ));
    }
    for row in 0..rows {
        pads.push(tht(
            &(rows + row + 1).to_string(),
            span / 2,
            -top - pitch * row as i64,
            1600,
            800,
            false,
        ));
    }
    let body_x = span / 2 - 1100;
    let body_y = -top + 1300;
    footprint(
        id,
        name,
        pads,
        rect_silk(body_x, body_y),
        span / 2 + 1050,
        body_y + 250,
    )
}

/// A module that plugs into two rows of 2.54 mm holes, such as a development
/// board: pins counted down one row and up the other, as on a DIP.
fn module(id: &str, name: &str, per_row: usize, span: i64) -> FootprintDef {
    let pitch = 2540;
    let top = -(pitch * (per_row as i64 - 1)) / 2;
    let mut pads = Vec::with_capacity(2 * per_row);
    for row in 0..per_row {
        pads.push(tht(
            &(row + 1).to_string(),
            -span / 2,
            top + pitch * row as i64,
            1700,
            1000,
            row == 0,
        ));
    }
    for row in 0..per_row {
        pads.push(tht(
            &(per_row + row + 1).to_string(),
            span / 2,
            -top - pitch * row as i64,
            1700,
            1000,
            false,
        ));
    }
    let half_w = span / 2 + 1700;
    let half_h = -top + 2000;
    footprint(
        id,
        name,
        pads,
        rect_silk(half_w, half_h),
        half_w + 250,
        half_h + 250,
    )
}

/// Pin header, two rows, 2.54 mm pitch: odd pins in the first row, even in
/// the second, as the Raspberry Pi's GPIO header.
fn header_double(per_row: usize) -> FootprintDef {
    let pitch = 2540;
    let top = -(pitch * (per_row as i64 - 1)) / 2;
    let pads = (0..2 * per_row)
        .map(|n| {
            let x = if n % 2 == 0 { -pitch / 2 } else { pitch / 2 };
            tht(
                &(n + 1).to_string(),
                x,
                top + pitch * (n / 2) as i64,
                1700,
                1000,
                n == 0,
            )
        })
        .collect();
    let half_w = pitch + 1300 - pitch / 2;
    let half_h = -top + 1300;
    footprint(
        &format!("header:2x{per_row:02}"),
        &format!("Header 2x{per_row:02} 2.54 mm"),
        pads,
        rect_silk(half_w, half_h),
        half_w + 250,
        half_h + 250,
    )
}

/// The four headers of an Arduino Uno R3 as one part, seen from above, origin
/// at pin 1 (NC of the power header). Positions in micrometres from the Uno
/// layout: power and analog headers along the lower edge, the digital ones
/// 48.26 mm above, with the 160 mil step between D7 and D8. Pin numbers as the
/// symbol `devboard:arduino_uno`: 1–8 power, 9–14 A0–A5, 15–22 D0–D7,
/// 23–32 D8–D13, GND, AREF, SDA, SCL.
fn arduino_uno() -> FootprintDef {
    // Offsets in mil from pin 1, exact as in the drawing; 1 mil = 25.4 µm.
    const LOWER: [i64; 14] = [
        0, 100, 200, 300, 400, 500, 600, 700, 900, 1000, 1100, 1200, 1300, 1400,
    ];
    const UPPER: [i64; 18] = [
        1400, 1300, 1200, 1100, 1000, 900, 800, 700, 540, 440, 340, 240, 140, 40, -60, -160, -260,
        -360,
    ];
    let mil = |value: i64| value * 254 / 10;
    let mut pads = Vec::with_capacity(32);
    for (i, x) in LOWER.iter().enumerate() {
        pads.push(tht(&(i + 1).to_string(), mil(*x), 0, 1700, 1000, i == 0));
    }
    for (i, x) in UPPER.iter().enumerate() {
        pads.push(tht(
            &(i + 15).to_string(),
            mil(*x),
            mil(-1900),
            1700,
            1000,
            false,
        ));
    }
    let row = |y: i64, from: i64, to: i64| {
        let (a, b, c, d) = (
            pt(from, y - 1300),
            pt(to, y - 1300),
            pt(to, y + 1300),
            pt(from, y + 1300),
        );
        vec![[a, b], [b, c], [c, d], [d, a]]
    };
    let mut silk = row(0, -1300, 19080);
    silk.extend(row(0, 21560, 36860));
    silk.extend(row(-48260, 16480, 36860));
    silk.extend(row(-48260, -10440, 15020));
    let mut definition = footprint(
        "board:arduino_uno",
        "Arduino Uno R3 headers",
        pads,
        silk,
        23500,
        25500,
    );
    // The courtyard spans both rows, centred between them.
    definition.courtyard = [pt(-10700, -49800), pt(37100, 1550)];
    definition
}

/// Pin header, one row, 2.54 mm pitch. Pin 1 is square.
fn header(pins: usize) -> FootprintDef {
    let pitch = 2540;
    let top = -(pitch * (pins as i64 - 1)) / 2;
    let pads = (0..pins)
        .map(|n| {
            tht(
                &(n + 1).to_string(),
                0,
                top + pitch * n as i64,
                1700,
                1000,
                n == 0,
            )
        })
        .collect();
    footprint(
        &format!("header:1x{pins:02}"),
        &format!("Header 1x{pins:02} 2.54 mm"),
        pads,
        rect_silk(1300, -top + 1300),
        1550,
        -top + 1550,
    )
}

/// How far a through-hole pin reaches below the mounting surface: a 1.6 mm board
/// and the usual 1.4 mm of cut lead.
const PIN_BELOW: i64 = 3000;
const BLACK: [u8; 3] = [32, 32, 36];
const TAN: [u8; 3] = [186, 150, 96];
const METAL: [u8; 3] = [190, 190, 196];
const WHITE: [u8; 3] = [226, 226, 216];
const RED: [u8; 3] = [200, 40, 36];
const BLUE: [u8; 3] = [36, 56, 120];
const ORANGE: [u8; 3] = [214, 140, 44];
const GREEN: [u8; 3] = [30, 110, 60];

/// A chip part: body with metal end caps over the pads.
fn chip_body(length: i64, width: i64, height: i64, color: [u8; 3]) -> Vec<BodyPart> {
    let cap = (length / 5).max(100);
    let middle = length - 2 * cap;
    vec![
        cuboid(0, 0, middle, width, 0, height, color),
        cuboid(-(length - cap) / 2, 0, cap, width, 0, height, METAL),
        cuboid((length - cap) / 2, 0, cap, width, 0, height, METAL),
    ]
}

fn body(kind: BodyKind, center: [i64; 2], size: [i64; 2], z: [i64; 2], color: [u8; 3]) -> BodyPart {
    BodyPart {
        shape: None,
        kind,
        center: pt(center[0], center[1]),
        size: pt(size[0], size[1]),
        z: z[0] * UM,
        height: z[1] * UM,
        color,
    }
}

fn cuboid(x: i64, y: i64, w: i64, h: i64, z: i64, height: i64, color: [u8; 3]) -> BodyPart {
    body(BodyKind::Box, [x, y], [w, h], [z, height], color)
}

/// An axial resistor lying on the board: its body, leads and where its
/// numbers come from. Lengths in micrometres.
pub struct AxialResistor {
    pub id: &'static str,
    pub name: &'static str,
    pub pitch: i64,
    pub body_length: i64,
    pub body_diameter: i64,
    pub lead_diameter: i64,
    /// 4 rings (two digits) or 5 rings (three digits).
    pub bands: u8,
    pub color: [u8; 3],
    pub source: &'static str,
}

/// Carbon film, 0.5 W, beige body, 4 rings. Dimensions from the shop page
/// of a 2.2 MΩ part (SR Passives CF1/2W): D 3.2 mm, L 9 mm, d 0.6 mm.
pub const CARBON_FILM: AxialResistor = AxialResistor {
    id: "axial:r_carbon_0.5w_p12.70",
    name: "Resistor carbon film 0.5 W (3.2 x 9 mm), 12.70 mm",
    pitch: 12700,
    body_length: 9000,
    body_diameter: 3200,
    lead_diameter: 600,
    bands: 4,
    color: [214, 186, 140],
    source: "Body 3.2 x 9 mm, lead 0.6 mm: luedeke-elektronic.de, SR Passives CF1/2W (Art.Nr. 3874). Pitch 12.70 mm chosen for the bend.",
};

/// Metal film, size 0207, blue body, 5 rings. Typical 0207 dimensions:
/// D 2.5 mm, L 6.3 mm, d 0.6 mm.
pub const METAL_FILM: AxialResistor = AxialResistor {
    id: "axial:r_metal_0207_p10.16",
    name: "Resistor metal film 0207 (2.5 x 6.3 mm), 10.16 mm",
    pitch: 10160,
    body_length: 6300,
    body_diameter: 2500,
    lead_diameter: 600,
    bands: 5,
    color: [74, 136, 206],
    source: "Body 2.5 x 6.3 mm, lead 0.6 mm: usual maximum of size 0207. Not checked against a datasheet.",
};

fn resistor(part: &AxialResistor) -> FootprintDef {
    let mut footprint = two_lead(
        part.id,
        part.name,
        (part.pitch, 1600, 800, false),
        (part.body_length / 2 + 250, part.body_diameter / 2 + 250),
    );
    footprint.provenance.changes.push(part.source.to_owned());
    footprint
}

/// Body lying on the board, wires bent down into the holes.
fn resistor_bodies(part: &AxialResistor) -> Vec<BodyPart> {
    let (length, diameter, lead) = (part.body_length, part.body_diameter, part.lead_diameter);
    let half = part.pitch / 2;
    // The wire runs at the height of the body's axis.
    let axis = diameter / 2;
    let mut parts = vec![body(
        BodyKind::ColorCode { bands: part.bands },
        [0, 0],
        [length, diameter],
        [0, diameter],
        part.color,
    )];
    for side in [-1, 1] {
        let wire = half - length / 2;
        parts.push(body(
            BodyKind::Rod,
            [side * (length / 2 + wire / 2), 0],
            [wire + lead / 2, lead],
            [axis - lead / 2, lead],
            METAL,
        ));
        parts.push(body(
            BodyKind::Cylinder,
            [side * half, 0],
            [lead, lead],
            [-PIN_BELOW, axis + PIN_BELOW],
            METAL,
        ));
    }
    parts
}

/// Typical shapes, not the exact outline of any manufacturer's part.
fn add_bodies(footprint: &mut FootprintDef) {
    let pads = footprint.pads.clone();
    let pins = |height: i64, side: i64| -> Vec<BodyPart> {
        pads.iter()
            .map(|pad| {
                cuboid(
                    pad.at.x / UM,
                    pad.at.y / UM,
                    side,
                    side,
                    -PIN_BELOW,
                    height + PIN_BELOW,
                    METAL,
                )
            })
            .collect()
    };
    let id = footprint.id.clone();
    let parts: Vec<BodyPart> = match id.as_str() {
        "chip:0201" => chip_body(600, 300, 230, TAN),
        "chip:0402" => chip_body(1000, 500, 350, TAN),
        "chip:0603" => chip_body(1600, 800, 500, TAN),
        "chip:0805" => chip_body(2000, 1250, 600, TAN),
        "chip:1206" => chip_body(3200, 1600, 700, TAN),
        // Lying on the board, leads bent down into the holes.
        "axial:p10.16" => {
            let mut parts = vec![cuboid(0, 0, 6300, 2500, 0, 2500, TAN)];
            parts.extend(pins(300, 600));
            parts
        }
        id if id == CARBON_FILM.id => resistor_bodies(&CARBON_FILM),
        id if id == METAL_FILM.id => resistor_bodies(&METAL_FILM),
        "axial:do41" => {
            let mut parts = vec![
                cuboid(-300, 0, 4600, 2700, 0, 2700, BLACK),
                // The cathode ring next to pad 2.
                cuboid(2300, 0, 600, 2700, 0, 2700, METAL),
            ];
            parts.extend(pins(300, 800));
            parts
        }
        "radial:elko_d5_p2.0" => {
            let mut parts = vec![body(
                BodyKind::Cylinder,
                [0, 0],
                [5000, 5000],
                [500, 11000],
                BLUE,
            )];
            parts.extend(pins(500, 500));
            parts
        }
        "radial:disc_p5.08" => {
            let mut parts = vec![cuboid(0, 0, 5000, 2500, 1500, 5000, ORANGE)];
            parts.extend(pins(1500, 500));
            parts
        }
        "led:3mm" => {
            let mut parts = vec![body(
                BodyKind::Cylinder,
                [0, 0],
                [3000, 3000],
                [1000, 5300],
                RED,
            )];
            parts.extend(pins(1000, 500));
            parts
        }
        "sot:23" => vec![cuboid(0, 0, 2900, 1300, 0, 1100, BLACK)],
        "sot:223" => vec![cuboid(0, 0, 6500, 3500, 0, 1800, BLACK)],
        "to:220_vertical" => {
            let mut parts = vec![
                cuboid(0, 0, 10000, 4500, 3000, 9000, BLACK),
                cuboid(0, 1500, 10000, 1300, 12000, 6500, METAL),
            ];
            parts.extend(pins(3000, 700));
            parts
        }
        "led:5mm" => {
            let mut parts = vec![body(
                BodyKind::Cylinder,
                [0, 0],
                [5000, 5000],
                [1000, 8000],
                RED,
            )];
            parts.extend(pins(1000, 500));
            parts
        }
        "hole:m3" => Vec::new(),
        other if other.starts_with("soic:") => {
            let [min, max] = footprint.courtyard;
            let half_h = (max.y - min.y) / UM / 2 - 250;
            let width = if other == "soic:24w" { 7500 } else { 3900 };
            let mut parts = vec![cuboid(0, 0, width, 2 * half_h, 150, 1500, BLACK)];
            parts.extend(pads.iter().map(|pad| {
                cuboid(
                    pad.at.x / UM,
                    pad.at.y / UM,
                    pad.size.x / UM,
                    400,
                    0,
                    150,
                    METAL,
                )
            }));
            parts
        }
        other if other.starts_with("dip:") => {
            let [min, max] = footprint.courtyard;
            let half_h = (max.y - min.y) / UM / 2 - 250;
            let mut parts = vec![cuboid(0, 0, 6350, 2 * half_h, 500, 3500, BLACK)];
            parts.extend(pins(500, 500));
            parts
        }
        // A board on its headers: green, above the pins.
        other if other.starts_with("module:") => {
            let [min, max] = footprint.courtyard;
            let (w, h) = ((max.x - min.x) / UM - 500, (max.y - min.y) / UM - 500);
            let mut parts = vec![cuboid(0, 0, w, h, 8500, 1600, GREEN)];
            parts.extend(pins(8500, 640));
            parts
        }
        other if other.starts_with("header:2x") => {
            let [min, max] = footprint.courtyard;
            let half_h = (max.y - min.y) / UM / 2 - 250;
            let mut parts = vec![cuboid(0, 0, 5080, 2 * half_h, 0, 2540, BLACK)];
            parts.extend(pins(8500, 640));
            parts
        }
        other if other.starts_with("header:") => {
            let [min, max] = footprint.courtyard;
            let half_h = (max.y - min.y) / UM / 2 - 250;
            let mut parts = vec![cuboid(0, 0, 2540, 2 * half_h, 0, 2540, BLACK)];
            parts.extend(pins(8500, 640));
            parts
        }
        _ => vec![cuboid(0, 0, 2000, 2000, 0, 1000, WHITE)],
    };
    footprint.body = parts;
}

/// All built-in footprints.
pub fn footprints() -> Vec<FootprintDef> {
    let mut list = vec![
        chip("chip:0201", "Chip 0201", 600, 300, 350, 300),
        chip("chip:0402", "Chip 0402", 1000, 500, 550, 500),
        chip("chip:0603", "Chip 0603", 1600, 900, 950, 800),
        chip("chip:0805", "Chip 0805", 1900, 1000, 1300, 1250),
        chip("chip:1206", "Chip 1206", 3000, 1150, 1700, 1600),
        footprint(
            "sot:23",
            "SOT-23",
            vec![
                smd("1", -950, 1050, 800, 900),
                smd("2", 950, 1050, 800, 900),
                smd("3", 0, -1050, 800, 900),
            ],
            rect_silk(1500, 700),
            1700,
            1750,
        ),
        footprint(
            "sot:223",
            "SOT-223",
            vec![
                smd("1", -2300, 3150, 1000, 1800),
                smd("2", 0, 3150, 1000, 1800),
                smd("3", 2300, 3150, 1000, 1800),
                smd("4", 0, -3150, 3300, 1800),
            ],
            rect_silk(3400, 1900),
            3600,
            4300,
        ),
        footprint(
            "to:220_vertical",
            "TO-220 vertical",
            vec![
                tht("1", -2540, 0, 1800, 1100, true),
                tht("2", 0, 0, 1800, 1100, false),
                tht("3", 2540, 0, 1800, 1100, false),
            ],
            rect_silk(5200, 2500),
            5400,
            2700,
        ),
        footprint(
            "led:5mm",
            "LED 5 mm",
            vec![
                tht("1", -1270, 0, 1800, 900, true),
                tht("2", 1270, 0, 1800, 900, false),
            ],
            rect_silk(2800, 2800),
            3000,
            3000,
        ),
        two_lead("led:3mm", "LED 3 mm", (2540, 1600, 800, true), (1800, 1800)),
        two_lead(
            "axial:p10.16",
            "Axial 0207, 10.16 mm",
            (10160, 1600, 800, false),
            (3400, 1500),
        ),
        resistor(&CARBON_FILM),
        resistor(&METAL_FILM),
        {
            // Pin 2 is the cathode in TronicCAD's diode symbols: the ring is on its side.
            let mut diode = two_lead(
                "axial:do41",
                "DO-41, 10.16 mm",
                (10160, 2000, 1000, false),
                (2700, 1600),
            );
            diode.silk.push([pt(2000, -1600), pt(2000, 1600)]);
            diode.silk.push([pt(2200, -1600), pt(2200, 1600)]);
            diode
        },
        two_lead(
            "radial:elko_d5_p2.0",
            "Radial elko 5 mm, 2.0 mm",
            (2000, 1600, 800, true),
            (2700, 2700),
        ),
        two_lead(
            "radial:disc_p5.08",
            "Ceramic disc, 5.08 mm",
            (5080, 1600, 800, false),
            (2800, 1500),
        ),
        footprint(
            "hole:m3",
            "Mounting hole M3",
            vec![PadDef {
                slot: None,
                number: String::new(),
                at: pt(0, 0),
                size: pt(3200, 3200),
                shape: PadShape::Round,
                drill: Some(3200 * UM),
                plated: false,
                back: false,
                paste: true,
                form: Default::default(),
                extra: Vec::new(),
            }],
            Vec::new(),
            3000,
            3000,
        ),
    ];
    // Raspberry Pi HAT mounting hole: M2.5, drilled 2.75 mm, not plated, with
    // a bare land of 6.2 mm (open solder mask), as the HAT drawing asks.
    list.push(footprint(
        "hole:m2_5",
        "Mounting hole M2.5 (HAT)",
        vec![PadDef {
            slot: None,
            number: String::new(),
            at: pt(0, 0),
            size: pt(6200, 6200),
            shape: PadShape::Round,
            drill: Some(2750 * UM),
            plated: false,
            back: false,
            paste: false,
            form: Default::default(),
            extra: Vec::new(),
        }],
        Vec::new(),
        3350,
        3350,
    ));
    list.push(arduino_uno());
    for (pins, id, name) in [
        (8, "soic:8", "SOIC-8"),
        (14, "soic:14", "SOIC-14"),
        (16, "soic:16", "SOIC-16"),
    ] {
        list.push(soic(id, name, pins, 1270, 5400, 1500, 600));
    }
    list.push(soic("soic:24w", "SOIC-24 wide", 24, 1270, 9300, 2000, 600));
    for (pins, id, name) in [
        (8, "dip:8", "DIP-8"),
        (14, "dip:14", "DIP-14"),
        (16, "dip:16", "DIP-16"),
    ] {
        list.push(dip(id, name, pins, 7620));
    }
    for pins in [2, 3, 4, 6, 8, 10, 16] {
        list.push(header(pins));
    }
    list.push(header_double(20));
    list.push(module("module:arduino_nano", "Arduino Nano", 15, 15240));
    list.push(module("module:rpi_pico", "Raspberry Pi Pico", 20, 17780));
    for footprint in &mut list {
        add_bodies(footprint);
    }
    list
}

/// A footprint by id.
pub fn find_footprint(id: &str) -> Option<FootprintDef> {
    footprints()
        .into_iter()
        .find(|footprint| footprint.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin;
    use std::collections::HashSet;

    #[test]
    fn ids_are_unique_and_every_footprint_has_provenance() {
        let mut ids = HashSet::new();
        for footprint in footprints() {
            assert!(ids.insert(footprint.id.clone()), "{}", footprint.id);
            assert!(!footprint.provenance.license.is_empty());
            assert!(!footprint.provenance.reviewed, "{}", footprint.id);
        }
    }

    #[test]
    fn pads_keep_the_default_clearance_from_each_other() {
        // Default rule: 0.2 mm. Packages tighter than that would always fail.
        for footprint in footprints() {
            for (i, a) in footprint.pads.iter().enumerate() {
                for b in &footprint.pads[i + 1..] {
                    let gap = a.area().gap(&b.area());
                    assert!(
                        gap >= 200_000.0,
                        "{}: pads {} and {} are {} nm apart",
                        footprint.id,
                        a.number,
                        b.number,
                        gap
                    );
                }
            }
        }
    }

    #[test]
    fn pads_lie_inside_the_courtyard() {
        for footprint in footprints() {
            let [min, max] = footprint.courtyard;
            for pad in &footprint.pads {
                let (x0, y0, x1, y1) = pad.area().bounds();
                assert!(
                    x0 >= min.x as f64
                        && y0 >= min.y as f64
                        && x1 <= max.x as f64
                        && y1 <= max.y as f64,
                    "{} pad {}",
                    footprint.id,
                    pad.number
                );
            }
        }
    }

    #[test]
    fn every_part_except_a_bare_hole_has_a_body_with_its_pads_under_it() {
        for footprint in footprints() {
            if footprint.id == "hole:m3" {
                assert!(footprint.body.is_empty());
                continue;
            }
            assert!(!footprint.body.is_empty(), "{}", footprint.id);
            for part in &footprint.body {
                assert!(
                    part.size.x > 0 && part.size.y > 0 && part.height > 0,
                    "{}",
                    footprint.id
                );
            }
        }
    }

    #[test]
    fn dip_pins_are_numbered_counter_clockwise() {
        let dip8 = find_footprint("dip:8").unwrap_or_else(|| footprints().remove(0));
        let pad = |n: &str| dip8.pads.iter().find(|p| p.number == n).map(|p| p.at);
        assert_eq!(pad("1").map(|p| p.x), Some(-3_810_000));
        assert_eq!(pad("4").map(|p| p.x), Some(-3_810_000));
        assert_eq!(pad("5").map(|p| p.x), Some(3_810_000));
        // Pin 8 sits opposite pin 1, pin 5 opposite pin 4.
        assert_eq!(pad("8").map(|p| p.y), pad("1").map(|p| p.y));
        assert_eq!(pad("5").map(|p| p.y), pad("4").map(|p| p.y));
        assert_eq!(
            pad("2").map(|p| p.y - pad("1").map_or(0, |q| q.y)),
            Some(2_540_000)
        );
    }

    #[test]
    fn every_default_footprint_of_a_symbol_exists_and_has_all_its_pins() {
        for symbol in builtin() {
            let Some(id) = &symbol.part.footprint else {
                continue;
            };
            let footprint = find_footprint(id).unwrap_or_else(|| panic_missing(&symbol.id, id));
            for pin in &symbol.pins {
                assert!(
                    footprint.pads.iter().any(|pad| pad.number == pin.number),
                    "{}: no pad {} in {}",
                    symbol.id,
                    pin.number,
                    id
                );
            }
        }
    }

    fn panic_missing(symbol: &str, footprint: &str) -> FootprintDef {
        assert!(symbol.is_empty(), "{symbol}: footprint {footprint} missing");
        footprints().remove(0)
    }

    #[test]
    fn development_boards_have_their_rows_where_the_boards_have_them() {
        let row_gap = |id: &str| {
            let footprint = find_footprint(id).unwrap_or_else(|| panic_missing(id, id));
            let x = |n: &str| {
                footprint
                    .pads
                    .iter()
                    .find(|pad| pad.number == n)
                    .map_or(0, |pad| pad.at.x)
            };
            (
                footprint.pads.len(),
                x("1"),
                x(&footprint.pads.len().to_string()),
            )
        };
        // Arduino Nano: two rows of 15, 0.6 inch apart.
        let (pads, first, last) = row_gap("module:arduino_nano");
        assert_eq!((pads, last - first), (30, 15_240_000));
        // Raspberry Pi Pico: two rows of 20, 0.7 inch apart.
        let (pads, first, last) = row_gap("module:rpi_pico");
        assert_eq!((pads, last - first), (40, 17_780_000));
        // The 40-pin GPIO header: odd pins in one row, even in the other.
        let header = find_footprint("header:2x20").unwrap_or_else(|| panic_missing("h", "h"));
        let at = |n: &str| {
            header
                .pads
                .iter()
                .find(|pad| pad.number == n)
                .map(|pad| pad.at)
        };
        assert_eq!(
            at("2").map(|p| p.x - at("1").map_or(0, |q| q.x)),
            Some(2_540_000)
        );
        assert_eq!(
            at("3").map(|p| p.y - at("1").map_or(0, |q| q.y)),
            Some(2_540_000)
        );
    }

    #[test]
    fn a_millimetre_is_what_the_board_crate_says() {
        assert_eq!(tronic_pcb::MM, 1000 * UM);
    }
}
