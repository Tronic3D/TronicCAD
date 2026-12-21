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
    let positions = tronic_stepread::read(&bytes, LIMIT).unwrap().positions;
    assert_eq!(positions.len() % 9, 0);
    // Board 50 × 40 × 1.6 mm, top at 0; its parts have no model and are not
    // in the file.
    close(bounds(&positions), [0.0, -40.0, -1.6, 50.0, 0.0, 0.0]);
}

#[test]
fn a_template_with_round_corners_and_holes_reads_back() {
    let template = tronic_library::template("rpi_hat").unwrap().unwrap();
    let (bytes, _) = tronic_step::write(&template.board, "hat", "2026-11-20T00:00:00").unwrap();
    let b = bounds(&tronic_stepread::read(&bytes, LIMIT).unwrap().positions);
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
    let b = bounds(
        &tronic_stepread::read(text.as_bytes(), LIMIT)
            .unwrap()
            .positions,
    );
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
            bounds(&tronic_stepread::read(&bytes, LIMIT).unwrap().positions),
            expected,
        );
    }
}

#[test]
fn the_colours_of_a_model_come_in_runs_of_triangles() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tronic-kicad/tests/fixtures/library/3dmodels/TestFootprints.3dshapes/R_0805_Test.step"
    );
    let model = tronic_stepread::read(&std::fs::read(path).unwrap(), LIMIT).unwrap();
    let triangles = (model.positions.len() / 9) as u32;
    assert!(!model.colors.is_empty(), "the file styles a solid");
    // Runs start at 0 or later, in order, inside the model, each a new colour.
    let firsts: Vec<u32> = model.colors.iter().map(|run| run.first).collect();
    assert!(firsts.windows(2).all(|w| w[0] < w[1]), "{firsts:?}");
    assert!(firsts.iter().all(|&first| first < triangles));
    assert!(model.colors.windows(2).all(|w| w[0].color != w[1].color));
    // The file colours its board green (0.125, 0.376, 0.188); the rest has none.
    assert!(model
        .colors
        .iter()
        .any(|run| run.color == Some([32, 96, 48])));
}

/// The packed models of the TronicCAD library, after a release build.
#[test]
#[ignore = "needs target/release/Basisbibliothek"]
fn library_models_have_their_colours() {
    use std::io::Read;
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/release/Basisbibliothek/3dmodels/"
    );
    for name in [
        "SOIC-8_3.9x4.9mm_P1.27mm",
        "R_0805_2012Metric",
        "LED_D5.0mm",
        "C_Disc_D5.0mm_W2.5mm_P5.00mm",
    ] {
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(
            std::fs::File::open(format!("{folder}{name}.step.gz")).unwrap(),
        )
        .read_to_end(&mut bytes)
        .unwrap();
        let start = std::time::Instant::now();
        let model = tronic_stepread::read(&bytes, LIMIT).unwrap();
        let distinct: std::collections::BTreeSet<_> =
            model.colors.iter().map(|run| run.color).collect();
        println!(
            "{name}: {} triangles, {} runs, colours {distinct:?}, {:?}",
            model.positions.len() / 9,
            model.colors.len(),
            start.elapsed()
        );
        assert!(distinct.len() >= 2, "{name}: {distinct:?}");
    }
}
