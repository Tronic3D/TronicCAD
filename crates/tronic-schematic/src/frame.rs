//! Drawing frame and title block of schematic sheets.
//! Specification: `docs/specs/drawing-frame.md`.
//!
//! The paper lies with its top left corner at the origin of the sheet, in
//! the sheet's coordinates (nanometres, Y downwards). ISO sheets follow
//! ISO 216 and the frame ISO 5457: a 20 mm filing margin on the left, 10 mm
//! elsewhere, a 0.7 mm frame line, grid fields of 50 mm counted from the
//! centring marks (the outermost field takes the rest), letters downwards
//! without I and O, numbers to the right. ANSI and ARCH sheets get the
//! same kind of frame with 0.5 inch margins; their frame is not checked
//! against ASME Y14.1.
//!
//! The title block is a template of lines and texts. A text may hold
//! placeholders: `{label.title}` for a field name in the language of the
//! interface (the interface passes the names in, the backend has no
//! display text), `{title}` for a value the user typed, and `{sheet}`,
//! `{sheets}`, `{sheet_name}` for what the program knows.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

use crate::geometry::Point;

const MM: i64 = 1_000_000;
const UM: i64 = 1000;
const INCH: i64 = 25_400_000;
/// Largest logo, as stored (base64 of at most 200 KiB).
pub const MAX_LOGO_BYTES: usize = 200 * 1024;
const MAX_VALUES: usize = 40;
const MAX_VALUE_CHARS: usize = 200;
const MAX_TEMPLATE_ITEMS: usize = 400;

/// Sheet sizes by series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperSize {
    A4,
    A3,
    A2,
    A1,
    A0,
    AnsiA,
    AnsiB,
    AnsiC,
    AnsiD,
    AnsiE,
    ArchA,
    ArchB,
    ArchC,
    ArchD,
    ArchE,
    ArchE1,
}

impl PaperSize {
    pub const ALL: [PaperSize; 16] = [
        PaperSize::A4,
        PaperSize::A3,
        PaperSize::A2,
        PaperSize::A1,
        PaperSize::A0,
        PaperSize::AnsiA,
        PaperSize::AnsiB,
        PaperSize::AnsiC,
        PaperSize::AnsiD,
        PaperSize::AnsiE,
        PaperSize::ArchA,
        PaperSize::ArchB,
        PaperSize::ArchC,
        PaperSize::ArchD,
        PaperSize::ArchE,
        PaperSize::ArchE1,
    ];

    /// Short side and long side.
    pub fn sides(self) -> (i64, i64) {
        let mm = |a: i64, b: i64| (a * MM, b * MM);
        let inch = |a: i64, b: i64| (a * INCH / 2, b * INCH / 2);
        match self {
            PaperSize::A4 => mm(210, 297),
            PaperSize::A3 => mm(297, 420),
            PaperSize::A2 => mm(420, 594),
            PaperSize::A1 => mm(594, 841),
            PaperSize::A0 => mm(841, 1189),
            // In half inches, so that 8.5 × 11 stays exact.
            PaperSize::AnsiA => inch(17, 22),
            PaperSize::AnsiB => inch(22, 34),
            PaperSize::AnsiC => inch(34, 44),
            PaperSize::AnsiD => inch(44, 68),
            PaperSize::AnsiE => inch(68, 88),
            PaperSize::ArchA => inch(18, 24),
            PaperSize::ArchB => inch(24, 36),
            PaperSize::ArchC => inch(36, 48),
            PaperSize::ArchD => inch(48, 72),
            PaperSize::ArchE => inch(72, 96),
            PaperSize::ArchE1 => inch(60, 84),
        }
    }

    pub fn is_iso(self) -> bool {
        matches!(
            self,
            PaperSize::A4 | PaperSize::A3 | PaperSize::A2 | PaperSize::A1 | PaperSize::A0
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    #[default]
    Landscape,
    Portrait,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaperFormat {
    pub size: PaperSize,
    #[serde(default)]
    pub orientation: Orientation,
}

impl PaperFormat {
    /// Width and height of the sheet.
    pub fn paper(self) -> Point {
        let (short, long) = self.size.sides();
        match self.orientation {
            Orientation::Landscape => Point::new(long, short),
            Orientation::Portrait => Point::new(short, long),
        }
    }

    /// Margins left, top, right and bottom between paper edge and frame.
    pub fn margins(self) -> [i64; 4] {
        if self.size.is_iso() {
            [20 * MM, 10 * MM, 10 * MM, 10 * MM]
        } else {
            let half_inch = INCH / 2;
            [half_inch; 4]
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Start,
    Middle,
    End,
}

/// A text of a title block template. `at` is the left (or middle, or right)
/// end of its baseline, relative to the top left corner of the block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateText {
    pub at: Point,
    /// Height of capitals.
    pub height: i64,
    pub text: String,
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default)]
    pub bold: bool,
}

/// A title block: lines and texts in a box anchored at the bottom right
/// corner of the frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TitleBlockTemplate {
    pub name: String,
    pub size: Point,
    pub lines: Vec<[Point; 2]>,
    pub texts: Vec<TemplateText>,
    /// Where the logo goes, as top left and bottom right corner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<[Point; 2]>,
}

/// A logo picture for the title block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Logo {
    /// `image/png` or `image/jpeg`.
    pub mime: String,
    /// The file, base64.
    pub data: String,
}

/// The frame of a schematic: paper, title block and its values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawingFrame {
    pub format: PaperFormat,
    pub template: TitleBlockTemplate,
    #[serde(default)]
    pub values: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<Logo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum FrameError {
    #[error("the logo must be a PNG or JPEG file of at most 200 KiB")]
    BadLogo,
    #[error("a title block value is too long or there are too many")]
    TooMuchText,
    #[error("the title block does not fit inside the frame")]
    TemplateTooLarge,
    #[error("the title block template has too many lines or texts")]
    TooManyItems,
}

/// The built-in title block templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuiltinTemplate {
    /// Fields of ISO 7200, 180 mm wide (fits an A4 sheet upright).
    Iso7200,
    /// A block for ANSI and ARCH sheets, after the fields usual in the US.
    Ansi,
}

fn p(x: f64, y: f64) -> Point {
    Point::new(
        (x * MM as f64).round() as i64,
        (y * MM as f64).round() as i64,
    )
}

fn label(x: f64, y: f64, key: &str) -> TemplateText {
    TemplateText {
        at: p(x + 1.0, y + 2.6),
        height: 1_800 * UM,
        text: format!("{{label.{key}}}"),
        align: TextAlign::Start,
        bold: false,
    }
}

fn value(x: f64, y: f64, key: &str, height: f64, bold: bool) -> TemplateText {
    TemplateText {
        at: p(x + 1.0, y),
        height: (height * MM as f64).round() as i64,
        text: format!("{{{key}}}"),
        align: TextAlign::Start,
        bold,
    }
}

fn line(a: (f64, f64), b: (f64, f64)) -> [Point; 2] {
    [p(a.0, a.1), p(b.0, b.1)]
}

/// A cell: its label at the top, its value below.
fn cell(texts: &mut Vec<TemplateText>, x: f64, y: f64, key: &str, value_y: f64) {
    texts.push(label(x, y, key));
    texts.push(value(x, y + value_y, key, 3.5, false));
}

impl BuiltinTemplate {
    pub fn template(self) -> TitleBlockTemplate {
        match self {
            BuiltinTemplate::Iso7200 => {
                // Compact after ISO 7200: 180 mm wide, 32 mm high, with the
                // text heights of ISO 3098 (labels 1.8 mm, values 2.5 mm,
                // number and title 3.5 mm).
                let (w, h) = (180.0, 32.0);
                let mut lines = vec![
                    line((0.0, 0.0), (w, 0.0)),
                    line((0.0, 0.0), (0.0, h)),
                    line((0.0, 7.0), (w, 7.0)),
                    line((125.0, 15.0), (w, 15.0)),
                    line((45.0, 23.0), (w, 23.0)),
                ];
                for (x, top, bottom) in [
                    (45.0, 0.0, h),
                    (85.0, 0.0, 7.0),
                    (125.0, 0.0, h),
                    (145.0, 15.0, 23.0),
                    (75.0, 23.0, h),
                    (90.0, 23.0, h),
                ] {
                    lines.push(line((x, top), (x, bottom)));
                }
                let mut texts = Vec::new();
                let small =
                    |texts: &mut Vec<TemplateText>, x: f64, y: f64, key: &str, below: f64| {
                        texts.push(label(x, y, key));
                        texts.push(value(x, y + below, key, 2.5, false));
                    };
                small(&mut texts, 0.0, 0.0, "department", 5.9);
                small(&mut texts, 45.0, 0.0, "creator", 5.9);
                small(&mut texts, 85.0, 0.0, "approved", 5.9);
                small(&mut texts, 125.0, 0.0, "document_type", 5.9);
                texts.push(label(0.0, 7.0, "owner"));
                texts.push(value(0.0, 13.0, "owner", 2.5, true));
                texts.push(label(45.0, 7.0, "title"));
                texts.push(value(45.0, 15.5, "title", 3.5, true));
                texts.push(value(45.0, 20.8, "subtitle", 2.5, false));
                texts.push(label(125.0, 7.0, "number"));
                texts.push(value(125.0, 14.0, "number", 3.5, true));
                small(&mut texts, 125.0, 15.0, "revision", 6.5);
                small(&mut texts, 145.0, 15.0, "date", 6.5);
                small(&mut texts, 45.0, 23.0, "status", 7.5);
                small(&mut texts, 75.0, 23.0, "language", 7.5);
                small(&mut texts, 90.0, 23.0, "sheet_name", 7.5);
                texts.push(label(125.0, 23.0, "sheet"));
                texts.push(value(125.0, 30.5, "sheet", 2.5, false));
                texts.push(TemplateText {
                    at: p(136.0, 30.5),
                    height: 1_800 * UM,
                    text: "{label.of}".to_owned(),
                    align: TextAlign::Middle,
                    bold: false,
                });
                texts.push(value(140.0, 30.5, "sheets", 2.5, false));
                TitleBlockTemplate {
                    name: "ISO 7200".to_owned(),
                    size: p(w, h),
                    lines,
                    texts,
                    // Above the note at the bottom.
                    logo: Some([p(2.0, 14.5), p(43.0, 29.0)]),
                }
            }
            BuiltinTemplate::Ansi => {
                let (w, h) = (6.25 * 25.4, 1.75 * 25.4);
                let mut lines = vec![
                    line((0.0, 0.0), (w, 0.0)),
                    line((0.0, 0.0), (0.0, h)),
                    line((0.0, 9.0), (w, 9.0)),
                    line((60.0, 27.0), (w, 27.0)),
                    line((60.0, 36.0), (w, 36.0)),
                ];
                for (x, top, bottom) in [
                    (60.0, 0.0, h),
                    (110.0, 0.0, 9.0),
                    (100.0, 27.0, h),
                    (130.0, 27.0, h),
                ] {
                    lines.push(line((x, top), (x, bottom)));
                }
                let mut texts = Vec::new();
                cell(&mut texts, 0.0, 0.0, "creator", 7.5);
                cell(&mut texts, 60.0, 0.0, "approved", 7.5);
                cell(&mut texts, 110.0, 0.0, "date", 7.5);
                texts.push(label(0.0, 9.0, "owner"));
                texts.push(value(0.0, 15.5, "owner", 3.5, true));
                texts.push(label(60.0, 9.0, "title"));
                texts.push(value(60.0, 18.0, "title", 5.0, true));
                texts.push(value(60.0, 25.0, "subtitle", 3.5, false));
                cell(&mut texts, 60.0, 27.0, "number", 7.5);
                cell(&mut texts, 100.0, 27.0, "revision", 7.5);
                cell(&mut texts, 130.0, 27.0, "document_type", 7.5);
                cell(&mut texts, 60.0, 36.0, "sheet_name", 7.8);
                texts.push(label(100.0, 36.0, "sheet"));
                texts.push(value(100.0, 43.8, "sheet", 3.5, false));
                texts.push(TemplateText {
                    at: p(115.0, 43.8),
                    height: 1_800 * UM,
                    text: "{label.of}".to_owned(),
                    align: TextAlign::Middle,
                    bold: false,
                });
                texts.push(value(119.0, 43.8, "sheets", 3.5, false));
                lines.push(line((100.0, 36.0), (100.0, h)));
                TitleBlockTemplate {
                    name: "ANSI".to_owned(),
                    size: p(w, h),
                    lines,
                    texts,
                    // Above the note at the bottom.
                    logo: Some([p(2.0, 17.5), p(58.0, h - 3.5)]),
                }
            }
        }
    }
}

impl DrawingFrame {
    /// A frame with the usual template for the paper.
    pub fn new(format: PaperFormat) -> Self {
        let builtin = if format.size.is_iso() {
            BuiltinTemplate::Iso7200
        } else {
            BuiltinTemplate::Ansi
        };
        Self {
            format,
            template: builtin.template(),
            values: BTreeMap::new(),
            logo: None,
        }
    }

    /// Checks what a user may change: values, logo and template.
    pub fn check(&self) -> Result<(), FrameError> {
        if self.values.len() > MAX_VALUES
            || self
                .values
                .iter()
                .any(|(k, v)| k.chars().count() > 40 || v.chars().count() > MAX_VALUE_CHARS)
        {
            return Err(FrameError::TooMuchText);
        }
        if let Some(logo) = &self.logo {
            let decoded = logo.data.len() / 4 * 3;
            if !matches!(logo.mime.as_str(), "image/png" | "image/jpeg")
                || decoded > MAX_LOGO_BYTES
                || logo.data.is_empty()
                || !logo
                    .data
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
            {
                return Err(FrameError::BadLogo);
            }
        }
        check_template(&self.template, self.format)
    }
}

/// A template must have few enough items, sane texts and fit in the frame.
pub fn check_template(
    template: &TitleBlockTemplate,
    format: PaperFormat,
) -> Result<(), FrameError> {
    if template.lines.len() + template.texts.len() > MAX_TEMPLATE_ITEMS
        || template.name.chars().count() > 80
    {
        return Err(FrameError::TooManyItems);
    }
    if template
        .texts
        .iter()
        .any(|t| t.text.chars().count() > MAX_VALUE_CHARS || t.height <= 0 || t.height > 50 * MM)
    {
        return Err(FrameError::TooMuchText);
    }
    let paper = format.paper();
    let [left, top, right, bottom] = format.margins();
    let inside = Point::new(paper.x - left - right, paper.y - top - bottom);
    let within =
        |q: Point| q.x >= 0 && q.y >= 0 && q.x <= template.size.x && q.y <= template.size.y;
    if template.size.x <= 0
        || template.size.y <= 0
        || template.size.x > inside.x
        || template.size.y > inside.y
        || !template.lines.iter().flatten().all(|q| within(*q))
        || !template.texts.iter().all(|t| within(t.at))
        || template
            .logo
            .is_some_and(|[a, b]| !within(a) || !within(b) || a.x >= b.x || a.y >= b.y)
    {
        return Err(FrameError::TemplateTooLarge);
    }
    Ok(())
}

/// What a sheet tells the title block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetInfo {
    pub number: usize,
    pub count: usize,
    pub name: String,
    /// Name of the project, for `{project}`.
    pub project: String,
    /// Program and version, e.g. "TronicCAD V0.1.0", for `{program}` and the
    /// note at the bottom of every title block. Empty: no note.
    pub program: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FrameLine {
    pub a: Point,
    pub b: Point,
    pub width: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FrameText {
    pub at: Point,
    pub height: i64,
    pub text: String,
    pub align: TextAlign,
    pub bold: bool,
    /// Centred on `at` vertically as well (grid letters and numbers).
    pub centered: bool,
}

/// Everything a frame draws on one sheet, in sheet coordinates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FrameDrawing {
    pub paper: Point,
    /// The inner edge of the frame: where the drawing goes.
    pub inside: [Point; 2],
    pub lines: Vec<FrameLine>,
    pub texts: Vec<FrameText>,
    /// Where the logo is drawn, if the frame has one.
    pub logo: Option<[Point; 2]>,
}

/// Letters of grid rows: A to Z without I and O, then AA, BB, ….
pub fn grid_letter(index: usize) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    let n = LETTERS.len();
    let letter = LETTERS[index % n] as char;
    letter.to_string().repeat(index / n + 1)
}

/// Field boundaries along one edge of the frame, from `start` to `end`:
/// fields of 50 mm from the middle outwards; the outermost take the rest.
/// The count follows the paper side: two fields per 100 mm, rounded.
fn fields(start: i64, end: i64, paper_side: i64) -> Vec<i64> {
    let per_half = (((paper_side as f64) / (100.0 * MM as f64)).round() as i64).max(1);
    let middle = (start + end) / 2;
    let mut cuts = vec![start];
    for i in (1..per_half).rev() {
        cuts.push(middle - i * 50 * MM);
    }
    cuts.push(middle);
    for i in 1..per_half {
        cuts.push(middle + i * 50 * MM);
    }
    cuts.push(end);
    cuts.retain(|c| *c >= start && *c <= end);
    cuts.dedup();
    cuts
}

fn fill(
    text: &str,
    values: &BTreeMap<String, String>,
    labels: &BTreeMap<String, String>,
    sheet: &SheetInfo,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let key = &after[..close];
        let replaced = match key {
            "sheet" => sheet.number.to_string(),
            "sheets" => sheet.count.to_string(),
            "sheet_name" => sheet.name.clone(),
            "project" => sheet.project.clone(),
            "program" => sheet.program.clone(),
            _ => match key.strip_prefix("label.") {
                Some(name) => labels.get(name).cloned().unwrap_or_default(),
                // A value may hold variables itself, e.g. "{project}"; they
                // are filled once, a value cannot name another value.
                None => values
                    .get(key)
                    .map(|value| fill(value, &BTreeMap::new(), labels, sheet))
                    .unwrap_or_default(),
            },
        };
        out.push_str(&replaced);
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

/// Height of the "made with TronicCAD" note.
pub const NOTE_HEIGHT: i64 = 1_800 * UM;

/// The frame of one sheet: `format` is the sheet's own if it has one.
pub fn frame_drawing(
    frame: &DrawingFrame,
    format: PaperFormat,
    sheet: &SheetInfo,
    labels: &BTreeMap<String, String>,
) -> FrameDrawing {
    let paper = format.paper();
    let [left, top, right, bottom] = format.margins();
    let (x0, y0, x1, y1) = (left, top, paper.x - right, paper.y - bottom);
    let thick = 700 * UM;
    let thin = 350 * UM;
    let mut lines = Vec::new();
    let mut texts = Vec::new();
    let mut add = |a: Point, b: Point, width: i64| lines.push(FrameLine { a, b, width });
    // Frame.
    let corners = [
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
    ];
    for i in 0..4 {
        add(corners[i], corners[(i + 1) % 4], thick);
    }
    // Centring marks: from the paper edge to 5 mm into the frame.
    let (mx, my) = ((x0 + x1) / 2, (y0 + y1) / 2);
    add(Point::new(mx, 0), Point::new(mx, y0 + 5 * MM), thick);
    // At the bottom the mark stops at the frame where the title block lies,
    // so that it runs through no field.
    let block_left = x1 - frame.template.size.x;
    let bottom_end = if mx > block_left { y1 } else { y1 - 5 * MM };
    add(Point::new(mx, paper.y), Point::new(mx, bottom_end), thick);
    add(Point::new(0, my), Point::new(x0 + 5 * MM, my), thick);
    add(Point::new(paper.x, my), Point::new(x1 - 5 * MM, my), thick);
    // Grid: ticks into the margin at the field boundaries, names in the fields.
    let tick = 5 * MM;
    let grid_text = 3_500 * UM;
    let columns = fields(x0, x1, paper.x);
    let rows = fields(y0, y1, paper.y);
    for (i, pair) in columns.windows(2).enumerate() {
        for (edge, outward) in [(y0, -1), (y1, 1)] {
            if pair[0] != x0 {
                add(
                    Point::new(pair[0], edge),
                    Point::new(pair[0], edge + outward * tick),
                    thin,
                );
            }
            texts.push(FrameText {
                at: Point::new((pair[0] + pair[1]) / 2, edge + outward * tick / 2),
                height: grid_text,
                text: (i + 1).to_string(),
                align: TextAlign::Middle,
                bold: false,
                centered: true,
            });
        }
    }
    for (i, pair) in rows.windows(2).enumerate() {
        for (edge, outward) in [(x0, -1), (x1, 1)] {
            if pair[0] != y0 {
                add(
                    Point::new(edge, pair[0]),
                    Point::new(edge + outward * tick, pair[0]),
                    thin,
                );
            }
            texts.push(FrameText {
                at: Point::new(edge + outward * tick / 2, (pair[0] + pair[1]) / 2),
                height: grid_text,
                text: grid_letter(i),
                align: TextAlign::Middle,
                bold: false,
                centered: true,
            });
        }
    }
    // Title block at the bottom right corner of the frame.
    let template = &frame.template;
    let origin = Point::new(x1 - template.size.x, y1 - template.size.y);
    let at = |q: Point| Point::new(origin.x + q.x, origin.y + q.y);
    for [a, b] in &template.lines {
        add(at(*a), at(*b), thin);
    }
    for text in &template.texts {
        let filled = fill(&text.text, &frame.values, labels, sheet);
        if filled.trim().is_empty() {
            continue;
        }
        texts.push(FrameText {
            at: at(text.at),
            height: text.height,
            text: filled,
            align: text.align,
            bold: text.bold,
            centered: false,
        });
    }
    // The note that the drawing was made with TronicCAD: in every title
    // block, at the bottom of the owner's cell (the bottom left corner), and
    // not part of any template, so that no template can remove it.
    if !sheet.program.is_empty() {
        let made_with = labels
            .get("created_with")
            .map(String::as_str)
            .unwrap_or("Created with");
        texts.push(FrameText {
            at: at(Point::new(MM, template.size.y - MM)),
            height: NOTE_HEIGHT,
            text: format!("{made_with} {}", sheet.program).trim().to_owned(),
            align: TextAlign::Start,
            bold: false,
            centered: false,
        });
    }
    let logo = frame
        .logo
        .as_ref()
        .and(template.logo)
        .map(|[a, b]| [at(a), at(b)]);
    FrameDrawing {
        paper,
        inside: [Point::new(x0, y0), Point::new(x1, y1)],
        lines,
        texts,
        logo,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn iso(size: PaperSize, orientation: Orientation) -> PaperFormat {
        PaperFormat { size, orientation }
    }

    fn sheet() -> SheetInfo {
        SheetInfo {
            number: 2,
            count: 3,
            name: "Netzteil".to_owned(),
            project: "Sensor".to_owned(),
            program: "TronicCAD V0.1.0".to_owned(),
        }
    }

    #[test]
    fn paper_sizes_are_those_of_the_series() {
        assert_eq!(
            iso(PaperSize::A4, Orientation::Portrait).paper(),
            Point::new(210 * MM, 297 * MM)
        );
        assert_eq!(
            iso(PaperSize::A0, Orientation::Landscape).paper(),
            Point::new(1189 * MM, 841 * MM)
        );
        // 8.5 × 11 inch and 36 × 48 inch, exact in nanometres.
        assert_eq!(
            iso(PaperSize::AnsiA, Orientation::Portrait).paper(),
            Point::new(215_900_000, 279_400_000)
        );
        assert_eq!(
            iso(PaperSize::ArchE, Orientation::Landscape).paper(),
            Point::new(1_219_200_000, 914_400_000)
        );
        assert_eq!(
            iso(PaperSize::ArchE1, Orientation::Portrait).paper(),
            Point::new(762_000_000, 1_066_800_000)
        );
    }

    #[test]
    fn iso_sheets_get_the_field_counts_of_iso_5457() {
        // Long side × short side: A0 24 × 16, A1 16 × 12, A2 12 × 8, A3 8 × 6, A4 6 × 4.
        for (size, long, short) in [
            (PaperSize::A0, 24, 16),
            (PaperSize::A1, 16, 12),
            (PaperSize::A2, 12, 8),
            (PaperSize::A3, 8, 6),
            (PaperSize::A4, 6, 4),
        ] {
            let format = iso(size, Orientation::Landscape);
            let drawing = frame_drawing(
                &DrawingFrame::new(format),
                format,
                &sheet(),
                &BTreeMap::new(),
            );
            let numbers = drawing
                .texts
                .iter()
                .filter(|t| t.centered && t.text.parse::<u32>().is_ok())
                .count();
            let letters = drawing
                .texts
                .iter()
                .filter(|t| t.centered && t.text.parse::<u32>().is_err())
                .count();
            assert_eq!((numbers / 2, letters / 2), (long, short), "{size:?}");
        }
    }

    #[test]
    fn the_frame_keeps_the_filing_margin_and_the_fields_start_at_the_middle() {
        let format = iso(PaperSize::A3, Orientation::Landscape);
        let drawing = frame_drawing(
            &DrawingFrame::new(format),
            format,
            &sheet(),
            &BTreeMap::new(),
        );
        assert_eq!(
            drawing.inside,
            [Point::new(20 * MM, 10 * MM), Point::new(410 * MM, 287 * MM)]
        );
        assert!(drawing
            .lines
            .iter()
            .any(|l| l.width == 700 * UM && l.a == Point::new(20 * MM, 10 * MM)));
        // A tick at the middle of the frame and 50 mm beside it.
        let middle = (20 * MM + 410 * MM) / 2;
        for x in [middle, middle + 50 * MM, middle - 50 * MM] {
            assert!(
                drawing
                    .lines
                    .iter()
                    .any(|l| l.a == Point::new(x, 10 * MM) && l.width == 350 * UM),
                "{x}"
            );
        }
        assert_eq!(grid_letter(7), "H");
        assert_eq!(grid_letter(8), "J");
        assert_eq!(grid_letter(12), "N");
        assert_eq!(grid_letter(13), "P");
        assert_eq!(grid_letter(24), "AA");
    }

    #[test]
    fn the_title_block_fills_in_names_values_and_the_sheet() {
        let format = iso(PaperSize::A4, Orientation::Portrait);
        let mut frame = DrawingFrame::new(format);
        frame.values.insert("title".into(), "Netzteil 5 V".into());
        let labels = BTreeMap::from([
            ("title".to_owned(), "Titel".to_owned()),
            ("sheet".to_owned(), "Blatt".to_owned()),
        ]);
        let drawing = frame_drawing(&frame, format, &sheet(), &labels);
        let texts: Vec<_> = drawing.texts.iter().map(|t| t.text.as_str()).collect();
        for wanted in ["Titel", "Netzteil 5 V", "Blatt", "2", "3", "Netzteil"] {
            assert!(texts.contains(&wanted), "{wanted}: {texts:?}");
        }
        // 180 mm wide: fits between the frame lines of an upright A4.
        assert_eq!(frame.template.size.x, 180 * MM);
        assert!(frame.check().is_ok());
        // The block sits in the bottom right corner of the frame.
        assert!(drawing
            .lines
            .iter()
            .any(|l| l.a == Point::new(200 * MM - 180 * MM, 287 * MM - frame.template.size.y)));
    }

    #[test]
    fn both_templates_fit_every_sheet_they_are_meant_for() {
        for size in PaperSize::ALL {
            for orientation in [Orientation::Landscape, Orientation::Portrait] {
                let frame = DrawingFrame::new(PaperFormat { size, orientation });
                assert!(frame.check().is_ok(), "{size:?} {orientation:?}");
            }
        }
    }

    #[test]
    fn bad_input_is_refused() {
        let format = iso(PaperSize::A4, Orientation::Landscape);
        let mut frame = DrawingFrame::new(format);
        frame.values.insert("title".into(), "x".repeat(201));
        assert_eq!(frame.check(), Err(FrameError::TooMuchText));
        let mut frame = DrawingFrame::new(format);
        frame.logo = Some(Logo {
            mime: "image/gif".into(),
            data: "AAAA".into(),
        });
        assert_eq!(frame.check(), Err(FrameError::BadLogo));
        frame.logo = Some(Logo {
            mime: "image/png".into(),
            data: "A".repeat(300_000),
        });
        assert_eq!(frame.check(), Err(FrameError::BadLogo));
        let mut frame = DrawingFrame::new(format);
        frame.template.size = Point::new(400 * MM, 40 * MM);
        assert_eq!(frame.check(), Err(FrameError::TemplateTooLarge));
        let mut frame = DrawingFrame::new(format);
        frame
            .template
            .lines
            .push([Point::new(0, 0), Point::new(-MM, 0)]);
        assert_eq!(frame.check(), Err(FrameError::TemplateTooLarge));
    }

    #[test]
    fn placeholders_are_filled_and_unknown_ones_left_empty() {
        let values = BTreeMap::from([("title".to_owned(), "T".to_owned())]);
        let labels = BTreeMap::from([("of".to_owned(), "von".to_owned())]);
        assert_eq!(
            fill(
                "{sheet} {label.of} {sheets}: {title}{nothing}",
                &values,
                &labels,
                &sheet()
            ),
            "2 von 3: T"
        );
        assert_eq!(
            fill("open {brace", &values, &labels, &sheet()),
            "open {brace"
        );
    }

    #[test]
    fn values_may_hold_variables_but_not_other_values() {
        let values = BTreeMap::from([
            ("title".to_owned(), "{project} ({program})".to_owned()),
            ("subtitle".to_owned(), "{title}".to_owned()),
        ]);
        let labels = BTreeMap::new();
        assert_eq!(
            fill("{title}", &values, &labels, &sheet()),
            "Sensor (TronicCAD V0.1.0)"
        );
        assert_eq!(fill("{subtitle}", &values, &labels, &sheet()), "");
    }

    #[test]
    fn every_title_block_carries_the_note_and_a_template_cannot_remove_it() {
        let labels = BTreeMap::from([("created_with".to_owned(), "Erstellt mit".to_owned())]);
        let format = iso(PaperSize::A3, Orientation::Landscape);
        let mut frame = DrawingFrame::new(format);
        // Even an own template without any text gets it.
        frame.template.texts.clear();
        let drawing = frame_drawing(&frame, format, &sheet(), &labels);
        let note = drawing
            .texts
            .iter()
            .find(|text| text.text == "Erstellt mit TronicCAD V0.1.0")
            .unwrap();
        let block_left = drawing.inside[1].x - frame.template.size.x;
        assert_eq!(
            note.at,
            Point::new(block_left + MM, drawing.inside[1].y - MM)
        );
        assert_eq!(note.height, NOTE_HEIGHT);
        // Below the logo of both built-in templates.
        for builtin in [BuiltinTemplate::Iso7200, BuiltinTemplate::Ansi] {
            let template = builtin.template();
            let [_, bottom] = template.logo.unwrap();
            assert!(
                bottom.y <= template.size.y - MM - NOTE_HEIGHT,
                "{:?}",
                builtin
            );
        }
        // Without a program name (only in tests of other parts) there is none.
        let mut quiet = sheet();
        quiet.program.clear();
        let drawing = frame_drawing(&frame, format, &quiet, &labels);
        assert!(drawing
            .texts
            .iter()
            .all(|text| !text.text.contains("Erstellt")));
    }

    /// The right edge of the cell a text starts in: the nearest vertical
    /// line right of it that spans its baseline, or the block's edge.
    fn cell_right(template: &TitleBlockTemplate, text: &TemplateText) -> i64 {
        template
            .lines
            .iter()
            .filter(|[a, b]| a.x == b.x && a.x > text.at.x)
            .filter(|[a, b]| a.y.min(b.y) < text.at.y && a.y.max(b.y) >= text.at.y)
            .map(|[a, _]| a.x)
            .min()
            .unwrap_or(template.size.x)
    }

    /// A generous width for a text: Noto Sans digits and capitals are at
    /// most 0.8 times the height of capitals wide.
    fn width_of(characters: usize, height: i64) -> i64 {
        characters as i64 * height * 8 / 10
    }

    #[test]
    fn typical_values_fit_their_cells_in_both_templates() {
        // A date as ISO 7200 asks for it, a long document number, a revision.
        let samples = [
            ("{date}", "2026-12-06"),
            ("{number}", "TC-2026-00042"),
            ("{revision}", "A12"),
            ("{status}", "Freigegeben"),
        ];
        for builtin in [BuiltinTemplate::Iso7200, BuiltinTemplate::Ansi] {
            let template = builtin.template();
            for (placeholder, value) in samples {
                let Some(text) = template.texts.iter().find(|t| t.text == placeholder) else {
                    continue;
                };
                let room = cell_right(&template, text) - text.at.x - MM / 2;
                let needed = width_of(value.chars().count(), text.height);
                assert!(
                    needed <= room,
                    "{builtin:?} {placeholder}: {value} needs {needed} nm, the cell has {room} nm"
                );
            }
        }
    }

    #[test]
    fn no_centring_mark_runs_into_the_title_block() {
        for size in PaperSize::ALL {
            for orientation in [Orientation::Landscape, Orientation::Portrait] {
                let format = PaperFormat { size, orientation };
                let frame = DrawingFrame::new(format);
                let drawing = frame_drawing(&frame, format, &sheet(), &BTreeMap::new());
                let [_, inside] = drawing.inside;
                let (left, top) = (
                    inside.x - frame.template.size.x,
                    inside.y - frame.template.size.y,
                );
                for line in &drawing.lines {
                    let vertical = line.a.x == line.b.x;
                    let inside_block = line.a.x > left
                        && line.a.x < inside.x
                        && line.a.y.min(line.b.y) < inside.y
                        && line.a.y.max(line.b.y) > top;
                    // Template lines are thin; the frame and its marks are thick.
                    assert!(
                        !(vertical && inside_block && line.width > 350 * UM),
                        "{size:?} {orientation:?}: {line:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_iso_block_uses_the_text_heights_of_iso_3098_and_stays_compact() {
        let template = BuiltinTemplate::Iso7200.template();
        for text in &template.texts {
            assert!(
                [1_800 * UM, 2_500 * UM, 3_500 * UM, 5_000 * UM].contains(&text.height),
                "{} is {} nm high",
                text.text,
                text.height
            );
            // Every text lies inside the block.
            assert!(text.at.x < template.size.x && text.at.y < template.size.y);
        }
        // At most as wide as ISO 7200 allows, lower than before (40 mm).
        assert_eq!(template.size.x, 180 * MM);
        assert!(template.size.y <= 32 * MM);
        // The title is the largest text, the number next.
        let height = |key: &str| {
            template
                .texts
                .iter()
                .find(|t| t.text == key)
                .map(|t| t.height)
        };
        assert_eq!(height("{title}"), Some(3_500 * UM));
        assert_eq!(height("{date}"), Some(2_500 * UM));
    }
}
