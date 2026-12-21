//! Helpers to draw symbols. Coordinates are in grid units unless noted.

use serde::Deserialize;
use tronic_schematic::{
    Graphic, PartInfo, PinDef, PinDirection, PinKind, Point, Provenance, SymbolDef, SymbolKind,
    SymbolUnit, GRID,
};

pub const SOURCE: &str = "TronicCAD built-in library";
pub const AUTHOR: &str = "TronicCAD project";
pub const LICENSE: &str = "Apache-2.0";

pub fn p(x: f64, y: f64) -> Point {
    Point::new((x * GRID as f64) as i64, (y * GRID as f64) as i64)
}

pub fn line(points: &[(f64, f64)]) -> Graphic {
    Graphic::Line {
        points: points.iter().map(|&(x, y)| p(x, y)).collect(),
    }
}

pub fn polygon(points: &[(f64, f64)], filled: bool) -> Graphic {
    Graphic::Polygon {
        points: points.iter().map(|&(x, y)| p(x, y)).collect(),
        filled,
    }
}

pub fn rect(a: (f64, f64), b: (f64, f64)) -> Graphic {
    Graphic::Rect {
        a: p(a.0, a.1),
        b: p(b.0, b.1),
    }
}

pub fn circle(center: (f64, f64), radius: f64, filled: bool) -> Graphic {
    Graphic::Circle {
        center: p(center.0, center.1),
        radius: (radius * GRID as f64) as i64,
        filled,
    }
}

pub fn arc(center: (f64, f64), radius: f64, start_deg: i32, end_deg: i32) -> Graphic {
    Graphic::Arc {
        center: p(center.0, center.1),
        radius: (radius * GRID as f64) as i64,
        start_deg,
        end_deg,
    }
}

pub fn text(at: (f64, f64), value: &str) -> Graphic {
    Graphic::Text {
        at: p(at.0, at.1),
        text: value.to_owned(),
        size: GRID,
    }
}

/// A pin given by connection point, direction into the body and length.
pub fn pin(
    number: &str,
    name: &str,
    kind: PinKind,
    at: (i64, i64),
    direction: PinDirection,
    length: i64,
) -> PinDef {
    PinDef {
        number: number.to_owned(),
        name: name.to_owned(),
        kind,
        at: Point::grid(at.0, at.1),
        direction,
        length: length * GRID,
        hide_name: true,
        hide_number: false,
        style: Default::default(),
    }
}

pub fn provenance() -> Provenance {
    Provenance {
        source: SOURCE.to_owned(),
        author: AUTHOR.to_owned(),
        license: LICENSE.to_owned(),
        reviewed: false,
        changes: Vec::new(),
    }
}

/// Everything but the drawing of a built-in symbol.
pub struct Meta<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub category: &'a str,
    pub prefix: &'a str,
    pub value: &'a str,
}

pub fn symbol(meta: Meta<'_>, graphics: Vec<Graphic>, pins: Vec<PinDef>) -> SymbolDef {
    SymbolDef {
        units: Vec::new(),
        id: meta.id.to_owned(),
        name: meta.name.to_owned(),
        category: meta.category.to_owned(),
        kind: SymbolKind::Part,
        reference_prefix: meta.prefix.to_owned(),
        default_value: meta.value.to_owned(),
        description: String::new(),
        graphics,
        pins,
        part: PartInfo::default(),
        provenance: provenance(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinSide {
    Left,
    Right,
}

/// One pin in the description of a custom part.
#[derive(Debug, Clone, Deserialize)]
pub struct SpecPin {
    pub number: String,
    pub name: String,
    pub kind: PinKind,
    pub side: PinSide,
}

/// A user's description of a rectangular part.
#[derive(Debug, Clone, Deserialize)]
pub struct CustomPartSpec {
    pub id: String,
    pub name: String,
    pub category: String,
    pub reference_prefix: String,
    pub value: String,
    pub pins: Vec<SpecPin>,
    #[serde(default)]
    pub provenance: Option<Provenance>,
}

/// A symbol the user drew: graphics and pins in symbol space.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, serde::Serialize)]
pub struct DrawnSymbol {
    pub graphics: Vec<Graphic>,
    pub pins: Vec<PinDef>,
}

/// Why a drawn symbol is refused; the interface translates the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrawnError {
    NoPins,
    TooMany,
    /// A pin without number, a number used twice, or a name that is too long.
    BadPin(String),
    /// A pin's connection point is not on the grid, so wires would miss it.
    PinOffGrid(String),
    /// A coordinate, size or text out of range.
    BadGraphic(usize),
}

/// Largest distance from the origin, in grid units (127 mm).
const DRAWN_REACH: i64 = 100;
const MAX_GRAPHICS: usize = 500;
const MAX_POINTS: usize = 200;
const MAX_DRAWN_PINS: usize = 400;

/// Checks a drawn symbol before it replaces the box.
pub fn check_drawn(symbol: &DrawnSymbol) -> Result<(), DrawnError> {
    if symbol.pins.is_empty() {
        return Err(DrawnError::NoPins);
    }
    if symbol.pins.len() > MAX_DRAWN_PINS || symbol.graphics.len() > MAX_GRAPHICS {
        return Err(DrawnError::TooMany);
    }
    let reach = DRAWN_REACH * GRID;
    let inside = |p: &Point| p.x.abs() <= reach && p.y.abs() <= reach;
    let mut numbers = std::collections::HashSet::new();
    for pin in &symbol.pins {
        let number = pin.number.trim();
        if number.is_empty()
            || number.chars().count() > 16
            || pin.name.chars().count() > 40
            || pin.name.chars().any(char::is_control)
            || number.chars().any(char::is_control)
            || !numbers.insert(number.to_owned())
            || !(0..=10 * GRID).contains(&pin.length)
            || !inside(&pin.at)
        {
            return Err(DrawnError::BadPin(pin.number.clone()));
        }
        if pin.at.x % GRID != 0 || pin.at.y % GRID != 0 {
            return Err(DrawnError::PinOffGrid(pin.number.clone()));
        }
    }
    for (index, graphic) in symbol.graphics.iter().enumerate() {
        let ok = match graphic {
            Graphic::Line { points } => {
                (2..=MAX_POINTS).contains(&points.len()) && points.iter().all(inside)
            }
            Graphic::Polygon { points, .. } => {
                (3..=MAX_POINTS).contains(&points.len()) && points.iter().all(inside)
            }
            Graphic::Rect { a, b } => inside(a) && inside(b) && a.x != b.x && a.y != b.y,
            Graphic::Circle { center, radius, .. } => {
                inside(center) && (1..=reach).contains(radius)
            }
            Graphic::Arc {
                center,
                radius,
                start_deg,
                end_deg,
            } => {
                inside(center)
                    && (1..=reach).contains(radius)
                    && (-720..=720).contains(start_deg)
                    && (-720..=720).contains(end_deg)
                    && start_deg != end_deg
            }
            Graphic::Text { at, text, size } => {
                let text = text.trim();
                inside(at)
                    && !text.is_empty()
                    && text.chars().count() <= 100
                    && !text.chars().any(char::is_control)
                    && (1..=10 * GRID).contains(size)
            }
        };
        if !ok {
            return Err(DrawnError::BadGraphic(index));
        }
    }
    Ok(())
}

/// The whole symbol from its units: beside each other, with four grid steps
/// between them. A pin that several units show is drawn once.
pub fn compose_units(units: &[SymbolUnit]) -> DrawnSymbol {
    let mut whole = DrawnSymbol {
        graphics: Vec::new(),
        pins: Vec::new(),
    };
    let mut right: Option<i64> = None;
    for unit in units {
        let mut xs: Vec<i64> = unit.pins.iter().map(|pin| pin.at.x).collect();
        for graphic in &unit.graphics {
            match graphic {
                Graphic::Line { points } | Graphic::Polygon { points, .. } => {
                    xs.extend(points.iter().map(|p| p.x));
                }
                Graphic::Rect { a, b } => xs.extend([a.x, b.x]),
                Graphic::Circle { center, radius, .. } | Graphic::Arc { center, radius, .. } => {
                    xs.extend([center.x - radius, center.x + radius]);
                }
                Graphic::Text { at, .. } => xs.push(at.x),
            }
        }
        let low = xs.iter().copied().min().unwrap_or(0).div_euclid(GRID);
        let high = -(-xs.iter().copied().max().unwrap_or(0)).div_euclid(GRID);
        let shift = right.map_or(0, |right| right + 4 - low);
        right = Some(high + shift);
        let by = Point::new(shift * GRID, 0);
        for pin in &unit.pins {
            if whole.pins.iter().all(|known| known.number != pin.number) {
                whole.pins.push(PinDef {
                    at: pin.at.offset(by),
                    ..pin.clone()
                });
            }
        }
        for graphic in &unit.graphics {
            let mut graphic = graphic.clone();
            match &mut graphic {
                Graphic::Line { points } | Graphic::Polygon { points, .. } => {
                    for point in points {
                        *point = point.offset(by);
                    }
                }
                Graphic::Rect { a, b } => {
                    *a = a.offset(by);
                    *b = b.offset(by);
                }
                Graphic::Circle { center, .. } | Graphic::Arc { center, .. } => {
                    *center = center.offset(by);
                }
                Graphic::Text { at, .. } => *at = at.offset(by),
            }
            whole.graphics.push(graphic);
        }
    }
    whole
}

/// Draws a part as a box with pins on the left and right side.
pub fn rectangular_part(spec: &CustomPartSpec) -> SymbolDef {
    let (left, right): (Vec<&SpecPin>, Vec<&SpecPin>) =
        spec.pins.iter().partition(|pin| pin.side == PinSide::Left);
    let rows = left.len().max(right.len()).max(1) as i64;
    let half_width = rows.clamp(4, 6) * 2;
    // Pins sit on even grid lines so that they line up with other parts.
    let top = -rows + 1;
    let place = |row: usize| top + 2 * row as i64;
    let mut pins = Vec::with_capacity(spec.pins.len());
    let mut add = |list: &[&SpecPin], x: i64, direction: PinDirection| {
        for (row, definition) in list.iter().enumerate() {
            pins.push(PinDef {
                number: definition.number.clone(),
                name: definition.name.clone(),
                kind: definition.kind,
                at: Point::grid(x, place(row)),
                direction,
                length: 3 * GRID,
                hide_name: false,
                hide_number: false,
                style: Default::default(),
            });
        }
    };
    add(&left, -half_width - 3, PinDirection::Right);
    add(&right, half_width + 3, PinDirection::Left);
    let bottom = top + 2 * (rows - 1);
    let graphics = vec![Graphic::Rect {
        a: Point::grid(-half_width, top - 2),
        b: Point::grid(half_width, bottom + 2),
    }];
    SymbolDef {
        units: Vec::new(),
        id: spec.id.clone(),
        name: spec.name.clone(),
        category: spec.category.clone(),
        kind: SymbolKind::Part,
        reference_prefix: spec.reference_prefix.clone(),
        default_value: spec.value.clone(),
        description: String::new(),
        graphics,
        pins,
        part: PartInfo::default(),
        provenance: spec.provenance.clone().unwrap_or_else(provenance),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn unit(name: &str, pins: &[(&str, i64, i64)], half: i64) -> SymbolUnit {
        let pins: Vec<serde_json::Value> = pins
            .iter()
            .map(|(number, x, y)| {
                serde_json::json!({"number": number, "name": "", "kind": "passive",
                    "at": Point::grid(*x, *y), "direction": "left", "length": GRID})
            })
            .collect();
        SymbolUnit {
            name: name.to_owned(),
            swap_group: None,
            graphics: vec![Graphic::Rect {
                a: Point::grid(-half, -2),
                b: Point::grid(half, 2),
            }],
            pins: serde_json::from_value(pins.into()).unwrap(),
            alternate: None,
        }
    }

    #[test]
    fn units_stand_beside_each_other_and_a_shared_pin_is_drawn_once() {
        let whole = compose_units(&[
            unit("A", &[("1", -4, 0), ("9", 0, -4)], 3),
            unit("B", &[("2", -6, 0), ("9", 0, -4)], 5),
        ]);
        let numbers: Vec<&str> = whole.pins.iter().map(|pin| pin.number.as_str()).collect();
        assert_eq!(numbers, ["1", "9", "2"]);
        // The first unit ends at 3, the second begins four steps later.
        assert_eq!(whole.pins[2].at, Point::grid(7, 0));
        assert_eq!(whole.graphics.len(), 2);
        assert!(whole.pins.iter().all(|pin| pin.at.x % GRID == 0));
    }
}
