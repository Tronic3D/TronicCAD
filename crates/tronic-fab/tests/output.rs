//! Structure of the generated files. Independent parsing happens in
//! `scripts/verify_gerber.py`, on files written by the example `fab_sample`.
#![allow(clippy::unwrap_used, clippy::panic)]

use tronic_fab::{generate, sample_board, FabFile};
use tronic_pcb::*;

fn file<'a>(files: &'a [FabFile], suffix: &str) -> &'a str {
    &files
        .iter()
        .find(|f| f.name.ends_with(suffix))
        .unwrap_or_else(|| panic!("no file {suffix}"))
        .content
}

#[test]
fn every_copper_layer_gets_a_file_for_each_supported_count() {
    for layers in ALLOWED_LAYER_COUNTS {
        let board = sample_board(layers);
        let files = generate(&board, "Test");
        let copper = files.iter().filter(|f| f.name.contains("copper-")).count();
        assert_eq!(copper, layers as usize);
        assert!(file(&files, "copper-l1-top.gbr").contains("%TF.FileFunction,Copper,L1,Top*%"));
        if layers > 1 {
            let bottom = format!("copper-l{layers}-bottom.gbr");
            let function = format!("%TF.FileFunction,Copper,L{layers},Bot*%");
            assert!(file(&files, &bottom).contains(&function));
        }
        if layers > 2 {
            assert!(file(&files, "copper-l2-inner.gbr").contains("Copper,L2,Inr"));
        }
    }
}

#[test]
fn gerber_files_are_complete_and_well_formed() {
    let files = generate(&sample_board(2), "Test");
    for f in files.iter().filter(|f| f.name.ends_with(".gbr")) {
        assert!(f.content.contains("%FSLAX46Y46*%"), "{}", f.name);
        assert!(f.content.contains("%MOMM*%"), "{}", f.name);
        assert!(f.content.trim_end().ends_with("M02*"), "{}", f.name);
        for line in f.content.lines() {
            assert!(
                line.ends_with('*') || line.ends_with("*%"),
                "{}: {line}",
                f.name
            );
        }
    }
}

#[test]
fn the_y_axis_points_up_in_gerber() {
    let mut board = PcbEditor::default();
    board
        .apply(PcbCommand::AddTracks {
            net: "A".to_owned(),
            layer: 0,
            points: vec![
                tronic_schematic::Point::new(MM, 2 * MM),
                tronic_schematic::Point::new(3 * MM, 2 * MM),
            ],
            width: 250_000,
        })
        .unwrap();
    let files = generate(board.board(), "T");
    let copper = file(&files, "copper-l1-top.gbr");
    assert!(copper.contains("X1000000Y-2000000D02*"), "{copper}");
    assert!(copper.contains("X3000000Y-2000000D01*"), "{copper}");
}

#[test]
fn vias_appear_on_all_layers_and_in_the_plated_drill_file() {
    let board = sample_board(4);
    let files = generate(&board, "T");
    let drill = file(&files, "plated.drl");
    assert!(drill.starts_with("M48\n"));
    assert!(drill.contains("METRIC"));
    assert!(drill.trim_end().ends_with("M30"));
    assert!(drill.contains("T1C0.300"));
    for name in [
        "copper-l1-top.gbr",
        "copper-l2-inner.gbr",
        "copper-l3-inner.gbr",
        "copper-l4-bottom.gbr",
    ] {
        assert!(file(&files, name).contains("D03*"), "{name}");
    }
}

#[test]
fn mounting_holes_go_to_the_non_plated_drill_file_and_no_copper_layer() {
    let board = sample_board(2);
    let files = generate(&board, "T");
    assert!(file(&files, "nonplated.drl").contains("T1C3.200"));
    assert!(!file(&files, "plated.drl").contains("C3.200"));
    assert!(!file(&files, "copper-l1-top.gbr").contains("C,3.200000"));
}

#[test]
fn zones_are_written_as_regions() {
    let files = generate(&sample_board(2), "T");
    let bottom = file(&files, "copper-l2-bottom.gbr");
    assert!(bottom.contains("G36*"));
    assert!(bottom.contains("G37*"));
    assert!(bottom.contains("%LPC*%"), "the zone has cut-outs");
}

#[test]
fn solder_mask_openings_are_larger_than_the_pads_and_negative() {
    let files = generate(&sample_board(2), "T");
    let mask = file(&files, "mask-top.gbr");
    assert!(mask.contains("%TF.FilePolarity,Negative*%"));
    // 0805 pads are 1.0 x 1.3 mm, plus 0.05 mm margin per side.
    assert!(mask.contains("R,1.100000X1.400000*%"), "{mask}");
}

#[test]
fn paste_has_surface_pads_only() {
    let files = generate(&sample_board(2), "T");
    let paste = file(&files, "paste-top.gbr");
    assert!(paste.contains("R,1.000000X1.300000*%"));
    assert!(!paste.contains("C,1.700000"), "no through-hole pads");
}

#[test]
fn the_outline_is_closed() {
    let files = generate(&sample_board(2), "T");
    let outline = file(&files, "outline.gbr");
    assert!(outline.contains("Profile,NP"));
    let d01: Vec<&str> = outline.lines().filter(|l| l.ends_with("D01*")).collect();
    let d02: Vec<&str> = outline.lines().filter(|l| l.ends_with("D02*")).collect();
    assert_eq!(d01.len(), 4);
    assert_eq!(d02.len(), 1);
    assert_eq!(
        d01.last().unwrap().trim_end_matches("D01*"),
        d02[0].trim_end_matches("D02*")
    );
}

#[test]
fn silk_has_references_and_bottom_parts_go_to_the_bottom_side() {
    let board = sample_board(2);
    let files = generate(&board, "T");
    let top = file(&files, "silk-top.gbr");
    assert!(top.contains("D01*"));
    let bottom = file(&files, "silk-bottom.gbr");
    assert!(
        bottom.contains("D01*"),
        "the sample has a part on the bottom"
    );
    let paste_bottom = file(&files, "paste-bottom.gbr");
    assert!(paste_bottom.contains("D03*"));
}

/// The largest X of all strokes in a Gerber file, in file units.
fn max_x(gerber: &str) -> i64 {
    gerber
        .lines()
        .filter(|line| line.ends_with("D01*") || line.ends_with("D02*"))
        .filter_map(|line| {
            let rest = line.strip_prefix('X')?;
            let end = rest.find('Y')?;
            rest[..end].parse::<i64>().ok()
        })
        .max()
        .unwrap_or(0)
}

#[test]
fn a_reference_moved_by_hand_is_printed_where_it_was_moved() {
    let mut board = sample_board(2);
    let before = max_x(file(&generate(&board, "T"), "silk-top.gbr"));
    let part = std::sync::Arc::make_mut(&mut board.footprints)
        .iter_mut()
        .find(|part| !part.bottom)
        .unwrap();
    // 40 mm to the right of the part, beyond everything else on the board.
    part.reference_at = Some(tronic_schematic::Point::new(40_000_000, 0));
    let at = part.at.x;
    let after = max_x(file(&generate(&board, "T"), "silk-top.gbr"));
    assert!(after > before, "{after} > {before}");
    // Gerber units of 1 nm: the text is centred about 40 mm right of the part.
    assert!(
        (after - (at + 40_000_000)).abs() < 5_000_000,
        "{after} near {}",
        at + 40_000_000
    );
}

#[test]
fn lists_contain_every_part() {
    let board = sample_board(2);
    let files = generate(&board, "T");
    let placement = file(&files, "placement.csv");
    for part in board.footprints.iter() {
        assert!(
            placement.contains(&format!("{},", part.reference)),
            "{}",
            part.reference
        );
    }
    assert!(placement.contains(",bottom"));
    let bom = file(&files, "bom.csv");
    let total: usize = bom
        .lines()
        .skip(1)
        .map(|line| line.split(',').next().unwrap().parse::<usize>().unwrap())
        .sum();
    assert_eq!(total, board.footprints.len());
}

#[test]
fn file_names_survive_any_project_name() {
    let files = generate(&sample_board(1), "Größe / 电路: *");
    for f in &files {
        assert!(!f.name.contains(['/', ':', '*', ' ']), "{}", f.name);
    }
}

#[test]
fn output_is_deterministic() {
    assert_eq!(
        generate(&sample_board(2), "T"),
        generate(&sample_board(2), "T")
    );
}

#[test]
fn drawings_reach_silkscreen_mask_paste_and_files_of_their_own() {
    let mut board = sample_board(2);
    let mut next = board.next_id;
    let mut add = |layer: DrawLayer, shape: DrawShape, filled: bool| {
        let drawing = Drawing {
            id: next,
            layer,
            shape,
            width: 200_000,
            filled,
            mask_open: false,
        };
        next += 1;
        drawing
    };
    let rect = DrawShape::Rect {
        a: tronic_schematic::Point::new(0, 0),
        b: tronic_schematic::Point::new(2 * MM, 2 * MM),
    };
    let drawings = vec![
        add(
            DrawLayer::SilkTop,
            DrawShape::Text {
                at: tronic_schematic::Point::new(5 * MM, 5 * MM),
                text: "REV A".to_owned(),
                height: MM,
            },
            false,
        ),
        add(DrawLayer::MaskBottom, rect.clone(), true),
        add(DrawLayer::PasteTop, rect.clone(), true),
        add(DrawLayer::Mechanical, rect.clone(), false),
        add(DrawLayer::Keepout, rect, true),
    ];
    let plain = generate(&board, "Test");
    board.drawings = std::sync::Arc::new(drawings);
    board.next_id = next;
    board.validate().unwrap();
    let files = generate(&board, "Test");
    for (suffix, grows) in [
        ("silk-top.gbr", true),
        ("mask-bottom.gbr", true),
        ("paste-top.gbr", true),
        ("silk-bottom.gbr", false),
    ] {
        let before = file(&plain, suffix).len();
        let after = file(&files, suffix).len();
        assert_eq!(after > before, grows, "{suffix}: {before} -> {after}");
    }
    assert!(file(&files, "mechanical.gbr").contains("%TF.FileFunction,OtherDrawing,Mechanical*%"));
    // Nothing on documentation, so no file; keepouts are not manufactured.
    assert!(!files.iter().any(|f| f.name.ends_with("documentation.gbr")));
    assert!(!plain.iter().any(|f| f.name.ends_with("mechanical.gbr")));
}

/// Corners of the regions (G36 … G37) of a Gerber file, in file units.
fn region_points(gerber: &str) -> Vec<(i64, i64)> {
    let mut inside = false;
    let mut points = Vec::new();
    for line in gerber.lines() {
        if line.starts_with("G36") {
            inside = true;
        } else if line.starts_with("G37") {
            inside = false;
        } else if inside {
            let Some(rest) = line.strip_prefix('X') else {
                continue;
            };
            let (Some(y), Some(end)) = (rest.find('Y'), rest.find('D')) else {
                continue;
            };
            if let (Ok(x), Ok(y)) = (rest[..y].parse(), rest[y + 1..end].parse()) {
                points.push((x, y));
            }
        }
    }
    points
}

#[test]
fn a_graphic_is_a_region_with_holes_and_mirrored_on_the_bottom() {
    use tronic_schematic::Point as P;
    // An L shape with a square hole: not symmetric, so mirroring shows.
    let shapes = vec![vec![
        vec![
            P::new(0, 0),
            P::new(6 * MM, 0),
            P::new(6 * MM, 2 * MM),
            P::new(2 * MM, 2 * MM),
            P::new(2 * MM, 6 * MM),
            P::new(0, 6 * MM),
        ],
        vec![
            P::new(MM / 2, MM / 2),
            P::new(MM, MM / 2),
            P::new(MM, MM),
            P::new(MM / 2, MM),
        ],
    ]];
    let mut board = sample_board(2);
    let graphic = |id, layer| Drawing {
        id,
        layer,
        shape: DrawShape::Graphic {
            shapes: shapes.clone(),
        },
        width: 0,
        filled: true,
        mask_open: false,
    };
    let empty_top = region_points(file(&generate(&board, "T"), "silk-top.gbr")).len();
    board.drawings = std::sync::Arc::new(vec![
        graphic(board.next_id, DrawLayer::SilkTop),
        graphic(board.next_id + 1, DrawLayer::SilkBottom),
    ]);
    board.next_id += 2;
    board.validate().unwrap();
    let files = generate(&board, "T");
    let top = region_points(file(&files, "silk-top.gbr"));
    let bottom = region_points(file(&files, "silk-bottom.gbr"));
    assert!(top.len() > empty_top, "the graphic adds regions on top");
    // Format 4.6 in millimetres: one unit is a nanometre; Y points up in Gerber.
    let top_has = |x: i64, y: i64| top.contains(&(x, -y));
    let bottom_has = |x: i64, y: i64| bottom.contains(&(x, -y));
    // The long arm points right on top and, mirrored about the middle (3 mm), left below.
    assert!(top_has(6 * MM, 0));
    assert!(!bottom_has(6 * MM, 2 * MM));
    assert!(bottom_has(0, 2 * MM));
    // The hole comes along on both sides.
    assert!(top_has(MM / 2, MM / 2));
    assert!(bottom_has(6 * MM - MM / 2, MM / 2));
}

#[test]
fn copper_drawings_reach_the_outer_copper_and_open_the_mask_only_when_asked() {
    type P = tronic_schematic::Point;
    let square = vec![vec![vec![
        P::new(0, 0),
        P::new(4 * MM, 0),
        P::new(4 * MM, 2 * MM),
        P::new(0, 2 * MM),
    ]]];
    let mut board = sample_board(2);
    let empty_top = region_points(file(&generate(&board, "T"), "copper-l1-top.gbr")).len();
    let empty_mask = region_points(file(&generate(&board, "T"), "mask-bottom.gbr")).len();
    let next = board.next_id;
    let drawing = |id, layer, shape, mask_open| Drawing {
        id,
        layer,
        shape,
        width: 200_000,
        filled: true,
        mask_open,
    };
    board.drawings = std::sync::Arc::new(vec![
        drawing(
            next,
            DrawLayer::CopperTop,
            DrawShape::Graphic {
                shapes: square.clone(),
            },
            false,
        ),
        drawing(
            next + 1,
            DrawLayer::CopperBottom,
            DrawShape::Graphic { shapes: square },
            true,
        ),
        drawing(
            next + 2,
            DrawLayer::CopperTop,
            DrawShape::Text {
                at: P::new(20 * MM, 20 * MM),
                text: "V1".to_owned(),
                height: 2 * MM,
            },
            false,
        ),
    ]);
    board.next_id += 3;
    board.validate().unwrap();
    let files = generate(&board, "T");
    let top = file(&files, "copper-l1-top.gbr");
    assert!(
        region_points(top).len() > empty_top,
        "the graphic is a region in top copper"
    );
    assert!(region_points(file(&files, "copper-l2-bottom.gbr")).contains(&(4 * MM, 0)));
    // The text is stroked: more drawn moves (D01) than without it.
    let strokes = |gerber: &str| gerber.matches("D01*").count();
    let plain = generate(&sample_board(2), "T");
    assert!(
        strokes(top)
            > strokes(file(&plain, "copper-l1-top.gbr")) + region_points(top).len() - empty_top
    );
    // Only the bottom graphic asked for an open mask.
    assert_eq!(
        region_points(file(&files, "mask-top.gbr")).len(),
        region_points(file(&plain, "mask-top.gbr")).len()
    );
    assert!(region_points(file(&files, "mask-bottom.gbr")).len() > empty_mask);
}

#[test]
fn silkscreen_drawn_in_the_footprint_editor_is_printed() {
    // Library footprints keep their silkscreen as a drawing only; the list of
    // strokes stays empty.
    let mut board = sample_board(2);
    let part = board.footprints.iter().find(|part| !part.bottom).unwrap();
    let id = part.footprint.clone();
    let far = part.at.x + 100_000_000;
    let definition = std::sync::Arc::make_mut(board.footprint_defs.get_mut(&id).unwrap());
    definition.silk.clear();
    definition.graphics = vec![FootprintGraphic {
        layer: FootprintLayer::Silk,
        width: 120_000,
        shape: FootprintShape::Line {
            points: vec![
                tronic_schematic::Point::new(0, 0),
                tronic_schematic::Point::new(100_000_000, 0),
            ],
        },
    }];
    // 100 mm to the right: nothing else on the sample board reaches there.
    let top = max_x(file(&generate(&board, "T"), "silk-top.gbr"));
    assert!(top >= far - 1_000_000, "{top} reaches {far}");
}

/// The divided paste of a thermal pad, and an opening in the mask on the other
/// side, on a part on top and turned on the bottom.
#[test]
fn openings_reach_paste_and_mask_of_their_side() {
    use tronic_schematic::{Point, Rotation};
    let flash = |p: Point| format!("X{}Y{}D03*", p.x, -p.y);
    for (bottom, near, far) in [(false, "top", "bottom"), (true, "bottom", "top")] {
        let mut board = sample_board(2);
        let part = &mut std::sync::Arc::make_mut(&mut board.footprints)[0];
        part.bottom = bottom;
        part.rotation = Rotation::R90;
        let (id, origin) = (part.footprint.clone(), part.at);
        let definition = std::sync::Arc::make_mut(board.footprint_defs.get_mut(&id).unwrap());
        let opening = |layer, back| Opening {
            layer,
            at: Point::new(123_000, 0),
            size: Point::new(200_000, 300_000),
            shape: PadShape::Rect,
            form: Default::default(),
            extra: Vec::new(),
            back,
        };
        definition.openings = vec![
            opening(OpeningLayer::Paste, false),
            opening(OpeningLayer::Mask, true),
        ];
        let at = flash(place_on_board(
            Point::new(123_000, 0),
            origin,
            Rotation::R90,
            bottom,
        ));
        let files = generate(&board, "T");
        let has = |name: String| file(&files, &name).contains(&at);
        assert!(has(format!("paste-{near}.gbr")), "{at}");
        assert!(!has(format!("paste-{far}.gbr")));
        assert!(has(format!("mask-{far}.gbr")));
        assert!(!has(format!("mask-{near}.gbr")));
        // Turned a quarter: the sides are swapped.
        assert!(file(&files, &format!("paste-{near}.gbr")).contains("R,0.300000X0.200000"));
    }
}
