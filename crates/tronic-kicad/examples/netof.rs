//! Prints the nets of an imported schematic that hold the given pins.
#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::expect_used)]
use tronic_schematic::{Connectivity, Netlist};
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let import = tronic_kicad::import_schematic(std::path::Path::new(&args[0])).unwrap();
    let doc = &import.schematic;
    let netlist = Netlist::build(doc, &Connectivity::analyze(doc));
    for net in &netlist.nets {
        let pins: Vec<String> = net
            .nodes
            .iter()
            .map(|n| format!("{}.{}", n.reference, n.pin))
            .collect();
        if args[1..].iter().any(|wanted| pins.contains(wanted)) {
            println!("{} : {}", net.name, pins.join(" "));
        }
    }
}
