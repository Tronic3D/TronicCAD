//! Lists the symbols of a schematic's own library that cannot be read, with the reason.
#![allow(clippy::print_stdout)]

fn main() {
    for file in std::env::args().skip(1) {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let Ok(tree) = tronic_kicad::sexpr::parse(&text) else {
            continue;
        };
        let Some(library) = tree.child("lib_symbols") else {
            continue;
        };
        let import = tronic_kicad::import_library(
            library,
            &tronic_kicad::SymbolSource {
                library: "project",
                source: "x",
                license: "x",
            },
        );
        for (name, reason) in import.skipped {
            println!("{file}: {name}: {reason}");
        }
    }
}
