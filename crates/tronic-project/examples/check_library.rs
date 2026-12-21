//! Reads a library folder as TronicCAD does and names every file it refuses.
//! With the folder of the original footprints as second argument it also
//! compares every pad with what the importer makes of the original.
//!
//! `cargo run --release -p tronic-project --example check_library -- <folder> [<footprints>]`
#![allow(clippy::print_stdout)]

use std::path::Path;
use std::process::ExitCode;
use tronic_pcb::PadDef;
use tronic_project::library_folder;

fn same(a: &PadDef, b: &PadDef) -> bool {
    let near = |a: i64, b: i64| (a - b).abs() <= 2;
    near(a.at.x, b.at.x)
        && near(a.at.y, b.at.y)
        && near(a.size.x, b.size.x)
        && near(a.size.y, b.size.y)
        && a.shape == b.shape
        && near(a.form.corner, b.form.corner)
        && near(a.form.taper_x, b.form.taper_x)
        && near(a.form.taper_y, b.form.taper_y)
        && near(a.form.angle, b.form.angle)
        && a.drill == b.drill
        && a.back == b.back
        && a.paste == b.paste
        && a.has_copper() == b.has_copper()
}

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let Some(folder) = arguments.next() else {
        println!("check_library <folder> [<original footprints>]");
        return ExitCode::FAILURE;
    };
    let originals = arguments.next();
    let contents = match library_folder::read(Path::new(&folder)) {
        Ok(contents) => contents,
        Err(error) => {
            println!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let footprints = &contents.footprints;
    let count = |test: &dyn Fn(&PadDef) -> bool| {
        footprints
            .iter()
            .filter(|f| f.footprint.pads.iter().any(test))
            .count()
    };
    println!("symbols {}", contents.symbols.len());
    println!(
        "  with units {}, with a De Morgan drawing {}",
        contents
            .symbols
            .iter()
            .filter(|s| !s.units.is_empty())
            .count(),
        contents
            .symbols
            .iter()
            .filter(|s| s.units.iter().any(|unit| unit.alternate.is_some()))
            .count()
    );
    println!("footprints {}", footprints.len());
    println!(
        "  rounded {}, tapered {}, at an angle {}, composed {}",
        count(&|p| p.form.corner != 0),
        count(&|p| p.form.taper_x != 0 || p.form.taper_y != 0),
        count(&|p| p.form.angle != 0),
        count(&|p| !p.extra.is_empty())
    );
    let mut bad = contents.problems.len();
    for problem in &contents.problems {
        println!("refused: {problem:?}");
    }
    if let Some(originals) = originals {
        let (mut pads, mut apart) = (0, 0);
        for stored in footprints {
            let source = &stored.footprint.provenance.source;
            let Some((library, name)) = source
                .split_once(' ')
                .and_then(|(_, rest)| rest.rsplit_once(", Tag "))
                .and_then(|(id, _)| id.split_once(':'))
            else {
                continue;
            };
            let file = Path::new(&originals)
                .join(format!("{library}.pretty"))
                .join(format!("{name}.kicad_mod"));
            let original = match tronic_kicad::load_footprint(&file, library, "", "") {
                Ok(original) => original.footprint,
                Err(error) => {
                    println!("original {library}:{name}: {error}");
                    continue;
                }
            };
            // Composed pads are beyond the importer.
            for pad in stored.footprint.pads.iter().filter(|p| p.extra.is_empty()) {
                pads += 1;
                let found = original
                    .pads
                    .iter()
                    .any(|other| other.number == pad.number && same(pad, other));
                if !found {
                    apart += 1;
                    if apart <= 20 {
                        println!("{library}:{name} pad {} differs: {pad:?}", pad.number);
                    }
                }
            }
        }
        println!("pads compared {pads}, different {apart}");
        bad += apart;
    }
    if bad == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
