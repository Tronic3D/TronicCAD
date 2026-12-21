//! EasyEDA Standard schematics to TronicCAD schematics.
//!
//! A schematic file holds one sheet (`docType` 1) or several (`docType` 5,
//! each sheet under `schematics`). Parts carry their symbols in the file,
//! drawn at their place on the sheet. Each symbol is turned back into the
//! part's own frame with TronicCAD's placement, so that its pins land exactly
//! where EasyEDA has them. Net labels and net flags join across all sheets,
//! as in EasyEDA, so they become global labels and supply ports.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::Value;
use tronic_schematic::{
    geometry::place, Component, Graphic, Label, LabelKind, Marker, PartInfo, PinDef, PinDirection,
    PinKind, Point, Provenance, Rotation, Schematic, Segment, Sheet, SymbolDef, SymbolKind,
    SymbolUnit,
};

use crate::board::{attributes, number, right_angle, rotation_of, Units, SAME};
use crate::path::points;
use crate::{DocumentKind, EasyedaError, Notes};

/// Text height of symbol texts; the file gives a font size, not a height.
const TEXT_SIZE: i64 = 1_270_000;
/// The prefix of EasyEDA's net flags, as in `part_netLabel_gnD`.
const FLAG_PREFIX: &str = "part_netLabel_";

#[derive(Debug)]
pub struct SchematicImport {
    pub schematic: Schematic,
    pub notes: Notes,
}

/// A pin as EasyEDA places it, for checking an import against its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePin {
    pub reference: String,
    pub number: String,
    /// Position on the sheet in nanometres, after the origin is moved.
    pub at: Point,
}

/// The sheets of a schematic file: name and sheet document (`head`, `shape`).
fn sheets(json: &Value) -> Result<Vec<(String, Value)>, EasyedaError> {
    if let Some(list) = json.get("schematics").and_then(Value::as_array) {
        let mut out = Vec::new();
        for (index, entry) in list.iter().enumerate() {
            let data = match &entry["dataStr"] {
                Value::String(text) => serde_json::from_str(text)
                    .map_err(|error| EasyedaError::NotEasyeda(error.to_string()))?,
                Value::Object(_) => entry["dataStr"].clone(),
                _ => return Err(EasyedaError::NotEasyeda("sheet without data".to_owned())),
            };
            let name = entry["title"]
                .as_str()
                .map(str::trim)
                .filter(|title| !title.is_empty())
                .map_or_else(|| (index + 1).to_string(), str::to_owned);
            out.push((name, data));
        }
        if out.is_empty() {
            return Err(EasyedaError::NotEasyeda("no sheets".to_owned()));
        }
        return Ok(out);
    }
    let name = json["title"]
        .as_str()
        .or_else(|| json["head"]["title"].as_str())
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .unwrap_or("1")
        .to_owned();
    Ok(vec![(name, json.clone())])
}

fn shape_lines(sheet: &Value) -> Vec<&str> {
    sheet["shape"]
        .as_array()
        .map(|shapes| shapes.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

/// Pairs of numbers, `x y x y …`.
fn pairs(text: &str) -> Vec<[f64; 2]> {
    let values: Vec<f64> = text
        .split([' ', ','])
        .filter(|v| !v.is_empty())
        .filter_map(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .collect();
    values.as_chunks::<2>().0.to_vec()
}

/// A path with several `M` pieces, as separate point lists.
fn path_pieces(path: &str) -> Vec<Vec<[f64; 2]>> {
    let mut pieces = Vec::new();
    let mut start = 0;
    let bytes = path.as_bytes();
    for index in 1..=bytes.len() {
        if index == bytes.len() || matches!(bytes[index], b'M' | b'm') {
            if let Some(points) = points(&path[start..index]) {
                pieces.push(points);
            }
            start = index;
        }
    }
    pieces
}

/// Where a pin connects: the second group of its fields. The first group
/// holds a position too, which EasyEDA does not keep up to date.
fn connection(segments: &[Vec<&str>]) -> Option<[f64; 2]> {
    let at = segments.get(1)?;
    Some([number(at.first().copied())?, number(at.get(1).copied())?])
}

/// Both ends of a pin's line, `M x y h d`, `M x y v d` or `M x y L x y`.
fn pin_line(path: &str) -> Option<([f64; 2], [f64; 2])> {
    let tokens: Vec<&str> = path
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .flat_map(|token| {
            // "M145" and "h-20" are written without a space, too.
            let split = token
                .char_indices()
                .find(|(_, c)| c.is_ascii_alphabetic())
                .filter(|(index, _)| *index == 0 && token.len() > 1);
            match split {
                Some(_) => vec![&token[..1], &token[1..]],
                None => vec![token],
            }
        })
        .collect();
    let value = |index: usize| -> Option<f64> {
        tokens
            .get(index)?
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
    };
    if !tokens.first()?.eq_ignore_ascii_case("M") {
        return None;
    }
    let start = [value(1)?, value(2)?];
    let end = match *tokens.get(3)? {
        "h" => [start[0] + value(4)?, start[1]],
        "v" => [start[0], start[1] + value(4)?],
        "H" => [value(4)?, start[1]],
        "V" => [start[0], value(4)?],
        "L" | "l" => [value(4)?, value(5)?],
        _ => return None,
    };
    Some((start, end))
}

/// The position of a sheet point in a part's own frame: the inverse of
/// TronicCAD's placement without mirror.
fn unplace(p: Point, at: Point, rotation: Rotation) -> Point {
    rotation.negated().apply(Point::new(p.x - at.x, p.y - at.y))
}

/// EasyEDA turns counter-clockwise on screen, TronicCAD clockwise.
fn rotation(degrees: f64) -> Rotation {
    rotation_of(-(degrees / 90.0).round() as i64)
}

fn direction(from: Point, to: Point) -> PinDirection {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    if dx.abs() >= dy.abs() {
        if dx < 0 {
            PinDirection::Left
        } else {
            PinDirection::Right
        }
    } else if dy < 0 {
        PinDirection::Up
    } else {
        PinDirection::Down
    }
}

fn pin_kind(electric: &str) -> PinKind {
    match electric {
        "1" => PinKind::Input,
        "2" => PinKind::Output,
        "3" => PinKind::Bidirectional,
        "4" => PinKind::PowerIn,
        _ => PinKind::Passive,
    }
}

fn filled(fill: Option<&&str>) -> bool {
    fill.is_some_and(|fill| {
        let fill = fill.trim();
        !fill.is_empty() && !fill.eq_ignore_ascii_case("none") && fill != "transparent"
    })
}

fn graphic_points(graphic: &Graphic) -> Vec<Point> {
    match graphic {
        Graphic::Line { points } | Graphic::Polygon { points, .. } => points.clone(),
        Graphic::Rect { a, b } => vec![*a, *b],
        Graphic::Circle { center, radius, .. } | Graphic::Arc { center, radius, .. } => {
            vec![*center, Point::new(*radius, 0)]
        }
        Graphic::Text { at, .. } => vec![*at],
    }
}

fn close(a: &[Point], b: &[Point]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, q)| (p.x - q.x).abs() <= SAME && (p.y - q.y).abs() <= SAME)
}

/// Copies of a symbol are the same if their pins agree exactly and their
/// drawings within the rounding of the file. A line may be drawn either way.
fn same_symbol(a: &SymbolDef, b: &SymbolDef) -> bool {
    a.pins == b.pins
        && a.graphics.len() == b.graphics.len()
        && a.graphics.iter().zip(&b.graphics).all(|(a, b)| {
            let (pa, mut pb) = (graphic_points(a), graphic_points(b));
            if std::mem::discriminant(a) != std::mem::discriminant(b) {
                return false;
            }
            if close(&pa, &pb) {
                return true;
            }
            pb.reverse();
            matches!(a, Graphic::Line { .. }) && close(&pa, &pb)
        })
}

/// A turn and a mirror of a symbol's own frame, as TronicCAD places parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Orientation {
    turn: Rotation,
    mirror: bool,
}

const ORIENTATIONS: [Orientation; 8] = {
    let turns = [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270];
    let mut out = [Orientation {
        turn: Rotation::R0,
        mirror: false,
    }; 8];
    let mut i = 0;
    while i < 8 {
        out[i] = Orientation {
            turn: turns[i % 4],
            mirror: i >= 4,
        };
        i += 1;
    }
    out
};

fn orient(p: Point, o: Orientation) -> Point {
    place(p, Point::new(0, 0), o.turn, o.mirror)
}

/// A symbol turned and mirrored in its own frame.
fn oriented(symbol: &SymbolDef, o: Orientation) -> SymbolDef {
    let mut out = symbol.clone();
    for pin in &mut out.pins {
        let toward = match pin.direction {
            PinDirection::Left => Point::new(-1, 0),
            PinDirection::Right => Point::new(1, 0),
            PinDirection::Up => Point::new(0, -1),
            PinDirection::Down => Point::new(0, 1),
        };
        pin.at = orient(pin.at, o);
        pin.direction = direction(Point::new(0, 0), orient(toward, o));
    }
    for graphic in &mut out.graphics {
        match graphic {
            Graphic::Line { points } | Graphic::Polygon { points, .. } => {
                points.iter_mut().for_each(|p| *p = orient(*p, o));
            }
            Graphic::Rect { a, b } => {
                let (p, q) = (orient(*a, o), orient(*b, o));
                *a = Point::new(p.x.min(q.x), p.y.min(q.y));
                *b = Point::new(p.x.max(q.x), p.y.max(q.y));
            }
            Graphic::Circle { center, .. } | Graphic::Arc { center, .. } => {
                *center = orient(*center, o);
            }
            Graphic::Text { at, .. } => *at = orient(*at, o),
        }
    }
    out
}

/// Two turns one after the other.
fn compose(first: Rotation, then: Rotation) -> Rotation {
    let steps = match then {
        Rotation::R0 => 0,
        Rotation::R90 => 1,
        Rotation::R180 => 2,
        Rotation::R270 => 3,
    };
    (0..steps).fold(first, |turn, _| turn.clockwise())
}

struct Builder {
    doc: Schematic,
    notes: Notes,
    file: String,
    /// Supply ports so far, for their references.
    supplies: usize,
    source: Vec<SourcePin>,
}

impl Builder {
    fn id(&mut self) -> u64 {
        let id = self.doc.next_id;
        self.doc.next_id += 1;
        id
    }

    fn sheet_mut(&mut self, index: usize) -> &mut Sheet {
        Arc::make_mut(&mut self.doc.sheets[index])
    }

    /// Stores a symbol, or finds a stored one of the same name that it is a
    /// turned or mirrored copy of: EasyEDA keeps no mirror flag but stores
    /// a flipped part flipped. Returns the symbol and how the stored one is
    /// turned to give this one. A differing one gets an id of its own.
    fn define(&mut self, base: String, mut definition: SymbolDef) -> (String, Orientation) {
        let mut id = base.clone();
        let mut n = 1;
        while let Some(existing) = self.doc.symbols.get(&id) {
            if let Some(o) = ORIENTATIONS
                .iter()
                .find(|o| same_symbol(&oriented(existing, **o), &definition))
            {
                return (id, *o);
            }
            n += 1;
            id = format!("{base}#{n}");
        }
        if n > 1 {
            self.notes.add("schematicSymbolVariant");
        }
        definition.id.clone_from(&id);
        self.doc.symbols.insert(id.clone(), Arc::new(definition));
        (id, ORIENTATIONS[0])
    }

    /// The drawing of a symbol shape, in the part's own frame.
    fn graphic(
        &mut self,
        f: &[&str],
        frame: &dyn Fn([f64; 2]) -> Point,
        units: Units,
    ) -> Vec<Graphic> {
        let line = |corners: &[[f64; 2]]| corners.iter().map(|&p| frame(p)).collect::<Vec<_>>();
        match f.first().copied() {
            Some("PL") => {
                let corners = pairs(f.get(1).copied().unwrap_or(""));
                (corners.len() >= 2)
                    .then(|| Graphic::Line {
                        points: line(&corners),
                    })
                    .into_iter()
                    .collect()
            }
            Some("PG") => {
                let corners = pairs(f.get(1).copied().unwrap_or(""));
                (corners.len() >= 3)
                    .then(|| Graphic::Polygon {
                        points: line(&corners),
                        filled: filled(f.get(5)),
                    })
                    .into_iter()
                    .collect()
            }
            Some("R") => {
                let read = |i: usize| number(f.get(i).copied());
                let (Some(x), Some(y), Some(w), Some(h)) = (read(1), read(2), read(5), read(6))
                else {
                    return Vec::new();
                };
                // A turned rectangle stays a rectangle: its corners are turned.
                let (a, b) = (frame([x, y]), frame([x + w, y + h]));
                vec![Graphic::Rect {
                    a: Point::new(a.x.min(b.x), a.y.min(b.y)),
                    b: Point::new(a.x.max(b.x), a.y.max(b.y)),
                }]
            }
            Some("E") => {
                let read = |i: usize| number(f.get(i).copied());
                let (Some(cx), Some(cy), Some(rx), Some(ry)) = (read(1), read(2), read(3), read(4))
                else {
                    return Vec::new();
                };
                if (rx - ry).abs() < 0.01 {
                    vec![Graphic::Circle {
                        center: frame([cx, cy]),
                        radius: units.length(rx),
                        filled: filled(f.get(8)),
                    }]
                } else {
                    let corners: Vec<[f64; 2]> = (0..36)
                        .map(|step| {
                            let angle = f64::from(step) * 10f64.to_radians();
                            [cx + rx * angle.cos(), cy + ry * angle.sin()]
                        })
                        .collect();
                    vec![Graphic::Polygon {
                        points: line(&corners),
                        filled: filled(f.get(8)),
                    }]
                }
            }
            Some("A") | Some("PT") => {
                let fill = if f.first() == Some(&"PT") {
                    f.get(5)
                } else {
                    f.get(6)
                };
                path_pieces(f.get(1).copied().unwrap_or(""))
                    .into_iter()
                    .filter(|piece| piece.len() >= 2)
                    .map(|piece| {
                        if filled(fill) && piece.len() >= 3 {
                            Graphic::Polygon {
                                points: line(&piece),
                                filled: true,
                            }
                        } else {
                            Graphic::Line {
                                points: line(&piece),
                            }
                        }
                    })
                    .collect()
            }
            Some("T") => {
                let (Some(x), Some(y)) = (number(f.get(2).copied()), number(f.get(3).copied()))
                else {
                    return Vec::new();
                };
                let text = f.get(12).copied().unwrap_or("").trim();
                let visible = f.get(13).copied() != Some("0");
                (visible && !text.is_empty())
                    .then(|| Graphic::Text {
                        at: frame([x, y]),
                        text: text.to_owned(),
                        size: TEXT_SIZE,
                    })
                    .into_iter()
                    .collect()
            }
            Some("I") => {
                self.notes.add("schematicImage");
                Vec::new()
            }
            _ => {
                self.notes.add("schematicUnknownShape");
                Vec::new()
            }
        }
    }

    /// A pin, in the part's own frame.
    fn pin(&mut self, line: &str, frame: &dyn Fn([f64; 2]) -> Point) -> Option<PinDef> {
        let segments: Vec<Vec<&str>> = line.split("^^").map(|s| s.split('~').collect()).collect();
        let head = segments.first()?;
        let connection = connection(&segments)?;
        let field = |segment: usize, index: usize| -> &str {
            segments
                .get(segment)
                .and_then(|s| s.get(index))
                .copied()
                .unwrap_or("")
                .trim()
        };
        let number = Some(field(4, 4))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| head.get(3).copied().unwrap_or("").trim())
            .to_owned();
        if number.is_empty() {
            return None;
        }
        let at = frame(connection);
        // The far end of the line is where the pin meets the body.
        let body = pin_line(field(2, 0)).map_or(at, |(start, end)| {
            let (start, end) = (frame(start), frame(end));
            let distance = |p: Point| (p.x - at.x).abs() + (p.y - at.y).abs();
            if distance(start) >= distance(end) {
                start
            } else {
                end
            }
        });
        let length = ((body.x - at.x) as f64)
            .hypot((body.y - at.y) as f64)
            .round() as i64;
        Some(PinDef {
            number,
            name: field(3, 4).to_owned(),
            kind: pin_kind(head.get(2).copied().unwrap_or("")),
            at,
            direction: if length > 0 {
                direction(at, body)
            } else {
                PinDirection::Right
            },
            length,
            hide_name: field(3, 0) != "1",
            hide_number: field(4, 0) != "1",
            style: Default::default(),
        })
    }

    fn part(&mut self, sheet: usize, line: &str, units: Units) {
        let mut shapes = line.split("#@$");
        let head: Vec<&str> = shapes.next().unwrap_or("").split('~').collect();
        let (Some(x), Some(y)) = (number(head.get(1).copied()), number(head.get(2).copied()))
        else {
            self.notes.add("schematicPartUnreadable");
            return;
        };
        let attrs = attributes(head.get(3).copied().unwrap_or(""));
        let degrees = number(head.get(4).copied()).unwrap_or(0.0);
        if !right_angle(degrees) {
            self.notes.add("schematicPartAngle");
        }
        let rotation = rotation(degrees);
        let at = units.point([x, y]);
        let frame = move |p: [f64; 2]| unplace(units.point(p), at, rotation);
        let shapes: Vec<&str> = shapes.collect();
        let text = |kind: &str| {
            shapes
                .iter()
                .map(|s| s.split('~').collect::<Vec<_>>())
                .find(|f| f.first() == Some(&"T") && f.get(1) == Some(&kind))
                .and_then(|f| f.get(12).map(|t| t.trim().to_owned()))
                .filter(|t| !t.is_empty())
        };
        let mut pins = Vec::new();
        let mut graphics = Vec::new();
        for shape in &shapes {
            let f: Vec<&str> = shape.split('~').collect();
            match f.first().copied() {
                Some("P") => match self.pin(shape, &frame) {
                    Some(pin) => pins.push(pin),
                    None => self.notes.add("schematicPinUnreadable"),
                },
                // Name and reference are the part's own texts.
                Some("T") if matches!(f.get(1).copied(), Some("N" | "P")) => {}
                _ => graphics.extend(self.graphic(&f, &frame, units)),
            }
        }
        if pins.is_empty() {
            // Drawing frames and logos are parts without pins.
            self.notes.add("schematicNoPins");
            return;
        }
        let mut numbers = std::collections::HashSet::new();
        for pin in &mut pins {
            if !numbers.insert(pin.number.clone()) {
                self.notes.add("schematicPinRepeated");
                let mut n = 2;
                while numbers.contains(&format!("{}#{n}", pin.number)) {
                    n += 1;
                }
                pin.number = format!("{}#{n}", pin.number);
                numbers.insert(pin.number.clone());
            }
        }
        let reference = text("P").unwrap_or_else(|| {
            attrs
                .get("pre")
                .or_else(|| attrs.get("spicePre"))
                .map(|p| p.replace('?', ""))
                .unwrap_or_default()
        });
        let value = text("N").unwrap_or_default();
        let prefix: String = attrs
            .get("spicePre")
            .filter(|p| !p.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| {
                reference
                    .chars()
                    .take_while(char::is_ascii_alphabetic)
                    .collect()
            });
        let name = attrs
            .get("spiceSymbolName")
            .filter(|n| !n.trim().is_empty())
            .cloned()
            .or_else(|| (!value.is_empty()).then(|| value.clone()))
            .or_else(|| attrs.get("package").cloned())
            .unwrap_or_else(|| prefix.clone());
        let known = |key: &str| {
            attrs
                .get(key)
                .map(|v| v.trim())
                .filter(|v| !v.is_empty() && *v != "undefined" && *v != "?")
                .map(str::to_owned)
        };
        let definition = SymbolDef {
            units: Vec::new(),
            id: String::new(),
            name: name.clone(),
            category: "easyeda".to_owned(),
            kind: SymbolKind::Part,
            reference_prefix: if prefix.is_empty() {
                "U".to_owned()
            } else {
                prefix
            },
            default_value: value.clone(),
            description: String::new(),
            graphics,
            pins,
            part: PartInfo {
                manufacturer: known("Manufacturer"),
                part_number: known("Manufacturer Part"),
                ..PartInfo::default()
            },
            provenance: self.provenance(),
        };
        let (symbol, o) = self.define(format!("easyeda:{name}"), definition);
        let id = self.id();
        let component = Component {
            reference_at: None,
            value_at: None,
            unit: None,
            alternate: false,
            id,
            symbol,
            reference,
            value,
            at,
            rotation: compose(rotation, o.turn),
            mirror: o.mirror,
            footprint: None,
            datasheet: None,
            manufacturer: None,
            part_number: None,
        };
        let placed: Vec<SourcePin> = shapes
            .iter()
            .filter(|s| s.starts_with("P~"))
            .filter_map(|s| {
                let segments: Vec<Vec<&str>> =
                    s.split("^^").map(|s| s.split('~').collect()).collect();
                let head = segments.first()?;
                let at = units.point(connection(&segments)?);
                let shown = segments.get(4).and_then(|s| s.get(4)).map(|n| n.trim());
                let number = shown
                    .filter(|n| !n.is_empty())
                    .or_else(|| head.get(3).map(|n| n.trim()))?
                    .to_owned();
                Some(SourcePin {
                    reference: component.reference.clone(),
                    number,
                    at,
                })
            })
            .collect();
        self.source.extend(placed);
        self.sheet_mut(sheet).components.push(component);
    }

    /// Parts such as U1.1 and U1.2 are the units of one part, U1. Each keeps
    /// its place and drawing; their symbols become the units of one symbol.
    /// Where a unit stands twice they stay parts of their own.
    fn join_sub_parts(&mut self) {
        let mut parts: BTreeMap<String, BTreeMap<u32, Vec<Component>>> = BTreeMap::new();
        for component in self.doc.sheets.iter().flat_map(|sheet| &sheet.components) {
            if let Some((base, unit)) = sub_part(&component.reference) {
                let units = parts.entry(base.to_owned()).or_default();
                units.entry(unit).or_default().push(component.clone());
            }
        }
        let whole: std::collections::HashSet<String> = self
            .doc
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.components)
            .map(|component| component.reference.clone())
            .collect();
        // The parts with most units first: one with fewer takes their symbol.
        let mut parts: Vec<(String, BTreeMap<u32, Vec<Component>>)> = parts.into_iter().collect();
        parts.sort_by_key(|(_, units)| std::cmp::Reverse(units.len()));
        let mut known: Vec<(BTreeMap<u32, String>, String)> = Vec::new();
        // The new symbol and unit of each component.
        let mut changed: BTreeMap<u64, (String, String, String)> = BTreeMap::new();
        for (base, units) in parts {
            if whole.contains(&base) || units.values().any(|placed| placed.len() > 1) {
                self.notes.add("schematicSubPart");
                continue;
            }
            let symbols: BTreeMap<u32, String> = units
                .iter()
                .flat_map(|(unit, placed)| placed.iter().map(|c| (*unit, c.symbol.clone())))
                .collect();
            let fits = known.iter().find(|(other, _)| {
                symbols
                    .iter()
                    .all(|(unit, symbol)| other.get(unit) == Some(symbol))
            });
            let id = match fits {
                Some((_, id)) => id.clone(),
                None => {
                    let id = self.join_symbols(&symbols);
                    known.push((symbols, id.clone()));
                    id
                }
            };
            for (unit, placed) in units {
                for component in placed {
                    changed.insert(component.id, (base.clone(), id.clone(), unit.to_string()));
                }
            }
        }
        if changed.is_empty() {
            return;
        }
        for sheet in &mut self.doc.sheets {
            for component in &mut Arc::make_mut(sheet).components {
                if let Some((base, symbol, unit)) = changed.remove(&component.id) {
                    for pin in &mut self.source {
                        if pin.reference == component.reference {
                            pin.reference.clone_from(&base);
                        }
                    }
                    component.reference = base;
                    component.symbol = symbol;
                    component.unit = Some(unit);
                }
            }
        }
        let used: std::collections::HashSet<&String> = self
            .doc
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.components)
            .map(|component| &component.symbol)
            .collect();
        let unused: Vec<String> = self
            .doc
            .symbols
            .keys()
            .filter(|id| !used.contains(id))
            .cloned()
            .collect();
        for id in unused {
            self.doc.symbols.remove(&id);
        }
    }

    /// One symbol with these as its units.
    fn join_symbols(&mut self, symbols: &BTreeMap<u32, String>) -> String {
        let units: Vec<SymbolUnit> = symbols
            .iter()
            .filter_map(|(unit, id)| {
                let symbol = self.doc.symbols.get(id)?;
                Some(SymbolUnit {
                    name: unit.to_string(),
                    swap_group: None,
                    graphics: symbol.graphics.clone(),
                    pins: symbol.pins.clone(),
                    alternate: None,
                })
            })
            .collect();
        let first = symbols.values().next().cloned().unwrap_or_default();
        let base = format!("{first}:units");
        let mut id = base.clone();
        let mut n = 1;
        while self.doc.symbols.contains_key(&id) {
            n += 1;
            id = format!("{base}#{n}");
        }
        if let Some(symbol) = self.doc.symbols.get(&first) {
            let drawn = tronic_library::compose_units(&units);
            let joined = SymbolDef {
                id: id.clone(),
                graphics: drawn.graphics,
                pins: drawn.pins,
                units,
                ..symbol.as_ref().clone()
            };
            self.doc.symbols.insert(id.clone(), Arc::new(joined));
        }
        id
    }

    fn provenance(&self) -> Provenance {
        Provenance {
            source: format!("EasyEDA schematic {}", self.file),
            author: String::new(),
            license: "From the imported project".to_owned(),
            reviewed: false,
            changes: Vec::new(),
        }
    }

    /// A net flag: a supply symbol such as GND or VCC, or a net port.
    fn flag(&mut self, sheet: usize, line: &str, units: Units) {
        let segments: Vec<Vec<&str>> = line.split("^^").map(|s| s.split('~').collect()).collect();
        let head = segments.first().cloned().unwrap_or_default();
        let kind = head.get(1).copied().unwrap_or("");
        let pin = segments
            .get(1)
            .and_then(|s| Some([number(s.first().copied())?, number(s.get(1).copied())?]));
        let name = segments
            .get(2)
            .and_then(|s| s.first())
            .map(|n| n.trim().to_owned())
            .unwrap_or_default();
        let Some(pin) = pin.filter(|_| !name.is_empty()) else {
            self.notes.add("schematicFlagUnreadable");
            return;
        };
        let at = units.point(pin);
        let degrees = number(head.get(4).copied()).unwrap_or(0.0);
        let rotation = rotation(degrees);
        let kind = kind.strip_prefix(FLAG_PREFIX).unwrap_or(kind);
        if kind.eq_ignore_ascii_case("netPort") || kind.is_empty() {
            let id = self.id();
            self.sheet_mut(sheet).labels.push(Label {
                id,
                at,
                name,
                kind: LabelKind::Global,
                rotation,
            });
            self.notes.add("schematicNetPort");
            return;
        }
        let frame = move |p: [f64; 2]| unplace(units.point(p), at, rotation);
        let mut graphics = Vec::new();
        for segment in segments.iter().skip(3) {
            graphics.extend(self.graphic(segment, &frame, units));
        }
        // The pin points into the drawing.
        let drawn: Vec<Point> = graphics.iter().flat_map(graphic_points).collect();
        let centre = if drawn.is_empty() {
            Point::new(0, 1)
        } else {
            let n = drawn.len() as i64;
            Point::new(
                drawn.iter().map(|p| p.x).sum::<i64>() / n,
                drawn.iter().map(|p| p.y).sum::<i64>() / n,
            )
        };
        let definition = SymbolDef {
            units: Vec::new(),
            id: String::new(),
            name: kind.to_owned(),
            category: "supply".to_owned(),
            kind: SymbolKind::SupplyPort,
            reference_prefix: "#PWR".to_owned(),
            default_value: name.clone(),
            description: String::new(),
            graphics,
            pins: vec![PinDef {
                number: "1".to_owned(),
                // The net is the part's value; the pin is named after the
                // flag, so that flags of other nets share the symbol.
                name: kind.to_owned(),
                kind: PinKind::SupplyPort,
                at: Point::new(0, 0),
                direction: direction(Point::new(0, 0), centre),
                length: 0,
                hide_name: true,
                hide_number: true,
                style: Default::default(),
            }],
            part: PartInfo::default(),
            provenance: self.provenance(),
        };
        let (symbol, o) = self.define(format!("easyeda:flag:{kind}"), definition);
        self.supplies += 1;
        let reference = format!("#PWR{:02}", self.supplies);
        let id = self.id();
        self.sheet_mut(sheet).components.push(Component {
            reference_at: None,
            value_at: None,
            unit: None,
            alternate: false,
            id,
            symbol,
            reference,
            value: name,
            at,
            rotation: compose(rotation, o.turn),
            mirror: o.mirror,
            footprint: None,
            datasheet: None,
            manufacturer: None,
            part_number: None,
        });
        self.notes.add("powerSymbol");
    }

    /// Wires or buses; slanted pieces become an L of straight ones.
    fn wire(&mut self, sheet: usize, f: &[&str], units: Units, bus: bool) {
        let corners: Vec<Point> = pairs(f.get(1).copied().unwrap_or(""))
            .into_iter()
            .map(|p| units.point(p))
            .collect();
        if corners.len() < 2 {
            self.notes.add("schematicWireUnreadable");
            return;
        }
        let mut pieces = Vec::new();
        for pair in corners.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a == b {
                continue;
            }
            if a.x == b.x || a.y == b.y {
                pieces.push((a, b));
            } else {
                self.notes.add("slantedWire");
                let corner = Point::new(b.x, a.y);
                pieces.push((a, corner));
                pieces.push((corner, b));
            }
        }
        for (a, b) in pieces {
            let id = self.id();
            let segment = Segment { id, a, b };
            let target = self.sheet_mut(sheet);
            if bus {
                target.buses.push(segment);
            } else {
                target.wires.push(segment);
            }
        }
    }

    fn point_shape(&mut self, f: &[&str], units: Units) -> Option<Point> {
        let p = [number(f.get(1).copied())?, number(f.get(2).copied())?];
        Some(units.point(p))
    }

    fn sheet_shape(&mut self, sheet: usize, line: &str, units: Units) {
        let f: Vec<&str> = line.split('~').collect();
        match f.first().copied() {
            Some("LIB") => self.part(sheet, line, units),
            Some("F") => self.flag(sheet, line, units),
            Some("W") => self.wire(sheet, &f, units, false),
            Some("B") => self.wire(sheet, &f, units, true),
            Some("J") => {
                if let Some(at) = self.point_shape(&f, units) {
                    let id = self.id();
                    self.sheet_mut(sheet).junctions.push(Marker { id, at });
                }
            }
            Some("O") => {
                if let Some(at) = self.point_shape(&f, units) {
                    let id = self.id();
                    self.sheet_mut(sheet).no_connects.push(Marker { id, at });
                }
            }
            Some("N") => {
                let name = f.get(5).copied().unwrap_or("").trim().to_owned();
                match self.point_shape(&f, units) {
                    Some(at) if !name.is_empty() => {
                        let id = self.id();
                        let rotation = rotation(number(f.get(3).copied()).unwrap_or(0.0));
                        self.sheet_mut(sheet).labels.push(Label {
                            id,
                            at,
                            name,
                            kind: LabelKind::Global,
                            rotation,
                        });
                    }
                    _ => self.notes.add("schematicLabelUnreadable"),
                }
            }
            Some("BE") => self.notes.add("busEntry"),
            Some("T" | "PL" | "PG" | "R" | "E" | "A" | "PT" | "I" | "AR") => {
                self.notes.add("drawing")
            }
            _ => self.notes.add("schematicUnknownShape"),
        }
    }
}

/// `U1.2` as U1 and 2.
fn sub_part(reference: &str) -> Option<(&str, u32)> {
    let (base, unit) = reference.rsplit_once('.')?;
    let unit = unit.parse().ok()?;
    (!base.is_empty()).then_some((base, unit))
}

/// The checked document: a schematic of EasyEDA Standard.
fn document(text: &str) -> Result<Value, EasyedaError> {
    let json = crate::parse(text)?;
    match crate::kind_of(&json)? {
        DocumentKind::Schematic => Ok(json),
        DocumentKind::Board => Err(EasyedaError::NotSchematic("3".to_owned())),
        DocumentKind::Other(kind) => Err(EasyedaError::NotSchematic(kind)),
    }
}

fn read(text: &str, file: &str) -> Result<Builder, EasyedaError> {
    let json = document(text)?;
    let sheets = sheets(&json)?;
    let mut builder = Builder {
        doc: Schematic {
            frame: None,
            next_id: 1,
            sheets: Vec::new(),
            symbols: BTreeMap::new(),
        },
        notes: Notes::default(),
        file: file.to_owned(),
        supplies: 0,
        source: Vec::new(),
    };
    for (name, sheet) in &sheets {
        let id = builder.id();
        builder.doc.sheets.push(Arc::new(Sheet {
            id,
            name: name.clone(),
            ..Sheet::default()
        }));
        let index = builder.doc.sheets.len() - 1;
        let units = Units {
            origin: crate::board::origin(sheet),
        };
        for line in shape_lines(sheet) {
            builder.sheet_shape(index, line, units);
        }
    }
    builder.join_sub_parts();
    Ok(builder)
}

/// Reads a schematic exported from EasyEDA Standard. `file` names it in the
/// symbols' origin.
pub fn import_schematic(text: &str, file: &str) -> Result<SchematicImport, EasyedaError> {
    let builder = read(text, file)?;
    builder
        .doc
        .validate()
        .map_err(|error| EasyedaError::Inconsistent(error.0))?;
    Ok(SchematicImport {
        schematic: builder.doc,
        notes: builder.notes,
    })
}

/// Every pin of every part as EasyEDA places it.
pub fn source_pins(text: &str) -> Result<Vec<SourcePin>, EasyedaError> {
    Ok(read(text, "")?.source)
}

/// Where a pin of an imported part lies: TronicCAD's own placement.
pub fn placed_pin(schematic: &Schematic, component: &Component, number: &str) -> Option<Point> {
    let symbol = schematic.symbols.get(&component.symbol)?;
    let pin = symbol
        .pins_of(component)
        .iter()
        .find(|pin| pin.number == number)?;
    Some(place(
        pin.at,
        component.at,
        component.rotation,
        component.mirror,
    ))
}
