//! Reader for Excellon drill files: tools with their diameter and the holes
//! drilled with them. Coordinates may be decimal or integer with the format of
//! the header. Slots are read (G85), routing is refused with an error.

use crate::ReadError;
use serde::Serialize;
use tronic_schematic::Point;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hole {
    /// Board orientation, Y pointing down.
    pub at: Point,
    pub diameter: i64,
    /// The other end of a slot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<Point>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DrillImage {
    /// From the X2 comment `; #@! TF.FileFunction,...`: true for plated holes.
    pub plated: Option<bool>,
    pub holes: Vec<Hole>,
}

struct State {
    inch: bool,
    /// Digits after the point for integer coordinates.
    decimals: u32,
    /// Integer coordinates keep their trailing zeros (leading ones omitted).
    trailing_zeros_kept: bool,
    tools: Vec<(u32, i64)>,
    current: Option<i64>,
    position: Point,
}

impl State {
    fn nm(&self, mm_or_inch: f64) -> i64 {
        let scale = if self.inch { 25_400_000.0 } else { 1_000_000.0 };
        (mm_or_inch * scale).round() as i64
    }

    /// A position as `X…Y…`, where a part left out stays as in `last`.
    fn point(&self, text: &str, last: Point, line: usize) -> Result<Point, ReadError> {
        let part = |letter: char, other: char| {
            text.find(letter)
                .map(|start| {
                    let end = text.find(other).filter(|end| *end > start);
                    self.coordinate(&text[start + 1..end.unwrap_or(text.len())], line)
                })
                .transpose()
        };
        Ok(Point::new(
            part('X', 'Y')?.unwrap_or(last.x),
            part('Y', 'X')?.map_or(last.y, |y| -y),
        ))
    }

    fn coordinate(&self, text: &str, line: usize) -> Result<i64, ReadError> {
        let bad = || ReadError::new("badNumber", line).with(text);
        if text.contains('.') {
            let value: f64 = text.parse().map_err(|_| bad())?;
            if !value.is_finite() {
                return Err(bad());
            }
            return Ok(self.nm(value));
        }
        let (sign, digits) = match text.strip_prefix('-') {
            Some(rest) => (-1.0, rest),
            None => (1.0, text.strip_prefix('+').unwrap_or(text)),
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad());
        }
        let integer_digits = if self.inch { 2 } else { 3 };
        let value: f64 = if self.trailing_zeros_kept {
            digits.parse::<f64>().map_err(|_| bad())? / 10f64.powi(self.decimals as i32)
        } else {
            // Leading zeros kept: the first digits are the integer part.
            let width = (integer_digits + self.decimals) as usize;
            let padded = format!("{digits:0<width$}");
            padded.parse::<f64>().map_err(|_| bad())? / 10f64.powi(self.decimals as i32)
        };
        Ok(self.nm(sign * value))
    }
}

/// Reads an Excellon drill file.
pub fn read_excellon(text: &str) -> Result<DrillImage, ReadError> {
    let mut image = DrillImage {
        plated: None,
        holes: Vec::new(),
    };
    let mut state = State {
        inch: false,
        decimals: 3,
        trailing_zeros_kept: true,
        tools: Vec::new(),
        current: None,
        position: Point::new(0, 0),
    };
    let mut header = false;
    let mut ended = false;
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let command = raw.trim();
        if command.is_empty() {
            continue;
        }
        if let Some(comment) = command.strip_prefix(';') {
            if let Some(function) = comment.trim().strip_prefix("#@! TF.FileFunction,") {
                if function.starts_with("NonPlated") {
                    image.plated = Some(false);
                } else if function.starts_with("Plated") {
                    image.plated = Some(true);
                }
            }
            continue;
        }
        if ended {
            return Err(ReadError::new("afterEnd", line));
        }
        if command == "M48" {
            header = true;
            continue;
        }
        if command == "%" || command == "M95" {
            header = false;
            continue;
        }
        if command == "M30" || command == "M00" {
            ended = true;
            continue;
        }
        if command.starts_with("METRIC") || command.starts_with("INCH") {
            state.inch = command.starts_with("INCH");
            state.decimals = if state.inch { 4 } else { 3 };
            for part in command.split(',').skip(1) {
                match part {
                    // "TZ": trailing zeros are kept and leading ones left out,
                    // so the number is read from the right. "LZ" the reverse.
                    "TZ" => state.trailing_zeros_kept = true,
                    "LZ" => state.trailing_zeros_kept = false,
                    format if format.contains('.') => {
                        let decimals = format.split('.').nth(1).map_or(0, str::len);
                        state.decimals = u32::try_from(decimals).unwrap_or(3);
                    }
                    _ => return Err(ReadError::new("badFormat", line).with(command)),
                }
            }
            continue;
        }
        match command {
            // Absolute coordinates, drill mode, format and version: the defaults.
            "G90" | "G05" | "FMAT,2" | "ICI,OFF" | "VER,1" => continue,
            "M71" => {
                state.inch = false;
                continue;
            }
            "M72" => {
                state.inch = true;
                continue;
            }
            _ => {}
        }
        if let Some(rest) = command.strip_prefix('T') {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            let code: u32 = digits
                .parse()
                .map_err(|_| ReadError::new("unknownCommand", line).with(command))?;
            let after = &rest[digits.len()..];
            if header || after.starts_with('C') || after.contains('C') {
                // A tool definition: T1C0.300, possibly with feed and speed.
                let diameter = after
                    .split('C')
                    .nth(1)
                    .map(|d| {
                        d.chars()
                            .take_while(|c| c.is_ascii_digit() || *c == '.')
                            .collect::<String>()
                    })
                    .filter(|d| !d.is_empty())
                    .ok_or_else(|| ReadError::new("badTool", line).with(command))?;
                let diameter: f64 = diameter
                    .parse()
                    .map_err(|_| ReadError::new("badTool", line).with(command))?;
                if !diameter.is_finite() || diameter <= 0.0 {
                    return Err(ReadError::new("badTool", line).with(command));
                }
                let nm = state.nm(diameter);
                state.tools.retain(|(existing, _)| *existing != code);
                state.tools.push((code, nm));
                if !header {
                    state.current = Some(nm);
                }
            } else if code == 0 {
                state.current = None;
            } else {
                let diameter = state
                    .tools
                    .iter()
                    .find(|(existing, _)| *existing == code)
                    .map(|(_, d)| *d)
                    .ok_or_else(|| ReadError::new("missingTool", line).with(command))?;
                state.current = Some(diameter);
            }
            continue;
        }
        if command.starts_with('X') || command.starts_with('Y') {
            let (start, end) = match command.split_once("G85") {
                Some((start, end)) => (start, Some(end)),
                None => (command, None),
            };
            // Routed paths have other G codes.
            if start.contains('G') || end.is_some_and(|end| end.contains('G')) {
                return Err(ReadError::new("unsupported", line).with(command));
            }
            let at = state.point(start, state.position, line)?;
            let to = match end {
                Some("") => return Err(ReadError::new("badNumber", line).with(command)),
                Some(end) => Some(state.point(end, at, line)?),
                None => None,
            };
            let diameter = state
                .current
                .ok_or_else(|| ReadError::new("missingTool", line))?;
            image.holes.push(Hole { at, diameter, to });
            state.position = to.unwrap_or(at);
            continue;
        }
        return Err(ReadError::new("unknownCommand", line).with(command));
    }
    if !ended {
        return Err(ReadError::new("truncated", text.lines().count()));
    }
    Ok(image)
}
