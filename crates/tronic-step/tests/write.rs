//! The STEP file of the known test board and of a template, read back as
//! text. The check with an independent reader is `scripts/step_crosscheck.py`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use tronic_pcb::{Board, BodyKind, BodyPart, Via, MM};
use tronic_schematic::Point;
use tronic_step::{write, StepError};

const STAMP: &str = "2026-11-20T12:00:00";

fn text(board: &Board) -> (String, tronic_step::Summary) {
    let (bytes, summary) = write(board, "Testplatine", STAMP).unwrap();
    (String::from_utf8(bytes).unwrap(), summary)
}

/// Solid names in the order written.
fn solids(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.split("MANIFOLD_SOLID_BREP('").nth(1))
        .map(|rest| rest.split('\'').next().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn the_test_board_becomes_a_board_with_its_holes_and_parts() {
    let board = tronic_fab::sample_board(2);
    let (text, summary) = text(&board);
    assert!(text.starts_with("ISO-10303-21;\nHEADER;"));
    assert!(text.contains("FILE_SCHEMA(('AUTOMOTIVE_DESIGN"));
    assert!(text.contains("SI_UNIT(.MILLI.,.METRE.)"));
    assert!(text.trim_end().ends_with("END-ISO-10303-21;"));
    // Two header pads, the mounting hole and the via.
    assert_eq!(summary.holes, 4);
    assert_eq!(text.matches("CYLINDRICAL_SURFACE").count(), 4);
    for radius in ["CIRCLE('',#", ",0.5)", ",1.6)", ",0.15)"] {
        assert!(text.contains(radius), "{radius}");
    }
    assert_eq!(
        solids(&text),
        ["Board"],
        "parts without a model are not made up"
    );
    assert_eq!(summary.parts, 0);
    assert_eq!(summary.without_model, 4);
    // The board's corners: 50 × 40 mm, Y up, top at Z = 0, 1.6 mm thick.
    for corner in ["(50.,-40.,0.)", "(50.,-40.,-1.6)", "(0.,0.,-1.6)"] {
        assert!(
            text.contains(&format!("CARTESIAN_POINT('',{corner})")),
            "{corner}"
        );
    }
    // The same board gives the same file.
    assert_eq!(text, self::text(&board).0);
}

#[test]
fn a_part_below_the_board_hangs_under_it() {
    let mut board = tronic_fab::sample_board(2);
    let id = board
        .footprints
        .iter()
        .find(|f| f.reference == "C1")
        .unwrap()
        .footprint
        .clone();
    let mut definition = (**board.footprint_defs.get(&id).unwrap()).clone();
    definition.body = vec![BodyPart {
        shape: None,
        kind: BodyKind::Box,
        center: Point::new(0, 0),
        size: Point::new(MM, MM),
        z: 0,
        height: MM,
        color: [20, 20, 20],
    }];
    board.footprint_defs.insert(id, Arc::new(definition));
    let (text, _) = text(&board);
    // C1 sits on the bottom: its body reaches from -1.6 mm down by 1 mm.
    assert!(text.contains(",-2.6)"), "no point below the board");
}

#[test]
fn bodies_become_boxes_and_cylinders_with_their_colour() {
    let mut board = tronic_fab::sample_board(2);
    let mut header = (**board.footprint_defs.get("header").unwrap()).clone();
    header.body = vec![
        BodyPart {
            shape: None,
            kind: BodyKind::Box,
            center: Point::new(0, MM),
            size: Point::new(2 * MM, 4 * MM),
            z: 0,
            height: 8_500_000,
            color: [20, 20, 20],
        },
        BodyPart {
            shape: None,
            kind: BodyKind::Cylinder,
            center: Point::new(0, 0),
            size: Point::new(MM, MM),
            z: 8_500_000,
            height: MM,
            color: [200, 160, 40],
        },
    ];
    board
        .footprint_defs
        .insert("header".to_owned(), Arc::new(header));
    let (text, summary) = text(&board);
    let names = solids(&text);
    assert!(
        names.contains(&"J1.1".to_owned()) && names.contains(&"J1.2".to_owned()),
        "{names:?}"
    );
    assert_eq!(summary.without_model, 3);
    // Four holes in the board, one cylinder body.
    assert_eq!(text.matches("CYLINDRICAL_SURFACE").count(), 5);
    assert!(text.contains(",9.5)"), "the cylinder's top at 9.5 mm");
    assert!(text.contains("COLOUR_RGB('',0.7843137255,0.6274509804,0.1568627451)"));
}

#[test]
fn a_template_with_round_corners_and_many_holes() {
    let template = tronic_library::template("rpi_hat").unwrap().unwrap();
    let (text, summary) = text(&template.board);
    // 40 header pads and four mounting holes.
    assert_eq!(summary.holes, 44);
    assert_eq!(
        text.matches("CYLINDRICAL_SURFACE").count() - 44,
        summary_cylinder_bodies(&template.board)
    );
    assert_eq!(solids(&text)[0], "Board");
}

fn summary_cylinder_bodies(board: &Board) -> usize {
    board
        .footprints
        .iter()
        .filter_map(|i| board.footprint_defs.get(&i.footprint))
        .filter(|d| d.model.is_none())
        .flat_map(|d| d.body.iter())
        .filter(|b| b.kind == BodyKind::Cylinder)
        .count()
}

#[test]
fn a_board_without_outline_or_with_touching_holes_is_refused() {
    let mut board = tronic_fab::sample_board(2);
    board.outline.clear();
    assert_eq!(write(&board, "x", STAMP).unwrap_err(), StepError::NoOutline);

    let mut board = tronic_fab::sample_board(2);
    // A via right next to the via at (25, 10): 0.3 mm holes 0.2 mm apart.
    std::sync::Arc::make_mut(&mut board.vias).push(Via {
        id: 99,
        net: "SIG".to_owned(),
        at: Point::new(25_200_000, 10 * MM),
        drill: 300_000,
        diameter: 600_000,
    });
    let error = write(&board, "x", STAMP).unwrap_err();
    assert_eq!(error.code(), "step.holeOverlap");

    // A hole cut by the board edge.
    let mut board = tronic_fab::sample_board(2);
    std::sync::Arc::make_mut(&mut board.vias).push(Via {
        id: 99,
        net: "SIG".to_owned(),
        at: Point::new(50 * MM, 20 * MM),
        drill: 300_000,
        diameter: 600_000,
    });
    assert_eq!(
        write(&board, "x", STAMP).unwrap_err().code(),
        "step.holeOverlap"
    );
}

#[test]
fn names_outside_ascii_are_encoded() {
    let board = tronic_fab::sample_board(2);
    let (bytes, _) = write(&board, "Lötstation „Mini“", STAMP).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.is_ascii());
    assert!(text.contains("'L\\X2\\00F6\\X0\\tstation \\X2\\201E\\X0\\Mini\\X2\\201C\\X0\\'"));
}

/// A SOIC-8 computed from its dimension table: bevelled body, eight
/// gull-wing leads and the pin-1 mark go out as solids with planar faces,
/// and an independent reader (truck, through tronic-3d) reads them back
/// with the package's outer size.
#[test]
fn a_package_from_its_table_goes_out_with_its_leads() {
    use tronic_library::{land_pattern, Density, PackageDimensions, PackageFamily, Range};
    let r = |min: i64, nom: i64, max: i64| Range { min, nom, max };
    let dimensions = PackageDimensions {
        family: PackageFamily::GullWingDual,
        pins: 8,
        rows: 0,
        columns: 0,
        pitch: 1_270_000,
        body_length: r(4_800_000, 4_900_000, 5_000_000),
        body_width: r(3_800_000, 3_900_000, 4_000_000),
        span: Some(r(5_800_000, 6_000_000, 6_200_000)),
        height: Range::exact(1_750_000),
        standoff: Some(r(100_000, 175_000, 250_000)),
        lead_width: r(310_000, 410_000, 510_000),
        lead_length: Some(r(400_000, 835_000, 1_270_000)),
        lead_thickness: Some(r(170_000, 210_000, 250_000)),
        exposed_length: None,
        exposed_width: None,
    };
    let pattern = land_pattern(&dimensions, Density::Nominal).unwrap();
    let mut board = tronic_fab::sample_board(2);
    let mut header = (**board.footprint_defs.get("header").unwrap()).clone();
    header.body = pattern.body.clone();
    board
        .footprint_defs
        .insert("header".to_owned(), Arc::new(header));
    let (bytes, _) = write(&board, "Testplatine", STAMP).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    let names = solids(&text);
    // Body, mark and eight leads of J1.
    assert_eq!(
        names.iter().filter(|n| n.starts_with("J1.")).count(),
        10,
        "{names:?}"
    );
    // The independent reader sees the leads 6.0 mm apart over their tips.
    let mesh = tronic_3d::parse_step_within(&bytes, std::time::Duration::from_secs(60)).unwrap();
    let instance = board
        .footprints
        .iter()
        .find(|f| f.reference == "J1")
        .unwrap();
    let (cx, cy) = (
        instance.at.x as f32 / MM as f32,
        -instance.at.y as f32 / MM as f32,
    );
    let near: Vec<[f32; 3]> = mesh
        .positions
        .chunks(3)
        .map(|p| [p[0], p[1], p[2]])
        .filter(|p| (p[0] - cx).abs() < 4.0 && (p[1] - cy).abs() < 4.0 && p[2] >= -0.001)
        .collect();
    let extent = |axis: usize| {
        near.iter().map(|p| p[axis]).fold(f32::MIN, f32::max)
            - near.iter().map(|p| p[axis]).fold(f32::MAX, f32::min)
    };
    let top = near.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
    // 1.75 mm body and the 0.02 mm pin-1 mark on it.
    assert!((top - 1.77).abs() < 0.005, "height {top}");
    // Over the lead tips 6.0 mm, along the body 4.9 mm.
    let (a, b) = (extent(0), extent(1));
    assert!((a.max(b) - 6.0).abs() < 0.005, "span {a} {b}");
    assert!((a.min(b) - 4.9).abs() < 0.005, "length {a} {b}");
}
