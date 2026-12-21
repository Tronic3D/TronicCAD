//! Puts accepted parts into a TronicCAD library folder (Etappe D4).
//!
//! `tronic-accept --library <folder> --date 2026-12-20 <package.json> [...]`
//!
//! Each file is a package as the website received it (`tronic-shared-part`).
//! The parts then go out with the next library version, see docs/RELEASE.md.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::path::Path;
use tronic_share::accept::accept;
use tronic_share::{SharedPart, MAX_PACKAGE_BYTES};

fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [library_option, library, date_option, date, packages @ ..] = arguments.as_slice() else {
        return Err(
            "usage: tronic-accept --library <folder> --date YYYY-MM-DD <package.json> ..."
                .to_owned(),
        );
    };
    if library_option != "--library" || date_option != "--date" || packages.is_empty() {
        return Err(
            "usage: tronic-accept --library <folder> --date YYYY-MM-DD <package.json> ..."
                .to_owned(),
        );
    }
    let mut failed = 0;
    for path in packages {
        let result = std::fs::read(path)
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                if bytes.len() > MAX_PACKAGE_BYTES {
                    return Err("larger than 2 MB".to_owned());
                }
                serde_json::from_slice::<SharedPart>(&bytes).map_err(|error| error.to_string())
            })
            .and_then(|part| {
                accept(&part, Path::new(library), date).map_err(|error| error.to_string())
            });
        match result {
            Ok(accepted) => println!(
                "{path}: {} taken in, credit {}",
                accepted.symbol, accepted.credit
            ),
            Err(error) => {
                failed += 1;
                eprintln!("{path}: not taken in: {error}");
            }
        }
    }
    if failed > 0 {
        return Err(format!(
            "{failed} of {} packages were not taken in",
            packages.len()
        ));
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
