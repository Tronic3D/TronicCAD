//! Writes STEP files of known boards with what an independent reader must
//! find in them, for `scripts/step_crosscheck.py`:
//! `cargo run -p tronic-step --example crosscheck -- <directory>`

use std::path::PathBuf;

use tronic_pcb::{Board, MM};

fn mm(nm: i64) -> f64 {
    nm as f64 / MM as f64
}

fn expectation(board: &Board, file: &str, solids: usize) -> String {
    let outline: Vec<(f64, f64)> = board.outline.iter().map(|p| (mm(p.x), -mm(p.y))).collect();
    let area = (0..outline.len())
        .map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f64>()
        .abs()
        / 2.0;
    let mut holes = std::collections::BTreeSet::new();
    for pad in board.resolved_pads() {
        if let Some(drill) = pad.drill {
            holes.insert((pad.at.x, pad.at.y, drill));
        }
    }
    for via in board.vias.iter() {
        holes.insert((via.at.x, via.at.y, via.drill));
    }
    let holes: Vec<String> = holes
        .iter()
        .map(|(x, y, d)| format!("[{}, {}, {}]", mm(*x), -mm(*y), mm(*d) / 2.0))
        .collect();
    let xs = outline.iter().map(|p| p.0);
    let ys = outline.iter().map(|p| p.1);
    format!(
        "{{\"file\": \"{file}\", \"solids\": {solids}, \"thickness\": {}, \"area\": {area}, \"bbox\": [{}, {}, {}, {}], \"holes\": [{}]}}",
        mm(board.mechanics.thickness),
        xs.clone().fold(f64::INFINITY, f64::min),
        xs.fold(f64::NEG_INFINITY, f64::max),
        ys.clone().fold(f64::INFINITY, f64::min),
        ys.fold(f64::NEG_INFINITY, f64::max),
        holes.join(", ")
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = PathBuf::from(std::env::args().nth(1).ok_or("directory missing")?);
    std::fs::create_dir_all(&directory)?;
    let mut boards = vec![("sample".to_owned(), tronic_fab::sample_board(2))];
    for id in ["rpi_hat", "arduino_uno_shield"] {
        let template = tronic_library::template(id)
            .ok_or("template")?
            .map_err(|e| format!("{e:?}"))?;
        boards.push((id.to_owned(), template.board));
    }
    let mut lines = Vec::new();
    for (name, board) in boards {
        let (bytes, summary) = tronic_step::write(&board, &name, "2026-11-20T12:00:00")?;
        let file = format!("{name}.step");
        std::fs::write(directory.join(&file), bytes)?;
        let solids = 1 + summary.parts + count_extra_bodies(&board);
        lines.push(expectation(&board, &file, solids));
    }
    std::fs::write(
        directory.join("expected.json"),
        format!("[{}]\n", lines.join(",\n")),
    )?;
    Ok(())
}

/// Parts with several bodies give one solid per body.
fn count_extra_bodies(board: &Board) -> usize {
    board
        .footprints
        .iter()
        .filter_map(|i| board.footprint_defs.get(&i.footprint))
        .filter(|d| d.model.is_none() && d.body.len() > 1)
        .map(|d| d.body.len() - 1)
        .sum()
}
