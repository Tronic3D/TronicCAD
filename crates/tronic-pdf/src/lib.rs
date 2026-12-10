//! TronicCAD's PDF writer. Specification: `docs/specs/drawing-frame.md`.
//!
//! Pages are lists of vector items as the interface draws them: paths,
//! texts and pictures, in millimetres with Y downwards from the top left
//! corner of the page. Texts are set in Noto Sans, and in Noto Sans SC for
//! characters Noto Sans does not have (Chinese); only the glyphs used are
//! embedded, with a table back to Unicode, so text can be searched and
//! copied. Both fonts are under the SIL Open Font License 1.1 (`fonts/`).

use std::collections::BTreeMap;
use std::io::Cursor;

use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use serde::Deserialize;
use subsetter::GlyphRemapper;
use thiserror::Error;

const NOTO_SANS: &[u8] = include_bytes!("../fonts/NotoSans-Regular.ttf");
const NOTO_SANS_BOLD: &[u8] = include_bytes!("../fonts/NotoSans-Bold.ttf");
const NOTO_SANS_SC: &[u8] = include_bytes!("../fonts/NotoSansSC-Regular.otf");
const NOTO_SANS_SC_BOLD: &[u8] = include_bytes!("../fonts/NotoSansSC-Bold.otf");

const PT_PER_MM: f64 = 72.0 / 25.4;
const MAX_PAGES: usize = 500;
const MAX_ITEMS: usize = 2_000_000;
const MAX_TEXT_CHARS: usize = 2000;
const MAX_IMAGES: usize = 20;
const MAX_IMAGE_BYTES: usize = 1024 * 1024;
const MAX_COORDINATE: f64 = 5000.0;

/// One page of the document.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Page {
    /// Width and height of the paper, in millimetres.
    pub width: f64,
    pub height: f64,
    pub items: Vec<Item>,
}

/// How a text sits on its point, as in a canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Baseline {
    #[default]
    Alphabetic,
    Middle,
    Top,
    Bottom,
}

/// Something drawn on a page.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Item {
    /// A line through the points, or a closed shape.
    Path {
        points: Vec<[f64; 2]>,
        #[serde(default)]
        closed: bool,
        /// Line width in millimetres and colour; none for a filled shape only.
        #[serde(default)]
        stroke: Option<(f64, [u8; 3])>,
        #[serde(default)]
        fill: Option<[u8; 3]>,
        /// Dash and gap lengths in millimetres.
        #[serde(default)]
        dash: Vec<f64>,
    },
    Text {
        at: [f64; 2],
        /// Size of the font (em) in millimetres.
        size: f64,
        text: String,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        color: [u8; 3],
        #[serde(default)]
        align: Align,
        #[serde(default)]
        baseline: Baseline,
        /// Turn in radians, clockwise on the page as in a canvas.
        #[serde(default)]
        angle: f64,
    },
    /// A PNG or JPEG picture in the rectangle from `at` with `size`.
    Image {
        at: [f64; 2],
        size: [f64; 2],
        mime: String,
        /// The file, base64.
        data: String,
    },
}

/// An entry of the bookmark list, leading to a page.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Bookmark {
    pub title: String,
    /// Index of the page, from 0.
    pub page: usize,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Document {
    pub title: String,
    pub pages: Vec<Page>,
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PdfError {
    #[error("the document is empty or too large")]
    TooLarge,
    #[error("a size or position is not a usable number")]
    BadValue,
    #[error("a picture is not a readable PNG or JPEG file")]
    BadImage,
    #[error("a font could not be embedded")]
    Font,
}

/// A font as it is used: which glyphs and for which characters.
struct FontUse {
    data: &'static [u8],
    name: &'static str,
    remapper: GlyphRemapper,
    /// Old glyph id to the characters it shows, for the Unicode table.
    chars: BTreeMap<u16, char>,
}

/// The four faces: Noto Sans, bold, and Noto Sans SC, bold.
struct Fonts {
    faces: Vec<ttf_parser::Face<'static>>,
    uses: Vec<FontUse>,
}

impl Fonts {
    fn new() -> Result<Self, PdfError> {
        let sources: [(&'static [u8], &'static str); 4] = [
            (NOTO_SANS, "NotoSans-Regular"),
            (NOTO_SANS_BOLD, "NotoSans-Bold"),
            (NOTO_SANS_SC, "NotoSansSC-Regular"),
            (NOTO_SANS_SC_BOLD, "NotoSansSC-Bold"),
        ];
        let mut faces = Vec::new();
        let mut uses = Vec::new();
        for (data, name) in sources {
            faces.push(ttf_parser::Face::parse(data, 0).map_err(|_| PdfError::Font)?);
            uses.push(FontUse {
                data,
                name,
                remapper: GlyphRemapper::new(),
                chars: BTreeMap::new(),
            });
        }
        Ok(Self { faces, uses })
    }

    /// Splits a text into runs of one font: (font, glyphs with advance in em).
    fn shape(&mut self, text: &str, bold: bool) -> Vec<(usize, Vec<(u16, f64)>)> {
        let latin = usize::from(bold);
        let chinese = 2 + usize::from(bold);
        let mut runs: Vec<(usize, Vec<(u16, f64)>)> = Vec::new();
        for c in text.chars().filter(|c| !c.is_control()) {
            let (font, glyph) = match self.faces[latin].glyph_index(c) {
                Some(glyph) => (latin, glyph),
                None => match self.faces[chinese].glyph_index(c) {
                    Some(glyph) => (chinese, glyph),
                    None => (latin, ttf_parser::GlyphId(0)),
                },
            };
            let face = &self.faces[font];
            let advance = f64::from(face.glyph_hor_advance(glyph).unwrap_or(0))
                / f64::from(face.units_per_em());
            self.uses[font].remapper.remap(glyph.0);
            self.uses[font].chars.entry(glyph.0).or_insert(c);
            match runs.last_mut() {
                Some((last, glyphs)) if *last == font => glyphs.push((glyph.0, advance)),
                _ => runs.push((font, vec![(glyph.0, advance)])),
            }
        }
        runs
    }
}

fn finite(values: &[f64]) -> bool {
    values
        .iter()
        .all(|v| v.is_finite() && v.abs() <= MAX_COORDINATE)
}

/// Decodes base64 as written by browsers (with padding, no line breaks).
fn base64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let bytes = text.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= value(*c)? << (18 - 6 * i);
        }
        let take = chunk.len().saturating_sub(1);
        if take == 0 {
            return None;
        }
        for i in 0..take {
            out.push((n >> (16 - 8 * i)) as u8);
        }
    }
    Some(out)
}

/// A picture ready for the PDF.
struct Picture {
    width: u32,
    height: u32,
    /// DCT data for a JPEG, raw samples for a PNG.
    data: Vec<u8>,
    jpeg: bool,
    gray: bool,
    alpha: Option<Vec<u8>>,
}

fn jpeg_size(data: &[u8]) -> Option<(u32, u32, u8)> {
    if !data.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut at = 2;
    while at + 9 < data.len() {
        if data[at] != 0xFF {
            return None;
        }
        let marker = data[at + 1];
        let length = usize::from(u16::from_be_bytes([data[at + 2], data[at + 3]]));
        if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            let height = u16::from_be_bytes([data[at + 5], data[at + 6]]);
            let width = u16::from_be_bytes([data[at + 7], data[at + 8]]);
            let components = data[at + 9];
            return Some((u32::from(width), u32::from(height), components));
        }
        at += 2 + length;
    }
    None
}

fn picture(mime: &str, data: &str) -> Result<Picture, PdfError> {
    if data.len() > MAX_IMAGE_BYTES * 4 / 3 + 4 {
        return Err(PdfError::BadImage);
    }
    let bytes = base64(data).ok_or(PdfError::BadImage)?;
    match mime {
        "image/jpeg" => {
            let (width, height, components) = jpeg_size(&bytes).ok_or(PdfError::BadImage)?;
            if !matches!(components, 1 | 3) || width == 0 || height == 0 {
                return Err(PdfError::BadImage);
            }
            Ok(Picture {
                width,
                height,
                data: bytes,
                jpeg: true,
                gray: components == 1,
                alpha: None,
            })
        }
        "image/png" => {
            let mut decoder = png::Decoder::new(Cursor::new(bytes));
            decoder
                .set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
            let mut reader = decoder.read_info().map_err(|_| PdfError::BadImage)?;
            let size = reader.output_buffer_size().ok_or(PdfError::BadImage)?;
            if size > 64 * 1024 * 1024 {
                return Err(PdfError::BadImage);
            }
            let mut buffer = vec![0; size];
            let info = reader
                .next_frame(&mut buffer)
                .map_err(|_| PdfError::BadImage)?;
            buffer.truncate(info.buffer_size());
            let (channels, gray) = match info.color_type {
                png::ColorType::Grayscale => (1, true),
                png::ColorType::GrayscaleAlpha => (2, true),
                png::ColorType::Rgb => (3, false),
                png::ColorType::Rgba => (4, false),
                png::ColorType::Indexed => return Err(PdfError::BadImage),
            };
            let colors = if gray { 1 } else { 3 };
            let (data, alpha) = if channels == colors {
                (buffer, None)
            } else {
                let mut data = Vec::with_capacity(buffer.len());
                let mut alpha = Vec::with_capacity(buffer.len() / channels);
                for pixel in buffer.chunks(channels) {
                    data.extend_from_slice(&pixel[..colors]);
                    alpha.push(pixel[colors]);
                }
                (data, Some(alpha))
            };
            Ok(Picture {
                width: info.width,
                height: info.height,
                data,
                jpeg: false,
                gray,
                alpha,
            })
        }
        _ => Err(PdfError::BadImage),
    }
}

fn deflate(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

/// A text laid out: runs and where it starts.
struct Placed {
    runs: Vec<(usize, Vec<(u16, f64)>)>,
    /// Start of the baseline on the page, in PDF points (Y up).
    origin: (f64, f64),
    size_pt: f64,
    angle: f64,
    color: [u8; 3],
}

/// Writes the document as a PDF file.
pub fn write(document: &Document) -> Result<Vec<u8>, PdfError> {
    let items: usize = document.pages.iter().map(|p| p.items.len()).sum();
    if document.pages.is_empty() || document.pages.len() > MAX_PAGES || items > MAX_ITEMS {
        return Err(PdfError::TooLarge);
    }
    let mut fonts = Fonts::new()?;
    let mut pictures: Vec<Picture> = Vec::new();
    // First pass: check everything, lay out texts, collect glyphs and pictures.
    enum Prepared<'a> {
        Path(&'a Item),
        Text(Placed),
        Image(usize, [f64; 2], [f64; 2]),
    }
    let mut prepared: Vec<Vec<Prepared>> = Vec::new();
    for page in &document.pages {
        if !finite(&[page.width, page.height]) || page.width < 10.0 || page.height < 10.0 {
            return Err(PdfError::BadValue);
        }
        let mut list = Vec::with_capacity(page.items.len());
        for item in &page.items {
            match item {
                Item::Path {
                    points,
                    stroke,
                    dash,
                    ..
                } => {
                    let flat: Vec<f64> = points.iter().flatten().copied().collect();
                    let width = stroke.map_or(0.0, |(w, _)| w);
                    if !finite(&flat) || !finite(dash) || !finite(&[width]) || width < 0.0 {
                        return Err(PdfError::BadValue);
                    }
                    if points.len() >= 2 {
                        list.push(Prepared::Path(item));
                    }
                }
                Item::Text {
                    at,
                    size,
                    text,
                    bold,
                    color,
                    align,
                    baseline,
                    angle,
                } => {
                    if !finite(&[at[0], at[1], *size, *angle]) || *size <= 0.0 {
                        return Err(PdfError::BadValue);
                    }
                    if text.chars().count() > MAX_TEXT_CHARS {
                        return Err(PdfError::TooLarge);
                    }
                    if text.trim().is_empty() {
                        continue;
                    }
                    let runs = fonts.shape(text, *bold);
                    let width: f64 = runs
                        .iter()
                        .flat_map(|(_, g)| g.iter().map(|(_, a)| a))
                        .sum::<f64>()
                        * size;
                    let dx = match align {
                        Align::Start => 0.0,
                        Align::Center => -width / 2.0,
                        Align::End => -width,
                    };
                    // Noto: ascender 1.069, descender 0.293 em.
                    let dy = match baseline {
                        Baseline::Alphabetic => 0.0,
                        Baseline::Middle => 0.35 * size,
                        Baseline::Top => 0.88 * size,
                        Baseline::Bottom => -0.24 * size,
                    };
                    let (sin, cos) = angle.sin_cos();
                    let x = at[0] + dx * cos - dy * sin;
                    let y = at[1] + dx * sin + dy * cos;
                    list.push(Prepared::Text(Placed {
                        runs,
                        origin: (x * PT_PER_MM, (page.height - y) * PT_PER_MM),
                        size_pt: size * PT_PER_MM,
                        angle: *angle,
                        color: *color,
                    }));
                }
                Item::Image {
                    at,
                    size,
                    mime,
                    data,
                } => {
                    if !finite(&[at[0], at[1], size[0], size[1]])
                        || size[0] <= 0.0
                        || size[1] <= 0.0
                    {
                        return Err(PdfError::BadValue);
                    }
                    if pictures.len() >= MAX_IMAGES {
                        return Err(PdfError::TooLarge);
                    }
                    pictures.push(picture(mime, data)?);
                    list.push(Prepared::Image(pictures.len() - 1, *at, *size));
                }
            }
        }
        prepared.push(list);
    }

    let mut next = 1;
    let mut alloc = || {
        let r = Ref::new(next);
        next += 1;
        r
    };
    let catalog_id = alloc();
    let tree_id = alloc();
    let outline_id = alloc();
    let info_id = alloc();
    let page_ids: Vec<Ref> = document.pages.iter().map(|_| alloc()).collect();
    let content_ids: Vec<Ref> = document.pages.iter().map(|_| alloc()).collect();
    let used: Vec<bool> = fonts.uses.iter().map(|u| !u.chars.is_empty()).collect();
    let font_ids: Vec<Ref> = fonts.uses.iter().map(|_| alloc()).collect();
    let image_ids: Vec<(Ref, Option<Ref>)> = pictures
        .iter()
        .map(|p| (alloc(), p.alpha.as_ref().map(|_| alloc())))
        .collect();
    let bookmarks: Vec<&Bookmark> = document
        .bookmarks
        .iter()
        .filter(|b| b.page < document.pages.len())
        .take(10_000)
        .collect();
    let bookmark_ids: Vec<Ref> = bookmarks.iter().map(|_| alloc()).collect();

    let mut pdf = Pdf::new();
    {
        let mut catalog = pdf.catalog(catalog_id);
        catalog.pages(tree_id);
        if !bookmarks.is_empty() {
            catalog.outlines(outline_id);
        }
    }
    pdf.document_info(info_id)
        .title(TextStr(&document.title))
        .creator(TextStr("TronicCAD"));
    pdf.pages(tree_id)
        .kids(page_ids.iter().copied())
        .count(page_ids.len() as i32);

    // Fonts: Type 0 with a CID font of the subset, Identity-H, Unicode table.
    for (index, font) in fonts.uses.iter().enumerate() {
        if !used[index] {
            continue;
        }
        let face = &fonts.faces[index];
        let subset = subsetter::subset(font.data, 0, &font.remapper).map_err(|_| PdfError::Font)?;
        let cid_id = alloc();
        let descriptor_id = alloc();
        let file_id = alloc();
        let cmap_id = alloc();
        let base = format!("TRONIC+{}", font.name);
        let truetype = face.tables().glyf.is_some();
        pdf.type0_font(font_ids[index])
            .base_font(Name(base.as_bytes()))
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(cid_id)
            .to_unicode(cmap_id);
        let upem = f32::from(face.units_per_em());
        let scale = |v: i16| f32::from(v) * 1000.0 / upem;
        {
            let mut cid = pdf.cid_font(cid_id);
            cid.subtype(if truetype {
                CidFontType::Type2
            } else {
                CidFontType::Type0
            })
            .base_font(Name(base.as_bytes()))
            .system_info(SystemInfo {
                registry: Str(b"Adobe"),
                ordering: Str(b"Identity"),
                supplement: 0,
            })
            .font_descriptor(descriptor_id)
            .default_width(0.0);
            if truetype {
                cid.cid_to_gid_map_predefined(Name(b"Identity"));
            }
            let mut widths = cid.widths();
            for &old in font.chars.keys() {
                if let Some(new) = font.remapper.get(old) {
                    let advance = face
                        .glyph_hor_advance(ttf_parser::GlyphId(old))
                        .unwrap_or(0);
                    widths.consecutive(new, [f32::from(advance) * 1000.0 / upem]);
                }
            }
        }
        let bbox = face.global_bounding_box();
        {
            let mut descriptor = pdf.font_descriptor(descriptor_id);
            descriptor
                .name(Name(base.as_bytes()))
                .flags(FontFlags::NON_SYMBOLIC)
                .bbox(Rect::new(
                    scale(bbox.x_min),
                    scale(bbox.y_min),
                    scale(bbox.x_max),
                    scale(bbox.y_max),
                ))
                .italic_angle(0.0)
                .ascent(scale(face.ascender()))
                .descent(scale(face.descender()))
                .cap_height(scale(face.capital_height().unwrap_or(700)))
                .stem_v(80.0);
            if truetype {
                descriptor.font_file2(file_id);
            } else {
                descriptor.font_file3(file_id);
            }
        }
        let packed = deflate(&subset);
        if truetype {
            pdf.stream(file_id, &packed).filter(Filter::FlateDecode);
        } else {
            pdf.stream(file_id, &packed)
                .filter(Filter::FlateDecode)
                .pair(Name(b"Subtype"), Name(b"OpenType"));
        }
        let mut cmap = UnicodeCmap::new(
            Name(b"Custom"),
            SystemInfo {
                registry: Str(b"Adobe"),
                ordering: Str(b"Identity"),
                supplement: 0,
            },
        );
        for (&old, &c) in &font.chars {
            if let Some(new) = font.remapper.get(old) {
                cmap.pair(new, c);
            }
        }
        let cmap = cmap.finish();
        pdf.cmap(cmap_id, &cmap);
    }

    for (picture, (id, mask)) in pictures.iter().zip(&image_ids) {
        if picture.jpeg {
            let mut image = pdf.image_xobject(*id, &picture.data);
            image.filter(Filter::DctDecode);
            image
                .width(picture.width as i32)
                .height(picture.height as i32);
            if picture.gray {
                image.color_space().device_gray();
            } else {
                image.color_space().device_rgb();
            }
            image.bits_per_component(8);
        } else {
            let packed = deflate(&picture.data);
            let mut image = pdf.image_xobject(*id, &packed);
            image.filter(Filter::FlateDecode);
            image
                .width(picture.width as i32)
                .height(picture.height as i32);
            if picture.gray {
                image.color_space().device_gray();
            } else {
                image.color_space().device_rgb();
            }
            image.bits_per_component(8);
            if let Some(mask) = mask {
                image.s_mask(*mask);
            }
            image.finish();
            if let (Some(mask), Some(alpha)) = (mask, &picture.alpha) {
                let packed = deflate(alpha);
                let mut soft = pdf.image_xobject(*mask, &packed);
                soft.filter(Filter::FlateDecode);
                soft.width(picture.width as i32)
                    .height(picture.height as i32);
                soft.color_space().device_gray();
                soft.bits_per_component(8);
            }
        }
    }

    for (index, (page, list)) in document.pages.iter().zip(&prepared).enumerate() {
        let mut content = Content::new();
        let pt = |x: f64| (x * PT_PER_MM) as f32;
        let y_of = |y: f64| ((page.height - y) * PT_PER_MM) as f32;
        content.set_line_cap(pdf_writer::types::LineCapStyle::RoundCap);
        content.set_line_join(pdf_writer::types::LineJoinStyle::RoundJoin);
        for item in list {
            match item {
                Prepared::Path(Item::Path {
                    points,
                    closed,
                    stroke,
                    fill,
                    dash,
                }) => {
                    content.move_to(pt(points[0][0]), y_of(points[0][1]));
                    for point in &points[1..] {
                        content.line_to(pt(point[0]), y_of(point[1]));
                    }
                    if *closed {
                        content.close_path();
                    }
                    if let Some([r, g, b]) = fill {
                        content.set_fill_rgb(
                            f32::from(*r) / 255.0,
                            f32::from(*g) / 255.0,
                            f32::from(*b) / 255.0,
                        );
                    }
                    if let Some((width, [r, g, b])) = stroke {
                        content.set_stroke_rgb(
                            f32::from(*r) / 255.0,
                            f32::from(*g) / 255.0,
                            f32::from(*b) / 255.0,
                        );
                        content.set_line_width(pt(*width));
                        content.set_dash_pattern(dash.iter().map(|d| pt(*d)), 0.0);
                    }
                    match (fill.is_some(), stroke.is_some()) {
                        (true, true) => {
                            content.fill_nonzero_and_stroke();
                        }
                        (true, false) => {
                            content.fill_nonzero();
                        }
                        (false, true) => {
                            content.stroke();
                        }
                        (false, false) => {
                            content.end_path();
                        }
                    }
                }
                Prepared::Path(_) => {}
                Prepared::Text(placed) => {
                    let [r, g, b] = placed.color;
                    content.set_fill_rgb(
                        f32::from(r) / 255.0,
                        f32::from(g) / 255.0,
                        f32::from(b) / 255.0,
                    );
                    content.begin_text();
                    let (sin, cos) = placed.angle.sin_cos();
                    let (mut x, mut y) = placed.origin;
                    for (font, glyphs) in &placed.runs {
                        let name = format!("F{font}");
                        content.set_font(Name(name.as_bytes()), placed.size_pt as f32);
                        // Turned clockwise on the page: Y is up in the PDF.
                        content.set_text_matrix([
                            cos as f32,
                            -sin as f32,
                            sin as f32,
                            cos as f32,
                            x as f32,
                            y as f32,
                        ]);
                        let mut codes = Vec::with_capacity(glyphs.len() * 2);
                        let mut advance = 0.0;
                        for (old, width) in glyphs {
                            let new = fonts.uses[*font].remapper.get(*old).unwrap_or(0);
                            codes.extend_from_slice(&new.to_be_bytes());
                            advance += width;
                        }
                        content.show(Str(&codes));
                        x += advance * placed.size_pt * cos;
                        y -= advance * placed.size_pt * sin;
                    }
                    content.end_text();
                }
                Prepared::Image(picture, at, size) => {
                    content.save_state();
                    content.transform([
                        pt(size[0]),
                        0.0,
                        0.0,
                        pt(size[1]),
                        pt(at[0]),
                        y_of(at[1] + size[1]),
                    ]);
                    let name = format!("I{picture}");
                    content.x_object(Name(name.as_bytes()));
                    content.restore_state();
                }
            }
        }
        let data = deflate(&content.finish());
        pdf.stream(content_ids[index], &data)
            .filter(Filter::FlateDecode);
        let mut pdf_page = pdf.page(page_ids[index]);
        pdf_page
            .parent(tree_id)
            .media_box(Rect::new(0.0, 0.0, pt(page.width), pt(page.height)))
            .contents(content_ids[index]);
        let mut resources = pdf_page.resources();
        {
            let mut dict = resources.fonts();
            for (font, id) in font_ids.iter().enumerate() {
                if used[font] {
                    let name = format!("F{font}");
                    dict.pair(Name(name.as_bytes()), *id);
                }
            }
        }
        let mut objects = resources.x_objects();
        for (picture, (id, _)) in image_ids.iter().enumerate() {
            let name = format!("I{picture}");
            objects.pair(Name(name.as_bytes()), *id);
        }
    }

    if !bookmarks.is_empty() {
        pdf.outline(outline_id)
            .first(bookmark_ids[0])
            .last(bookmark_ids[bookmark_ids.len() - 1])
            .count(bookmark_ids.len() as i32);
        for (i, bookmark) in bookmarks.iter().enumerate() {
            let mut item = pdf.outline_item(bookmark_ids[i]);
            item.parent(outline_id).title(TextStr(&bookmark.title));
            if i > 0 {
                item.prev(bookmark_ids[i - 1]);
            }
            if i + 1 < bookmarks.len() {
                item.next(bookmark_ids[i + 1]);
            }
            let height = document.pages[bookmark.page].height;
            item.dest()
                .page(page_ids[bookmark.page])
                .xyz(0.0, (height * PT_PER_MM) as f32, None);
        }
    }
    Ok(pdf.finish())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn text(text: &str, at: [f64; 2]) -> Item {
        Item::Text {
            at,
            size: 5.0,
            text: text.to_owned(),
            bold: false,
            color: [0, 0, 0],
            align: Align::Start,
            baseline: Baseline::Alphabetic,
            angle: 0.0,
        }
    }

    fn document(items: Vec<Item>) -> Document {
        Document {
            title: "Test".to_owned(),
            pages: vec![Page {
                width: 297.0,
                height: 210.0,
                items,
            }],
            bookmarks: vec![Bookmark {
                title: "Blatt 1".to_owned(),
                page: 0,
            }],
        }
    }

    #[test]
    fn a_page_with_lines_and_texts_in_two_scripts_is_written() {
        let bytes = write(&document(vec![
            Item::Path {
                points: vec![[10.0, 10.0], [287.0, 10.0], [287.0, 200.0]],
                closed: false,
                stroke: Some((0.7, [0, 0, 0])),
                fill: None,
                dash: vec![],
            },
            text("Netzteil 5 V", [20.0, 30.0]),
            text("电源", [20.0, 40.0]),
        ]))
        .unwrap();
        let file = String::from_utf8_lossy(&bytes);
        assert!(file.starts_with("%PDF-"));
        // A4 landscape in points.
        assert!(
            file.contains("/MediaBox [0 0 841.8898 595.2756]"),
            "{}",
            &file[..400]
        );
        assert!(file.contains("TRONIC+NotoSans-Regular"));
        assert!(file.contains("TRONIC+NotoSansSC-Regular"));
        assert!(!file.contains("NotoSans-Bold"));
        assert!(file.contains("/Outlines"));
        // The subset is small: far below the 8 MB of the Chinese font.
        assert!(bytes.len() < 200_000, "{}", bytes.len());
    }

    #[test]
    fn an_independent_reader_finds_the_text_again() {
        let bytes = write(&document(vec![
            text("Netzteil 5 V", [20.0, 30.0]),
            text("电源 Ω", [20.0, 40.0]),
            Item::Text {
                at: [100.0, 100.0],
                size: 3.5,
                text: "Fett".to_owned(),
                bold: true,
                color: [200, 0, 0],
                align: Align::Center,
                baseline: Baseline::Middle,
                angle: -std::f64::consts::FRAC_PI_2,
            },
        ]))
        .unwrap();
        let read = pdf_extract::extract_text_from_mem(&bytes).unwrap();
        for wanted in ["Netzteil 5 V", "电源", "Ω", "Fett"] {
            assert!(read.contains(wanted), "{wanted} in {read:?}");
        }
    }

    #[test]
    fn bad_values_are_refused() {
        assert_eq!(
            write(&document(vec![text("x", [f64::NAN, 0.0])])),
            Err(PdfError::BadValue)
        );
        assert_eq!(
            write(&document(vec![text("x", [1e9, 0.0])])),
            Err(PdfError::BadValue)
        );
        let mut empty = document(vec![]);
        empty.pages.clear();
        assert_eq!(write(&empty), Err(PdfError::TooLarge));
        assert_eq!(
            write(&document(vec![Item::Image {
                at: [0.0, 0.0],
                size: [10.0, 10.0],
                mime: "image/png".into(),
                data: "bm90IGEgcG5n".into()
            }])),
            Err(PdfError::BadImage)
        );
    }

    #[test]
    fn base64_is_read() {
        assert_eq!(base64("TWFu").unwrap(), b"Man");
        assert_eq!(base64("TWE=").unwrap(), b"Ma");
        assert_eq!(base64("TQ==").unwrap(), b"M");
        assert!(base64("T$==").is_none());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod local {
    /// Reads a PDF the program wrote, for a look at its text:
    /// `TRONICCAD_PDF=<path> cargo test -p tronic-pdf -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn print_the_text_of_a_written_pdf() {
        let path = std::env::var("TRONICCAD_PDF").unwrap();
        let bytes = std::fs::read(path).unwrap();
        println!("{}", pdf_extract::extract_text_from_mem(&bytes).unwrap());
    }
}
