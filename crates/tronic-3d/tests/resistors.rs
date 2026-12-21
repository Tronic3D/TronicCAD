//! Axial resistors show their value as colour rings.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeMap;
use std::sync::Arc;
use tronic_3d::colorcode::Ring::*;
use tronic_3d::*;
use tronic_pcb::*;
use tronic_schematic::{Point, Rotation};

fn board(footprint: &str, value: &str, rotation: Rotation) -> Board {
    let definition = tronic_library::find_footprint(footprint).unwrap();
    let mut board = Board {
        outline: vec![
            Point::new(0, 0),
            Point::new(50 * MM, 0),
            Point::new(50 * MM, 50 * MM),
            Point::new(0, 50 * MM),
        ],
        ..Board::default()
    };
    board
        .footprint_defs
        .insert(definition.id.clone(), Arc::new(definition));
    board.footprints = Arc::new(vec![FootprintInstance {
        source: None,
        reference_at: None,
        id: 1,
        reference: "R1".to_owned(),
        value: value.to_owned(),
        footprint: footprint.to_owned(),
        at: Point::new(25 * MM, 25 * MM),
        rotation,
        bottom: false,
        pad_nets: BTreeMap::new(),
        locked: false,
    }]);
    board
}

fn extent(scene: &Scene) -> ([f32; 3], [f32; 3]) {
    let mut all = Mesh::default();
    for mesh in &scene.parts[0].meshes {
        all.append(&mesh.mesh);
    }
    all.bounds().unwrap()
}

#[test]
fn a_metal_film_resistor_shows_five_rings_for_its_value() {
    let scene = build_scene(&board("axial:r_metal_0207_p10.16", "10k", Rotation::R0));
    let part = &scene.parts[0];
    assert_eq!(part.color_code, Some(vec![Brown, Black, Black, Red, Brown]));
    for ring in [Brown, Black, Red] {
        assert!(
            part.meshes.iter().any(|mesh| mesh.color == ring.rgb()),
            "{ring:?}"
        );
    }
}

#[test]
fn a_carbon_film_resistor_shows_four_rings_with_the_tolerance_of_its_value() {
    let scene = build_scene(&board(
        "axial:r_carbon_0.5w_p12.70",
        "2,2M 10%",
        Rotation::R0,
    ));
    assert_eq!(
        scene.parts[0].color_code,
        Some(vec![Red, Red, Green, Silver])
    );
}

#[test]
fn the_body_lies_along_the_part_and_turns_with_it() {
    // 9 mm long, 3.2 mm thick, lying on the board.
    let (min, max) = extent(&build_scene(&board(
        "axial:r_carbon_0.5w_p12.70",
        "1k",
        Rotation::R0,
    )));
    assert!(
        max[0] - min[0] > 12.0 && max[1] - min[1] < 3.5,
        "{min:?} {max:?}"
    );
    // Rings are painted on, 4 % thicker than the body, around its axis at 1.6 mm.
    assert!((max[2] - (1.6 + 1.6 * 1.04)).abs() < 0.01, "{max:?}");
    let (min, max) = extent(&build_scene(&board(
        "axial:r_carbon_0.5w_p12.70",
        "1k",
        Rotation::R90,
    )));
    assert!(
        max[1] - min[1] > 12.0 && max[0] - min[0] < 3.5,
        "{min:?} {max:?}"
    );
}

#[test]
fn a_value_the_rings_cannot_show_leaves_the_plain_body() {
    let scene = build_scene(&board("axial:r_carbon_0.5w_p12.70", "4k75", Rotation::R0));
    assert_eq!(scene.parts[0].color_code, None);
    assert!(!scene.parts[0].meshes.is_empty());
}

/// The rings follow the value in the part's properties at once, without
/// first updating the board from the schematic.
#[test]
fn the_rings_follow_the_value_in_the_schematic() {
    use tronic_schematic::{Component, Schematic, Sheet};
    let board = board("axial:r_metal_0207_p10.16", "1k", Rotation::R0);
    let component = |reference: &str, value: &str| Component {
        reference_at: None,
        value_at: None,
        unit: None,
        alternate: false,
        id: 1,
        symbol: "device:resistor".to_owned(),
        reference: reference.to_owned(),
        value: value.to_owned(),
        at: Point::new(0, 0),
        rotation: Rotation::R0,
        mirror: false,
        footprint: None,
        datasheet: None,
        manufacturer: None,
        part_number: None,
    };
    let schematic = Schematic {
        sheets: vec![Arc::new(Sheet {
            components: vec![component("R1", "4k7"), component("R9", "10k")],
            ..Sheet::default()
        })],
        ..Schematic::default()
    };
    let scene = build_scene_with_values(&board, &schematic);
    assert_eq!(
        scene.parts[0].color_code,
        Some(vec![Yellow, Violet, Black, Brown, Brown])
    );
    // A part missing from the schematic keeps the value on the board.
    let scene = build_scene_with_values(&board, &Schematic::default());
    assert_eq!(
        scene.parts[0].color_code,
        Some(vec![Brown, Black, Black, Brown, Brown])
    );
}
