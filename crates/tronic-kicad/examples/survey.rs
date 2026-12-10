//! Reads a whole KiCad library folder and reports what TronicCAD can use:
//! `cargo run --release -p tronic-kicad --example survey -- <folder>`
#![allow(clippy::print_stdout, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::time::Instant;

fn main() {
    let Some(root) = std::env::args().nth(1) else {
        println!("usage: survey <folder>");
        return;
    };
    let start = Instant::now();
    let index = tronic_kicad::build_index(
        std::path::Path::new(&root),
        None,
        "KiCad",
        tronic_kicad::KICAD_LICENSE,
    );
    let built = start.elapsed();
    let symbols: Vec<_> = index.symbols().collect();
    let usable = symbols.iter().filter(|s| s.skipped.is_none()).count();
    let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
    for symbol in &symbols {
        if let Some(reason) = &symbol.skipped {
            *reasons.entry(reason).or_default() += 1;
        }
    }
    let errors: Vec<_> = index
        .files
        .iter()
        .filter_map(|(path, file)| file.error.as_ref().map(|e| (path, e)))
        .collect();
    println!("indexed in {:.1} s", built.as_secs_f64());
    println!(
        "symbols {} usable {} skipped {}",
        symbols.len(),
        usable,
        symbols.len() - usable
    );
    for (reason, count) in reasons {
        println!("  {reason}: {count}");
    }
    println!(
        "footprints {} files with errors {}",
        index.footprints().count(),
        errors.len()
    );
    for (path, error) in errors.iter().take(10) {
        println!("  {path}: {error}");
    }
    let again = Instant::now();
    let _ = tronic_kicad::build_index(
        std::path::Path::new(&root),
        Some(&index),
        "KiCad",
        tronic_kicad::KICAD_LICENSE,
    );
    println!("refresh in {:.2} s", again.elapsed().as_secs_f64());
    let json = serde_json::to_vec(&index).unwrap();
    println!("index size {} KB", json.len() / 1024);
    for hit in index.search("resistor", 5) {
        println!("  hit {}:{} {}", hit.library, hit.name, hit.description);
    }
}
