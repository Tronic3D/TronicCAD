//! Prints what an import of an EasyEDA board brings and how its footprints
//! were shared. Usage: cargo run -p tronic-easyeda --example probe -- <file>
use std::collections::BTreeMap;

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: probe <board.json>");
        return;
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{error}");
            return;
        }
    };
    let import = match tronic_easyeda::import_board(&text, "probe") {
        Ok(import) => import,
        Err(error) => {
            eprintln!("{error}");
            return;
        }
    };
    let board = &import.board;
    println!(
        "layers {} parts {} defs {} tracks {} vias {} zones {} outline {}",
        board.copper_layers,
        board.footprints.len(),
        board.footprint_defs.len(),
        board.tracks.len(),
        board.vias.len(),
        board.zones.len(),
        board.outline.len()
    );
    let mut uses: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for part in board.footprints.iter() {
        uses.entry(&part.footprint).or_default().push(format!(
            "{}@{:?}{}",
            part.reference,
            part.rotation,
            if part.bottom { "B" } else { "" }
        ));
    }
    for (id, parts) in uses {
        println!("{id}: {}", parts.join(" "));
    }
    // How far variants of one package lie apart.
    let defs: Vec<_> = board.footprint_defs.values().collect();
    for a in &defs {
        for b in &defs {
            if a.id < b.id && a.name == b.name && a.pads.len() == b.pads.len() {
                let pad = a
                    .pads
                    .iter()
                    .zip(&b.pads)
                    .map(|(p, q)| {
                        (p.at.x - q.at.x)
                            .abs()
                            .max((p.at.y - q.at.y).abs())
                            .max((p.size.x - q.size.x).abs())
                            .max((p.size.y - q.size.y).abs())
                    })
                    .max()
                    .unwrap_or(0);
                let silk = if a.silk.len() == b.silk.len() {
                    a.silk
                        .iter()
                        .zip(&b.silk)
                        .map(|(p, q)| {
                            (0..2)
                                .map(|i| (p[i].x - q[i].x).abs().max((p[i].y - q[i].y).abs()))
                                .max()
                                .unwrap_or(0)
                        })
                        .max()
                        .unwrap_or(0)
                } else {
                    -1
                };
                println!(
                    "  {} vs {}: pads {} nm, silk {} nm (counts {} {}), court {:?} {:?}",
                    a.id,
                    b.id,
                    pad,
                    silk,
                    a.silk.len(),
                    b.silk.len(),
                    a.courtyard,
                    b.courtyard
                );
            }
        }
    }
    println!("notes {:?}", import.notes.0);
    println!("rules {:?}", board.rules);
}
