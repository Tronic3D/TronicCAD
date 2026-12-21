//! A Gerber RS-274X writer. Coordinates are written in nanometres, which is
//! format 4.6 in millimetres. Gerber's Y axis points up, ours down.

use std::collections::BTreeMap;
use std::fmt::Write;
use tronic_pcb::geom::Shape;
use tronic_pcb::{pad_area, PadForm, PadShape};
use tronic_schematic::Point;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polarity {
    Positive,
    Negative,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Aperture {
    Circle(i64),
    Rect(i64, i64),
    Oblong(i64, i64),
    /// Everything within a radius of two or four corners, relative to the
    /// flash, with Y pointing up as in the file.
    Around(Vec<(i64, i64)>, i64),
}

/// The macro for [`Aperture::Around`]: the area between the corners, with
/// strokes and discs of twice the radius along its edge.
fn around_macro(code: u32, corners: &[(i64, i64)], radius: i64) -> String {
    let mut out = format!("%AMPAD{code}*\n");
    if corners.len() > 2 {
        let _ = write!(out, "4,1,{}", corners.len());
        for (x, y) in corners.iter().chain(corners.first()) {
            let _ = write!(out, ",{},{}", mm(*x), mm(*y));
        }
        out.push_str(",0*\n");
    }
    if radius > 0 {
        let width = mm(2 * radius);
        let edges = if corners.len() > 2 { corners.len() } else { 1 };
        for i in 0..edges {
            let (a, b) = (corners[i], corners[(i + 1) % corners.len()]);
            let _ = writeln!(
                out,
                "20,1,{width},{},{},{},{},0*",
                mm(a.0),
                mm(a.1),
                mm(b.0),
                mm(b.1)
            );
        }
        for (x, y) in corners {
            let _ = writeln!(out, "1,1,{width},{},{},0*", mm(*x), mm(*y));
        }
    }
    out.push_str("%\n");
    out
}

pub struct Gerber {
    header: String,
    body: String,
    apertures: BTreeMap<Aperture, u32>,
    current: Option<u32>,
    dark: bool,
    position: Option<Point>,
}

fn mm(nm: i64) -> String {
    format!("{:.6}", nm as f64 / 1_000_000.0)
}

impl Gerber {
    pub fn new(function: &str, polarity: Polarity) -> Self {
        let mut header = String::new();
        let _ = writeln!(
            header,
            "%TF.GenerationSoftware,TronicCAD,TronicCAD,{}*%",
            env!("CARGO_PKG_VERSION")
        );
        let _ = writeln!(header, "%TF.FileFunction,{function}*%");
        let _ = writeln!(
            header,
            "%TF.FilePolarity,{}*%",
            match polarity {
                Polarity::Positive => "Positive",
                Polarity::Negative => "Negative",
            }
        );
        header.push_str("%FSLAX46Y46*%\n%MOMM*%\n%LPD*%\n");
        Self {
            header,
            body: String::new(),
            apertures: BTreeMap::new(),
            current: None,
            dark: true,
            position: None,
        }
    }

    fn select(&mut self, aperture: Aperture) {
        let next = 10 + self.apertures.len() as u32;
        let code = *self.apertures.entry(aperture).or_insert(next);
        if self.current != Some(code) {
            let _ = writeln!(self.body, "D{code}*");
            self.current = Some(code);
        }
    }

    fn coordinate(p: Point) -> String {
        format!("X{}Y{}", p.x, -p.y)
    }

    fn set_dark(&mut self, dark: bool) {
        if self.dark != dark {
            self.body
                .push_str(if dark { "%LPD*%\n" } else { "%LPC*%\n" });
            self.dark = dark;
        }
    }

    /// A line of the given width with round ends.
    pub fn stroke(&mut self, a: Point, b: Point, width: i64) {
        self.set_dark(true);
        self.select(Aperture::Circle(width));
        if self.position != Some(a) {
            let _ = writeln!(self.body, "{}D02*", Self::coordinate(a));
        }
        let _ = writeln!(self.body, "{}D01*", Self::coordinate(b));
        self.position = Some(b);
    }

    pub fn flash(&mut self, at: Point, shape: PadShape, size: Point) {
        self.set_dark(true);
        self.select(match shape {
            PadShape::Round => Aperture::Circle(size.x),
            PadShape::Rect => Aperture::Rect(size.x, size.y),
            PadShape::Oblong => Aperture::Oblong(size.x, size.y),
        });
        let _ = writeln!(self.body, "{}D03*", Self::coordinate(at));
        self.position = Some(at);
    }

    /// A pad, its edge moved outwards by `margin`.
    pub fn flash_pad(
        &mut self,
        at: Point,
        shape: PadShape,
        size: Point,
        form: PadForm,
        margin: i64,
    ) {
        if form.is_plain() {
            let size = Point::new(size.x + 2 * margin, size.y + 2 * margin);
            return self.flash(at, shape, size);
        }
        let corner = |p: (f64, f64)| (p.0.round() as i64, -p.1.round() as i64);
        let area = pad_area(Point::new(0, 0), size, shape, form).grown(margin as f64);
        let aperture = match area {
            Shape::Capsule { a, b, r } if a == b => Aperture::Circle((2.0 * r).round() as i64),
            Shape::Capsule { a, b, r } => {
                Aperture::Around(vec![corner(a), corner(b)], r.round() as i64)
            }
            Shape::Box { min, max } => Aperture::Rect(
                (max.0 - min.0).round() as i64,
                (max.1 - min.1).round() as i64,
            ),
            Shape::Hull { corners, r } => {
                Aperture::Around(corners.map(corner).to_vec(), r.round() as i64)
            }
        };
        self.set_dark(true);
        self.select(aperture);
        let _ = writeln!(self.body, "{}D03*", Self::coordinate(at));
        self.position = Some(at);
    }

    /// Further copper of a composed pad: an area, and where it grows by
    /// `margin`, a stroke along its edge.
    pub fn area(&mut self, contour: &[Point], margin: i64) {
        self.set_dark(true);
        self.region(contour);
        if margin > 0 {
            for (i, point) in contour.iter().enumerate() {
                self.stroke(*point, contour[(i + 1) % contour.len()], 2 * margin);
            }
        }
    }

    fn region(&mut self, contour: &[Point]) {
        let Some(first) = contour.first() else {
            return;
        };
        self.body.push_str("G36*\n");
        let _ = writeln!(self.body, "{}D02*", Self::coordinate(*first));
        for point in &contour[1..] {
            let _ = writeln!(self.body, "{}D01*", Self::coordinate(*point));
        }
        let _ = writeln!(self.body, "{}D01*", Self::coordinate(*first));
        self.body.push_str("G37*\n");
        self.position = None;
    }

    /// A filled area: first contour dark, the following ones cleared.
    pub fn region_with_holes(&mut self, contours: &[Vec<Point>]) {
        for (index, contour) in contours.iter().enumerate() {
            self.set_dark(index == 0);
            self.region(contour);
        }
        self.set_dark(true);
    }

    pub fn finish(self) -> String {
        let mut out = self.header;
        for (aperture, code) in &self.apertures {
            let _ = match aperture {
                Aperture::Circle(d) => writeln!(out, "%ADD{code}C,{}*%", mm(*d)),
                Aperture::Rect(w, h) => writeln!(out, "%ADD{code}R,{}X{}*%", mm(*w), mm(*h)),
                Aperture::Oblong(w, h) => writeln!(out, "%ADD{code}O,{}X{}*%", mm(*w), mm(*h)),
                Aperture::Around(corners, radius) => {
                    out.push_str(&around_macro(*code, corners, *radius));
                    writeln!(out, "%ADD{code}PAD{code}*%")
                }
            };
        }
        out.push_str("G01*\n");
        out.push_str(&self.body);
        out.push_str("M02*\n");
        out
    }
}
