//! Prints what TronicCAD's own reader understands of every manufacturing file
//! in a folder, as JSON, for the comparison with an independent parser in
//! `scripts/gerber_crosscheck.py`. Development tool only.
//!
//!     cargo run -p tronic-gerber --example summary -- <folder> [<out.json>]

use std::fmt::Write;
use tronic_gerber::{read_file, Content, Primitive};

/// Millimetres with Y pointing up, as in the file.
fn mm(x: i64, y: i64) -> String {
    format!("[{:.4},{:.4}]", x as f64 / 1e6, -y as f64 / 1e6)
}

fn main() -> std::io::Result<()> {
    let folder = std::env::args().nth(1).unwrap_or_else(|| ".".to_owned());
    let mut entries: Vec<_> = std::fs::read_dir(&folder)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "gbr" || e == "drl"))
        .collect();
    entries.sort();
    let mut out = String::from("{");
    for (index, path) in entries.iter().enumerate() {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let text = std::fs::read_to_string(path)?;
        let layer = read_file(name, &text);
        if index > 0 {
            out.push(',');
        }
        let _ = write!(out, "\"{name}\":{{");
        match layer.content {
            Content::Gerber(image) => {
                let mut flashes = Vec::new();
                let mut lines = Vec::new();
                let (mut dark, mut clear) = (0, 0);
                for object in &image.objects {
                    match &object.primitive {
                        Primitive::Flash { at, .. } => flashes.push(mm(at.x, at.y)),
                        Primitive::Line { a, b, .. } => {
                            lines.push(format!("[{},{}]", mm(a.x, a.y), mm(b.x, b.y)))
                        }
                        Primitive::Region { .. } if object.dark => dark += 1,
                        Primitive::Region { .. } => clear += 1,
                    }
                }
                let _ = write!(
                    out,
                    "\"flashes\":[{}],\"lines\":[{}],\"dark_regions\":{dark},\"clear_regions\":{clear}",
                    flashes.join(","),
                    lines.join(",")
                );
            }
            Content::Drill(image) => {
                let holes: Vec<String> = image
                    .holes
                    .iter()
                    .filter(|h| h.to.is_none())
                    .map(|h| {
                        format!(
                            "[{:.4},{:.4},{:.4}]",
                            h.at.x as f64 / 1e6,
                            -h.at.y as f64 / 1e6,
                            h.diameter as f64 / 1e6
                        )
                    })
                    .collect();
                let slots: Vec<String> = image
                    .holes
                    .iter()
                    .filter_map(|h| Some((h, h.to?)))
                    .map(|(h, to)| {
                        format!(
                            "[{},{},{:.4}]",
                            mm(h.at.x, h.at.y),
                            mm(to.x, to.y),
                            h.diameter as f64 / 1e6
                        )
                    })
                    .collect();
                let _ = write!(
                    out,
                    "\"holes\":[{}],\"slots\":[{}]",
                    holes.join(","),
                    slots.join(",")
                );
            }
            Content::Error(error) => {
                let _ = write!(out, "\"error\":\"{} line {}\"", error.code, error.line);
            }
        }
        out.push('}');
    }
    out.push('}');
    match std::env::args().nth(2) {
        Some(target) => std::fs::write(target, out),
        None => {
            println!("{out}");
            Ok(())
        }
    }
}
