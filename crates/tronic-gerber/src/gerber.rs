//! Reader for Gerber X2 (RS-274X). It understands everything TronicCAD writes
//! and the common rest: circular, rectangular, obround and polygon apertures,
//! lines, arcs in multi-quadrant mode, flashes, regions and both polarities.
//! Of aperture macros it knows discs, strokes and outlines with plain numbers,
//! as used for pads with rounded corners or at an angle. Other macros, step
//! and repeat and image transformations are refused with an error instead of
//! being drawn wrongly.

use crate::{ReadError, ARC_SEGMENT_NM};
use serde::Serialize;
use tronic_schematic::Point;

/// The shape of an aperture. Sizes in nanometres.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Aperture {
    Circle {
        diameter: i64,
    },
    Rect {
        width: i64,
        height: i64,
    },
    Obround {
        width: i64,
        height: i64,
    },
    Polygon {
        diameter: i64,
        vertices: u32,
        rotation: f64,
    },
    /// Several parts that together make the shape.
    Macro {
        parts: Vec<MacroPart>,
    },
}

/// A part of a macro, relative to the flash, Y pointing down.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "part", rename_all = "snake_case")]
pub enum MacroPart {
    Disc {
        at: Point,
        diameter: i64,
    },
    /// A stroke with square ends that stop at `a` and `b`.
    Stroke {
        a: Point,
        b: Point,
        width: i64,
    },
    Outline {
        points: Vec<Point>,
    },
}

/// One drawn object. Coordinates in nanometres, Y pointing down as on the
/// board; the file has it pointing up.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Primitive {
    /// A straight stroke; arcs arrive as several of them.
    Line {
        a: Point,
        b: Point,
        aperture: usize,
    },
    Flash {
        at: Point,
        aperture: usize,
    },
    Region {
        points: Vec<Point>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Object {
    /// Dark adds material, clear (false) removes it again.
    pub dark: bool,
    #[serde(flatten)]
    pub primitive: Primitive,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GerberImage {
    /// `%TF.FileFunction`, for example "Copper,L1,Top".
    pub function: Option<String>,
    /// `%TF.FilePolarity`: "Positive" or "Negative".
    pub polarity: Option<String>,
    pub apertures: Vec<Aperture>,
    pub objects: Vec<Object>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Interpolation {
    Linear,
    Clockwise,
    CounterClockwise,
}

struct Format {
    decimals: u32,
}

struct State {
    format: Option<Format>,
    unit_set: bool,
    inch: bool,
    /// D-code to index in `apertures`.
    codes: Vec<(u32, usize)>,
    /// Macros by name; None for one this reader cannot draw.
    macros: Vec<(String, Option<Vec<MacroPart>>)>,
    current: Option<usize>,
    interpolation: Interpolation,
    multi_quadrant: bool,
    region: Option<Vec<Vec<Point>>>,
    dark: bool,
    position: Point,
    image: GerberImage,
}

/// Reads a Gerber file.
pub fn read_gerber(text: &str) -> Result<GerberImage, ReadError> {
    let mut state = State {
        format: None,
        unit_set: false,
        inch: false,
        codes: Vec::new(),
        macros: Vec::new(),
        current: None,
        interpolation: Interpolation::Linear,
        multi_quadrant: false,
        region: None,
        dark: true,
        position: Point::new(0, 0),
        image: GerberImage {
            function: None,
            polarity: None,
            apertures: Vec::new(),
            objects: Vec::new(),
        },
    };
    let mut line = 1usize;
    let mut chars = text.char_indices().peekable();
    let mut ended = false;
    while let Some((start, c)) = chars.next() {
        match c {
            '\n' => line += 1,
            '\r' | ' ' | '\t' => {}
            '%' => {
                // An extended command, up to the closing %.
                let mut end = None;
                for (index, c) in chars.by_ref() {
                    if c == '%' {
                        end = Some(index);
                        break;
                    }
                }
                let Some(end) = end else {
                    return Err(ReadError::new("truncated", line));
                };
                let block = &text[start + 1..end];
                if let Some(definition) = block.trim_start().strip_prefix("AM") {
                    let (name, body) = definition.split_once('*').unwrap_or((definition, ""));
                    let parts = macro_parts(&state, body);
                    state.macros.push((name.trim().to_owned(), parts));
                    line += block.matches('\n').count();
                    continue;
                }
                for command in block.split('*') {
                    let command = command.trim();
                    if !command.is_empty() {
                        extended(&mut state, command, line)?;
                    }
                }
                line += block.matches('\n').count();
            }
            _ => {
                let mut end = None;
                for (index, c) in chars.by_ref() {
                    if c == '*' {
                        end = Some(index);
                        break;
                    }
                }
                let Some(end) = end else {
                    return Err(ReadError::new("truncated", line));
                };
                let word = &text[start..end];
                let newlines = word.matches('\n').count();
                let word: String = word.chars().filter(|c| !c.is_whitespace()).collect();
                if ended {
                    return Err(ReadError::new("afterEnd", line));
                }
                if word == "M02" || word == "M00" {
                    ended = true;
                } else {
                    statement(&mut state, &word, line)?;
                }
                line += newlines;
            }
        }
    }
    if !ended {
        return Err(ReadError::new("truncated", line));
    }
    if state.region.is_some() {
        return Err(ReadError::new("openRegion", line));
    }
    Ok(state.image)
}

fn extended(state: &mut State, command: &str, line: usize) -> Result<(), ReadError> {
    let unsupported = || ReadError::new("unsupported", line).with(command);
    if let Some(rest) = command.strip_prefix("FS") {
        // FSLAX46Y46: leading zeros omitted, absolute, 4 integer and 6 decimal digits.
        let rest = rest.strip_prefix("LA").ok_or_else(unsupported)?;
        let (x, y) = rest
            .split_once('Y')
            .ok_or_else(|| ReadError::new("badFormat", line))?;
        let x = x
            .strip_prefix('X')
            .ok_or_else(|| ReadError::new("badFormat", line))?;
        if x != y || x.len() != 2 {
            return Err(ReadError::new("badFormat", line).with(command));
        }
        let digit = |c: char| {
            c.to_digit(10)
                .ok_or_else(|| ReadError::new("badFormat", line))
        };
        let mut digits = x.chars();
        let _integer = digit(digits.next().unwrap_or(' '))?;
        let decimals = digit(digits.next().unwrap_or(' '))?;
        if decimals > 6 {
            return Err(ReadError::new("badFormat", line).with(command));
        }
        state.format = Some(Format { decimals });
    } else if command == "MOMM" || command == "MOIN" {
        state.inch = command == "MOIN";
        state.unit_set = true;
    } else if let Some(rest) = command.strip_prefix("AD") {
        aperture(state, rest, line)?;
    } else if command.starts_with("SR") && command != "SR" && command != "SRX1Y1I0J0" {
        return Err(unsupported());
    } else if command == "LPD" || command == "LPC" {
        state.dark = command == "LPD";
    } else if command == "LMN"
        || command == "LR0"
        || command == "LS1"
        || command == "IPPOS"
        || command.starts_with("OFA0B0")
        || command == "SR"
        || command == "SRX1Y1I0J0"
    {
        // The defaults; nothing changes.
    } else if command.starts_with("LM")
        || command.starts_with("LR")
        || command.starts_with("LS")
        || command.starts_with("IP")
        || command.starts_with("OF")
        || command.starts_with("AS")
        || command.starts_with("MI")
        || command.starts_with("SF")
        || command.starts_with("IR")
    {
        return Err(unsupported());
    } else if let Some(attribute) = command.strip_prefix("TF.") {
        if let Some(value) = attribute.strip_prefix("FileFunction,") {
            state.image.function = Some(value.to_owned());
        } else if let Some(value) = attribute.strip_prefix("FilePolarity,") {
            state.image.polarity = Some(value.to_owned());
        }
    } else if command.starts_with("TF")
        || command.starts_with("TA")
        || command.starts_with("TO")
        || command.starts_with("TD")
        || command.starts_with("IN")
        || command.starts_with("LN")
        || command.starts_with("G04")
    {
        // Attributes and names do not change the image.
    } else {
        return Err(ReadError::new("unknownCommand", line).with(command));
    }
    Ok(())
}

/// The parts of a macro; None when it uses anything but discs, strokes and
/// outlines that add material, with plain numbers and without a rotation.
fn macro_parts(state: &State, body: &str) -> Option<Vec<MacroPart>> {
    let scale = if state.inch {
        25_400_000.0
    } else {
        1_000_000.0
    };
    let mut parts = Vec::new();
    for primitive in body.split('*') {
        let text: String = primitive.chars().filter(|c| !c.is_whitespace()).collect();
        if text.is_empty() || text.starts_with("0 ") || primitive.trim_start().starts_with("0 ") {
            continue;
        }
        let values = text
            .split(',')
            .map(|value| value.parse::<f64>().ok().filter(|v| v.is_finite()))
            .collect::<Option<Vec<f64>>>()?;
        let nm = |value: f64| (value * scale).round() as i64;
        let at = |i: usize| Some(Point::new(nm(*values.get(i)?), -nm(*values.get(i + 1)?)));
        let (code, exposure) = (*values.first()?, *values.get(1)?);
        if exposure != 1.0 {
            return None;
        }
        let rotation = match code as i64 {
            1 => {
                parts.push(MacroPart::Disc {
                    diameter: nm(*values.get(2)?),
                    at: at(3)?,
                });
                values.get(5)
            }
            20 => {
                parts.push(MacroPart::Stroke {
                    width: nm(*values.get(2)?),
                    a: at(3)?,
                    b: at(5)?,
                });
                values.get(7)
            }
            4 => {
                let count = *values.get(2)?;
                if !(3.0..=5000.0).contains(&count) {
                    return None;
                }
                let count = count as usize;
                let points = (0..count).map(|i| at(3 + 2 * i)).collect::<Option<_>>()?;
                at(3 + 2 * count)?;
                parts.push(MacroPart::Outline { points });
                values.get(5 + 2 * count)
            }
            _ => return None,
        };
        if rotation.is_some_and(|angle| *angle != 0.0) {
            return None;
        }
    }
    (!parts.is_empty()).then_some(parts)
}

fn number(text: &str, line: usize) -> Result<f64, ReadError> {
    text.parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .ok_or_else(|| ReadError::new("badNumber", line).with(text))
}

fn aperture(state: &mut State, rest: &str, line: usize) -> Result<(), ReadError> {
    let rest = rest
        .strip_prefix('D')
        .ok_or_else(|| ReadError::new("badAperture", line).with(rest))?;
    let split = rest
        .find(|c: char| !c.is_ascii_digit())
        .ok_or_else(|| ReadError::new("badAperture", line).with(rest))?;
    let code: u32 = rest[..split]
        .parse()
        .map_err(|_| ReadError::new("badAperture", line).with(rest))?;
    if code < 10 {
        return Err(ReadError::new("badAperture", line).with(rest));
    }
    let (template, parameters) = rest[split..]
        .split_once(',')
        .unwrap_or((&rest[split..], ""));
    let values = parameters
        .split('X')
        .filter(|p| !p.is_empty())
        .map(|p| number(p, line))
        .collect::<Result<Vec<f64>, _>>()?;
    let nm = |value: f64| {
        let scale = if state.inch {
            25_400_000.0
        } else {
            1_000_000.0
        };
        (value * scale).round() as i64
    };
    let need = |count: usize| {
        if values.len() < count {
            Err(ReadError::new("badAperture", line).with(rest))
        } else {
            Ok(())
        }
    };
    // A hole in the aperture (a further parameter) only matters for the
    // flash itself, which the viewer draws without it.
    let shape = match template {
        "C" => {
            need(1)?;
            Aperture::Circle {
                diameter: nm(values[0]),
            }
        }
        "R" => {
            need(2)?;
            Aperture::Rect {
                width: nm(values[0]),
                height: nm(values[1]),
            }
        }
        "O" => {
            need(2)?;
            Aperture::Obround {
                width: nm(values[0]),
                height: nm(values[1]),
            }
        }
        "P" => {
            need(2)?;
            let vertices = values[1].round() as u32;
            if !(3..=12).contains(&vertices) {
                return Err(ReadError::new("badAperture", line).with(rest));
            }
            Aperture::Polygon {
                diameter: nm(values[0]),
                vertices,
                rotation: values.get(2).copied().unwrap_or(0.0),
            }
        }
        name => {
            let parts = state
                .macros
                .iter()
                .rev()
                .find(|(known, _)| known == name)
                .and_then(|(_, parts)| parts.clone())
                .ok_or_else(|| ReadError::new("unsupported", line).with(rest))?;
            Aperture::Macro { parts }
        }
    };
    state.image.apertures.push(shape);
    let index = state.image.apertures.len() - 1;
    state.codes.retain(|(existing, _)| *existing != code);
    state.codes.push((code, index));
    Ok(())
}

/// A coordinate of the file in nanometres.
fn coordinate(state: &State, digits: &str, line: usize) -> Result<i64, ReadError> {
    let format = state
        .format
        .as_ref()
        .ok_or_else(|| ReadError::new("noFormat", line))?;
    let value: i64 = digits
        .parse()
        .map_err(|_| ReadError::new("badNumber", line).with(digits))?;
    let scale = 10i64.pow(6 - format.decimals);
    let mm_nm = value
        .checked_mul(scale)
        .ok_or_else(|| ReadError::new("badNumber", line).with(digits))?;
    Ok(if state.inch {
        // 1 inch = 25.4 mm.
        (mm_nm as i128 * 254 / 10) as i64
    } else {
        mm_nm
    })
}

/// Splits "X100Y-200I5J6D01" into its letter and number pairs.
fn words(text: &str, line: usize) -> Result<Vec<(char, &str)>, ReadError> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let letter = bytes[i] as char;
        if !letter.is_ascii_uppercase() {
            return Err(ReadError::new("unknownCommand", line).with(text));
        }
        let start = i + 1;
        let mut end = start;
        while end < bytes.len()
            && (bytes[end].is_ascii_digit() || bytes[end] == b'-' || bytes[end] == b'+')
        {
            end += 1;
        }
        if end == start {
            return Err(ReadError::new("unknownCommand", line).with(text));
        }
        out.push((letter, &text[start..end]));
        i = end;
    }
    Ok(out)
}

fn statement(state: &mut State, word: &str, line: usize) -> Result<(), ReadError> {
    if word.starts_with("G04") {
        return Ok(());
    }
    let parts = words(word, line)?;
    let mut x = None;
    let mut y = None;
    let mut i = None;
    let mut j = None;
    let mut operation = None;
    for (letter, value) in parts {
        match letter {
            'G' => match value.trim_start_matches('0') {
                "1" => state.interpolation = Interpolation::Linear,
                "2" => state.interpolation = Interpolation::Clockwise,
                "3" => state.interpolation = Interpolation::CounterClockwise,
                "75" => state.multi_quadrant = true,
                "74" => return Err(ReadError::new("unsupported", line).with(word)),
                "36" => state.region = Some(Vec::new()),
                "37" => {
                    let contours = state
                        .region
                        .take()
                        .ok_or_else(|| ReadError::new("openRegion", line))?;
                    for points in contours {
                        if points.len() >= 3 {
                            state.image.objects.push(Object {
                                dark: state.dark,
                                primitive: Primitive::Region { points },
                            });
                        }
                    }
                }
                // Deprecated but harmless: select aperture prefix, absolute coordinates, units.
                "54" | "55" | "90" => {}
                "70" | "71" => {
                    state.inch = value.ends_with('0');
                    state.unit_set = true;
                }
                _ => return Err(ReadError::new("unknownCommand", line).with(word)),
            },
            'X' => x = Some(coordinate(state, value, line)?),
            'Y' => y = Some(coordinate(state, value, line)?),
            'I' => i = Some(coordinate(state, value, line)?),
            'J' => j = Some(coordinate(state, value, line)?),
            'D' => {
                let code: u32 = value
                    .parse()
                    .map_err(|_| ReadError::new("badNumber", line).with(word))?;
                if code >= 10 {
                    let index = state
                        .codes
                        .iter()
                        .find(|(existing, _)| *existing == code)
                        .map(|(_, index)| *index)
                        .ok_or_else(|| {
                            ReadError::new("missingAperture", line).with(format!("D{code}"))
                        })?;
                    state.current = Some(index);
                } else {
                    operation = Some(code);
                }
            }
            'M' => return Err(ReadError::new("unknownCommand", line).with(word)),
            _ => return Err(ReadError::new("unknownCommand", line).with(word)),
        }
    }
    if !state.unit_set && (x.is_some() || y.is_some()) {
        return Err(ReadError::new("noUnit", line));
    }
    // Gerber's Y points up, the board's down.
    let target = Point::new(
        x.unwrap_or(state.position.x),
        y.map_or(state.position.y, |y| -y),
    );
    let Some(operation) = operation else {
        if x.is_some() || y.is_some() {
            // Coordinates without an operation repeat the last one, which is
            // deprecated; refuse rather than guess.
            return Err(ReadError::new("unsupported", line).with(word));
        }
        return Ok(());
    };
    match operation {
        1 => {
            let path = match state.interpolation {
                Interpolation::Linear => vec![state.position, target],
                arc => {
                    if !state.multi_quadrant {
                        return Err(ReadError::new("unsupported", line).with(word));
                    }
                    // I and J are relative to the start, in file orientation.
                    let centre = Point::new(
                        state.position.x + i.unwrap_or(0),
                        state.position.y - j.unwrap_or(0),
                    );
                    // Flipping Y keeps the picture: clockwise stays clockwise on screen.
                    arc_points(
                        state.position,
                        target,
                        centre,
                        arc == Interpolation::Clockwise,
                    )
                }
            };
            if let Some(region) = &mut state.region {
                let contour = match region.last_mut() {
                    Some(contour) if !contour.is_empty() => contour,
                    _ => {
                        region.push(vec![state.position]);
                        region
                            .last_mut()
                            .ok_or_else(|| ReadError::new("openRegion", line))?
                    }
                };
                contour.extend(path.into_iter().skip(1));
            } else {
                let aperture = state
                    .current
                    .ok_or_else(|| ReadError::new("missingAperture", line))?;
                for pair in path.windows(2) {
                    state.image.objects.push(Object {
                        dark: state.dark,
                        primitive: Primitive::Line {
                            a: pair[0],
                            b: pair[1],
                            aperture,
                        },
                    });
                }
            }
        }
        2 => {
            if let Some(region) = &mut state.region {
                region.push(vec![target]);
            }
        }
        3 => {
            if state.region.is_some() {
                return Err(ReadError::new("flashInRegion", line));
            }
            let aperture = state
                .current
                .ok_or_else(|| ReadError::new("missingAperture", line))?;
            state.image.objects.push(Object {
                dark: state.dark,
                primitive: Primitive::Flash {
                    at: target,
                    aperture,
                },
            });
        }
        _ => return Err(ReadError::new("unknownCommand", line).with(word)),
    }
    state.position = target;
    Ok(())
}

/// The points of an arc from `a` to `b` around `centre`, with Y pointing down.
/// `clockwise_on_screen` is the turning direction as seen on the board.
fn arc_points(a: Point, b: Point, centre: Point, clockwise_on_screen: bool) -> Vec<Point> {
    let (cx, cy) = (centre.x as f64, centre.y as f64);
    let start = (a.y as f64 - cy).atan2(a.x as f64 - cx);
    let mut end = (b.y as f64 - cy).atan2(b.x as f64 - cx);
    let radius = (a.x as f64 - cx).hypot(a.y as f64 - cy);
    let tau = std::f64::consts::TAU;
    // With Y down, a positive angle turns clockwise on screen.
    if clockwise_on_screen {
        while end <= start {
            end += tau;
        }
    } else {
        while end >= start {
            end -= tau;
        }
    }
    let sweep = end - start;
    let length = (sweep * radius).abs();
    let steps = ((length / ARC_SEGMENT_NM).ceil() as usize).clamp(2, 720);
    let mut points = Vec::with_capacity(steps + 1);
    points.push(a);
    for step in 1..steps {
        let angle = start + sweep * step as f64 / steps as f64;
        points.push(Point::new(
            (cx + radius * angle.cos()).round() as i64,
            (cy + radius * angle.sin()).round() as i64,
        ));
    }
    points.push(b);
    points
}
