//! The reader on the files TronicCAD writes for its known test board, the
//! comparison with the board, and files that are broken in a known way.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tronic_fab::{generate, sample_board};
use tronic_gerber::*;
use tronic_pcb::ALLOWED_LAYER_COUNTS;
use tronic_schematic::Point;

const MM: i64 = 1_000_000;

fn layers(count: u8) -> Vec<Layer> {
    written(&sample_board(count))
}

fn written(board: &tronic_pcb::Board) -> Vec<Layer> {
    generate(board, "sample")
        .iter()
        .filter(|f| f.name.ends_with(".gbr") || f.name.ends_with(".drl"))
        .map(|f| read_file(&f.name, &f.content))
        .collect()
}

fn image<'a>(layers: &'a [Layer], suffix: &str) -> &'a GerberImage {
    match &layers
        .iter()
        .find(|l| l.name.ends_with(suffix))
        .unwrap()
        .content
    {
        Content::Gerber(image) => image,
        other => panic!("{suffix}: {other:?}"),
    }
}

fn drill<'a>(layers: &'a [Layer], suffix: &str) -> &'a DrillImage {
    match &layers
        .iter()
        .find(|l| l.name.ends_with(suffix))
        .unwrap()
        .content
    {
        Content::Drill(image) => image,
        other => panic!("{suffix}: {other:?}"),
    }
}

fn flashes(image: &GerberImage) -> Vec<Point> {
    image
        .objects
        .iter()
        .filter_map(|o| match o.primitive {
            Primitive::Flash { at, .. } => Some(at),
            _ => None,
        })
        .collect()
}

fn lines(image: &GerberImage) -> Vec<(Point, Point, &Aperture)> {
    image
        .objects
        .iter()
        .filter_map(|o| match &o.primitive {
            Primitive::Line { a, b, aperture } => Some((*a, *b, &image.apertures[*aperture])),
            _ => None,
        })
        .collect()
}

#[test]
fn every_file_of_the_test_board_reads_and_matches_the_board_for_each_layer_count() {
    for count in ALLOWED_LAYER_COUNTS {
        let read = layers(count);
        for layer in &read {
            assert!(
                !matches!(layer.content, Content::Error(_)),
                "{count} layers, {}: {:?}",
                layer.name,
                layer.content
            );
        }
        let copper = read
            .iter()
            .filter(|l| matches!(l.kind, LayerKind::Copper { .. }))
            .count();
        assert_eq!(copper, count as usize);
        let mismatches = compare(&sample_board(count), &read);
        assert!(mismatches.is_empty(), "{count} layers: {mismatches:?}");
    }
}

#[test]
fn the_kinds_come_from_the_file_attributes() {
    let read = layers(4);
    let kind = |suffix: &str| {
        read.iter()
            .find(|l| l.name.ends_with(suffix))
            .unwrap()
            .kind
            .clone()
    };
    assert_eq!(
        kind("copper-l1-top.gbr"),
        LayerKind::Copper {
            number: 1,
            side: Side::Top
        }
    );
    assert_eq!(
        kind("copper-l2-inner.gbr"),
        LayerKind::Copper {
            number: 2,
            side: Side::Inner
        }
    );
    assert_eq!(
        kind("copper-l4-bottom.gbr"),
        LayerKind::Copper {
            number: 4,
            side: Side::Bottom
        }
    );
    assert_eq!(
        kind("mask-bottom.gbr"),
        LayerKind::Mask { side: Side::Bottom }
    );
    assert_eq!(kind("silk-top.gbr"), LayerKind::Silk { side: Side::Top });
    assert_eq!(kind("paste-top.gbr"), LayerKind::Paste { side: Side::Top });
    assert_eq!(kind("outline.gbr"), LayerKind::Outline);
    assert_eq!(kind("-plated.drl"), LayerKind::Drill { plated: true });
    assert_eq!(kind("nonplated.drl"), LayerKind::Drill { plated: false });
    assert_eq!(
        image(&read, "mask-top.gbr").polarity.as_deref(),
        Some("Negative")
    );
}

#[test]
fn known_positions_and_sizes_of_the_test_board() {
    let read = layers(2);
    let top = image(&read, "copper-l1-top.gbr");
    let at = |x: f64, y: f64| Point::new((x * MM as f64) as i64, (y * MM as f64) as i64);
    // Board orientation: Y points down, as in the board model.
    for expected in [
        at(15.0 - 0.95, 10.0),
        at(15.0 + 0.95, 10.0),
        at(10.0, 25.0 - 1.27),
        at(25.0, 10.0),
    ] {
        assert!(
            flashes(top).contains(&expected),
            "{expected:?} in {:?}",
            flashes(top)
        );
    }
    let tracks = lines(top);
    assert_eq!(tracks.len(), 3);
    assert!(tracks
        .iter()
        .any(|(_, b, a)| *b == at(25.0, 10.0) && **a == Aperture::Circle { diameter: 250_000 }));
    assert_eq!(
        tracks
            .iter()
            .filter(|(_, _, a)| **a == Aperture::Circle { diameter: 400_000 })
            .count(),
        2
    );

    let bottom = image(&read, "copper-l2-bottom.gbr");
    let regions: Vec<&Object> = bottom
        .objects
        .iter()
        .filter(|o| matches!(o.primitive, Primitive::Region { .. }))
        .collect();
    assert!(regions.iter().any(|o| o.dark), "the ground zone");
    assert!(regions.iter().any(|o| !o.dark), "its cut-outs");

    let outline = lines(image(&read, "outline.gbr"));
    assert_eq!(outline.len(), 4);

    let plated = drill(&read, "-plated.drl");
    assert_eq!(plated.plated, Some(true));
    assert_eq!(plated.holes.len(), 3);
    assert!(plated.holes.contains(&Hole {
        to: None,
        at: at(25.0, 10.0),
        diameter: 300_000
    }));
    assert!(plated.holes.contains(&Hole {
        to: None,
        at: at(10.0, 23.73),
        diameter: 1_000_000
    }));
}

#[test]
fn a_pad_missing_from_the_file_is_found() {
    let board = sample_board(2);
    let mut files = generate(&board, "sample");
    let top = files
        .iter_mut()
        .find(|f| f.name.ends_with("copper-l1-top.gbr"))
        .unwrap();
    // R1 pad 1 sits at X14.05 mm, Y -10 mm in the file.
    let before = top.content.len();
    top.content = top
        .content
        .lines()
        .filter(|line| *line != "X14050000Y-10000000D03*")
        .map(|line| format!("{line}\n"))
        .collect();
    assert!(top.content.len() < before, "the line was there");
    let read: Vec<Layer> = files
        .iter()
        .filter(|f| f.name.ends_with(".gbr") || f.name.ends_with(".drl"))
        .map(|f| read_file(&f.name, &f.content))
        .collect();
    let found = compare(&board, &read);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code, "missing_pad");
    assert_eq!(found[0].params["reference"], "R1");
    assert_eq!(found[0].params["pad"], "1");
}

#[test]
fn a_missing_hole_and_a_missing_file_are_found() {
    let board = sample_board(2);
    let files = generate(&board, "sample");
    let mut read: Vec<Layer> = files
        .iter()
        .filter(|f| f.name.ends_with(".gbr") || f.name.ends_with(".drl"))
        .map(|f| read_file(&f.name, &f.content))
        .collect();
    if let Some(Layer {
        content: Content::Drill(image),
        ..
    }) = read.iter_mut().find(|l| l.name.ends_with("-plated.drl"))
    {
        image.holes.retain(|h| h.diameter != 300_000);
    }
    read.retain(|l| !l.name.ends_with("outline.gbr"));
    let codes: Vec<&str> = compare(&board, &read).iter().map(|m| m.code).collect();
    assert!(codes.contains(&"missing_hole"), "{codes:?}");
    assert!(codes.contains(&"missing_file"), "{codes:?}");
}

fn error(text: &str) -> ReadError {
    match read_file("x.gbr", text).content {
        Content::Error(error) => error,
        other => panic!("{other:?}"),
    }
}

const HEAD: &str = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.250000*%\nG01*\nD10*\n";

#[test]
fn broken_gerber_files_give_an_error_with_its_line() {
    let cut = error(&format!("{HEAD}X0Y0D02*\nX100"));
    assert_eq!(cut.code, "truncated");
    assert_eq!(
        error(&format!("{HEAD}X0Y0D02*\n")).code,
        "truncated",
        "no M02"
    );
    assert_eq!(
        error("%FSLAX46Y46*%\n%MOMM").code,
        "truncated",
        "open extended command"
    );
    let unknown = error(&format!("{HEAD}Q12*\nM02*\n"));
    assert_eq!((unknown.code, unknown.line), ("unknownCommand", 6));
    let aperture = error(&format!("{HEAD}D11*\nM02*\n"));
    assert_eq!(
        (aperture.code, aperture.detail.as_str()),
        ("missingAperture", "D11")
    );
    assert_eq!(
        error("%FSLAX46Y46*%\n%MOMM*%\nX0Y0D03*\nM02*\n").code,
        "missingAperture"
    );
    assert_eq!(
        error("%FSLAX46Y46*%\n%MOMM*%\n%AMBOX*1,1,$1,0,0*%\n%ADD10BOX,2*%\nM02*\n").code,
        "unsupported",
        "a macro with variables"
    );
    assert_eq!(
        error("%MOMM*%\n%ADD10C,0.1*%\nD10*\nX0Y0D03*\nM02*\n").code,
        "noFormat"
    );
    assert_eq!(error(&format!("{HEAD}M02*\nX0Y0D03*\n")).code, "afterEnd");
    assert_eq!(
        error(&format!("{HEAD}G36*\nX0Y0D02*\nM02*\n")).code,
        "openRegion"
    );
}

#[test]
fn arcs_turn_the_right_way_with_y_pointing_down() {
    // Clockwise in the file (Y up) from (1, 0) to (0, -1) around the origin.
    let text = format!("{HEAD}G75*\nX1000000Y0D02*\nG02*\nX0Y-1000000I-1000000J0D01*\nM02*\n");
    let Content::Gerber(image) = read_file("arc.gbr", &text).content else {
        panic!()
    };
    let points: Vec<Point> = lines(&image).iter().map(|(a, _, _)| *a).collect();
    assert!(points.len() > 8);
    // Board orientation: from (1, 0) to (0, 1), passing (0.707, 0.707).
    let middle = points[points.len() / 2];
    assert!(middle.x > 600_000 && middle.y > 600_000, "{middle:?}");
    for p in &points {
        let r = (p.x as f64).hypot(p.y as f64);
        assert!((r - 1_000_000.0).abs() < 2.0, "{p:?}");
    }
    // Without G75 the quadrant mode is refused.
    assert_eq!(error(&format!("{HEAD}G74*\nM02*\n")).code, "unsupported");
}

#[test]
fn inches_obrounds_and_polygons() {
    let text = "%FSLAX25Y25*%\n%MOIN*%\n%ADD10O,0.1X0.05*%\n%ADD11P,0.2X6*%\nD10*\nX100000Y0D03*\nD11*\nX0Y100000D03*\nM02*\n";
    let Content::Gerber(image) = read_file("inch.gbr", text).content else {
        panic!()
    };
    assert_eq!(
        image.apertures[0],
        Aperture::Obround {
            width: 2_540_000,
            height: 1_270_000
        }
    );
    assert!(matches!(
        image.apertures[1],
        Aperture::Polygon { vertices: 6, .. }
    ));
    // 1.00000 inch = 25.4 mm.
    assert_eq!(
        flashes(&image),
        [Point::new(25_400_000, 0), Point::new(0, -25_400_000)]
    );
}

#[test]
fn excellon_with_integer_coordinates_and_its_errors() {
    let trailing = "M48\nMETRIC,TZ\nT1C0.800\n%\nT1\nX15000Y-2500\nM30\n";
    let Content::Drill(image) = read_file("a.drl", trailing).content else {
        panic!()
    };
    assert_eq!(
        image.holes,
        [Hole {
            to: None,
            at: Point::new(15 * MM, 2_500_000),
            diameter: 800_000
        }]
    );
    let leading = "M48\nMETRIC,LZ\nT1C1.0\n%\nT1\nX015Y-0025\nM30\n";
    let Content::Drill(image) = read_file("a.drl", leading).content else {
        panic!()
    };
    assert_eq!(image.holes[0].at, Point::new(15 * MM, 2_500_000));

    let drill_error = |text: &str| match read_file("b.drl", text).content {
        Content::Drill(_) => panic!("read {text}"),
        Content::Error(e) => e.code,
        Content::Gerber(_) => unreachable!(),
    };
    assert_eq!(
        drill_error("M48\nMETRIC\nT1C0.8\n%\nT2\nX1.0Y1.0\nM30\n"),
        "missingTool"
    );
    assert_eq!(
        drill_error("M48\nMETRIC\nT1C0.8\n%\nT1\nX1.0Y1.0\n"),
        "truncated"
    );
    assert_eq!(
        drill_error("M48\nMETRIC\nT1C0.8\n%\nT1\nX1.0Y1.0G00X2.0Y1.0\nM30\n"),
        "unsupported"
    );
    assert_eq!(
        drill_error("M48\nMETRIC\nT1C0.8\n%\nT1\nX1.0Y1.0G85\nM30\n"),
        "badNumber"
    );
    assert_eq!(drill_error("M48\nMETRIC\nT1C-1\n%\nM30\n"), "badTool");
}

/// The test board with pads of every kind, its parts turned and on both sides.
fn board_with_forms() -> tronic_pcb::Board {
    use tronic_pcb::{PadForm, PadShape};
    let mut board = sample_board(2);
    let forms = [
        (PadShape::Rect, (250_000, 0, 0, 0)),
        (PadShape::Rect, (0, 400_000, 0, 30_000)),
        (PadShape::Rect, (100_000, 0, -300_000, -15_500)),
        (PadShape::Rect, (0, 0, 0, 45_000)),
        (PadShape::Rect, (500_000, 0, 0, 10_000)),
        (PadShape::Oblong, (0, 0, 0, 20_000)),
    ];
    let mut next = 0;
    for definition in board.footprint_defs.values_mut() {
        let definition = std::sync::Arc::make_mut(definition);
        for pad in definition.pads.iter_mut().filter(|p| !p.number.is_empty()) {
            let (shape, (corner, taper_x, taper_y, angle)) = forms[next % forms.len()];
            next += 1;
            pad.shape = shape;
            pad.size = Point::new(1_700_000, 1_900_000);
            pad.form = PadForm {
                corner,
                taper_x,
                taper_y,
                angle,
            };
        }
    }
    assert!(next >= 4, "{next} pads");
    board
}

#[test]
fn rounded_tapered_and_turned_pads_come_back_as_they_were() {
    let board = board_with_forms();
    let read = written(&board);
    for layer in &read {
        assert!(
            !matches!(layer.content, Content::Error(_)),
            "{}: {:?}",
            layer.name,
            layer.content
        );
    }
    assert_eq!(compare(&board, &read), Vec::new());
    // A board whose pad has another angle or radius does not match the files.
    for change in 0..2 {
        let mut other = board.clone();
        let definition = other.footprint_defs.values_mut().next().unwrap();
        let definition = std::sync::Arc::make_mut(definition);
        if change == 0 {
            definition.pads[0].form.angle += 5_000;
        } else {
            definition.pads[0].form.corner += 50_000;
        }
        assert!(
            compare(&other, &read)
                .iter()
                .any(|m| m.code == "missing_pad"),
            "change {change}"
        );
    }
}

#[test]
fn composed_pads_and_pads_of_one_number_come_back_as_they_were() {
    let mut board = sample_board(2);
    let definition = board.footprint_defs.values_mut().next().unwrap();
    let definition = std::sync::Arc::make_mut(definition);
    let p = |x: i64, y: i64| Point::new(x * MM / 10, y * MM / 10);
    definition.pads[0].extra = vec![
        vec![p(0, 0), p(12, 0), p(12, 3), p(3, 3), p(3, 12), p(0, 12)],
        vec![p(-9, -9), p(-2, -9), p(-5, -2)],
    ];
    let twin = definition.pads[0].clone();
    definition.pads.push(tronic_pcb::PadDef {
        slot: None,
        at: Point::new(twin.at.x, twin.at.y + 3 * MM),
        extra: Vec::new(),
        ..twin
    });
    let read = written(&board);
    assert_eq!(compare(&board, &read), Vec::new());

    let mut other = board.clone();
    let definition = other.footprint_defs.values_mut().next().unwrap();
    std::sync::Arc::make_mut(definition).pads[0].extra[1][0].x -= 50_000;
    assert!(compare(&other, &read)
        .iter()
        .any(|m| m.code == "missing_pad"));
}

/// The mounting hole of the test board as a slot, lying at an angle.
#[test]
fn a_slot_is_written_and_read_back() {
    use tronic_pcb::Slot;
    let mut board = sample_board(2);
    let mut slots = 0;
    for definition in board.footprint_defs.values_mut() {
        for pad in &mut std::sync::Arc::make_mut(definition).pads {
            if pad.drill == Some(3_200_000) {
                pad.slot = Some(Slot {
                    size: Point::new(5_200_000, 3_200_000),
                    angle: 30_000,
                });
                slots += 1;
            }
        }
    }
    assert!(slots > 0);
    let read = written(&board);
    let hole = drill(&read, "nonplated.drl")
        .holes
        .iter()
        .find(|hole| hole.diameter == 3_200_000)
        .unwrap();
    let to = hole.to.unwrap();
    // 2 mm from end to end.
    let length = ((to.x - hole.at.x) as f64).hypot((to.y - hole.at.y) as f64);
    assert!((length - 2_000_000.0).abs() < 5.0, "{length}");
    assert_eq!(compare(&board, &read), Vec::new());
    // Round holes instead are noticed.
    assert!(compare(&board, &layers(2))
        .iter()
        .any(|m| m.code == "missing_hole"));
}
