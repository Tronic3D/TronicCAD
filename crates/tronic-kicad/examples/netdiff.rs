//! For each net of KiCad's own netlist that the import connects differently,
//! shows the KiCad name and the imported nets its pins landed in:
//! `cargo run -p tronic-kicad --example netdiff -- <kicad-cli> <file.kicad_sch> [limit]`
#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use tronic_kicad::sexpr::parse;
use tronic_schematic::{Connectivity, Netlist};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cli, file) = (&args[0], Path::new(&args[1]));
    let limit: usize = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(15);
    let out = std::env::temp_dir().join("tronic-netdiff.net");
    let status = Command::new(cli)
        .args(["sch", "export", "netlist", "--format", "kicadsexpr", "-o"])
        .arg(&out)
        .arg(file)
        .output()
        .unwrap();
    assert!(status.status.success());
    let tree = parse(&std::fs::read_to_string(&out).unwrap()).unwrap();
    // Parts KiCad leaves out of the netlist, such as those not on the board.
    let known: BTreeSet<String> = tree
        .child("components")
        .map(|c| {
            c.children("comp")
                .filter_map(|c| c.child("ref")?.arg(0).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let mut kicad: Vec<(String, BTreeSet<String>)> = Vec::new();
    for net in tree.child("nets").unwrap().children("net") {
        let name = net
            .child("name")
            .and_then(|n| n.arg(0))
            .unwrap_or("")
            .to_owned();
        let pins: BTreeSet<String> = net
            .children("node")
            .filter_map(|node| {
                let reference = node.child("ref")?.arg(0)?;
                let pin = node.child("pin")?.arg(0)?;
                (!reference.starts_with('#')).then(|| format!("{reference}.{pin}"))
            })
            .collect();
        if pins.len() > 1 {
            kicad.push((name, pins));
        }
    }
    let import = tronic_kicad::import_schematic(file).unwrap();
    let doc = &import.schematic;
    let netlist = Netlist::build(doc, &Connectivity::analyze(doc));
    let mut tronic_of: BTreeMap<String, (String, BTreeSet<String>)> = BTreeMap::new();
    for net in &netlist.nets {
        let pins: BTreeSet<String> = net
            .nodes
            .iter()
            .filter(|n| !n.reference.starts_with('#') && known.contains(&n.reference))
            .map(|n| format!("{}.{}", n.reference, n.pin))
            .collect();
        for pin in &pins {
            tronic_of.insert(pin.clone(), (net.name.clone(), pins.clone()));
        }
    }
    let mut shown = 0;
    let mut wrong = 0;
    for (name, pins) in &kicad {
        let landed: BTreeMap<&str, usize> = pins.iter().fold(BTreeMap::new(), |mut m, pin| {
            let key = tronic_of.get(pin).map_or("(no net)", |(n, _)| n.as_str());
            *m.entry(key).or_default() += 1;
            m
        });
        let exact = landed.len() == 1
            && pins
                .iter()
                .next()
                .and_then(|p| tronic_of.get(p))
                .is_some_and(|(_, t)| t == pins);
        if exact {
            continue;
        }
        wrong += 1;
        if shown < limit {
            shown += 1;
            let foreign: Vec<String> = landed
                .keys()
                .filter_map(|n| netlist.nets.iter().find(|net| net.name == *n))
                .flat_map(|net| net.nodes.iter())
                .filter(|x| !x.reference.starts_with('#') && known.contains(&x.reference))
                .map(|x| format!("{}.{}", x.reference, x.pin))
                .filter(|p| !pins.contains(p))
                .collect();
            let missing: Vec<&String> = pins
                .iter()
                .filter(|p| !tronic_of.contains_key(*p))
                .collect();
            println!(
                "{name} ({} pins) -> {landed:?} foreign {:?} unplaced {missing:?}",
                pins.len(),
                &foreign[..foreign.len().min(6)]
            );
        }
    }
    println!(
        "{wrong} of {} KiCad nets differ; notes {:?}",
        kicad.len(),
        import.notes.0
    );
}
