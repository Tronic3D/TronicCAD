//! KiCad symbol libraries (`.kicad_sym`) to TronicCAD symbols.
//!
//! KiCad counts in millimetres with the Y axis upwards; TronicCAD in
//! nanometres with the Y axis downwards. Everything that cannot be carried over
//! exactly is listed in the symbol's change notes.

use std::collections::BTreeMap;
use std::f64::consts::PI;

use tronic_schematic::{
    usable_filter, Graphic, PartInfo, PinDef, PinDirection, PinKind, PinStyle, Point, Provenance,
    SymbolDef, SymbolKind, SymbolUnit, UnitDrawing, MAX_FILTERS, MAX_KEYWORDS,
};

use crate::sexpr::Sexpr;

const NM_PER_MM: f64 = 1_000_000.0;

/// What a library file gave: the symbols that could be read, and those that
/// could not, with the reason.
#[derive(Debug, Default)]
pub struct SymbolImport {
    pub symbols: Vec<ImportedSymbol>,
    pub skipped: Vec<(String, String)>,
}

/// A symbol and the list of what differs from the original.
#[derive(Debug, Clone)]
pub struct ImportedSymbol {
    pub symbol: SymbolDef,
    pub changes: Vec<String>,
    pub keywords: String,
    /// KiCad's patterns of the footprints that fit, such as "R_*", for
    /// symbols that leave the footprint open.
    pub footprint_filters: Vec<String>,
    /// For symbols of several units: where each unit was moved to, and its pins.
    pub units: Vec<UnitPlacement>,
    /// The units as drawn one by one, in the order of `symbol.units`.
    pub singles: Vec<SingleUnit>,
    /// Invisible power inputs as (pin number, net name): KiCad joins them to
    /// that net without a wire.
    pub hidden_power: Vec<(String, String)>,
    /// Further pins with the number of a pin already in the symbol. KiCad
    /// treats them as the same pad; TronicCAD keeps the first and leaves these
    /// out of the symbol. The schematic import joins their places by labels.
    pub stacked: Vec<StackedPin>,
}

/// A pin left out because an earlier pin has its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackedPin {
    pub number: String,
    /// Where it was, in the symbol as converted (units already moved apart).
    pub at: Point,
    /// The unit it belongs to, None if shared by all.
    pub unit: Option<u32>,
}

/// Further places of a pin number: the number, where its pin stands, and
/// where it stands again.
pub type Doubled = Vec<(String, Point, Point)>;

/// What belongs to one of `symbol.units` but has no place in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SingleUnit {
    pub unit: u32,
    pub doubled: Doubled,
    /// The same in the De Morgan drawing.
    pub doubled_alternate: Doubled,
}

/// One unit of a symbol with several, placed side by side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitPlacement {
    pub unit: u32,
    /// How far the unit was moved to the right, in nanometres.
    pub shift: i64,
    pub pins: Vec<String>,
}

fn nm(mm: f64) -> i64 {
    (mm * NM_PER_MM).round() as i64
}

/// A point of a symbol: Y turned round.
fn point(item: &Sexpr) -> Option<Point> {
    Some(Point::new(nm(item.number(0)?), -nm(item.number(1)?)))
}

fn property<'a>(symbol: &'a Sexpr, name: &str) -> Option<&'a str> {
    symbol
        .children("property")
        .find(|property| property.arg(0) == Some(name))
        .and_then(|property| property.arg(1))
}

fn pin_kind(kind: &str) -> PinKind {
    match kind {
        "input" => PinKind::Input,
        "output" => PinKind::Output,
        "bidirectional" => PinKind::Bidirectional,
        "tri_state" => PinKind::TriState,
        "power_in" => PinKind::PowerIn,
        "power_out" => PinKind::PowerOut,
        "open_collector" => PinKind::OpenCollector,
        "open_emitter" => PinKind::OpenEmitter,
        "no_connect" => PinKind::NotConnected,
        // "passive", "unspecified" and "free".
        _ => PinKind::Passive,
    }
}

/// The unit and body style from a sub-symbol name such as `R_1_1`.
fn unit_of(name: &str) -> Option<(u32, u32)> {
    let mut parts = name.rsplitn(3, '_');
    let style = parts.next()?.parse().ok()?;
    let unit = parts.next()?.parse().ok()?;
    Some((unit, style))
}

/// The circle through three points, or None if they lie on a line.
fn circle_through(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> Option<((f64, f64), f64)> {
    let d = 2.0 * (a.0 * (b.1 - c.1) + b.0 * (c.1 - a.1) + c.0 * (a.1 - b.1));
    if d.abs() < 1e-9 {
        return None;
    }
    let sq = |p: (f64, f64)| p.0 * p.0 + p.1 * p.1;
    let x = (sq(a) * (b.1 - c.1) + sq(b) * (c.1 - a.1) + sq(c) * (a.1 - b.1)) / d;
    let y = (sq(a) * (c.0 - b.0) + sq(b) * (a.0 - c.0) + sq(c) * (b.0 - a.0)) / d;
    Some(((x, y), ((a.0 - x).powi(2) + (a.1 - y).powi(2)).sqrt()))
}

fn angle(center: (f64, f64), p: (f64, f64)) -> f64 {
    (p.1 - center.1).atan2(p.0 - center.0).rem_euclid(2.0 * PI)
}

/// An arc through start, mid and end, drawn clockwise on screen as TronicCAD does.
fn arc(item: &Sexpr) -> Option<Graphic> {
    let get = |name: &str| item.child(name).and_then(point);
    let (s, m, e) = (get("start")?, get("mid")?, get("end")?);
    let f = |p: Point| (p.x as f64, p.y as f64);
    let (center, radius) = circle_through(f(s), f(m), f(e))?;
    let (a_s, a_m, a_e) = (
        angle(center, f(s)),
        angle(center, f(m)),
        angle(center, f(e)),
    );
    let clockwise = |from: f64, to: f64| (to - from).rem_euclid(2.0 * PI);
    // Clockwise from start reaches mid before end: start to end; else the other way.
    let (from, to) = if clockwise(a_s, a_m) <= clockwise(a_s, a_e) {
        (a_s, a_e)
    } else {
        (a_e, a_s)
    };
    let degrees = |a: f64| (a * 180.0 / PI).round() as i32;
    Some(Graphic::Arc {
        center: Point::new(center.0.round() as i64, center.1.round() as i64),
        radius: radius.round() as i64,
        start_deg: degrees(from),
        end_deg: degrees(to),
    })
}

/// Solid shapes only: "background" tints the body of a symbol, an amplifier
/// or a gate, and stays an outline here.
fn filled(item: &Sexpr) -> bool {
    item.child("fill")
        .and_then(|fill| fill.child("type"))
        .and_then(|kind| kind.arg(0))
        .is_some_and(|kind| kind != "none" && kind != "background")
}

fn graphic(item: &Sexpr, changes: &mut Vec<String>) -> Option<Graphic> {
    match item.head()? {
        "rectangle" => Some(Graphic::Rect {
            a: item.child("start").and_then(point)?,
            b: item.child("end").and_then(point)?,
        }),
        "polyline" => {
            let points: Vec<Point> = item
                .child("pts")?
                .children("xy")
                .filter_map(point)
                .collect();
            if points.len() < 2 {
                return None;
            }
            Some(if filled(item) {
                Graphic::Polygon {
                    points,
                    filled: true,
                }
            } else {
                Graphic::Line { points }
            })
        }
        "circle" => {
            let center = item.child("center").and_then(point)?;
            let radius = nm(item.child("radius")?.number(0)?);
            Some(Graphic::Circle {
                center,
                radius,
                filled: filled(item),
            })
        }
        "arc" => arc(item),
        "bezier" => {
            // Drawn through its control points: close, not the same curve.
            changes.push("bezier".to_owned());
            let points: Vec<Point> = item
                .child("pts")?
                .children("xy")
                .filter_map(point)
                .collect();
            (points.len() >= 2).then_some(Graphic::Line { points })
        }
        "text" => {
            let text = item.arg(0)?.to_owned();
            let size = item
                .child("effects")
                .and_then(|effects| effects.child("font"))
                .and_then(|font| font.child("size"))
                .and_then(|size| size.number(0))
                .map_or(1_270_000, nm);
            Some(Graphic::Text {
                at: item.child("at").and_then(point)?,
                text,
                size,
            })
        }
        _ => None,
    }
}

fn pin(item: &Sexpr, hide_names: bool, hide_numbers: bool) -> Option<PinDef> {
    let at = item.child("at")?;
    let position = point(at)?;
    // KiCad's angle points from the connection into the body.
    let direction = match at.number(2).unwrap_or(0.0).rem_euclid(360.0).round() as i64 {
        0 => PinDirection::Right,
        90 => PinDirection::Up,
        180 => PinDirection::Left,
        270 => PinDirection::Down,
        _ => return None,
    };
    let name = item
        .child("name")
        .and_then(|name| name.arg(0))
        .unwrap_or("");
    let number = item.child("number").and_then(|number| number.arg(0))?;
    Some(PinDef {
        number: number.to_owned(),
        name: if name == "~" {
            String::new()
        } else {
            name.to_owned()
        },
        kind: pin_kind(item.arg(0).unwrap_or("passive")),
        at: position,
        direction,
        length: nm(item
            .child("length")
            .and_then(|length| length.number(0))
            .unwrap_or(2.54)),
        hide_name: hide_names,
        hide_number: hide_numbers,
        style: pin_style(item.arg(1).unwrap_or("line")),
    })
}

/// The graphic style of a KiCad pin; unknown ones are drawn as a line.
fn pin_style(style: &str) -> PinStyle {
    match style {
        "inverted" => PinStyle::Inverted,
        "clock" => PinStyle::Clock,
        "inverted_clock" => PinStyle::InvertedClock,
        "input_low" | "clock_low" => PinStyle::InputLow,
        "output_low" => PinStyle::OutputLow,
        "edge_clock_high" => PinStyle::FallingEdge,
        "non_logic" => PinStyle::NonLogic,
        _ => PinStyle::Line,
    }
}

const GRID_NM: i64 = 1_270_000;
const UNIT_GAP: i64 = 5_080_000;

/// Left and right edge of a unit's drawing and pins.
fn extent(graphics: &[Graphic], pins: &[PinDef]) -> Option<(i64, i64)> {
    let mut xs: Vec<i64> = Vec::new();
    for graphic in graphics {
        match graphic {
            Graphic::Line { points } | Graphic::Polygon { points, .. } => {
                xs.extend(points.iter().map(|p| p.x))
            }
            Graphic::Rect { a, b } => xs.extend([a.x, b.x]),
            Graphic::Circle { center, radius, .. } | Graphic::Arc { center, radius, .. } => {
                xs.extend([center.x - radius, center.x + radius])
            }
            Graphic::Text { at, .. } => xs.push(at.x),
        }
    }
    for pin in pins {
        let end = match pin.direction {
            PinDirection::Right => pin.at.x + pin.length,
            PinDirection::Left => pin.at.x - pin.length,
            PinDirection::Up | PinDirection::Down => pin.at.x,
        };
        xs.extend([pin.at.x, end]);
    }
    Some((*xs.iter().min()?, *xs.iter().max()?))
}

/// "A", "B" ... "Z", "AA", as KiCad names units.
fn unit_letters(mut number: usize) -> String {
    let mut name = String::new();
    while number > 0 {
        number -= 1;
        name.insert(0, char::from(b'A' + (number % 26) as u8));
        number /= 26;
    }
    name
}

/// The contents of the sub-symbols, by unit and body style.
type Styles = BTreeMap<(u32, u32), (Vec<Graphic>, Vec<PinDef>)>;

/// One unit in one body style, with what all units and styles share. A pin
/// number stays where it stands first.
fn unit_drawing(styles: &Styles, unit: u32, style: u32) -> (UnitDrawing, Doubled) {
    let mut drawing = UnitDrawing {
        graphics: Vec::new(),
        pins: Vec::new(),
    };
    let mut doubled = Vec::new();
    for key in [(0, 0), (0, style), (unit, 0), (unit, style)] {
        let Some((graphics, pins)) = styles.get(&key) else {
            continue;
        };
        drawing.graphics.extend(graphics.iter().cloned());
        for pin in pins {
            match drawing.pins.iter().find(|p| p.number == pin.number) {
                Some(kept) if kept.at == pin.at => {}
                Some(kept) => doubled.push((pin.number.clone(), kept.at, pin.at)),
                None => drawing.pins.push(pin.clone()),
            }
        }
    }
    (drawing, doubled)
}

/// The units one by one, for a symbol with several or with a De Morgan
/// drawing; empty for any other. The flag tells that a second drawing had
/// other pins and was left out.
fn single_units(styles: &Styles, locked: bool) -> (Vec<SymbolUnit>, Vec<SingleUnit>, bool) {
    let mut numbers: Vec<u32> = styles.keys().map(|key| key.0).filter(|n| *n > 0).collect();
    numbers.dedup();
    if numbers.is_empty() {
        numbers.push(1);
    }
    let numbers_of = |drawing: &UnitDrawing| {
        let mut all: Vec<String> = drawing.pins.iter().map(|pin| pin.number.clone()).collect();
        all.sort();
        all
    };
    let mut units: Vec<SymbolUnit> = Vec::new();
    let mut singles = Vec::new();
    let mut dropped = false;
    for number in numbers {
        let (drawing, doubled) = unit_drawing(styles, number, 1);
        if drawing.pins.is_empty() {
            continue;
        }
        let mut alternate = None;
        let mut doubled_alternate = Vec::new();
        if styles.contains_key(&(number, 2)) || styles.contains_key(&(0, 2)) {
            let (second, more) = unit_drawing(styles, number, 2);
            if numbers_of(&second) == numbers_of(&drawing) {
                alternate = Some(second);
                doubled_alternate = more;
            } else {
                dropped = true;
            }
        }
        units.push(SymbolUnit {
            name: unit_letters(units.len() + 1),
            swap_group: None,
            graphics: drawing.graphics,
            pins: drawing.pins,
            alternate,
        });
        singles.push(SingleUnit {
            unit: number,
            doubled,
            doubled_alternate,
        });
    }
    if units.len() < 2 && units.iter().all(|unit| unit.alternate.is_none()) {
        return (Vec::new(), Vec::new(), dropped);
    }
    if !locked {
        // Units with the same pins at the same places can stand in for each other.
        let form = |unit: &SymbolUnit| {
            let mut pins: Vec<(String, String, i64, i64)> = unit
                .pins
                .iter()
                .map(|p| (format!("{:?}", p.kind), p.name.clone(), p.at.x, p.at.y))
                .collect();
            pins.sort();
            pins
        };
        let forms: Vec<_> = units.iter().map(form).collect();
        let mut group = 0;
        for (index, own) in forms.iter().enumerate() {
            if units[index].swap_group.is_some() || !forms[index + 1..].contains(own) {
                continue;
            }
            group += 1;
            for (unit, other) in units.iter_mut().zip(&forms) {
                if other == own {
                    unit.swap_group = Some(group);
                }
            }
        }
    }
    (units, singles, dropped)
}

fn shifted_graphic(graphic: Graphic, dx: i64) -> Graphic {
    let move_point = |p: Point| Point::new(p.x + dx, p.y);
    match graphic {
        Graphic::Line { points } => Graphic::Line {
            points: points.into_iter().map(move_point).collect(),
        },
        Graphic::Polygon { points, filled } => Graphic::Polygon {
            points: points.into_iter().map(move_point).collect(),
            filled,
        },
        Graphic::Rect { a, b } => Graphic::Rect {
            a: move_point(a),
            b: move_point(b),
        },
        Graphic::Circle {
            center,
            radius,
            filled,
        } => Graphic::Circle {
            center: move_point(center),
            radius,
            filled,
        },
        Graphic::Arc {
            center,
            radius,
            start_deg,
            end_deg,
        } => Graphic::Arc {
            center: move_point(center),
            radius,
            start_deg,
            end_deg,
        },
        Graphic::Text { at, text, size } => Graphic::Text {
            at: move_point(at),
            text,
            size,
        },
    }
}

/// What KiCad calls the library: the file name without its extension.
pub struct SymbolSource<'a> {
    pub library: &'a str,
    /// Such as "KiCad 10.0 library".
    pub source: &'a str,
    pub license: &'a str,
}

/// Converts every symbol of a library file that TronicCAD can represent.
pub fn import_library(root: &Sexpr, source: &SymbolSource<'_>) -> SymbolImport {
    let mut result = SymbolImport::default();
    let all: BTreeMap<&str, &Sexpr> = root
        .children("symbol")
        .filter_map(|symbol| Some((symbol.arg(0)?, symbol)))
        .collect();
    for (name, symbol) in &all {
        match convert(symbol, &all, source) {
            Ok(imported) => result.symbols.push(imported),
            Err(reason) => result.skipped.push(((*name).to_owned(), reason.to_owned())),
        }
    }
    result
}

fn convert(
    symbol: &Sexpr,
    all: &BTreeMap<&str, &Sexpr>,
    source: &SymbolSource<'_>,
) -> Result<ImportedSymbol, &'static str> {
    let name = symbol.arg(0).ok_or("no name")?;
    // A derived symbol takes the drawing and pins of its parent.
    let body = match symbol.child("extends").and_then(|extends| extends.arg(0)) {
        Some(parent) => *all.get(parent).ok_or("parent symbol missing")?,
        None => symbol,
    };
    // Power symbols such as GND name their net by their value, as TronicCAD's
    // supply ports do.
    let power = body.flag("power");
    let hide_names = body
        .child("pin_names")
        .is_some_and(|names| names.flag("hide"));
    let hide_numbers = body
        .child("pin_numbers")
        .is_some_and(|numbers| numbers.flag("hide"));

    let mut changes = vec!["coordinates".to_owned()];
    let mut hidden_power: Vec<(String, String)> = Vec::new();
    // Unit 0 holds what all units share.
    let mut units: BTreeMap<u32, (Vec<Graphic>, Vec<PinDef>)> = BTreeMap::new();
    let mut styles = Styles::new();
    for unit in body.children("symbol") {
        let (number, style) = unit.arg(0).and_then(unit_of).ok_or("unknown unit")?;
        // Body style 2 is KiCad's alternative De Morgan drawing. It is part
        // of the single units only, not of the symbol drawn as a whole.
        if style > 1 {
            let entry = styles.entry((number, style)).or_default();
            for item in unit.args() {
                if item.head() == Some("pin") {
                    entry.1.extend(pin(item, hide_names, hide_numbers));
                } else {
                    entry.0.extend(graphic(item, &mut Vec::new()));
                }
            }
            continue;
        }
        let before = units
            .get(&number)
            .map_or((0, 0), |(graphics, pins)| (graphics.len(), pins.len()));
        let entry = units.entry(number).or_default();
        for item in unit.args() {
            if item.head() == Some("pin") {
                let converted = pin(item, hide_names, hide_numbers).ok_or("pin at an angle")?;
                // KiCad joins an invisible power input to the net of its name.
                if item.flag("hide")
                    && converted.kind == PinKind::PowerIn
                    && !converted.name.is_empty()
                {
                    hidden_power.push((converted.number.clone(), converted.name.clone()));
                }
                entry.1.push(converted);
            } else if let Some(drawn) = graphic(item, &mut changes) {
                entry.0.push(drawn);
            }
        }
        let single = styles.entry((number, style)).or_default();
        single.0.extend_from_slice(&entry.0[before.0..]);
        single.1.extend_from_slice(&entry.1[before.1..]);
    }
    let locked = property(symbol, "ki_locked").is_some() || property(body, "ki_locked").is_some();
    let (mut single, mut singles, dropped) = single_units(&styles, locked);
    if dropped {
        changes.push("deMorgan".to_owned());
    }
    let (common_graphics, common_pins) = units.remove(&0).unwrap_or_default();
    let mut graphics = Vec::new();
    // Each pin with its unit, None where all units share it.
    let mut pins: Vec<(PinDef, Option<u32>)> = common_pins.into_iter().map(|p| (p, None)).collect();
    let mut placements = Vec::new();
    if units.len() <= 1 {
        graphics.extend(common_graphics);
        if let Some((unit_graphics, unit_pins)) = units.into_values().next() {
            graphics.extend(unit_graphics);
            pins.extend(unit_pins.into_iter().map(|p| (p, None)));
        }
    } else {
        // Several units, such as the gates of a 74xx, side by side in one
        // symbol: every pin is there, so the netlist is complete.
        changes.push("unitsSideBySide".to_owned());
        let mut cursor: Option<i64> = None;
        for (number, (unit_graphics, unit_pins)) in units {
            let mut drawn = common_graphics.clone();
            drawn.extend(unit_graphics);
            let Some((left, right)) = extent(&drawn, &unit_pins) else {
                continue;
            };
            let shift = match cursor {
                None => 0,
                // On the 2.54 mm grid, so that the pins stay on the grid.
                Some(edge) => {
                    (edge + UNIT_GAP - left).div_euclid(2 * GRID_NM) * 2 * GRID_NM + 2 * GRID_NM
                }
            };
            cursor = Some(right + shift);
            placements.push(UnitPlacement {
                unit: number,
                shift,
                pins: unit_pins.iter().map(|pin| pin.number.clone()).collect(),
            });
            graphics.extend(drawn.into_iter().map(|g| shifted_graphic(g, shift)));
            pins.extend(unit_pins.into_iter().map(|mut p| {
                p.at = Point::new(p.at.x + shift, p.at.y);
                (p, Some(number))
            }));
        }
    }
    if pins.is_empty() {
        return Err("no pins");
    }
    // Pins with the same number are one pad in KiCad: the first one stays.
    let mut kept_in: BTreeMap<String, Option<u32>> = BTreeMap::new();
    let mut stacked = Vec::new();
    let pins: Vec<PinDef> = pins
        .into_iter()
        .filter_map(|(pin, unit)| {
            if kept_in.contains_key(&pin.number) {
                stacked.push(StackedPin {
                    number: pin.number,
                    at: pin.at,
                    unit,
                });
                None
            } else {
                kept_in.insert(pin.number.clone(), unit);
                Some(pin)
            }
        })
        .collect();
    // Together the units have the pins of the whole symbol, or they are of no use.
    if !pins.iter().all(|pin| {
        single
            .iter()
            .any(|unit| unit.pins.iter().any(|p| p.number == pin.number))
    }) {
        single.clear();
        singles.clear();
    }
    if !stacked.is_empty() {
        changes.push("stackedPins".to_owned());
        // A unit lists only the pins whose first place is in it.
        for placement in &mut placements {
            placement
                .pins
                .retain(|number| kept_in.get(number) == Some(&Some(placement.unit)));
            placement.pins.dedup();
        }
    }
    if pins
        .iter()
        .any(|pin| pin.at.x % 1_270_000 != 0 || pin.at.y % 1_270_000 != 0)
    {
        changes.push("offGrid".to_owned());
    }
    changes.sort();
    changes.dedup();

    let text = |key: &str| {
        property(symbol, key)
            .or_else(|| property(body, key))
            .filter(|value| !value.is_empty() && *value != "~")
    };
    let footprint = text("Footprint").map(|id| format!("kicad:{id}"));
    let datasheet = text("Datasheet")
        .filter(|link| link.starts_with("http://") || link.starts_with("https://"));
    let reference = text("Reference")
        .unwrap_or("U")
        .trim_end_matches('?')
        .to_owned();
    let keywords = text("ki_keywords").unwrap_or("").to_owned();
    let footprint_filters: Vec<String> = text("ki_fp_filters")
        .unwrap_or("")
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    Ok(ImportedSymbol {
        keywords: keywords.clone(),
        footprint_filters: footprint_filters.clone(),
        symbol: SymbolDef {
            units: single,
            id: format!("kicad:{}:{}", source.library, name),
            name: name.to_owned(),
            category: format!("kicad:{}", source.library),
            kind: if power {
                SymbolKind::SupplyPort
            } else {
                SymbolKind::Part
            },
            reference_prefix: if reference.is_empty() {
                "U".to_owned()
            } else {
                reference
            },
            default_value: text("Value").unwrap_or(name).to_owned(),
            description: text("Description").unwrap_or("").to_owned(),
            graphics,
            pins,
            part: PartInfo {
                footprint,
                model_3d: None,
                manufacturer: None,
                part_number: None,
                datasheet: datasheet.map(str::to_owned),
                limits: Vec::new(),
                // What the symbol checks allow; longer lists are cut.
                keywords: keywords
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(MAX_KEYWORDS)
                    .collect(),
                footprint_filters: footprint_filters
                    .into_iter()
                    .filter(|filter| usable_filter(filter))
                    .take(MAX_FILTERS)
                    .collect(),
            },
            provenance: Provenance {
                source: format!("{} {}", source.source, source.library),
                author: "KiCad Libraries Team and contributors".to_owned(),
                license: source.license.to_owned(),
                reviewed: false,
                changes: changes.clone(),
            },
        },
        changes,
        units: placements,
        singles,
        hidden_power,
        stacked,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::sexpr::parse;

    const SOURCE: SymbolSource<'static> = SymbolSource {
        library: "Device",
        source: "KiCad",
        license: "CC-BY-SA-4.0",
    };

    #[test]
    fn an_arc_through_three_points_keeps_its_way_round() {
        // A half circle on the right, from top to bottom through the right.
        let item = parse("(arc (start 0 1) (mid 1 0) (end 0 -1))").unwrap();
        let Some(Graphic::Arc {
            center,
            radius,
            start_deg,
            end_deg,
        }) = arc(&item)
        else {
            panic!()
        };
        assert_eq!(center, Point::new(0, 0));
        assert_eq!(radius, 1_000_000);
        // Y is turned round: KiCad's top is TronicCAD's -90°, the right is 0°.
        assert_eq!((start_deg, end_deg), (270, 90));
        assert!(arc(&parse("(arc (start 0 0) (mid 1 1) (end 2 2))").unwrap()).is_none());
    }

    #[test]
    fn units_go_side_by_side_on_the_grid_with_all_their_pins() {
        let library = parse(
            r#"(kicad_symbol_lib (symbol "Dual" (property "Reference" "U")
              (symbol "Dual_0_1" (rectangle (start -2.54 2.54) (end 2.54 -2.54)))
              (symbol "Dual_1_1" (pin input line (at -5.08 0 0) (length 2.54) (name "A") (number "1")))
              (symbol "Dual_2_1" (pin input line (at -5.08 0 0) (length 2.54) (name "B") (number "2")))
              (symbol "Dual_2_2" (pin input line (at -5.08 0 0) (length 2.54) (name "X") (number "9")))))"#,
        )
        .unwrap();
        let import = import_library(&library, &SOURCE);
        let symbol = &import.symbols[0];
        assert_eq!(symbol.symbol.pins.len(), 2, "De Morgan pins are left out");
        let (a, b) = (&symbol.symbol.pins[0], &symbol.symbol.pins[1]);
        assert!(b.at.x > a.at.x + 5_080_000, "units do not overlap");
        assert_eq!((b.at.x - a.at.x) % 2_540_000, 0, "and stay on the grid");
        assert_eq!(
            symbol.symbol.graphics.len(),
            2,
            "the shared body is drawn for each unit"
        );
        assert!(symbol.changes.contains(&"unitsSideBySide".to_owned()));
        assert!(symbol.changes.contains(&"deMorgan".to_owned()));
        // Each unit by itself too: at its own origin, with the shared body,
        // and free to stand in for the other? Not with other pin names.
        let units = &symbol.symbol.units;
        assert_eq!(units.len(), 2);
        assert_eq!((units[0].name.as_str(), units[1].name.as_str()), ("A", "B"));
        assert_eq!(units[1].pins[0].at, Point::new(-5_080_000, 0));
        assert_eq!(units[1].graphics.len(), 1);
        assert!(units
            .iter()
            .all(|u| u.swap_group.is_none() && u.alternate.is_none()));
    }

    #[test]
    fn gates_get_their_second_drawing_and_a_group_to_swap_in() {
        let gate = |unit: u32, style: u32, a: u32, x: f64| {
            format!(
                r#"(symbol "Gate_{unit}_{style}"
                  (pin input line (at {x} 0 0) (length 2.54) (name "~") (number "{a}")))"#
            )
        };
        let library = parse(&format!(
            r#"(kicad_symbol_lib (symbol "Gate" (property "Reference" "U") {} {} {} {}
              (symbol "Gate_3_0" (pin power_in line (at 0 5.08 270) (length 2.54) (name "VCC") (number "14")))))"#,
            gate(1, 1, 1, -5.08),
            gate(1, 2, 1, -7.62),
            gate(2, 1, 2, -5.08),
            gate(2, 2, 2, -7.62),
        ))
        .unwrap();
        let import = import_library(&library, &SOURCE);
        let symbol = &import.symbols[0];
        assert!(!symbol.changes.contains(&"deMorgan".to_owned()));
        let units = &symbol.symbol.units;
        assert_eq!(units.len(), 3);
        assert_eq!(units[0].swap_group, Some(1));
        assert_eq!(units[1].swap_group, Some(1));
        assert_eq!(units[2].swap_group, None);
        let second = units[1].alternate.as_ref().unwrap();
        assert_eq!(second.pins[0].at, Point::new(-7_620_000, 0));
        assert_eq!(
            (unit_letters(26), unit_letters(27)),
            ("Z".into(), "AA".into())
        );
    }

    #[test]
    fn unit_names_are_read_from_the_end() {
        assert_eq!(unit_of("R_1_1"), Some((1, 1)));
        assert_eq!(unit_of("Some_Name_With_Parts_0_1"), Some((0, 1)));
        assert_eq!(unit_of("Bad"), None);
    }

    #[test]
    fn pin_kinds_map_to_tronic_kinds() {
        assert_eq!(pin_kind("power_in"), PinKind::PowerIn);
        assert_eq!(pin_kind("no_connect"), PinKind::NotConnected);
        assert_eq!(pin_kind("unspecified"), PinKind::Passive);
        let _ = SOURCE.library;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod fill_tests {
    use super::*;

    #[test]
    fn only_solid_shapes_are_filled_not_the_body_of_a_symbol() {
        let shape = |text: &str| {
            let item = crate::sexpr::parse(text).unwrap();
            graphic(&item, &mut Vec::new()).unwrap()
        };
        let line = |kind: &str| {
            shape(&format!(
                "(polyline (pts (xy 0 0) (xy 1 0) (xy 1 1) (xy 0 0)) (fill (type {kind})))"
            ))
        };
        // "background" tints the body of an amplifier or a gate in the original.
        assert!(matches!(line("background"), Graphic::Line { points } if points.len() == 4));
        assert!(matches!(
            line("outline"),
            Graphic::Polygon { filled: true, .. }
        ));
        let circle = |kind: &str| {
            shape(&format!(
                "(circle (center 0 0) (radius 1) (fill (type {kind})))"
            ))
        };
        assert!(matches!(
            circle("background"),
            Graphic::Circle { filled: false, .. }
        ));
        assert!(matches!(
            circle("outline"),
            Graphic::Circle { filled: true, .. }
        ));
    }
}
