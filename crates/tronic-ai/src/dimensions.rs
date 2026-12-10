//! Dimension tables of package drawings, read on this computer without a
//! model. Specification: `docs/specs/package-dimensions.md`.
//!
//! A table has a head line with MIN, NOM (or TYP) and MAX, often twice for
//! millimetres and inches, and below it one line per dimension: its JEDEC
//! symbol (A, A1, b, D, E, E1, e, L …) and the values. Words are placed by
//! their position on the page, so a value goes to the column it stands
//! under. Millimetres are taken when the table has them; inches are turned
//! into millimetres. A table without a unit is read as millimetres and says
//! so. Nothing here decides what the values mean for a package: that is
//! `tronic_library::dimensions_from_rows`, after the user has looked.

use pdf_extract::Document;
use serde::Serialize;
use tronic_library::DimensionRow;

use crate::datasheet::{package_family, DatasheetError, MAX_PDF_BYTES};
use crate::pinout::{words_of, Word};

/// Pages read at most when looking for tables.
const MAX_SCANNED: usize = 40;
/// Last pages read when a PDF is longer than its text index.
const TAIL_PAGES: u32 = 30;
/// Lines of a table at most.
const MAX_ROWS: usize = 30;
/// The symbols a dimension table uses for what a footprint and body need.
const SYMBOLS: [&str; 22] = [
    "A", "A1", "A2", "A3", "b", "b1", "b2", "c", "D", "D1", "D2", "E", "E1", "E2", "e", "e1", "eA",
    "eB", "HE", "HD", "L", "L1",
];
const NM_PER_MM: f64 = 1_000_000.0;

/// One dimension table as found on a page.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DimensionTable {
    pub page: u32,
    /// The line naming the package above the table, such as "8-Lead SOIC".
    pub title: String,
    /// The package family that line names, such as "SOIC".
    pub family: Option<String>,
    /// The values were printed in inches and are turned into millimetres.
    pub inches: bool,
    /// No unit was found: the values are taken as millimetres.
    pub unit_assumed: bool,
    pub rows: Vec<DimensionRow>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Column {
    Min,
    Nom,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Unit {
    Millimetres,
    Inches,
}

/// A line of text: the words on one baseline, left to right.
struct Line {
    y: f64,
    size: f64,
    words: Vec<Word>,
}

impl Line {
    fn text(&self) -> String {
        self.words
            .iter()
            .map(|w| w.text.trim())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn horizontal(word: &Word) -> bool {
    let (dx, dy) = (word.end.0 - word.start.0, word.end.1 - word.start.1);
    (dx > 0.0 && dy.abs() <= dx * 0.1) || (dx == 0.0 && dy == 0.0)
}

/// Words of one page as lines, top to bottom. Only horizontal text counts:
/// tables are printed upright.
fn lines(words: &[Word]) -> Vec<Line> {
    let mut sorted: Vec<&Word> = words.iter().filter(|w| horizontal(w)).collect();
    sorted.sort_by(|a, b| a.start.1.total_cmp(&b.start.1));
    let mut lines: Vec<Line> = Vec::new();
    for word in sorted {
        match lines.last_mut() {
            Some(line) if (word.start.1 - line.y).abs() < 0.5 * line.size.max(word.size) => {
                line.words.push(word.clone());
            }
            _ => lines.push(Line {
                y: word.start.1,
                size: word.size,
                words: vec![word.clone()],
            }),
        }
    }
    for line in &mut lines {
        line.words.sort_by(|a, b| a.start.0.total_cmp(&b.start.0));
    }
    lines
}

fn center_x(word: &Word) -> f64 {
    (word.start.0 + word.end.0) / 2.0
}

fn clean(text: &str) -> String {
    text.trim()
        .trim_matches(|c: char| matches!(c, '.' | ':' | ',' | '(' | ')' | '[' | ']'))
        .to_uppercase()
}

fn column(text: &str) -> Option<Column> {
    match clean(text).as_str() {
        "MIN" | "MINIMUM" => Some(Column::Min),
        "NOM" | "NOMINAL" | "TYP" | "TYPICAL" => Some(Column::Nom),
        "MAX" | "MAXIMUM" => Some(Column::Max),
        _ => None,
    }
}

fn unit(text: &str) -> Option<Unit> {
    match clean(text).as_str() {
        "MILLIMETERS" | "MILLIMETRES" | "MILLIMETER" | "MILLIMETRE" | "MM" => {
            Some(Unit::Millimetres)
        }
        "INCHES" | "INCH" | "IN" => Some(Unit::Inches),
        _ => None,
    }
}

/// A printed value: "0.25", ".25", "0,25", also with BSC, REF or TYP
/// written onto it.
fn value(text: &str) -> Option<f64> {
    let mut t = text.trim().to_uppercase();
    for suffix in ["BSC", "REF", "TYP", "NOM"] {
        if let Some(rest) = t.strip_suffix(suffix) {
            t = rest.trim().to_owned();
        }
    }
    let t = t.replace(',', ".");
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    if t.matches('.').count() > 1 {
        return None;
    }
    t.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v < 1000.0)
}

fn symbol(text: &str) -> Option<String> {
    let t = text.trim().trim_end_matches(['.', ':']);
    SYMBOLS.contains(&t).then(|| t.to_owned())
}

/// The columns of a head line, grouped: a new group starts where MIN comes
/// again after NOM or MAX.
fn head(line: &Line) -> Option<Vec<Vec<(Column, f64)>>> {
    let found: Vec<(Column, f64)> = line
        .words
        .iter()
        .filter_map(|w| column(&w.text).map(|c| (c, center_x(w))))
        .collect();
    if !found.iter().any(|(c, _)| *c == Column::Min)
        || !found.iter().any(|(c, _)| *c == Column::Max)
    {
        return None;
    }
    let mut groups: Vec<Vec<(Column, f64)>> = Vec::new();
    for (c, x) in found {
        match groups.last_mut() {
            Some(group) if !(c == Column::Min && !group.is_empty()) => group.push((c, x)),
            _ => groups.push(vec![(c, x)]),
        }
    }
    Some(groups)
}

/// The unit of each column group: from the words in the lines just above
/// the head (or in it), the nearest one by position; otherwise a unit the
/// page names once, such as "Dimensions in millimeters".
fn units(lines: &[Line], at: usize, groups: &[Vec<(Column, f64)>]) -> Vec<Option<Unit>> {
    let above = at.saturating_sub(3);
    let labels: Vec<(Unit, f64)> = lines[above..=at]
        .iter()
        .flat_map(|line| line.words.iter())
        .filter_map(|w| unit(&w.text).map(|u| (u, center_x(w))))
        .collect();
    let page_unit = {
        let all: Vec<Unit> = lines
            .iter()
            .flat_map(|l| l.words.iter())
            .filter_map(|w| unit(&w.text))
            .collect();
        match all.first() {
            Some(first) if all.iter().all(|u| u == first) => Some(*first),
            _ => None,
        }
    };
    groups
        .iter()
        .map(|group| {
            let middle = group.iter().map(|(_, x)| x).sum::<f64>() / group.len() as f64;
            labels
                .iter()
                .min_by(|a, b| (a.1 - middle).abs().total_cmp(&(b.1 - middle).abs()))
                .map(|(u, _)| *u)
                .or(page_unit)
        })
        .collect()
}

/// The line naming the package: the nearest line above the table with a
/// package family in it.
fn title(lines: &[Line], at: usize) -> (String, Option<String>) {
    for line in lines[..at].iter().rev() {
        let text = line.text();
        if let Some(family) = package_family(&text) {
            return (text, Some(family.to_owned()));
        }
    }
    (String::new(), None)
}

fn table_at(lines: &[Line], at: usize, page: u32) -> Option<DimensionTable> {
    let groups = head(&lines[at])?;
    let found_units = units(lines, at, &groups);
    // Millimetres if the table has them, else inches, else the first group.
    let choice = found_units
        .iter()
        .position(|u| *u == Some(Unit::Millimetres))
        .or_else(|| found_units.iter().position(|u| *u == Some(Unit::Inches)))
        .unwrap_or(0);
    let unit = found_units[choice];
    let factor = if unit == Some(Unit::Inches) {
        25.4
    } else {
        1.0
    };
    let all: Vec<(usize, Column, f64)> = groups
        .iter()
        .enumerate()
        .flat_map(|(g, group)| group.iter().map(move |(c, x)| (g, *c, *x)))
        .collect();
    let first_x = all.iter().map(|(_, _, x)| *x).fold(f64::MAX, f64::min);
    let spacing = {
        let mut xs: Vec<f64> = all.iter().map(|(_, _, x)| *x).collect();
        xs.sort_by(f64::total_cmp);
        xs.windows(2)
            .map(|w| w[1] - w[0])
            .fold(f64::MAX, f64::min)
            .max(lines[at].size)
    };
    let mut rows: Vec<DimensionRow> = Vec::new();
    let mut last_y = lines[at].y;
    let mut skipped = 0;
    for line in lines.iter().skip(at + 1) {
        if line.y - last_y > 4.0 * line.size.max(lines[at].size) || rows.len() >= MAX_ROWS {
            break;
        }
        if head(line).is_some() {
            break;
        }
        // The symbol is the last word left of the value columns; words
        // before it describe the dimension ("Terminal Width b").
        let left = line
            .words
            .iter()
            .position(|w| center_x(w) >= first_x - spacing / 2.0)
            .unwrap_or(line.words.len());
        let Some(name) = line.words[..left].last().and_then(|w| symbol(&w.text)) else {
            // Notes end the table; a single other line (such as the number
            // of leads) is passed over.
            let starts_notes = line
                .words
                .first()
                .is_some_and(|w| clean(&w.text).starts_with("NOTE"));
            if !rows.is_empty() && (starts_notes || skipped > 0) {
                break;
            }
            if !rows.is_empty() {
                skipped += 1;
            }
            last_y = line.y;
            continue;
        };
        skipped = 0;
        let mut row = DimensionRow {
            symbol: name,
            min: None,
            nom: None,
            max: None,
        };
        for word in &line.words[left..] {
            let Some(v) = value(&word.text) else {
                continue;
            };
            let x = center_x(word);
            let Some(&(g, c, cx)) = all
                .iter()
                .min_by(|a, b| (a.2 - x).abs().total_cmp(&(b.2 - x).abs()))
            else {
                continue;
            };
            if g != choice || (cx - x).abs() > spacing * 0.75 {
                continue;
            }
            let nm = Some((v * factor * NM_PER_MM).round() as i64);
            match c {
                Column::Min => row.min = nm,
                Column::Nom => row.nom = nm,
                Column::Max => row.max = nm,
            }
        }
        last_y = line.y;
        if (row.min, row.nom, row.max) == (None, None, None) {
            continue;
        }
        if !rows.iter().any(|known| known.symbol == row.symbol) {
            rows.push(row);
        }
    }
    if rows.len() < 3 {
        return None;
    }
    let (title, family) = title(lines, at);
    Some(DimensionTable {
        page,
        title,
        family,
        inches: unit == Some(Unit::Inches),
        unit_assumed: unit.is_none(),
        rows,
    })
}

/// The dimension tables among the words of one page.
fn tables_on(words: &[Word], page: u32) -> Vec<DimensionTable> {
    let lines = lines(words);
    (0..lines.len())
        .filter_map(|at| table_at(&lines, at, page))
        .collect()
}

/// Reads the dimension tables of the given pages (1-based), at most
/// `MAX_SCANNED`, telling `progress` after each page.
pub fn read_dimension_tables_with(
    bytes: &[u8],
    pages: &[u32],
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Vec<DimensionTable>, DatasheetError> {
    if bytes.len() > MAX_PDF_BYTES {
        return Err(DatasheetError::TooLarge);
    }
    if !bytes.starts_with(b"%PDF") {
        return Err(DatasheetError::Unreadable);
    }
    let document = std::panic::catch_unwind(|| Document::load_mem(bytes))
        .map_err(|_| DatasheetError::Unreadable)?
        .map_err(|_| DatasheetError::Unreadable)?;
    let total = pages.len().min(MAX_SCANNED);
    progress(0, total);
    let mut found = Vec::new();
    for (index, &page) in pages.iter().take(MAX_SCANNED).enumerate() {
        found.extend(tables_on(&words_of(&document, page), page));
        progress(index + 1, total);
    }
    Ok(found)
}

/// How many pages a PDF has, also beyond the pages whose text is read.
pub fn page_count(bytes: &[u8]) -> Result<u32, DatasheetError> {
    if bytes.len() > MAX_PDF_BYTES || !bytes.starts_with(b"%PDF") {
        return Err(DatasheetError::Unreadable);
    }
    let document = std::panic::catch_unwind(|| Document::load_mem(bytes))
        .map_err(|_| DatasheetError::Unreadable)?
        .map_err(|_| DatasheetError::Unreadable)?;
    Ok(document.get_pages().len() as u32)
}

/// The pages to look for tables on: those the text marks, and, when the
/// PDF has more pages than are read as text, its last pages, where long
/// datasheets put the package drawings.
pub fn pages_to_scan(texts: &[String], count: u32) -> Vec<u32> {
    let mut pages = table_pages(texts);
    let read = texts.len() as u32;
    if count > read {
        let first = (read + 1).max(count.saturating_sub(TAIL_PAGES) + 1);
        pages.extend(first..=count);
    }
    pages.truncate(MAX_SCANNED);
    pages
}

/// Pages that may hold a dimension table: package pages, and pages that
/// have MIN and MAX in their text with a package family.
pub fn table_pages(pages: &[String]) -> Vec<u32> {
    use crate::datasheet::{page_topic, PageTopic};
    pages
        .iter()
        .enumerate()
        .filter(|(_, text)| {
            let upper = text.to_uppercase();
            page_topic(text) == Some(PageTopic::Package)
                || (upper.contains("MIN")
                    && upper.contains("MAX")
                    && package_family(text).is_some())
        })
        .map(|(index, _)| index as u32 + 1)
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn word(text: &str, x: f64, y: f64) -> Word {
        Word {
            text: text.to_owned(),
            start: (x, y),
            end: (x + 4.0 * text.len() as f64, y),
            size: 7.0,
            spaced: true,
        }
    }

    /// A table in millimetres and inches, as many datasheets print it.
    fn soic_table() -> Vec<Word> {
        let mut words = vec![
            word("8-Lead", 40.0, 80.0),
            word("SOIC", 70.0, 80.0),
            word("MILLIMETERS", 90.0, 100.0),
            word("INCHES", 200.0, 100.0),
            word("SYMBOL", 40.0, 110.0),
        ];
        for (i, head) in ["MIN", "NOM", "MAX", "MIN", "NOM", "MAX"]
            .iter()
            .enumerate()
        {
            words.push(word(
                head,
                80.0 + 30.0 * i as f64 + if i > 2 { 20.0 } else { 0.0 },
                110.0,
            ));
        }
        let rows: [(&str, [&str; 6]); 7] = [
            ("A", ["1.35", "", "1.75", "0.053", "", "0.069"]),
            ("A1", ["0.10", "", "0.25", "0.004", "", "0.010"]),
            ("b", ["0.31", "", "0.51", "0.012", "", "0.020"]),
            ("D", ["4.80", "4.90", "5.00", "0.189", "0.193", "0.197"]),
            ("E", ["5.80", "6.00", "6.20", "0.228", "0.236", "0.244"]),
            ("E1", ["3.80", "3.90", "4.00", "0.150", "0.154", "0.157"]),
            ("e", ["", "1.27 BSC", "", "", "0.050 BSC", ""]),
        ];
        for (r, (symbol, values)) in rows.iter().enumerate() {
            let y = 120.0 + 10.0 * r as f64;
            words.push(word(symbol, 45.0, y));
            for (i, v) in values.iter().enumerate() {
                if !v.is_empty() {
                    let text = v.split(' ').next().unwrap();
                    words.push(word(
                        text,
                        78.0 + 30.0 * i as f64 + if i > 2 { 20.0 } else { 0.0 },
                        y,
                    ));
                }
            }
        }
        words.push(word("NOTES:", 40.0, 260.0));
        words
    }

    fn get<'a>(table: &'a DimensionTable, symbol: &str) -> &'a DimensionRow {
        table.rows.iter().find(|r| r.symbol == symbol).unwrap()
    }

    #[test]
    fn a_table_in_millimetres_and_inches_gives_the_millimetres() {
        let tables = tables_on(&soic_table(), 12);
        assert_eq!(tables.len(), 1);
        let table = &tables[0];
        assert_eq!(table.page, 12);
        assert_eq!(table.family.as_deref(), Some("SOIC"));
        assert!(!table.inches && !table.unit_assumed);
        assert_eq!(table.rows.len(), 7);
        let d = get(table, "D");
        assert_eq!(
            (d.min, d.nom, d.max),
            (Some(4_800_000), Some(4_900_000), Some(5_000_000))
        );
        let a = get(table, "A");
        assert_eq!(
            (a.min, a.nom, a.max),
            (Some(1_350_000), None, Some(1_750_000))
        );
        assert_eq!(get(table, "e").nom, Some(1_270_000));
    }

    #[test]
    fn a_table_in_inches_only_is_turned_into_millimetres() {
        let words: Vec<Word> = soic_table()
            .into_iter()
            .filter(|w| w.start.0 < 165.0 || w.start.0 > 185.0 || w.text == "INCHES")
            .filter(|w| w.text != "MILLIMETERS")
            .filter(|w| !(w.start.0 > 70.0 && w.start.0 < 160.0 && w.start.1 >= 110.0))
            .collect();
        let tables = tables_on(&words, 1);
        assert_eq!(tables.len(), 1);
        let table = &tables[0];
        assert!(table.inches);
        // 0.193 in = 4.9022 mm.
        assert_eq!(get(table, "D").nom, Some(4_902_200));
        assert_eq!(get(table, "e").nom, Some(1_270_000));
    }

    #[test]
    fn a_table_without_unit_says_so() {
        let words: Vec<Word> = soic_table()
            .into_iter()
            .filter(|w| w.text != "MILLIMETERS" && w.text != "INCHES")
            .collect();
        let table = &tables_on(&words, 1)[0];
        assert!(table.unit_assumed);
    }

    /// A table that names each dimension before its symbol, with a line
    /// without symbol in between, as Microchip prints them.
    #[test]
    fn symbols_after_their_description_are_found() {
        let mut words = vec![
            word("32-Lead", 40.0, 60.0),
            word("VQFN", 80.0, 60.0),
            word("Units", 60.0, 90.0),
            word("MILLIMETERS", 150.0, 90.0),
            word("Dimension", 40.0, 100.0),
            word("Limits", 80.0, 100.0),
            word("MIN", 140.0, 100.0),
            word("NOM", 170.0, 100.0),
            word("MAX", 200.0, 100.0),
        ];
        let rows: [(&[&str], &str, [&str; 3]); 6] = [
            (&["Number", "of", "Terminals"], "N", ["", "32", ""]),
            (&["Pitch"], "e", ["", "0.50", ""]),
            (&["Overall", "Height"], "A", ["0.80", "0.85", "1.00"]),
            (&["Overall", "Length"], "D", ["", "5.00", ""]),
            (&["Terminal", "Width"], "b", ["0.18", "0.23", "0.30"]),
            (&["Terminal", "Length"], "L", ["0.30", "0.40", "0.50"]),
        ];
        for (r, (description, symbol, values)) in rows.iter().enumerate() {
            let y = 110.0 + 10.0 * r as f64;
            for (i, part) in description.iter().enumerate() {
                words.push(word(part, 40.0 + 30.0 * i as f64, y));
            }
            words.push(word(symbol, 125.0, y));
            for (i, v) in values.iter().enumerate() {
                if !v.is_empty() {
                    words.push(word(v, 138.0 + 30.0 * i as f64, y));
                }
            }
        }
        words.push(word("Notes:", 40.0, 175.0));
        words.push(word("1.", 40.0, 185.0));
        words.push(word("E", 60.0, 185.0));
        let tables = tables_on(&words, 642);
        assert_eq!(tables.len(), 1);
        let table = &tables[0];
        let symbols: Vec<_> = table.rows.iter().map(|r| r.symbol.as_str()).collect();
        assert_eq!(symbols, ["e", "A", "D", "b", "L"]);
        assert_eq!(get(table, "b").nom, Some(230_000));
        assert_eq!(table.family.as_deref(), Some("VQFN"));
    }

    #[test]
    fn values_are_read_as_printed() {
        assert_eq!(value("0.25"), Some(0.25));
        assert_eq!(value(".25"), Some(0.25));
        assert_eq!(value("0,25"), Some(0.25));
        assert_eq!(value("1.27BSC"), Some(1.27));
        assert_eq!(value("REF"), None);
        assert_eq!(value("1.2.3"), None);
        assert_eq!(value("8°"), None);
        assert_eq!(symbol("E1"), Some("E1".to_owned()));
        assert_eq!(symbol("Pin"), None);
    }

    #[test]
    fn the_tables_of_a_real_pdf_page_are_read_and_give_packages() {
        use tronic_library::{dimensions_from_rows, land_pattern, Density, PackageFamily};
        let bytes = include_bytes!("../tests/fixtures/package-tables.pdf");
        let pages = crate::datasheet::pdf_pages(bytes).unwrap();
        assert_eq!(table_pages(&pages), vec![2]);
        let mut seen = Vec::new();
        let tables =
            read_dimension_tables_with(bytes, &[1, 2], &mut |done, total| seen.push((done, total)))
                .unwrap();
        assert_eq!(seen.last(), Some(&(2, 2)));
        assert_eq!(tables.len(), 2, "{tables:#?}");
        let dip = &tables[0];
        assert_eq!((dip.page, dip.family.as_deref()), (2, Some("PDIP")));
        assert!(!dip.inches);
        let row_ea = get(dip, "eA");
        assert_eq!(row_ea.nom, Some(7_620_000));
        let d = dimensions_from_rows(PackageFamily::Dip, 8, 0, 0, &dip.rows).unwrap();
        assert!(land_pattern(&d, Density::Nominal).is_ok());
        let qfn = &tables[1];
        assert_eq!(qfn.family.as_deref(), Some("QFN"));
        assert_eq!(get(qfn, "D2").nom, Some(1_700_000));
        assert_eq!(get(qfn, "A1").min, Some(0));
        let d = dimensions_from_rows(PackageFamily::NoLeadQuad, 16, 0, 0, &qfn.rows).unwrap();
        let pattern = land_pattern(&d, Density::Nominal).unwrap();
        assert_eq!(pattern.pads.len(), 17);
    }

    /// The datasheet the user gave as the example; not part of the
    /// repository. Run with `TRONICCAD_PINOUT_PDF=<path> cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn the_example_datasheet_gives_its_dimension_tables() {
        let path = std::env::var("TRONICCAD_PINOUT_PDF").unwrap();
        let bytes = std::fs::read(path).unwrap();
        let pages = crate::datasheet::pdf_pages(&bytes).unwrap();
        let wanted = pages_to_scan(&pages, page_count(&bytes).unwrap());
        println!("pages {wanted:?}");
        let tables = read_dimension_tables_with(&bytes, &wanted, &mut |_, _| ()).unwrap();
        for table in &tables {
            let rows: Vec<_> = table
                .rows
                .iter()
                .map(|r| format!("{}={:?}/{:?}/{:?}", r.symbol, r.min, r.nom, r.max))
                .collect();
            println!(
                "p{} {:?} {:?} inch={} assumed={}: {}",
                table.page,
                table.title,
                table.family,
                table.inches,
                table.unit_assumed,
                rows.join(" ")
            );
        }
        // The VQFN-32 (32M1-A) on page 642 gives a footprint with its exposed pad.
        let vqfn = tables
            .iter()
            .find(|t| t.family.as_deref() == Some("VQFN"))
            .unwrap();
        let d = tronic_library::dimensions_from_rows(
            tronic_library::PackageFamily::NoLeadQuad,
            32,
            0,
            0,
            &vqfn.rows,
        )
        .unwrap();
        let pattern = tronic_library::land_pattern(&d, tronic_library::Density::Nominal).unwrap();
        assert_eq!(pattern.pads.len(), 33);
        println!(
            "pad 1 {:?}, pad 33 {:?}",
            pattern.pads[0].size, pattern.pads[32].size
        );
    }

    #[test]
    fn text_without_a_head_line_is_no_table() {
        let words: Vec<Word> = soic_table()
            .into_iter()
            .filter(|w| column(&w.text).is_none())
            .collect();
        assert!(tables_on(&words, 1).is_empty());
    }
}
