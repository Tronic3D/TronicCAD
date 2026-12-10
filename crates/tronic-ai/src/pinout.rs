//! Pin configurations read from the drawings of a datasheet, on this computer
//! and without a model.
//!
//! Many datasheets draw the pinout of each package as vector graphics with real
//! text: the package outline, the pin numbers along its sides and the pin names
//! beyond them. The text alone comes out of order, so the positions are used:
//! every character is read with its place on the page, characters become
//! words, the numbers of one drawing are grouped, and each number gets the
//! nearest name on its outer side. A drawing counts only if its numbers are
//! exactly 1 to N, each once, so a misread page is reported rather than guessed.
//! Scanned pages carry no text and give nothing.

use pdf_extract::{Document, MediaBox, OutputDev, OutputError, Transform};
use serde::Serialize;

use crate::datasheet::{DatasheetError, MAX_PDF_BYTES};

/// More pins than this are not taken for a drawing.
const MAX_PINS: usize = 400;
/// Pages read at most when looking for drawings.
const MAX_SCANNED: usize = 60;

/// A piece of text with its place, in points, Y down from the top of the page.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Word {
    pub(crate) text: String,
    /// Start and end of the baseline.
    pub(crate) start: (f64, f64),
    pub(crate) end: (f64, f64),
    pub(crate) size: f64,
    /// Ended by a space in the text, so the next piece is a word of its own.
    pub(crate) spaced: bool,
}

impl Word {
    fn center(&self) -> (f64, f64) {
        (
            (self.start.0 + self.end.0) / 2.0,
            (self.start.1 + self.end.1) / 2.0,
        )
    }

    fn number(&self) -> Option<usize> {
        let text = self.text.trim();
        if text.is_empty() || text.len() > 3 || !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        text.parse().ok().filter(|n| (1..=MAX_PINS).contains(n))
    }
}

/// Collects the words of one page.
struct Collector {
    wanted: u32,
    current: u32,
    height: f64,
    words: Vec<Word>,
    open: Option<Word>,
    /// Direction of the open word's baseline.
    direction: (f64, f64),
}

impl Collector {
    fn close(&mut self) {
        if let Some(word) = self.open.take() {
            if !word.text.trim().is_empty() {
                self.words.push(word);
            }
        }
    }
}

impl OutputDev for Collector {
    fn begin_page(
        &mut self,
        page: u32,
        media_box: &MediaBox,
        _: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
        self.current = page;
        self.height = media_box.ury - media_box.lly;
        Ok(())
    }

    fn end_page(&mut self) -> Result<(), OutputError> {
        self.close();
        Ok(())
    }

    fn output_character(
        &mut self,
        trm: &Transform,
        width: f64,
        _spacing: f64,
        font_size: f64,
        text: &str,
    ) -> Result<(), OutputError> {
        if self.current != self.wanted {
            return Ok(());
        }
        // Text space to the page, with Y turned to point down.
        let (x, y) = (trm.m31, self.height - trm.m32);
        let along = (trm.m11, -trm.m12);
        let scale = (along.0 * along.0 + along.1 * along.1).sqrt();
        if scale <= f64::EPSILON || !x.is_finite() || !y.is_finite() {
            return Ok(());
        }
        let direction = (along.0 / scale, along.1 / scale);
        let size = (font_size * scale).abs().max(0.1);
        let advance = width * font_size * scale;
        let end = (x + direction.0 * advance, y + direction.1 * advance);
        if text.chars().all(char::is_whitespace) {
            if let Some(word) = self.open.as_mut() {
                word.spaced = true;
            }
            self.close();
            return Ok(());
        }
        let continues = self.open.as_ref().is_some_and(|word| {
            let gap = ((x - word.end.0).powi(2) + (y - word.end.1).powi(2)).sqrt();
            let same_way = direction.0 * self.direction.0 + direction.1 * self.direction.1 > 0.99;
            same_way && gap < 0.1 * size
        });
        if continues {
            if let Some(word) = self.open.as_mut() {
                word.text.push_str(text);
                word.end = end;
            }
        } else {
            self.close();
            self.open = Some(Word {
                text: text.to_owned(),
                start: (x, y),
                end,
                size,
                spaced: false,
            });
            self.direction = direction;
        }
        Ok(())
    }

    fn begin_word(&mut self) -> Result<(), OutputError> {
        // Each text operation starts afresh: pin numbers drawn close together stay apart.
        self.close();
        Ok(())
    }

    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }

    fn end_line(&mut self) -> Result<(), OutputError> {
        self.close();
        Ok(())
    }
}

/// How the pins of a drawing are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Arrangement {
    /// Two rows facing each other, as DIP or SOIC.
    Dual,
    /// Four sides, as QFP.
    Quad,
    /// Four sides with an exposed pad underneath, as QFN.
    QuadExposed,
}

/// One pin as the drawing names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DrawnPin {
    pub number: String,
    /// The name next to the package, such as `PD3`.
    pub name: String,
    /// Further functions drawn beyond it, such as `PCINT19`, `OC2B`, `INT1`.
    pub functions: Vec<String>,
}

/// The pinout of one package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pinout {
    pub page: u32,
    /// The title the drawing gives, such as `28 PDIP` or `32 TQFP`.
    pub title: String,
    pub arrangement: Arrangement,
    pub pins: Vec<DrawnPin>,
}

pub(crate) fn words_of(document: &Document, page: u32) -> Vec<Word> {
    let mut collector = Collector {
        wanted: page,
        current: 0,
        height: 0.0,
        words: Vec::new(),
        open: None,
        direction: (1.0, 0.0),
    };
    // The reader may panic on damaged pages; such a page gives nothing.
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pdf_extract::output_doc_page(document, &mut collector, page)
    }));
    match done {
        Ok(Ok(())) => {
            collector.close();
            join_pieces(collector.words)
        }
        _ => Vec::new(),
    }
}

/// Joins pieces of one word that the PDF wrote apart, as `A` and `VCC` or
/// `(ADC4/SD` and `A/PCINT12)`: same direction, the next starting where the
/// last ends. Two numbers are never joined, as pin numbers stand close.
fn join_pieces(words: Vec<Word>) -> Vec<Word> {
    let way = |w: &Word| {
        let (dx, dy) = (w.end.0 - w.start.0, w.end.1 - w.start.1);
        let length = (dx * dx + dy * dy).sqrt().max(f64::EPSILON);
        (dx / length, dy / length)
    };
    let digits = |w: &Word| w.text.trim().bytes().all(|c| c.is_ascii_digit());
    let mut out: Vec<Word> = Vec::with_capacity(words.len());
    for word in words {
        if let Some(last) = out.last_mut() {
            let gap = distance(last.end, word.start);
            let (a, b) = (way(last), way(&word));
            if !last.spaced
                && gap < 0.1 * last.size
                && a.0 * b.0 + a.1 * b.1 > 0.99
                && !(digits(last) && digits(&word))
            {
                last.text.push_str(&word.text);
                last.end = word.end;
                continue;
            }
        }
        out.push(word);
    }
    out
}

fn distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn distance_to_word(p: (f64, f64), word: &Word) -> f64 {
    let (ax, ay) = word.start;
    let (bx, by) = word.end;
    let (dx, dy) = (bx - ax, by - ay);
    let length = dx * dx + dy * dy;
    let t = if length <= f64::EPSILON {
        0.0
    } else {
        (((p.0 - ax) * dx + (p.1 - ay) * dy) / length).clamp(0.0, 1.0)
    };
    distance(p, (ax + dx * t, ay + dy * t))
}

/// Groups numbers that lie close together: single linkage below `limit`.
fn clusters(points: &[(f64, f64)], limit: f64) -> Vec<Vec<usize>> {
    let mut group: Vec<usize> = (0..points.len()).collect();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    for i in 0..points.len() {
        for j in i + 1..points.len() {
            if distance(points[i], points[j]) < limit {
                let (a, b) = (root(&mut group, i), root(&mut group, j));
                group[a] = b;
            }
        }
    }
    let mut out: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for i in 0..points.len() {
        let r = root(&mut group, i);
        out.entry(r).or_default().push(i);
    }
    out.into_values().collect()
}

/// Splits `(PCINT19/OC2B/INT1)` into its functions.
fn functions_of(text: &str) -> Vec<String> {
    text.trim_matches(|c| c == '(' || c == ')')
        .split('/')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

const FAMILIES: [&str; 14] = [
    "PDIP", "SPDIP", "DIP", "SOIC", "SOP", "SSOP", "TSSOP", "MSOP", "TQFP", "LQFP", "QFP", "VQFN",
    "QFN", "MLF",
];

/// The pinouts drawn on one page; nothing if the page draws none.
fn pinouts_on(words: &[Word], page: u32) -> Vec<Pinout> {
    // A number followed by a package name or "Top View" is a title, such as
    // "28 PDIP", not a pin.
    let titled = |index: usize| {
        let word = &words[index];
        words.iter().any(|other| {
            let text = other.text.trim().trim_end_matches(',').to_uppercase();
            let title_word = FAMILIES.contains(&text.as_str()) || text == "TOP" || text == "BOTTOM";
            title_word
                && (other.start.1 - word.start.1).abs() < 0.5 * word.size
                && other.start.0 > word.start.0
                && other.start.0 - word.end.0 < 2.0 * word.size
        })
    };
    let numbers: Vec<(usize, usize)> = words
        .iter()
        .enumerate()
        .filter(|&(index, _)| !titled(index))
        .filter_map(|(index, word)| word.number().map(|n| (index, n)))
        .collect();
    if numbers.len() < 6 {
        return Vec::new();
    }
    let points: Vec<(f64, f64)> = numbers.iter().map(|&(i, _)| words[i].center()).collect();
    // Numbers of one drawing are about a pitch apart; drawings lie further apart.
    let mut nearest: Vec<f64> = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            points
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != i)
                .map(|(_, q)| distance(*p, *q))
                .fold(f64::INFINITY, f64::min)
        })
        .collect();
    nearest.sort_by(f64::total_cmp);
    let typical = nearest[nearest.len() / 2];
    let names: Vec<usize> = (0..words.len())
        .filter(|&i| words[i].number().is_none())
        .collect();
    let page_text: String = words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let exposed_note = [
        "Bottom pad",
        "bottom pad",
        "exposed pad",
        "Exposed pad",
        "thermal pad",
        "Thermal pad",
    ]
    .iter()
    .any(|note| page_text.contains(note));

    // Exactly 1 to N, each once.
    let whole = |cluster: &[usize]| {
        let mut seen: Vec<usize> = cluster.iter().map(|&k| numbers[k].1).collect();
        seen.sort_unstable();
        seen.len() >= 6 && seen.iter().enumerate().all(|(i, &n)| n == i + 1)
    };
    let center_of = |cluster: &[usize]| {
        let (sx, sy) = cluster
            .iter()
            .fold((0.0, 0.0), |(x, y), &k| (x + points[k].0, y + points[k].1));
        (sx / cluster.len() as f64, sy / cluster.len() as f64)
    };
    // The two rows of a narrow DIP may lie further apart than its pins: two
    // halves that only together make 1 to N are one drawing.
    let mut drawings: Vec<Vec<usize>> = Vec::new();
    let mut halves: Vec<Vec<usize>> = Vec::new();
    for group in clusters(&points, typical * 3.5) {
        if whole(&group) {
            drawings.push(group);
        } else {
            halves.push(group);
        }
    }
    while let Some(group) = halves.pop() {
        let here = center_of(&group);
        let nearest = |list: &[Vec<usize>]| {
            list.iter()
                .enumerate()
                .filter(|(_, other)| whole(&[group.as_slice(), other.as_slice()].concat()))
                .min_by(|a, b| {
                    distance(here, center_of(a.1)).total_cmp(&distance(here, center_of(b.1)))
                })
                .map(|(index, _)| index)
        };
        // The first half of a DIP is 1 to N/2, complete on its own: the other
        // half continuing it wins over taking it alone.
        if let Some(index) = nearest(&halves) {
            let other = halves.remove(index);
            drawings.push([group, other].concat());
        } else if let Some(index) = nearest(&drawings) {
            let other = drawings.remove(index);
            drawings.push([group, other].concat());
        }
    }
    // As the page reads: rows from the top, in a row from the left.
    drawings.sort_by(|a, b| {
        let (ax, ay) = center_of(a);
        let (bx, by) = center_of(b);
        let row = |y: f64| (y / (typical * 15.0)).floor();
        row(ay).total_cmp(&row(by)).then(ax.total_cmp(&bx))
    });
    let centers: Vec<(f64, f64)> = drawings.iter().map(|group| center_of(group)).collect();
    // A title or a note belongs to the drawing it is nearest to.
    let nearest_drawing = |at: (f64, f64)| {
        centers
            .iter()
            .enumerate()
            .min_by(|a, b| distance(at, *a.1).total_cmp(&distance(at, *b.1)))
            .map(|(index, _)| index)
    };

    let mut found = Vec::new();
    // Per drawing found: no package name was drawn and it has four sides.
    let mut unnamed: Vec<bool> = Vec::new();
    for (drawing, cluster) in drawings.iter().enumerate() {
        let count = cluster.len();
        let center = centers[drawing];
        // Two narrow columns (or rows) of numbers are a dual package, however
        // tall it is drawn; otherwise the pins face out on four sides.
        let bands = |values: Vec<f64>| {
            let low = values.iter().copied().fold(f64::INFINITY, f64::min);
            let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let narrow = values
                .iter()
                .all(|v| (v - low).abs() < typical || (v - high).abs() < typical);
            (narrow && high - low > 2.0 * typical).then_some((low + high) / 2.0)
        };
        let columns = bands(cluster.iter().map(|&k| points[k].0).collect());
        let rows = bands(cluster.iter().map(|&k| points[k].1).collect());
        let mut sides = [false; 4];
        let mut pins = Vec::with_capacity(count);
        let mut complete = true;
        let mut cluster_sorted = cluster.clone();
        cluster_sorted.sort_by_key(|&k| numbers[k].1);
        for &k in &cluster_sorted {
            let at = points[k];
            let size = words[numbers[k].0].size;
            let (dx, dy) = (at.0 - center.0, at.1 - center.1);
            // Out from the middle of the drawing, along its main axis.
            let outward = if let Some(middle) = columns {
                let left = at.0 < middle;
                sides[if left { 0 } else { 1 }] = true;
                (if left { -1.0 } else { 1.0 }, 0.0)
            } else if let Some(middle) = rows {
                let up = at.1 < middle;
                sides[if up { 2 } else { 3 }] = true;
                (0.0, if up { -1.0 } else { 1.0 })
            } else if dx.abs() >= dy.abs() {
                sides[if dx < 0.0 { 0 } else { 1 }] = true;
                (dx.signum(), 0.0)
            } else {
                sides[if dy < 0.0 { 2 } else { 3 }] = true;
                (0.0, dy.signum())
            };
            // Candidates beyond the number, in line with it.
            let mut beyond: Vec<(f64, usize)> = names
                .iter()
                .filter_map(|&i| {
                    let word = &words[i];
                    let c = word.center();
                    let ahead = (c.0 - at.0) * outward.0 + (c.1 - at.1) * outward.1;
                    let across = ((c.0 - at.0) * outward.1 - (c.1 - at.1) * outward.0).abs();
                    let reach = distance_to_word(at, word);
                    (ahead > 0.0 && across < 1.2 * size.max(word.size) && reach < 40.0 * size)
                        .then_some((reach, i))
                })
                .collect();
            beyond.sort_by(|a, b| a.0.total_cmp(&b.0));
            let Some(&(_, first)) = beyond.first() else {
                complete = false;
                break;
            };
            let name = words[first].text.trim().to_owned();
            let functions = beyond
                .get(1)
                .map(|&(_, i)| words[i].text.trim())
                .filter(|text| text.starts_with('('))
                .map(functions_of)
                .unwrap_or_default();
            pins.push(DrawnPin {
                number: numbers[k].1.to_string(),
                name,
                functions,
            });
        }
        if !complete
            || pins
                .iter()
                .any(|pin| pin.name.is_empty() || pin.name.starts_with('('))
        {
            continue;
        }
        let four = sides.iter().all(|&side| side);
        let two = (sides[0] && sides[1] && !sides[2] && !sides[3])
            || (sides[2] && sides[3] && !sides[0] && !sides[1]);
        if !(four || two) {
            continue;
        }
        // The title and a note on an exposed pad: those nearest to this drawing.
        let extent = cluster
            .iter()
            .map(|&k| distance(points[k], center))
            .fold(0.0, f64::max);
        let mine = |word: &Word| {
            nearest_drawing(word.center()) == Some(drawing)
                && distance(word.center(), center) < extent * 4.0
        };
        let pad_note = exposed_note
            && names.iter().map(|&i| &words[i]).any(|word| {
                let text = word.text.trim().to_lowercase();
                mine(word)
                    && ["bottom", "exposed", "thermal"]
                        .iter()
                        .any(|note| text.starts_with(note))
            });
        let family = names
            .iter()
            .map(|&i| &words[i])
            .filter(|word| mine(word))
            .find_map(|word| {
                let text = word.text.trim().trim_end_matches(',').to_uppercase();
                FAMILIES
                    .iter()
                    .find(|family| text == **family)
                    .map(|family| (*family).to_owned())
            });
        let arrangement = if two {
            Arrangement::Dual
        } else if family
            .as_deref()
            .is_some_and(|f| f.contains("QFN") || f == "MLF")
            || (family.is_none() && pad_note)
        {
            Arrangement::QuadExposed
        } else {
            Arrangement::Quad
        };
        unnamed.push(family.is_none() && arrangement != Arrangement::Dual);
        let named = family.unwrap_or_else(|| {
            match arrangement {
                Arrangement::Dual => "DIP",
                Arrangement::Quad => "QFP",
                Arrangement::QuadExposed => "QFN",
            }
            .to_owned()
        });
        found.push(Pinout {
            page,
            title: format!("{count} {named}"),
            arrangement,
            pins,
        });
    }
    // Notes on an exposed pad are often set beside the next drawing. When the
    // page has as many of them as unnamed four-sided drawings, each of those
    // has its pad.
    let notes = words
        .iter()
        .filter(|word| {
            let text = word.text.trim().to_lowercase();
            ["bottom", "exposed", "thermal"]
                .iter()
                .any(|note| text.starts_with(note))
        })
        .count();
    let waiting = unnamed.iter().filter(|&&open| open).count();
    if exposed_note && waiting > 0 && notes >= waiting {
        for (pinout, open) in found.iter_mut().zip(&unnamed) {
            if *open && pinout.arrangement == Arrangement::Quad {
                pinout.arrangement = Arrangement::QuadExposed;
                pinout.title = format!("{} QFN", pinout.pins.len());
            }
        }
    }
    found
}

/// Reads the pinout drawings of a PDF: the pages on pins first, at most
/// `MAX_SCANNED` pages in all. `pin_pages` are the pages the text index
/// marked as being about pins, 1-based.
pub fn read_pinouts(bytes: &[u8], pin_pages: &[u32]) -> Result<Vec<Pinout>, DatasheetError> {
    read_pinouts_with(bytes, pin_pages, &mut |_, _| ())
}

/// Like [`read_pinouts`], telling `progress` after each page how many of
/// how many pages are read.
pub fn read_pinouts_with(
    bytes: &[u8],
    pin_pages: &[u32],
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Vec<Pinout>, DatasheetError> {
    if bytes.len() > MAX_PDF_BYTES {
        return Err(DatasheetError::TooLarge);
    }
    if !bytes.starts_with(b"%PDF") {
        return Err(DatasheetError::Unreadable);
    }
    let document = std::panic::catch_unwind(|| Document::load_mem(bytes))
        .map_err(|_| DatasheetError::Unreadable)?
        .map_err(|_| DatasheetError::Unreadable)?;
    let mut found = Vec::new();
    let total = pin_pages.len().min(MAX_SCANNED);
    progress(0, total);
    for (index, &page) in pin_pages.iter().take(MAX_SCANNED).enumerate() {
        found.extend(pinouts_on(&words_of(&document, page), page));
        progress(index + 1, total);
    }
    // The same package drawn twice (a second figure) counts once.
    let mut unique: Vec<Pinout> = Vec::new();
    for pinout in found {
        if !unique
            .iter()
            .any(|known| known.title == pinout.title && known.pins == pinout.pins)
        {
            unique.push(pinout);
        }
    }
    Ok(unique)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn word(text: &str, x: f64, y: f64, vertical: bool) -> Word {
        let length = 4.0 * text.len() as f64;
        Word {
            text: text.to_owned(),
            start: (x, y),
            end: if vertical {
                (x, y - length)
            } else {
                (x + length, y)
            },
            size: 6.0,
            spaced: false,
        }
    }

    /// An 8-pin dual drawing: numbers inside the outline, names outside.
    fn dual() -> Vec<Word> {
        let mut words = Vec::new();
        let left = ["VCC", "IN", "OUT", "GND"];
        let right = ["NC", "EN", "FB", "SW"];
        for (row, name) in left.iter().enumerate() {
            let y = 100.0 + 20.0 * row as f64;
            words.push(word(&(row + 1).to_string(), 100.0, y, false));
            words.push(word(name, 70.0, y, false));
            words.push(word("(ALT/X)", 30.0, y, false));
        }
        for (row, name) in right.iter().enumerate() {
            // Counter-clockwise: 8 at the top right, 5 at the bottom.
            let y = 100.0 + 20.0 * (3 - row) as f64;
            words.push(word(&(row + 5).to_string(), 160.0, y, false));
            words.push(word(name, 180.0, y, false));
        }
        words.push(word("PDIP", 120.0, 190.0, false));
        words
    }

    #[test]
    fn a_dual_drawing_gives_each_number_its_name() {
        let found = pinouts_on(&dual(), 3);
        assert_eq!(found.len(), 1);
        let pinout = &found[0];
        assert_eq!(pinout.title, "8 PDIP");
        assert_eq!(pinout.arrangement, Arrangement::Dual);
        let names: Vec<_> = pinout
            .pins
            .iter()
            .map(|p| (p.number.as_str(), p.name.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("1", "VCC"),
                ("2", "IN"),
                ("3", "OUT"),
                ("4", "GND"),
                ("5", "NC"),
                ("6", "EN"),
                ("7", "FB"),
                ("8", "SW")
            ]
        );
        assert_eq!(pinout.pins[0].functions, ["ALT", "X"]);
        assert!(pinout.pins[4].functions.is_empty());
    }

    #[test]
    fn a_quad_drawing_with_rotated_names_and_a_pad_note_is_a_qfn() {
        let mut words = Vec::new();
        let pitch = 15.0;
        // 12 pins, 3 a side: left down, bottom right, right up, top left.
        for i in 0..3 {
            let along = 100.0 + pitch * i as f64;
            words.push(word(&(i + 1).to_string(), 80.0, along, false));
            words.push(word(&format!("L{i}"), 55.0, along, false));
            words.push(word(&(i + 4).to_string(), along, 160.0, false));
            words.push(word(&format!("B{i}"), along, 190.0, true));
            words.push(word(
                &(i + 7).to_string(),
                160.0,
                130.0 - pitch * i as f64,
                false,
            ));
            words.push(word(
                &format!("R{i}"),
                180.0,
                130.0 - pitch * i as f64,
                false,
            ));
            words.push(word(
                &(i + 10).to_string(),
                130.0 - pitch * i as f64,
                80.0,
                false,
            ));
            words.push(word(&format!("T{i}"), 130.0 - pitch * i as f64, 60.0, true));
        }
        words.push(word(
            "Bottom pad should be soldered to ground.",
            60.0,
            230.0,
            false,
        ));
        let found = pinouts_on(&words, 1);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].arrangement, Arrangement::QuadExposed);
        assert_eq!(found[0].title, "12 QFN");
        let names: Vec<_> = found[0].pins.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            ["L0", "L1", "L2", "B0", "B1", "B2", "R0", "R1", "R2", "T0", "T1", "T2"]
        );
    }

    #[test]
    fn a_drawing_with_a_missing_number_is_not_taken() {
        let words: Vec<Word> = dual().into_iter().filter(|w| w.text != "6").collect();
        assert!(pinouts_on(&words, 1).is_empty());
    }

    #[test]
    fn two_drawings_on_one_page_are_kept_apart() {
        let mut words = dual();
        words.extend(dual().into_iter().map(|w| Word {
            start: (w.start.0 + 400.0, w.start.1),
            end: (w.end.0 + 400.0, w.end.1),
            ..w
        }));
        assert_eq!(pinouts_on(&words, 1).len(), 2);
    }

    /// A page written for this test (`tests/fixtures/make_pinout_pdf.py`):
    /// an 8-pin DIP and a 16-pin QFN with rotated names and a pad note.
    #[test]
    fn reading_reports_every_page() {
        let bytes = include_bytes!("../tests/fixtures/pinout-drawing.pdf");
        let mut steps = Vec::new();
        let found = read_pinouts_with(bytes, &[1, 1], &mut |done, total| steps.push((done, total)))
            .unwrap();
        assert_eq!(steps, vec![(0, 2), (1, 2), (2, 2)]);
        // The same drawings on two pages count once.
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn a_real_pdf_page_with_two_drawings_is_read() {
        let bytes = include_bytes!("../tests/fixtures/pinout-drawing.pdf");
        let found = read_pinouts(bytes, &[1]).unwrap();
        let summary: Vec<String> = found
            .iter()
            .map(|p| {
                let pins: Vec<String> = p
                    .pins
                    .iter()
                    .map(|pin| format!("{}={}", pin.number, pin.name))
                    .collect();
                format!("{} {:?}: {}", p.title, p.arrangement, pins.join(" "))
            })
            .collect();
        assert_eq!(found.len(), 2, "{summary:#?}");
        let dip = found.iter().find(|p| p.title == "8 PDIP").unwrap();
        let names: Vec<_> = dip.pins.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            ["VCC", "RX", "TX", "GND", "SCK", "MISO", "MOSI", "RESET"],
            "{summary:#?}"
        );
        assert_eq!(dip.pins[1].functions, ["PCINT1", "RXD"]);
        let qfn = found.iter().find(|p| p.pins.len() == 16).unwrap();
        assert_eq!(qfn.arrangement, Arrangement::QuadExposed, "{summary:#?}");
        assert_eq!(qfn.title, "16 QFN");
        let names: Vec<_> = qfn.pins.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "P1", "P2", "P3", "P4", "B1", "B2", "B3", "B4", "R1", "R2", "R3", "R4", "T1", "T2",
                "T3", "T4"
            ],
            "{summary:#?}"
        );
    }

    #[test]
    fn files_that_are_no_pdf_are_refused() {
        assert_eq!(
            read_pinouts(b"no pdf", &[1]),
            Err(DatasheetError::Unreadable)
        );
    }

    /// The datasheet the user gave as the example; not part of the
    /// repository. Run with `TRONICCAD_PINOUT_PDF=<path> cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn the_example_datasheet_gives_its_four_packages() {
        let path = std::env::var("TRONICCAD_PINOUT_PDF").unwrap();
        let bytes = std::fs::read(path).unwrap();
        let found = read_pinouts(&bytes, &[12]).unwrap();
        let titles: Vec<_> = found.iter().map(|p| p.title.as_str()).collect();
        println!("{titles:?}");
        for pinout in &found {
            let pins: Vec<_> = pinout
                .pins
                .iter()
                .map(|p| format!("{}={}", p.number, p.name))
                .collect();
            println!(
                "{} {:?}: {}",
                pinout.title,
                pinout.arrangement,
                pins.join(" ")
            );
        }
        assert_eq!(found.len(), 4, "{titles:?}");
        let pdip = found.iter().find(|p| p.title == "28 PDIP").unwrap();
        assert_eq!(pdip.pins[0].name, "PC6");
        assert_eq!(pdip.pins[6].name, "VCC");
        assert_eq!(pdip.pins[27].name, "PC5");
        let tqfp = found.iter().find(|p| p.title == "32 TQFP").unwrap();
        assert_eq!(tqfp.arrangement, Arrangement::Quad);
        assert_eq!(tqfp.pins[0].name, "PD3");
        // Pin 19 is ADC6, pin 20 AREF; the functions come from the brackets.
        assert_eq!(tqfp.pins[18].name, "ADC6");
        assert_eq!(tqfp.pins[19].name, "AREF");
        assert_eq!(tqfp.pins[17].name, "AVCC");
        assert_eq!(tqfp.pins[0].functions, ["PCINT19", "OC2B", "INT1"]);
        assert!(
            found
                .iter()
                .filter(|p| p.arrangement == Arrangement::QuadExposed)
                .count()
                == 2
        );
    }
}

/// The part name a datasheet prints at the top of most pages, such as
/// `ATmega48A/PA/88A/PA/168A/PA/328/P`: the most frequent of the first lines,
/// found on at least three pages and a third of them.
pub fn printed_name(pages: &[String]) -> Option<String> {
    let mut counts: std::collections::BTreeMap<&str, usize> = Default::default();
    for page in pages {
        let mut seen = std::collections::HashSet::new();
        for line in page
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .take(2)
        {
            if seen.insert(line) {
                *counts.entry(line).or_default() += 1;
            }
        }
    }
    let looks_like_a_name = |line: &str| {
        let length = line.chars().count();
        (3..=80).contains(&length)
            && line.chars().any(|c| c.is_ascii_digit())
            && line.chars().any(|c| c.is_ascii_alphabetic())
            && !line.to_lowercase().contains("page")
            && !line.contains('©')
            && !line.to_lowercase().contains(" inc")
    };
    counts
        .into_iter()
        .filter(|&(line, count)| count >= 3 && count * 3 >= pages.len() && looks_like_a_name(line))
        .max_by_key(|&(_, count)| count)
        .map(|(line, _)| line.to_owned())
}

#[cfg(test)]
mod name_tests {
    use super::printed_name;

    #[test]
    fn the_name_on_most_pages_is_the_part() {
        let page = |head: &str| format!("{head}\nText of the page");
        let mut pages = vec![page("2020 Microchip Technology Inc. Data Sheet Complete")];
        pages.extend((0..5).map(|_| page("ATmega48A/PA/88A/PA/168A/PA/328/P")));
        assert_eq!(
            printed_name(&pages).as_deref(),
            Some("ATmega48A/PA/88A/PA/168A/PA/328/P")
        );
        assert_eq!(printed_name(&pages[..2]), None, "two pages say nothing");
    }
}
