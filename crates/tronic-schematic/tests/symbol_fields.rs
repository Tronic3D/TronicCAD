//! Pin styles, keywords and footprint filters of a symbol: what the symbol
//! editor adds, without changing files that do not use it.
#![allow(clippy::unwrap_used)]

use tronic_schematic::*;

fn pin(style: PinStyle) -> PinDef {
    PinDef {
        number: "1".to_owned(),
        name: "CLK".to_owned(),
        kind: PinKind::Input,
        at: Point::new(0, 0),
        direction: PinDirection::Right,
        length: 3 * GRID,
        hide_name: false,
        hide_number: false,
        style,
    }
}

fn symbol(pins: Vec<PinDef>, part: PartInfo) -> SymbolDef {
    SymbolDef {
        units: Vec::new(),
        id: "own:test".to_owned(),
        name: "test".to_owned(),
        category: "custom".to_owned(),
        kind: SymbolKind::Part,
        reference_prefix: "U".to_owned(),
        default_value: String::new(),
        description: String::new(),
        graphics: Vec::new(),
        pins,
        part,
        provenance: Provenance {
            source: String::new(),
            author: String::new(),
            license: String::new(),
            reviewed: true,
            changes: Vec::new(),
        },
    }
}

#[test]
fn a_plain_pin_and_an_empty_part_are_written_as_before() {
    let json =
        serde_json::to_string(&symbol(vec![pin(PinStyle::Line)], PartInfo::default())).unwrap();
    assert!(!json.contains("style"));
    assert!(!json.contains("keywords"));
    assert!(!json.contains("footprint_filters"));
    // An old file without the fields reads as a plain pin.
    let read: SymbolDef = serde_json::from_str(&json).unwrap();
    assert_eq!(read.pins[0].style, PinStyle::Line);
}

#[test]
fn pin_style_keywords_and_filters_survive_a_round_trip() {
    let part = PartInfo {
        keywords: "opamp dual".to_owned(),
        footprint_filters: vec![
            "SOIC*3.9x4.9mm*P1.27mm*".to_owned(),
            "DIP*W7.62mm*".to_owned(),
        ],
        ..PartInfo::default()
    };
    let original = symbol(vec![pin(PinStyle::InvertedClock)], part);
    let json = serde_json::to_string(&original).unwrap();
    assert!(json.contains("\"style\":\"inverted_clock\""));
    let read: SymbolDef = serde_json::from_str(&json).unwrap();
    assert_eq!(read, original);
    assert_eq!(validate_symbol(&read), Ok(()));
}

#[test]
fn unusable_keywords_and_filters_are_refused() {
    let long = PartInfo {
        keywords: "x".repeat(MAX_KEYWORDS + 1),
        ..PartInfo::default()
    };
    assert!(validate_symbol(&symbol(vec![pin(PinStyle::Line)], long)).is_err());
    for filter in ["", "two words", &"x".repeat(MAX_FILTER_LENGTH + 1)] {
        let part = PartInfo {
            footprint_filters: vec![filter.to_owned()],
            ..PartInfo::default()
        };
        assert!(
            validate_symbol(&symbol(vec![pin(PinStyle::Line)], part)).is_err(),
            "{filter:?}"
        );
    }
    let many = PartInfo {
        footprint_filters: vec!["R_*".to_owned(); MAX_FILTERS + 1],
        ..PartInfo::default()
    };
    assert!(validate_symbol(&symbol(vec![pin(PinStyle::Line)], many)).is_err());
}

#[test]
fn filters_match_like_in_kicad() {
    assert!(filter_matches("SOIC-*", "SOIC-8_3.9x4.9mm_P1.27mm"));
    assert!(filter_matches("soic-*", "SOIC-8"));
    assert!(!filter_matches("SOIC-*", "TSSOP-8"));
    // `?` stands for one character or none.
    assert!(filter_matches("SOT?23*", "SOT-23-5"));
    assert!(filter_matches("SOT?23*", "SOT23"));
    assert!(!filter_matches("SOT?23", "SOT--23"));
    assert!(filter_matches("*", ""));
    assert!(filter_matches("R_*Metric", "R_0805_2012Metric"));
    // Many stars on a long name stay quick.
    assert!(!filter_matches(&"*a".repeat(30), &"a".repeat(29)));
}

#[test]
fn the_units_of_a_symbol_have_exactly_its_pins() {
    let pin = |number: &str| {
        serde_json::json!({ "number": number, "name": "", "kind": "input",
            "at": { "x": 0, "y": 0 }, "direction": "right", "length": 2_540_000 })
    };
    let unit = |name: &str, numbers: &[&str], other: Option<&[&str]>| {
        let pins = |numbers: &[&str]| numbers.iter().map(|n| pin(n)).collect::<Vec<_>>();
        let mut unit = serde_json::json!({ "name": name, "graphics": [], "pins": pins(numbers) });
        if let Some(other) = other {
            unit["alternate"] = serde_json::json!({ "graphics": [], "pins": pins(other) });
        }
        unit
    };
    let check = |units: Vec<serde_json::Value>| {
        let mut value = serde_json::json!({
            "id": "own:g", "name": "g", "category": "custom", "reference_prefix": "U",
            "graphics": [], "pins": [pin("1"), pin("2"), pin("7")],
            "provenance": { "source": "x", "author": "x", "license": "x", "reviewed": false }
        });
        if !units.is_empty() {
            value["units"] = units.into();
        }
        let symbol: SymbolDef = serde_json::from_value(value.clone()).unwrap();
        // Nothing is lost on the way back into a file.
        assert_eq!(
            serde_json::to_value(&symbol)
                .unwrap()
                .get("units")
                .is_some(),
            value.get("units").is_some()
        );
        validate_symbol(&symbol).is_ok()
    };
    assert!(check(vec![]));
    assert!(check(vec![
        unit("A", &["1", "7"], Some(&["7", "1"])),
        unit("B", &["2", "7"], None)
    ]));
    assert!(!check(vec![unit("A", &["1", "7"], None)]), "pin 2 missing");
    assert!(
        !check(vec![unit("A", &["1", "2", "7", "8"], None)]),
        "a pin too many"
    );
    assert!(
        !check(vec![unit("A", &["1", "7"], None), unit("A", &["2"], None)]),
        "name twice"
    );
    assert!(
        !check(vec![unit("A", &["1", "2", "7"], Some(&["1", "2"]))]),
        "alternate"
    );
}
