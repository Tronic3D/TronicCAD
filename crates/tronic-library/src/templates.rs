//! Board templates: outline, mounting holes and the header of a development
//! board, fixed in place, with its pins as labelled nets in the schematic.
//! Specification: `docs/specs/next-version.md`, section N4. Sources of the
//! dimensions: `docs/LIBRARY_PROVENANCE.md`.

use std::collections::BTreeMap;
use std::sync::Arc;
use tronic_pcb::{FootprintInstance, PcbCommand, PcbEditor, PcbError};
use tronic_schematic::{
    geometry::place, Connectivity, EditCommand, EditError, Editor, ElementId, LabelKind, Netlist,
    PinDirection, Point, Rotation, Schematic, GRID,
};

use crate::{builtin, find_footprint};

/// The templates there are, by id.
pub const TEMPLATES: [&str; 4] = ["arduino_uno_shield", "rpi_hat", "pico_carrier", "eurocard"];

/// A new project's schematic and board.
#[derive(Debug, Clone)]
pub struct Template {
    pub schematic: Schematic,
    pub board: tronic_pcb::Board,
}

#[derive(Debug)]
pub enum TemplateError {
    Schematic(EditError),
    Board(PcbError),
    /// A part of the built-in library is missing; a defect of TronicCAD.
    MissingFootprint(&'static str),
}

impl From<EditError> for TemplateError {
    fn from(error: EditError) -> Self {
        Self::Schematic(error)
    }
}

impl From<PcbError> for TemplateError {
    fn from(error: PcbError) -> Self {
        Self::Board(error)
    }
}

const UM: i64 = 1_000;

/// Micrometres to a board point.
fn at(x: i64, y: i64) -> Point {
    Point::new(x * UM, y * UM)
}

/// The header of a template: which symbol, where its footprint goes and how
/// it is turned, in micrometres from the top left corner of the board.
struct Header {
    symbol: &'static str,
    reference: &'static str,
    value: &'static str,
    at: (i64, i64),
    rotation: Rotation,
}

struct Spec {
    outline: Vec<Point>,
    header: Option<Header>,
    hole: &'static str,
    holes: &'static [(i64, i64)],
}

/// The schematic and board of a template, or None for an unknown id.
pub fn template(id: &str) -> Option<Result<Template, TemplateError>> {
    let spec = match id {
        "arduino_uno_shield" => arduino_uno(),
        "rpi_hat" => rpi_hat(),
        "pico_carrier" => pico_carrier(),
        "eurocard" => eurocard(),
        _ => return None,
    };
    Some(build(spec))
}

/// A net name for a label from a pin name: supplies stay as they are,
/// characters that separate sheet paths become underscores.
fn net_name(pin: &str) -> Option<String> {
    if pin == "NC" {
        return None;
    }
    Some(pin.replace('/', "_"))
}

fn is_supply(net: &str) -> bool {
    matches!(
        net,
        "GND" | "3V3" | "5V" | "+5V" | "VIN" | "VSYS" | "VBUS" | "3V3_OUT"
    )
}

fn build(spec: Spec) -> Result<Template, TemplateError> {
    let mut editor = Editor::new(Schematic::default());
    if let Some(header) = &spec.header {
        editor.add_symbols(builtin().into_iter().filter(|s| s.id == header.symbol));
        let pins: Vec<(String, String)> = editor
            .doc()
            .symbols
            .get(header.symbol)
            .map(|symbol| {
                symbol
                    .pins
                    .iter()
                    .filter_map(|pin| net_name(&pin.name).map(|net| (pin.number.clone(), net)))
                    .collect()
            })
            .unwrap_or_default();
        place_part(
            &mut editor,
            header.symbol,
            (0, 0),
            header.reference,
            header.value,
            &pins,
            &is_supply,
        )?;
    }
    let schematic = editor.doc().clone();
    let netlist = Netlist::build(&schematic, &Connectivity::analyze(&schematic));

    let mut board = PcbEditor::default();
    board.apply(PcbCommand::SetOutline {
        points: spec.outline,
    })?;
    board.sync(&netlist, &find_footprint);
    let mut board = board.board().clone();
    if let Some(header) = &spec.header {
        for instance in Arc::make_mut(&mut board.footprints) {
            if instance.reference == header.reference {
                instance.at = at(header.at.0, header.at.1);
                instance.rotation = header.rotation;
                instance.locked = true;
            }
        }
    }
    let hole = find_footprint(spec.hole).ok_or(TemplateError::MissingFootprint(spec.hole))?;
    board
        .footprint_defs
        .insert(spec.hole.to_owned(), Arc::new(hole));
    for (index, (x, y)) in spec.holes.iter().enumerate() {
        let id = board.next_id;
        board.next_id += 1;
        Arc::make_mut(&mut board.footprints).push(FootprintInstance {
            source: None,
            reference_at: None,
            id,
            reference: format!("H{}", index + 1),
            value: String::new(),
            footprint: spec.hole.to_owned(),
            at: at(*x, *y),
            rotation: Rotation::R0,
            bottom: false,
            pad_nets: BTreeMap::new(),
            locked: true,
        });
    }
    Ok(Template { schematic, board })
}

/// A rectangle with rounded corners, each arc in `steps` pieces.
fn rounded_rect(width: i64, height: i64, radius: i64, steps: u32) -> Vec<Point> {
    let mut points = Vec::new();
    let corners = [
        (width - radius, radius, -90.0),
        (width - radius, height - radius, 0.0),
        (radius, height - radius, 90.0),
        (radius, radius, 180.0),
    ];
    for (cx, cy, start) in corners {
        for step in 0..=steps {
            let angle = (start + 90.0 * f64::from(step) / f64::from(steps)).to_radians();
            points.push(at(
                cx + (radius as f64 * angle.cos()).round() as i64,
                cy + (radius as f64 * angle.sin()).round() as i64,
            ));
        }
    }
    points
}

/// Arduino Uno R3 shield, seen from above. Outline, holes and headers from the
/// Uno layout (2700 × 2100 mil, holes and headers in mil from the lower left
/// corner), turned into millimetres with Y pointing down.
fn arduino_uno() -> Spec {
    // Corners in mil, Y up, as in the Uno drawing.
    const OUTLINE_MIL: [(i64, i64); 9] = [
        (0, 0),
        (2600, 0),
        (2600, 100),
        (2700, 200),
        (2700, 1500),
        (2600, 1600),
        (2600, 2050),
        (2550, 2100),
        (0, 2100),
    ];
    let mil = |x: i64, y_up: i64| at(x * 254 / 10, (2100 - y_up) * 254 / 10);
    Spec {
        outline: OUTLINE_MIL.iter().map(|(x, y)| mil(*x, *y)).collect(),
        header: Some(Header {
            symbol: "devboard:arduino_uno",
            reference: "J1",
            value: "Arduino Uno R3",
            // Pin 1 (NC of the power header) at (1100, 100) mil.
            at: (27_940, 50_800),
            rotation: Rotation::R0,
        }),
        hole: "hole:m3",
        // (550, 100), (600, 2000), (2600, 300), (2600, 1400) mil.
        holes: &[
            (13_970, 50_800),
            (15_240, 2_540),
            (66_040, 45_720),
            (66_040, 17_780),
        ],
    }
}

/// Raspberry Pi HAT: 65 × 56.5 mm, 3 mm corners, display flex cutout on the
/// left, M2.5 holes 3.5 mm from the edges. The GPIO header is centred on the
/// line of the upper holes, pin 1 on the left, even pins towards the edge.
fn rpi_hat() -> Spec {
    let mut outline = rounded_rect(65_000, 56_500, 3_000, 6);
    // The cutout for the display flex: 5 mm deep, 17 mm long, ending 19.5 mm
    // above the lower edge, with 1 mm radii inside. It goes into the left edge,
    // which runs upwards from the lower left corner.
    let lower = 56_500 - 19_500;
    let upper = lower - 17_000;
    let left = outline
        .iter()
        .position(|p| p.x == 0 && p.y == 3_000 * UM)
        .unwrap_or(outline.len());
    let cutout = vec![
        at(0, lower),
        at(4_000, lower),
        at(4_707, lower - 293),
        at(5_000, lower - 1_000),
        at(5_000, upper + 1_000),
        at(4_707, upper + 293),
        at(4_000, upper),
        at(0, upper),
    ];
    outline.splice(left..left, cutout);
    Spec {
        outline,
        header: Some(Header {
            symbol: "devboard:rpi_gpio",
            reference: "J1",
            value: "GPIO 2x20",
            at: (32_500, 3_500),
            rotation: Rotation::R270,
        }),
        hole: "hole:m2_5",
        holes: &[
            (3_500, 3_500),
            (61_500, 3_500),
            (3_500, 52_500),
            (61_500, 52_500),
        ],
    }
}

/// A carrier board for a Raspberry Pi Pico: TronicCAD's own size, 40 × 64 mm,
/// the Pico in the middle with USB at the top, M3 holes in the corners.
fn pico_carrier() -> Spec {
    Spec {
        outline: rounded_rect(40_000, 64_000, 2_000, 4),
        header: Some(Header {
            symbol: "devboard:rpi_pico",
            reference: "U1",
            value: "Raspberry Pi Pico",
            at: (20_000, 32_000),
            rotation: Rotation::R0,
        }),
        hole: "hole:m3",
        holes: &[
            (3_500, 3_500),
            (36_500, 3_500),
            (3_500, 60_500),
            (36_500, 60_500),
        ],
    }
}

/// A Eurocard, 160 × 100 mm, with M3 holes 5 mm from the edges. The holes are
/// TronicCAD's choice; the Eurocard standard itself has none.
fn eurocard() -> Spec {
    Spec {
        outline: vec![
            at(0, 0),
            at(160_000, 0),
            at(160_000, 100_000),
            at(0, 100_000),
        ],
        header: None,
        hole: "hole:m3",
        holes: &[
            (5_000, 5_000),
            (155_000, 5_000),
            (5_000, 95_000),
            (155_000, 95_000),
        ],
    }
}

const SHEET: ElementId = 1;
/// How far a pin's wire reaches out to its net label, in grid units.
const STUB: i64 = 2;

/// Places a part from the built-in library at `at` (grid units) and gives each
/// listed pin a short wire with a label naming its net. Nets for which
/// `global` says so get global labels, the others local ones.
fn place_part(
    editor: &mut Editor,
    symbol_id: &str,
    at: (i64, i64),
    reference: &str,
    value: &str,
    nets: &[(String, String)],
    global: &dyn Fn(&str) -> bool,
) -> Result<(), EditError> {
    let at = Point {
        x: at.0 * GRID,
        y: at.1 * GRID,
    };
    let created = editor.apply(EditCommand::PlaceComponent {
        sheet: SHEET,
        symbol: symbol_id.to_owned(),
        at,
        rotation: Rotation::default(),
        mirror: false,
        footprint: None,
        slot: None,
    })?;
    let Some(&id) = created.created.first() else {
        return Ok(());
    };
    editor.apply(EditCommand::SetComponent {
        sheet: SHEET,
        id,
        reference: reference.to_owned(),
        value: value.to_owned(),
    })?;
    let doc = editor.doc();
    let Some(component) = doc
        .sheet(SHEET)
        .and_then(|sheet| sheet.components.iter().find(|c| c.id == id))
    else {
        return Ok(());
    };
    let Some(symbol) = doc.symbols.get(symbol_id) else {
        return Ok(());
    };
    // A stub leaves the part the way its pin points. Judging by where the pin
    // lies instead would send the corner pins of a tall symbol up and down,
    // straight through their neighbours.
    let ends: Vec<(String, Point, Point)> = symbol
        .pins
        .iter()
        .zip(doc.pin_points(component))
        .map(|(pin, end)| {
            let out = match pin.direction {
                PinDirection::Left => Point::new(1, 0),
                PinDirection::Right => Point::new(-1, 0),
                PinDirection::Up => Point::new(0, 1),
                PinDirection::Down => Point::new(0, -1),
            };
            let out = place(out, Point::new(0, 0), component.rotation, component.mirror);
            (pin.number.clone(), end, out)
        })
        .collect();
    for (pin, net) in nets {
        let Some((_, end, out)) = ends.iter().find(|(number, ..)| number == pin) else {
            continue;
        };
        let step = Point::new(out.x * STUB * GRID, out.y * STUB * GRID);
        let label = Point {
            x: end.x + step.x,
            y: end.y + step.y,
        };
        editor.apply(EditCommand::AddWires {
            sheet: SHEET,
            points: vec![*end, label],
        })?;
        editor.apply(EditCommand::AddLabel {
            sheet: SHEET,
            at: label,
            name: net.clone(),
            kind: if global(net) {
                LabelKind::Global
            } else {
                LabelKind::Local
            },
        })?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn pads(board: &tronic_pcb::Board, reference: &str) -> BTreeMap<String, Point> {
        board
            .resolved_pads()
            .into_iter()
            .filter(|pad| pad.reference == reference)
            .map(|pad| (pad.number, pad.at))
            .collect()
    }

    fn holes(board: &tronic_pcb::Board) -> Vec<Point> {
        board
            .footprints
            .iter()
            .filter(|f| f.reference.starts_with('H'))
            .map(|f| f.at)
            .collect()
    }

    fn net(board: &tronic_pcb::Board, reference: &str, pad: &str) -> Option<String> {
        board
            .footprints
            .iter()
            .find(|f| f.reference == reference)
            .and_then(|f| f.pad_nets.get(pad).cloned())
    }

    #[test]
    fn every_template_builds_a_clean_board() {
        for id in TEMPLATES {
            let template = template(id).unwrap().unwrap();
            template.schematic.validate().unwrap();
            let board = &template.board;
            assert!(board.outline.len() >= 4, "{id}");
            assert_eq!(holes(board).len(), 4, "{id}");
            assert!(
                board.footprints.iter().all(|f| f.locked),
                "{id}: everything fixed"
            );
            let netlist = Netlist::build(
                &template.schematic,
                &Connectivity::analyze(&template.schematic),
            );
            assert!(
                tronic_pcb::compare_with_netlist(board, &netlist).is_empty(),
                "{id}: board and schematic agree"
            );
        }
        assert!(template("nothing").is_none());
    }

    /// The stubs of two pins must never meet: a pin shares its net only with
    /// pins of the same name.
    #[test]
    fn no_template_joins_pins_of_different_names() {
        for id in TEMPLATES {
            let schematic = template(id).unwrap().unwrap().schematic;
            let names: BTreeMap<(String, String), Option<String>> = schematic
                .sheet(SHEET)
                .unwrap()
                .components
                .iter()
                .flat_map(|c| {
                    schematic.symbols[&c.symbol].pins.iter().map(|pin| {
                        let key = (c.reference.clone(), pin.number.clone());
                        (key, net_name(&pin.name))
                    })
                })
                .collect();
            let netlist = Netlist::build(&schematic, &Connectivity::analyze(&schematic));
            for net in &netlist.nets {
                let joined: std::collections::BTreeSet<_> = net
                    .nodes
                    .iter()
                    .filter_map(|n| names[&(n.reference.clone(), n.pin.clone())].clone())
                    .collect();
                assert!(joined.len() <= 1, "{id}: {} joins {joined:?}", net.name);
            }
        }
    }

    #[test]
    fn the_hat_header_and_holes_sit_where_the_drawing_has_them() {
        let board = template("rpi_hat").unwrap().unwrap().board;
        assert_eq!(
            holes(&board),
            [
                at(3_500, 3_500),
                at(61_500, 3_500),
                at(3_500, 52_500),
                at(61_500, 52_500)
            ]
        );
        let j1 = pads(&board, "J1");
        // Pin 1 on the left, odd pins inside, even pins towards the edge.
        assert_eq!(j1["1"], at(32_500 - 24_130, 3_500 + 1_270));
        assert_eq!(j1["2"], at(32_500 - 24_130, 3_500 - 1_270));
        assert_eq!(j1["40"], at(32_500 + 24_130, 3_500 - 1_270));
        assert_eq!(net(&board, "J1", "1").as_deref(), Some("3V3"));
        assert_eq!(net(&board, "J1", "6").as_deref(), Some("GND"));
        assert_eq!(net(&board, "J1", "3").as_deref(), Some("/1/GPIO2_SDA"));
        let hole = &board.footprint_defs["hole:m2_5"].pads[0];
        assert_eq!(
            (hole.drill, hole.size.x, hole.plated),
            (Some(2_750_000), 6_200_000, false)
        );
        // The display cutout makes the left edge go in by 5 mm.
        assert!(board.outline.contains(&at(5_000, 36_000)));
    }

    #[test]
    fn the_uno_headers_keep_the_160_mil_step() {
        let board = template("arduino_uno_shield").unwrap().unwrap().board;
        let j1 = pads(&board, "J1");
        // Digital row 2.54 mm below the upper edge, power row on the lower one.
        assert_eq!(j1["1"], at(27_940, 50_800));
        assert_eq!(j1["15"].y, 2_540 * UM, "D0");
        let d7 = j1["22"].x;
        let d8 = j1["23"].x;
        assert_eq!(d7 - d8, 4_064 * UM, "160 mil between D7 and D8");
        assert_eq!(net(&board, "J1", "15").as_deref(), Some("/1/D0_RX"));
        assert_eq!(net(&board, "J1", "6").as_deref(), Some("GND"));
        assert_eq!(net(&board, "J1", "29").as_deref(), Some("GND"));
        // NC gets no label, only the net of a pin on its own.
        assert_eq!(net(&board, "J1", "1").as_deref(), Some("Net-J1-1"));
        assert_eq!(holes(&board)[0], at(13_970, 50_800));
        // 2700 × 2100 mil.
        let max_x = board.outline.iter().map(|p| p.x).max().unwrap();
        let max_y = board.outline.iter().map(|p| p.y).max().unwrap();
        assert_eq!((max_x, max_y), (68_580 * UM, 53_340 * UM));
    }

    #[test]
    fn the_eurocard_has_no_parts_but_its_holes() {
        let template = template("eurocard").unwrap().unwrap();
        assert!(template.schematic.sheets[0].components.is_empty());
        assert_eq!(template.board.footprints.len(), 4);
    }
}
