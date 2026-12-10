//! Imports a KiCad project and compares the board with KiCad's own IPC-D-356
//! export: where every pad is and which pads share a net.
//!
//! `cargo run -p tronic-kicad --example board_probe -- project.kicad_sch export.d356`
#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::expect_used)]

use std::path::PathBuf;
use tronic_kicad::ipc;

fn main() {
    let mut args = std::env::args().skip(1);
    let schematic = PathBuf::from(args.next().expect("schematic"));
    let d356 = PathBuf::from(args.next().expect("IPC-D-356 file"));
    let started = std::time::Instant::now();
    let report = ipc::compare_project(&schematic, &d356).unwrap();
    println!("{report}");
    println!("time: {:?}", started.elapsed());
}
