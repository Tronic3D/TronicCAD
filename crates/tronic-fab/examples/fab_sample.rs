//! Writes the sample board's manufacturing files, for `scripts/verify_gerber.py`.
//! Usage: `cargo run -p tronic-fab --example fab_sample -- <directory> [layers] [slots]`
//! With `slots`, one drilled pad of every footprint becomes a slot at 30°.

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let directory = args.next().unwrap_or_else(|| ".".to_owned());
    let layers = args.next().and_then(|n| n.parse().ok()).unwrap_or(2);
    std::fs::create_dir_all(&directory)?;
    let mut board = tronic_fab::sample_board(layers);
    if args.next().as_deref() == Some("slots") {
        for definition in board.footprint_defs.values_mut() {
            let definition = std::sync::Arc::make_mut(definition);
            if let Some(pad) = definition.pads.iter_mut().find(|p| p.drill.is_some()) {
                let drill = pad.drill.unwrap_or(tronic_pcb::MM);
                pad.slot = Some(tronic_pcb::Slot {
                    size: tronic_schematic::Point::new(drill + tronic_pcb::MM, drill),
                    angle: 30_000,
                });
            }
        }
    }
    for file in tronic_fab::generate(&board, "sample") {
        std::fs::write(format!("{directory}/{}", file.name), file.content)?;
    }
    Ok(())
}
