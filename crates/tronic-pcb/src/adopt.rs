//! Joining an imported board with its imported schematic: the parts take
//! the footprints they have on the board, the board takes the schematic's
//! net names. Used by the KiCad and the EasyEDA import.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use tronic_schematic::{Netlist, Schematic};

use crate::model::Board;

/// Gives the schematic's parts the footprints they have on the board, so
/// that updating the board from the schematic later keeps them.
pub fn adopt_board_footprints(schematic: &mut Schematic, board: &Board) {
    let placed: HashMap<&str, &str> = board
        .footprints
        .iter()
        .map(|instance| (instance.reference.as_str(), instance.footprint.as_str()))
        .collect();
    for sheet in &mut schematic.sheets {
        if !sheet
            .components
            .iter()
            .any(|c| placed.contains_key(c.reference.as_str()))
        {
            continue;
        }
        for component in &mut Arc::make_mut(sheet).components {
            if let Some(footprint) = placed.get(component.reference.as_str()) {
                component.footprint = Some((*footprint).to_owned());
            }
        }
    }
}

/// What taking over the schematic's nets found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NetAdoption {
    /// Parts only on the board; they keep the board's net names.
    pub board_only: usize,
    /// Pads whose net in the schematic is not the one the imported board gives them.
    pub differing_pads: usize,
}

/// Replaces the imported board's net names by the schematic's, matched through the pads,
/// and takes the schematic's values.
pub fn adopt_schematic_nets(board: &mut Board, netlist: &Netlist) -> NetAdoption {
    let mut pins: HashMap<(&str, &str), &str> = HashMap::new();
    // Nets of a single pin: an open pin, whose pad may have no net on the
    // board (EasyEDA leaves it empty, KiCad names it).
    let mut open: std::collections::HashSet<(&str, &str)> = std::collections::HashSet::new();
    for net in &netlist.nets {
        if let [node] = net.nodes.as_slice() {
            open.insert((node.reference.as_str(), node.pin.as_str()));
        }
        for node in &net.nodes {
            pins.insert(
                (node.reference.as_str(), node.pin.as_str()),
                net.name.as_str(),
            );
        }
    }
    let mut votes: HashMap<String, BTreeMap<String, usize>> = HashMap::new();
    for instance in board.footprints.iter() {
        for (pad, net) in &instance.pad_nets {
            if let Some(name) = pins.get(&(instance.reference.as_str(), pad.as_str())) {
                *votes
                    .entry(net.clone())
                    .or_default()
                    .entry((*name).to_owned())
                    .or_default() += 1;
            }
        }
    }
    let renamed: HashMap<String, String> = votes
        .into_iter()
        .filter_map(|(board_net, counts)| {
            let best = counts.into_iter().max_by_key(|(_, count)| *count)?.0;
            Some((board_net, best))
        })
        .collect();
    let rename = |net: &mut String| {
        if let Some(name) = renamed.get(net.as_str()) {
            net.clone_from(name);
        }
    };
    let components: HashMap<&str, &str> = netlist
        .components
        .iter()
        .map(|c| (c.reference.as_str(), c.value.as_str()))
        .collect();
    // Nets of a single pad are left unnamed by the schematic.
    let mut sizes: HashMap<String, usize> = HashMap::new();
    for instance in board.footprints.iter() {
        for net in instance.pad_nets.values() {
            *sizes.entry(net.clone()).or_default() += 1;
        }
    }
    let mut result = NetAdoption::default();
    let defs = board.footprint_defs.clone();
    for instance in Arc::make_mut(&mut board.footprints) {
        match components.get(instance.reference.as_str()) {
            Some(value) => {
                instance.value = (*value).to_owned();
                let old = std::mem::take(&mut instance.pad_nets);
                let pads = defs.get(&instance.footprint);
                instance.pad_nets = pads
                    .map(|definition| {
                        definition
                            .pads
                            .iter()
                            .filter_map(|pad| {
                                let net =
                                    pins.get(&(instance.reference.as_str(), pad.number.as_str()))?;
                                Some((pad.number.clone(), (*net).to_owned()))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                for (pad, board_net) in &old {
                    let wanted = renamed.get(board_net).unwrap_or(board_net);
                    let alone = sizes.get(board_net).copied().unwrap_or(0) < 2;
                    match instance.pad_nets.get(pad) {
                        Some(net) if net == wanted => {}
                        None if alone => {}
                        _ => result.differing_pads += 1,
                    }
                }
                result.differing_pads += instance
                    .pad_nets
                    .keys()
                    .filter(|pad| {
                        !old.contains_key(*pad)
                            && !open.contains(&(instance.reference.as_str(), pad.as_str()))
                    })
                    .count();
            }
            None => {
                result.board_only += 1;
                instance.pad_nets.values_mut().for_each(rename);
            }
        }
    }
    for track in Arc::make_mut(&mut board.tracks) {
        rename(&mut track.net);
    }
    for via in Arc::make_mut(&mut board.vias) {
        rename(&mut via.net);
    }
    for zone in Arc::make_mut(&mut board.zones) {
        rename(&mut zone.net);
    }
    result
}
