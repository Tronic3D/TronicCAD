//! Which pads change their net when a board is joined with its schematic.
//! For development.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use tronic_easyeda::{import_board, import_project};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let sch = std::fs::read_to_string(&args[1]).expect("schematic");
    let pcb = std::fs::read_to_string(&args[2]).expect("board");
    let before = import_board(&pcb, "b").unwrap().board;
    let after = import_project(&[("s", &sch), ("b", &pcb)])
        .unwrap()
        .board
        .unwrap();
    for (old, new) in before.footprints.iter().zip(after.footprints.iter()) {
        for (pad, net) in &old.pad_nets {
            let now = new.pad_nets.get(pad);
            if now.is_none_or(|n| n != net) {
                println!("{}.{pad}: {net} -> {now:?}", old.reference);
            }
        }
        for (pad, net) in &new.pad_nets {
            if !old.pad_nets.contains_key(pad) {
                println!("{}.{pad}: new {net}", new.reference);
            }
        }
    }
}
