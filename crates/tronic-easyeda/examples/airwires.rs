//! Lists the open connections of an imported EasyEDA board, with the pads at
//! their ends. Usage: cargo run -p tronic-easyeda --example airwires -- <file>
fn main() {
    let Some(path) = std::env::args().nth(1) else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let Ok(import) = tronic_easyeda::import_board(&text, "x") else {
        return;
    };
    let board = &import.board;
    let pads = board.resolved_pads();
    let near = |p: tronic_schematic::Point| {
        pads.iter()
            .filter(|pad| (pad.at.x - p.x).abs() < 50_000 && (pad.at.y - p.y).abs() < 50_000)
            .map(|pad| format!("{}.{}", pad.reference, pad.number))
            .collect::<Vec<_>>()
            .join(",")
    };
    let mm = |p: tronic_schematic::Point| {
        format!(
            "({:.2},{:.2}) EasyEDA ({:.2},{:.2})",
            p.x as f64 / 1e6,
            p.y as f64 / 1e6,
            p.x as f64 / 254_000.0,
            p.y as f64 / 254_000.0
        )
    };
    for wire in tronic_pcb::analyze(board).airwires {
        println!(
            "{}: {} [{}] -> {} [{}]",
            wire.net,
            mm(wire.a),
            near(wire.a),
            mm(wire.b),
            near(wire.b)
        );
    }
    for zone in board.zones.iter() {
        println!(
            "zone {} layer {} corners {}",
            zone.net,
            zone.layer,
            zone.outline.len()
        );
    }
}
