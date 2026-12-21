//! Manufacturing data: Gerber RS-274X with X2 attributes, Excellon drill files,
//! bill of materials and pick-and-place list. Specification: `docs/specs/pcb.md`.

mod gerber;
mod sample;

use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write;
use tronic_pcb::*;
use tronic_schematic::{Point, Rotation};

use gerber::{Gerber, Polarity};
pub use sample::sample_board;
use tronic_pcb::copper::mirror_axis;
use tronic_pcb::font::text_strokes;

/// Line width of the silkscreen, in nanometres.
pub const SILK_WIDTH: i64 = 150_000;
const OUTLINE_WIDTH: i64 = 100_000;
const TEXT_HEIGHT: i64 = 1_000_000;

/// One generated file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FabFile {
    pub name: String,
    pub content: String,
}

fn copper_function(board: &Board, layer: u8) -> String {
    let number = layer + 1;
    let kind = if layer == 0 {
        "Top"
    } else if layer == board.bottom_layer() {
        "Bot"
    } else {
        "Inr"
    };
    format!("Copper,L{number},{kind}")
}

fn copper_name(board: &Board, layer: u8) -> String {
    let side = if layer == 0 {
        "top"
    } else if layer == board.bottom_layer() {
        "bottom"
    } else {
        "inner"
    };
    format!("copper-l{}-{side}", layer + 1)
}

fn pad_on_layer(pad: &ResolvedPad, layer: u8) -> bool {
    pad.plated && pad.layer.is_none_or(|own| own == layer)
}

fn copper_layer(board: &Board, layer: u8, pads: &[ResolvedPad], fills: &[ZoneFill]) -> String {
    let mut out = Gerber::new(&copper_function(board, layer), Polarity::Positive);
    // Largest shapes first: a shape inside another one's hole is always smaller.
    let mut shapes: Vec<&Vec<Vec<Point>>> = fills
        .iter()
        .filter(|fill| fill.layer == layer)
        .flat_map(|fill| fill.shapes.iter())
        .collect();
    shapes.sort_by_key(|shape| std::cmp::Reverse(shape.first().map_or(0, |c| area_key(c))));
    for shape in shapes {
        out.region_with_holes(shape);
    }
    for track in board.tracks.iter().filter(|t| t.layer == layer) {
        out.stroke(track.a, track.b, track.width);
    }
    // Text and graphics in copper, on the outer layers only.
    if layer == 0 {
        draw_layer(&mut out, board, DrawLayer::CopperTop, false);
    }
    if layer == board.bottom_layer() && board.copper_layers >= 2 {
        draw_layer(&mut out, board, DrawLayer::CopperBottom, true);
    }
    for via in board.vias.iter() {
        out.flash(
            via.at,
            PadShape::Round,
            Point::new(via.diameter, via.diameter),
        );
    }
    for pad in pads.iter().filter(|pad| pad_on_layer(pad, layer)) {
        draw_pad(&mut out, pad, 0);
    }
    out.finish()
}

/// All copper of a pad, its edge moved outwards by `margin`.
fn draw_pad(out: &mut Gerber, pad: &ResolvedPad, margin: i64) {
    out.flash_pad(pad.at, pad.shape, pad.size, pad.form, margin);
    for polygon in pad.extra_on_board() {
        out.area(&polygon, margin);
    }
}

/// Openings the parts bring along beside those of their pads, exactly as drawn.
fn draw_openings(out: &mut Gerber, board: &Board, layer: OpeningLayer, bottom: bool) {
    for (_, opening) in board
        .resolved_openings()
        .iter()
        .filter(|(on, opening)| *on == layer && opening.bottom == bottom)
    {
        draw_pad(out, opening, 0);
    }
}

fn area_key(contour: &[Point]) -> i128 {
    let n = contour.len();
    let doubled: i128 = (0..n)
        .map(|i| {
            let (a, b) = (contour[i], contour[(i + 1) % n]);
            i128::from(a.x) * i128::from(b.y) - i128::from(a.y) * i128::from(b.x)
        })
        .sum();
    doubled.abs()
}

/// Draws the drawings of one layer. Text on the bottom side is mirrored so
/// that it reads correctly from below.
fn draw_layer(out: &mut Gerber, board: &Board, layer: DrawLayer, mirrored: bool) {
    draw_drawings(
        out,
        board.drawings.iter().filter(|d| d.layer == layer),
        mirrored,
    );
}

fn draw_drawings<'a>(
    out: &mut Gerber,
    drawings: impl Iterator<Item = &'a Drawing>,
    mirrored: bool,
) {
    for drawing in drawings {
        match &drawing.shape {
            DrawShape::Line { points } => {
                for pair in points.windows(2) {
                    out.stroke(pair[0], pair[1], drawing.width);
                }
            }
            DrawShape::Text { at, text, height } => {
                for (a, b) in text_strokes(text, *at, *height, mirrored) {
                    out.stroke(a, b, drawing.width);
                }
            }
            DrawShape::Graphic { shapes } => {
                // Like text, a graphic on the bottom is mirrored about its own middle.
                let axis = mirror_axis(shapes);
                for shape in shapes {
                    if mirrored {
                        let flipped: Vec<Vec<Point>> = shape
                            .iter()
                            .map(|contour| {
                                contour
                                    .iter()
                                    .map(|p| Point::new(2 * axis - p.x, p.y))
                                    .collect()
                            })
                            .collect();
                        out.region_with_holes(&flipped);
                    } else {
                        out.region_with_holes(shape);
                    }
                }
            }
            shape => {
                let Some(area) = shape.area() else { continue };
                if drawing.filled {
                    out.region_with_holes(&[area]);
                } else {
                    let n = area.len();
                    for i in 0..n {
                        out.stroke(area[i], area[(i + 1) % n], drawing.width);
                    }
                }
            }
        }
    }
}

/// Mechanical notes and documentation, one file each when there is anything on them.
fn drawing_file(board: &Board, layer: DrawLayer, function: &str) -> Option<String> {
    if !board.drawings.iter().any(|d| d.layer == layer) {
        return None;
    }
    let mut out = Gerber::new(function, Polarity::Positive);
    draw_layer(&mut out, board, layer, false);
    Some(out.finish())
}

fn mask_layer(board: &Board, bottom: bool, pads: &[ResolvedPad]) -> String {
    let side = if bottom { "Bot" } else { "Top" };
    // Negative: what is drawn here stays free of solder mask.
    let mut out = Gerber::new(&format!("Soldermask,{side}"), Polarity::Negative);
    let margin = board.rules.mask_margin;
    for pad in pads {
        let on_side = pad.drill.is_some() || pad.bottom == bottom;
        if on_side {
            draw_pad(&mut out, pad, margin);
        }
    }
    draw_openings(&mut out, board, OpeningLayer::Mask, bottom);
    let layer = if bottom {
        DrawLayer::MaskBottom
    } else {
        DrawLayer::MaskTop
    };
    draw_layer(&mut out, board, layer, bottom);
    // Copper drawings with an open mask are bare: the mask opens over exactly their shape.
    let copper = if bottom {
        DrawLayer::CopperBottom
    } else {
        DrawLayer::CopperTop
    };
    draw_drawings(
        &mut out,
        board
            .drawings
            .iter()
            .filter(|d| d.layer == copper && d.mask_open),
        bottom,
    );
    out.finish()
}

fn paste_layer(board: &Board, bottom: bool, pads: &[ResolvedPad]) -> String {
    let side = if bottom { "Bot" } else { "Top" };
    let mut out = Gerber::new(&format!("Paste,{side}"), Polarity::Positive);
    for pad in pads
        .iter()
        .filter(|p| p.drill.is_none() && p.paste && p.bottom == bottom)
    {
        draw_pad(&mut out, pad, 0);
    }
    draw_openings(&mut out, board, OpeningLayer::Paste, bottom);
    let layer = if bottom {
        DrawLayer::PasteBottom
    } else {
        DrawLayer::PasteTop
    };
    draw_layer(&mut out, board, layer, bottom);
    out.finish()
}

fn silk_layer(board: &Board, bottom: bool) -> String {
    let side = if bottom { "Bot" } else { "Top" };
    let mut out = Gerber::new(&format!("Legend,{side}"), Polarity::Positive);
    for instance in board.footprints.iter().filter(|f| f.bottom == bottom) {
        let Some(definition) = board.footprint_defs.get(&instance.footprint) else {
            continue;
        };
        for stroke in &definition.silk_strokes() {
            let a = place_on_board(stroke[0], instance.at, instance.rotation, instance.bottom);
            let b = place_on_board(stroke[1], instance.at, instance.rotation, instance.bottom);
            out.stroke(a, b, SILK_WIDTH);
        }
        let Some((min, max)) = board.courtyard(instance) else {
            continue;
        };
        // The reference sits above the part, centred, or where the user moved
        // it; mirrored on the bottom side.
        let anchor = match instance.reference_at {
            Some(offset) => Point::new(instance.at.x + offset.x, instance.at.y + offset.y),
            None => Point::new((min.x + max.x) / 2, min.y - 300_000),
        };
        for (a, b) in text_strokes(&instance.reference, anchor, TEXT_HEIGHT, bottom) {
            out.stroke(a, b, SILK_WIDTH);
        }
    }
    let layer = if bottom {
        DrawLayer::SilkBottom
    } else {
        DrawLayer::SilkTop
    };
    draw_layer(&mut out, board, layer, bottom);
    out.finish()
}

fn profile(board: &Board) -> String {
    let mut out = Gerber::new("Profile,NP", Polarity::Positive);
    let n = board.outline.len();
    for i in 0..n {
        out.stroke(board.outline[i], board.outline[(i + 1) % n], OUTLINE_WIDTH);
    }
    out.finish()
}

/// Coordinates in millimetres with 6 decimals, Y pointing up as in Gerber.
fn drill_coordinate(p: Point) -> String {
    format!(
        "X{:.6}Y{:.6}",
        p.x as f64 / MM as f64,
        -(p.y as f64) / MM as f64
    )
}

/// A hole from `a` to `b`, the same point for a round one, and its drill.
type Hole = (Point, Point, i64);

fn drill_file(holes: &[Hole], plated: bool, layers: u8) -> String {
    let mut tools: BTreeMap<i64, Vec<(Point, Point)>> = BTreeMap::new();
    for (a, b, drill) in holes {
        tools.entry(*drill).or_default().push((*a, *b));
    }
    let kind = if plated { "Plated" } else { "NonPlated" };
    let tag = if plated { "PTH" } else { "NPTH" };
    let mut out = String::from("M48\n");
    let _ = writeln!(out, "; TronicCAD {}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(out, "; #@! TF.FileFunction,{kind},1,{layers},{tag}");
    out.push_str("FMAT,2\nMETRIC,TZ\n");
    for (index, drill) in tools.keys().enumerate() {
        let _ = writeln!(out, "T{}C{:.3}", index + 1, *drill as f64 / MM as f64);
    }
    out.push_str("%\nG90\nG05\n");
    for (index, points) in tools.values().enumerate() {
        let _ = writeln!(out, "T{}", index + 1);
        for (a, b) in points {
            out.push_str(&drill_coordinate(*a));
            if a != b {
                // A slot: drilled from here to there.
                let _ = write!(out, "G85{}", drill_coordinate(*b));
            }
            out.push('\n');
        }
    }
    out.push_str("T0\nM30\n");
    out
}

fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

fn bill_of_materials(board: &Board) -> String {
    let mut groups: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for instance in board.footprints.iter() {
        let footprint = board
            .footprint_defs
            .get(&instance.footprint)
            .map_or(instance.footprint.clone(), |d| d.name.clone());
        groups
            .entry((instance.value.clone(), footprint))
            .or_default()
            .push(instance.reference.clone());
    }
    let mut out = String::from("Quantity,References,Value,Footprint\n");
    for ((value, footprint), mut references) in groups {
        references.sort();
        let _ = writeln!(
            out,
            "{},{},{},{}",
            references.len(),
            csv_field(&references.join(" ")),
            csv_field(&value),
            csv_field(&footprint)
        );
    }
    out
}

fn pick_and_place(board: &Board) -> String {
    let mut out = String::from("Reference,Value,Footprint,X_mm,Y_mm,Rotation,Side\n");
    let mut parts: Vec<&FootprintInstance> = board.footprints.iter().collect();
    parts.sort_by(|a, b| a.reference.cmp(&b.reference));
    for instance in parts {
        let footprint = board
            .footprint_defs
            .get(&instance.footprint)
            .map_or(instance.footprint.clone(), |d| d.name.clone());
        // Counter-clockwise, Y up, as placement machines expect.
        let rotation = match instance.rotation {
            Rotation::R0 => 0,
            Rotation::R90 => 270,
            Rotation::R180 => 180,
            Rotation::R270 => 90,
        };
        let _ = writeln!(
            out,
            "{},{},{},{:.4},{:.4},{},{}",
            csv_field(&instance.reference),
            csv_field(&instance.value),
            csv_field(&footprint),
            instance.at.x as f64 / MM as f64,
            -(instance.at.y as f64) / MM as f64,
            rotation,
            if instance.bottom { "bottom" } else { "top" },
        );
    }
    out
}

/// All manufacturing files of a board.
/// The start of every file name: the project name with only letters, digits,
/// "-" and "_".
pub fn file_base(project: &str) -> String {
    project
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn generate(board: &Board, project: &str) -> Vec<FabFile> {
    let pads = board.resolved_pads();
    let fills = fill_zones(board);
    let base = file_base(project);
    let mut files = Vec::new();
    let mut add = |suffix: &str, content: String| {
        files.push(FabFile {
            name: format!("{base}-{suffix}"),
            content,
        });
    };
    for layer in 0..board.copper_layers {
        add(
            &format!("{}.gbr", copper_name(board, layer)),
            copper_layer(board, layer, &pads, &fills),
        );
    }
    add("mask-top.gbr", mask_layer(board, false, &pads));
    add("silk-top.gbr", silk_layer(board, false));
    add("paste-top.gbr", paste_layer(board, false, &pads));
    if board.copper_layers > 1 {
        add("mask-bottom.gbr", mask_layer(board, true, &pads));
        add("silk-bottom.gbr", silk_layer(board, true));
        add("paste-bottom.gbr", paste_layer(board, true, &pads));
    }
    add("outline.gbr", profile(board));
    if let Some(content) = drawing_file(board, DrawLayer::Mechanical, "OtherDrawing,Mechanical") {
        add("mechanical.gbr", content);
    }
    if let Some(content) = drawing_file(
        board,
        DrawLayer::Documentation,
        "OtherDrawing,Documentation",
    ) {
        add("documentation.gbr", content);
    }

    let mut plated: Vec<Hole> = board.vias.iter().map(|v| (v.at, v.at, v.drill)).collect();
    let mut bare = Vec::new();
    for pad in &pads {
        if let (Some(drill), Some((a, b))) = (pad.drill, pad.hole_ends()) {
            if pad.plated {
                plated.push((a, b, drill));
            } else {
                bare.push((a, b, drill));
            }
        }
    }
    add("plated.drl", drill_file(&plated, true, board.copper_layers));
    add(
        "nonplated.drl",
        drill_file(&bare, false, board.copper_layers),
    );
    add("bom.csv", bill_of_materials(board));
    add("placement.csv", pick_and_place(board));
    files
}
