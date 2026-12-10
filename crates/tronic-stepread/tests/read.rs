//! Reads back what TronicCAD's own STEP writer produces, and, where KiCad is
//! installed, models of its library.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(60);

fn bounds(positions: &[f32]) -> [f32; 6] {
    let mut b = [
        f32::INFINITY,
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    for p in positions.as_chunks::<3>().0 {
        for axis in 0..3 {
            b[axis] = b[axis].min(p[axis]);
            b[axis + 3] = b[axis + 3].max(p[axis]);
        }
    }
    b
}

fn close(a: [f32; 6], b: [f32; 6]) {
    for i in 0..6 {
        assert!((a[i] - b[i]).abs() < 0.01, "{a:?} != {b:?}");
    }
}

#[test]
fn the_written_test_board_reads_back_with_its_extent() {
    let board = tronic_fab::sample_board(2);
    let (bytes, _) = tronic_step::write(&board, "t", "2026-11-20T00:00:00").unwrap();
    let positions = tronic_stepread::read(&bytes, LIMIT).unwrap();
    assert_eq!(positions.len() % 9, 0);
    // Board 50 × 40 × 1.6 mm, top at 0; C1's block hangs 1 mm below the board,
    // the blocks on top stand 1 mm high.
    close(bounds(&positions), [0.0, -40.0, -2.6, 50.0, 0.0, 1.0]);
}

#[test]
fn a_template_with_round_corners_and_holes_reads_back() {
    let template = tronic_library::template("rpi_hat").unwrap().unwrap();
    let (bytes, _) = tronic_step::write(&template.board, "hat", "2026-11-20T00:00:00").unwrap();
    let b = bounds(&tronic_stepread::read(&bytes, LIMIT).unwrap());
    close(
        [b[0], b[1], -1.6, b[3], b[4], 0.0],
        [0.0, -56.5, -1.6, 65.0, 0.0, 0.0],
    );
    // The header's pins reach below the board.
    assert!(b[2] <= -1.59, "{b:?}");
}

#[test]
fn a_file_in_inches_is_scaled_to_millimetres() {
    let board = tronic_fab::sample_board(2);
    let (bytes, _) = tronic_step::write(&board, "t", "2026-11-20T00:00:00").unwrap();
    let text = String::from_utf8(bytes).unwrap().replace(
        "( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) )",
        "( CONVERSION_BASED_UNIT('INCH',#9999) LENGTH_UNIT() NAMED_UNIT(*) )",
    );
    let b = bounds(&tronic_stepread::read(text.as_bytes(), LIMIT).unwrap());
    assert!((b[3] - 50.0 * 25.4).abs() < 0.5, "{b:?}");
}

/// Models of the installed KiCad library, against sizes from their names and
/// from Open CASCADE (FreeCAD 1.1.4). Needs KiCad 10 in its default place.
#[test]
#[ignore = "needs KiCad 10 installed"]
fn kicad_models_have_their_size() {
    let root = "C:/Program Files/KiCad/10.0/share/kicad/3dmodels";
    let cases = [
        (
            "Resistor_SMD.3dshapes/R_0805_2012Metric.step",
            [-1.0, -0.6, 0.0, 1.0, 0.6, 0.45],
        ),
        (
            "Package_SO.3dshapes/SOIC-8_3.9x4.9mm_P1.27mm.step",
            [-3.0, -2.45, 0.0, 3.0, 2.45, 1.75],
        ),
    ];
    for (file, expected) in cases {
        let bytes = std::fs::read(format!("{root}/{file}")).unwrap();
        close(
            bounds(&tronic_stepread::read(&bytes, LIMIT).unwrap()),
            expected,
        );
    }
}
