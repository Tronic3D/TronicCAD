//! Colour rings of axial resistors (IEC 60062), computed from the part's
//! value as written in the schematic: "10k", "4k7", "2,2M", "0R22", "470 Ω",
//! optionally with a tolerance such as "10k 1%".

use serde::Serialize;

/// The colours of IEC 60062, with the RGB the viewer paints them in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ring {
    Black,
    Brown,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Violet,
    Grey,
    White,
    Gold,
    Silver,
}

const DIGITS: [Ring; 10] = [
    Ring::Black,
    Ring::Brown,
    Ring::Red,
    Ring::Orange,
    Ring::Yellow,
    Ring::Green,
    Ring::Blue,
    Ring::Violet,
    Ring::Grey,
    Ring::White,
];

impl Ring {
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Black => [24, 24, 24],
            Self::Brown => [122, 70, 34],
            Self::Red => [204, 32, 32],
            Self::Orange => [240, 120, 24],
            Self::Yellow => [240, 208, 32],
            Self::Green => [36, 150, 60],
            Self::Blue => [36, 92, 204],
            Self::Violet => [130, 60, 170],
            Self::Grey => [128, 128, 128],
            Self::White => [242, 242, 242],
            Self::Gold => [212, 172, 52],
            Self::Silver => [196, 196, 204],
        }
    }
}

/// The resistance in ohms and the tolerance in percent, if the value names one.
pub fn parse_value(value: &str) -> Option<(f64, Option<f64>)> {
    let mut ohms = None;
    let mut tolerance = None;
    for word in value.split_whitespace() {
        if let Some(percent) = word.strip_suffix('%') {
            tolerance = Some(percent.replace(',', ".").parse::<f64>().ok()?);
        } else if ohms.is_none() {
            ohms = parse_ohms(word);
            ohms?;
        } else if !matches!(word, "Ω" | "Ohm" | "ohm") {
            return None;
        }
    }
    Some((ohms?, tolerance))
}

/// "4k7" → 4700, "2.2M" → 2 200 000, "0R22" → 0.22, "470" → 470.
fn parse_ohms(word: &str) -> Option<f64> {
    let word = word
        .trim_end_matches('Ω')
        .trim_end_matches("Ohm")
        .trim_end_matches("ohm")
        .replace(',', ".");
    let factor = |c: char| match c {
        'R' | 'r' => Some(1.0),
        'k' | 'K' => Some(1e3),
        'M' => Some(1e6),
        'G' => Some(1e9),
        _ => None,
    };
    let letters: Vec<(usize, char)> = word
        .char_indices()
        .filter(|(_, c)| !c.is_ascii_digit() && *c != '.')
        .collect();
    let number = |text: &str| -> Option<f64> {
        if text.is_empty() || text.chars().filter(|c| *c == '.').count() > 1 {
            return None;
        }
        text.parse::<f64>().ok()
    };
    let ohms = match letters.as_slice() {
        [] => number(&word)?,
        [(at, letter)] => {
            let scale = factor(*letter)?;
            let (whole, rest) = (&word[..*at], &word[at + letter.len_utf8()..]);
            if rest.is_empty() {
                number(whole)? * scale
            } else {
                // The letter stands for the decimal point: 4k7, 0R22.
                if whole.contains('.') || rest.contains('.') {
                    return None;
                }
                let whole = if whole.is_empty() { "0" } else { whole };
                number(&format!("{whole}.{rest}"))? * scale
            }
        }
        _ => return None,
    };
    (ohms.is_finite() && ohms > 0.0).then_some(ohms)
}

/// Tolerance in percent and its ring.
const TOLERANCES: [(f64, Ring); 7] = [
    (0.1, Ring::Violet),
    (0.25, Ring::Blue),
    (0.5, Ring::Green),
    (1.0, Ring::Brown),
    (2.0, Ring::Red),
    (5.0, Ring::Gold),
    (10.0, Ring::Silver),
];

/// The rings from left to right: `bands - 2` digits, the multiplier and the
/// tolerance. None if the value needs more digits than the rings have.
pub fn rings(ohms: f64, tolerance: f64, bands: u8) -> Option<Vec<Ring>> {
    let digits = match bands {
        4 => 2,
        5 => 3,
        _ => return None,
    };
    let tolerance = TOLERANCES
        .iter()
        .find(|(percent, _)| (percent - tolerance).abs() < 1e-9)
        .map(|(_, ring)| *ring)?;
    // value = significand × 10^exponent with exactly `digits` digits.
    for exponent in -2..=9_i32 {
        let significand = ohms / 10f64.powi(exponent);
        let rounded = significand.round();
        let lowest = 10f64.powi(digits - 1);
        if rounded < lowest || rounded >= lowest * 10.0 {
            continue;
        }
        if (significand - rounded).abs() > 1e-6 * rounded {
            return None;
        }
        let mut rings: Vec<Ring> = rounded
            .to_string()
            .chars()
            .map(|c| DIGITS[c.to_digit(10).unwrap_or(0) as usize])
            .collect();
        rings.push(match exponent {
            -2 => Ring::Silver,
            -1 => Ring::Gold,
            e => DIGITS[e as usize],
        });
        rings.push(tolerance);
        return Some(rings);
    }
    None
}

/// The rings of a part's value: 4 rings default to 5 %, 5 rings to 1 %.
pub fn rings_for_value(value: &str, bands: u8) -> Option<Vec<Ring>> {
    let (ohms, tolerance) = parse_value(value)?;
    let tolerance = tolerance.unwrap_or(if bands == 5 { 1.0 } else { 5.0 });
    rings(ohms, tolerance, bands)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Ring::*;

    #[test]
    fn values_as_written_in_schematics() {
        let ohms = |text: &str| parse_value(text).map(|(ohms, _)| ohms);
        assert_eq!(ohms("10k"), Some(10_000.0));
        assert_eq!(ohms("4k7"), Some(4_700.0));
        assert_eq!(ohms("2,2M"), Some(2_200_000.0));
        assert_eq!(ohms("2M2"), Some(2_200_000.0));
        assert_eq!(ohms("0R22"), Some(0.22));
        assert_eq!(ohms("R47"), Some(0.47));
        assert_eq!(ohms("470"), Some(470.0));
        assert_eq!(ohms("470R"), Some(470.0));
        assert_eq!(ohms("470 Ω"), Some(470.0));
        assert_eq!(ohms("1kΩ"), Some(1_000.0));
        assert_eq!(parse_value("10k 1%"), Some((10_000.0, Some(1.0))));
        for nonsense in ["", "NE555", "10uF", "4k7k", "1.2.3", "-5", "10k Widerstand"] {
            assert_eq!(parse_value(nonsense), None, "{nonsense}");
        }
    }

    #[test]
    fn the_examples_of_the_colour_code_chart() {
        // 5 rings: orange green black red gold = 35 kΩ 5 %.
        assert_eq!(
            rings(35_000.0, 5.0, 5),
            Some(vec![Orange, Green, Black, Red, Gold])
        );
        // 4 rings: green violet orange silver = 57 kΩ 10 %.
        assert_eq!(
            rings(57_000.0, 10.0, 4),
            Some(vec![Green, Violet, Orange, Silver])
        );
    }

    #[test]
    fn the_carbon_film_resistor_of_the_shop_page() {
        // 2,2 MΩ 5 %: red red green gold.
        assert_eq!(
            rings_for_value("2,2M", 4),
            Some(vec![Red, Red, Green, Gold])
        );
    }

    #[test]
    fn small_values_and_defaults() {
        assert_eq!(
            rings_for_value("4R7", 4),
            Some(vec![Yellow, Violet, Gold, Gold])
        );
        assert_eq!(
            rings_for_value("0R22", 4),
            Some(vec![Red, Red, Silver, Gold])
        );
        assert_eq!(
            rings_for_value("10k", 5),
            Some(vec![Brown, Black, Black, Red, Brown])
        );
        assert_eq!(
            rings_for_value("4k75", 5),
            Some(vec![Yellow, Violet, Green, Brown, Brown])
        );
    }

    #[test]
    fn values_the_rings_cannot_show_get_none() {
        // Three digits on four rings, an unknown tolerance, too small.
        assert_eq!(rings_for_value("4k75", 4), None);
        assert_eq!(rings_for_value("10k 3%", 4), None);
        assert_eq!(rings_for_value("0R01", 4), None);
        assert_eq!(rings_for_value("10k", 6), None);
    }
}
