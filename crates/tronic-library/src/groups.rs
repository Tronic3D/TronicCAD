//! The package group of a footprint, read from how its pads lie: what the
//! footprint editor and the footprint assignment show, so that nobody has to
//! choose it.

use serde::Serialize;
use tronic_pcb::{FootprintDef, PadDef};
use tronic_schematic::Point;

use crate::packages::{mount_of, Mount};

const MM: i64 = 1_000_000;
/// Positions closer than this count as one row or column.
const SAME: i64 = 50_000;

/// The group of a footprint, as far as its pads tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageGroup {
    /// Surface mount with two pads: chip resistors and capacitors, SOD, SMA.
    TwoPad,
    /// Small outline transistor, also with a tab: up to six pads on two sides.
    Sot,
    /// Two rows of surface pads: SOIC, SSOP, TSSOP, MSOP.
    Soic,
    /// Four sides of surface pads.
    Qfp,
    /// Four sides with an exposed pad in the middle.
    Qfn,
    /// A grid of round surface pads.
    Bga,
    /// Through hole, two pads at least 5 mm apart.
    Axial,
    /// Through hole, two pads closer than 5 mm.
    Radial,
    /// Through hole, two rows 7.62, 10.16 or 15.24 mm apart.
    Dip,
    /// Through hole in one or two rows: pin headers, SIP, terminal blocks.
    Header,
    /// Transistor packages: TO-92, TO-220, TO-247.
    To,
    Other,
}

fn near(a: i64, b: i64) -> bool {
    (a - b).abs() <= SAME
}

/// The distinct values, close ones merged, sorted.
fn levels(values: impl Iterator<Item = i64>) -> Vec<i64> {
    let mut sorted: Vec<i64> = values.collect();
    sorted.sort_unstable();
    let mut levels: Vec<i64> = Vec::new();
    for value in sorted {
        if levels.last().is_none_or(|last| !near(*last, value)) {
            levels.push(value);
        }
    }
    levels
}

/// Smallest distance between neighbouring levels.
fn pitch(levels: &[i64]) -> Option<i64> {
    levels.windows(2).map(|pair| pair[1] - pair[0]).min()
}

fn area(pad: &PadDef) -> i64 {
    (pad.size.x / 1000) * (pad.size.y / 1000)
}

fn surface(pads: &[&PadDef]) -> PackageGroup {
    let n = pads.len();
    if n == 2 {
        return PackageGroup::TwoPad;
    }
    let xs = levels(pads.iter().map(|pad| pad.at.x));
    let ys = levels(pads.iter().map(|pad| pad.at.y));
    let round = pads
        .iter()
        .all(|pad| pad.shape == tronic_pcb::PadShape::Round);
    if round && n >= 4 && xs.len() >= 2 && ys.len() >= 2 && n * 2 > xs.len() * ys.len() {
        return PackageGroup::Bga;
    }
    let (min, max) = match (xs.first(), xs.last(), ys.first(), ys.last()) {
        (Some(x0), Some(x1), Some(y0), Some(y1)) => (Point::new(*x0, *y0), Point::new(*x1, *y1)),
        _ => return PackageGroup::Other,
    };
    let on_edge = |pad: &PadDef| {
        near(pad.at.x, min.x)
            || near(pad.at.x, max.x)
            || near(pad.at.y, min.y)
            || near(pad.at.y, max.y)
    };
    let inner: Vec<&&PadDef> = pads.iter().filter(|pad| !on_edge(pad)).collect();
    let count = |edge: &dyn Fn(&PadDef) -> bool| pads.iter().filter(|pad| edge(pad)).count();
    // Corner pads belong to no side: two rows of a SOT are not four sides.
    let inside_y = |pad: &PadDef| !near(pad.at.y, min.y) && !near(pad.at.y, max.y);
    let inside_x = |pad: &PadDef| !near(pad.at.x, min.x) && !near(pad.at.x, max.x);
    let left = count(&|pad| near(pad.at.x, min.x) && inside_y(pad));
    let right = count(&|pad| near(pad.at.x, max.x) && inside_y(pad));
    let top = count(&|pad| near(pad.at.y, min.y) && inside_x(pad));
    let bottom = count(&|pad| near(pad.at.y, max.y) && inside_x(pad));
    let biggest_inside = inner.iter().map(|pad| area(pad)).max().unwrap_or(0);
    let largest_edge = pads
        .iter()
        .filter(|pad| on_edge(pad))
        .map(|pad| area(pad))
        .max()
        .unwrap_or(0);
    if left >= 2 && right >= 2 && top >= 2 && bottom >= 2 {
        let exposed = inner.len() == 1 || (inner.len() > 1 && biggest_inside > 4 * largest_edge);
        return if exposed && !inner.is_empty() {
            PackageGroup::Qfn
        } else if inner.is_empty() {
            PackageGroup::Qfp
        } else {
            PackageGroup::Other
        };
    }
    if !inner.is_empty() && inner.len() * 2 > n {
        return PackageGroup::Other;
    }
    if n <= 6 {
        return PackageGroup::Sot;
    }
    let two_columns = xs.len() == 2;
    let two_rows = ys.len() == 2;
    if two_columns || two_rows {
        return PackageGroup::Soic;
    }
    PackageGroup::Other
}

fn through_hole(pads: &[&PadDef]) -> PackageGroup {
    let n = pads.len();
    if n == 2 {
        let (a, b) = (pads[0].at, pads[1].at);
        let distance = ((a.x - b.x) as f64).hypot((a.y - b.y) as f64);
        return if distance >= 5.0 * MM as f64 {
            PackageGroup::Axial
        } else {
            PackageGroup::Radial
        };
    }
    let xs = levels(pads.iter().map(|pad| pad.at.x));
    let ys = levels(pads.iter().map(|pad| pad.at.y));
    let in_a_row = xs.len() == 1 || ys.len() == 1;
    if in_a_row {
        let along = if xs.len() == 1 { &ys } else { &xs };
        let step = pitch(along).unwrap_or(0);
        let oblong = pads.iter().any(|pad| !near(pad.size.x, pad.size.y));
        if n == 3 && (oblong || near(step, 1_270_000)) {
            return PackageGroup::To;
        }
        return PackageGroup::Header;
    }
    if n == 3 {
        return PackageGroup::To;
    }
    let (rows, along) = if xs.len() == 2 {
        (&xs, &ys)
    } else {
        (&ys, &xs)
    };
    if rows.len() == 2 {
        let span = rows[1] - rows[0];
        let step = pitch(along).unwrap_or(0);
        let dip_span = [7_620_000, 10_160_000, 15_240_000]
            .iter()
            .any(|width| (span - width).abs() <= 300_000);
        if dip_span && near(step, 2_540_000) && n >= 4 {
            return PackageGroup::Dip;
        }
        return PackageGroup::Header;
    }
    PackageGroup::Other
}

/// The group of a footprint from its numbered pads.
pub fn footprint_group(footprint: &FootprintDef) -> PackageGroup {
    let pads: Vec<&PadDef> = footprint
        .pads
        .iter()
        .filter(|pad| !pad.number.is_empty())
        .collect();
    match mount_of(footprint) {
        Mount::Smd => surface(&pads),
        Mount::Tht => through_hole(&pads),
        Mount::Mechanical => PackageGroup::Other,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::designer::{template_pads, FootprintTemplate};
    use crate::footprints::find_footprint;
    use tronic_schematic::Provenance;

    fn of(template: FootprintTemplate) -> PackageGroup {
        let pads = template_pads(&template).unwrap();
        footprint_group(&FootprintDef {
            id: "t".to_owned(),
            name: "t".to_owned(),
            pads,
            silk: Vec::new(),
            courtyard: [Point::new(0, 0), Point::new(0, 0)],
            provenance: Provenance {
                source: String::new(),
                author: String::new(),
                license: String::new(),
                reviewed: false,
                changes: Vec::new(),
            },
            body: Vec::new(),
            model: None,
            graphics: Vec::new(),
        })
    }

    const UM: i64 = 1000;

    #[test]
    fn surface_packages_are_recognised_from_their_pads() {
        let chip = FootprintTemplate::Chip {
            pitch: 1900 * UM,
            pad_width: 1000 * UM,
            pad_height: 1300 * UM,
        };
        assert_eq!(of(chip), PackageGroup::TwoPad);
        for pins in [3, 5, 6] {
            let sot = FootprintTemplate::Sot {
                pins,
                pitch: 950 * UM,
                span: 2200 * UM,
                pad_width: 600 * UM,
                pad_height: 1000 * UM,
            };
            assert_eq!(of(sot), PackageGroup::Sot, "SOT with {pins} pins");
        }
        let tab = FootprintTemplate::Tab {
            pins: 3,
            pitch: 2300 * UM,
            span: 6300 * UM,
            pad_width: 1000 * UM,
            pad_height: 2000 * UM,
            tab_width: 3600 * UM,
            tab_height: 2000 * UM,
        };
        assert_eq!(of(tab), PackageGroup::Sot);
        let soic = FootprintTemplate::Dual {
            pins: 8,
            pitch: 1270 * UM,
            span: 5400 * UM,
            pad_width: 1500 * UM,
            pad_height: 600 * UM,
            drill: None,
        };
        assert_eq!(of(soic), PackageGroup::Soic);
        let qfp = FootprintTemplate::Quad {
            pins_per_side: 8,
            pitch: 500 * UM,
            span: 6000 * UM,
            pad_width: 1200 * UM,
            pad_height: 300 * UM,
        };
        assert_eq!(of(qfp), PackageGroup::Qfp);
        let qfn = FootprintTemplate::Qfn {
            pins_per_side: 8,
            pitch: 500 * UM,
            span: 4900 * UM,
            pad_width: 800 * UM,
            pad_height: 250 * UM,
            thermal: 3100 * UM,
        };
        assert_eq!(of(qfn), PackageGroup::Qfn);
        let bga = FootprintTemplate::Bga {
            rows: 8,
            columns: 8,
            pitch: 800 * UM,
            ball: 400 * UM,
        };
        assert_eq!(of(bga), PackageGroup::Bga);
    }

    #[test]
    fn through_hole_packages_are_recognised_from_their_pads() {
        let dip = FootprintTemplate::Dual {
            pins: 8,
            pitch: 2540 * UM,
            span: 7620 * UM,
            pad_width: 1600 * UM,
            pad_height: 1600 * UM,
            drill: Some(800 * UM),
        };
        assert_eq!(of(dip), PackageGroup::Dip);
        let wide = FootprintTemplate::Dual {
            pins: 28,
            pitch: 2540 * UM,
            span: 15_240 * UM,
            pad_width: 1600 * UM,
            pad_height: 1600 * UM,
            drill: Some(800 * UM),
        };
        assert_eq!(of(wide), PackageGroup::Dip);
        for rows in [1, 2] {
            let header = FootprintTemplate::Header {
                pins: 8,
                rows,
                pitch: 2540 * UM,
                pad: 1700 * UM,
                drill: 1000 * UM,
            };
            assert_eq!(of(header), PackageGroup::Header, "{rows} rows");
        }
        let to92 = FootprintTemplate::Header {
            pins: 3,
            rows: 1,
            pitch: 1270 * UM,
            pad: 1000 * UM,
            drill: 600 * UM,
        };
        assert_eq!(of(to92), PackageGroup::To);
        let radial = FootprintTemplate::Header {
            pins: 2,
            rows: 1,
            pitch: 2500 * UM,
            pad: 1600 * UM,
            drill: 800 * UM,
        };
        assert_eq!(of(radial), PackageGroup::Radial);
        let axial = find_footprint(crate::footprints::METAL_FILM.id).unwrap();
        assert_eq!(footprint_group(&axial), PackageGroup::Axial);
    }

    #[test]
    fn mounting_holes_and_odd_layouts_are_other() {
        let mut hole = find_footprint(crate::footprints::METAL_FILM.id).unwrap();
        for pad in &mut hole.pads {
            pad.number.clear();
        }
        assert_eq!(footprint_group(&hole), PackageGroup::Other);
    }
}
