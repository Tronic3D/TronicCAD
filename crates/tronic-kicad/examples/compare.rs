//! Imports KiCad schematics and compares their connections with the netlist
//! KiCad itself writes:
//! `cargo run -p tronic-kicad --example compare -- <kicad-cli> <file.kicad_sch>...`
#![allow(clippy::print_stdout)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use tronic_kicad::sexpr::parse;
use tronic_schematic::{Connectivity, Netlist};

type Groups = BTreeSet<BTreeSet<String>>;

/// Groups of "reference.pin" connected together, with at least two members.
fn kicad_groups(cli: &str, schematic: &Path) -> Result<Groups, String> {
    let out = std::env::temp_dir().join("tronic-compare.net");
    let status = Command::new(cli)
        .args(["sch", "export", "netlist", "--format", "kicadsexpr", "-o"])
        .arg(&out)
        .arg(schematic)
        .output()
        .map_err(|e| e.to_string())?;
    if !status.status.success() {
        return Err(String::from_utf8_lossy(&status.stderr).into_owned());
    }
    let text = std::fs::read_to_string(&out).map_err(|e| e.to_string())?;
    let tree = parse(&text).map_err(|e| e.to_string())?;
    let nets = tree.child("nets").ok_or("no nets")?;
    Ok(nets
        .children("net")
        .map(|net| {
            net.children("node")
                .filter_map(|node| {
                    let reference = node.child("ref")?.arg(0)?;
                    let pin = node.child("pin")?.arg(0)?;
                    (!reference.starts_with('#')).then(|| format!("{reference}.{pin}"))
                })
                .collect::<BTreeSet<_>>()
        })
        .filter(|group| group.len() > 1)
        .collect())
}

fn tronic_groups(schematic: &Path) -> Result<(Groups, String), String> {
    let import = tronic_kicad::import_schematic(schematic).map_err(|e| e.to_string())?;
    let doc = &import.schematic;
    let netlist = Netlist::build(doc, &Connectivity::analyze(doc));
    let groups = netlist
        .nets
        .iter()
        .map(|net| {
            net.nodes
                .iter()
                .filter(|node| !node.reference.starts_with('#'))
                .map(|node| format!("{}.{}", node.reference, node.pin))
                .collect::<BTreeSet<_>>()
        })
        .filter(|group| group.len() > 1)
        .collect();
    Ok((groups, format!("{:?}", import.notes.0)))
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(cli) = args.next() else {
        println!("usage: compare <kicad-cli> <schematic>...");
        return;
    };
    for file in args {
        let path = Path::new(&file);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let expected = match kicad_groups(&cli, path) {
            Ok(groups) => groups,
            Err(error) => {
                println!("{name}: kicad-cli failed: {error}");
                continue;
            }
        };
        match tronic_groups(path) {
            Ok((actual, notes)) => {
                let missing: Vec<_> = expected.difference(&actual).collect();
                let extra: Vec<_> = actual.difference(&expected).collect();
                println!(
                    "{name}: kicad {} nets, tronic {} nets, same {}, missing {}, extra {}  notes {notes}",
                    expected.len(),
                    actual.len(),
                    expected.intersection(&actual).count(),
                    missing.len(),
                    extra.len()
                );
                for group in missing.iter().take(3) {
                    println!("   kicad only:  {group:?}");
                }
                for group in extra.iter().take(3) {
                    println!("   tronic only: {group:?}");
                }
            }
            Err(error) => println!("{name}: import failed: {error}"),
        }
    }
    let _: BTreeMap<(), ()> = BTreeMap::new();
}
