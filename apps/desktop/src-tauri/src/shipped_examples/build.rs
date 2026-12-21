//! The generator of the shipped examples. It builds each example with the
//! commands a user gives: parts from the base library into the schematic,
//! the board from the schematic, parts moved and turned into place, the
//! signals routed, ground areas on every layer, then what stays open routed
//! again after ripping up the tracks around it. Then ERC and DRC must find
//! nothing, and the file is written to `beispiele/`.
//!
//! Run with the base library of the setup:
//! `TRONICCAD_BASE_LIBRARY=<folder> cargo test -p troniccad-desktop --release build_shipped_examples -- --ignored --nocapture`
//!
//! For placing parts: `TRONICCAD_EXAMPLE=<id>` builds one example,
//! `TRONICCAD_EXAMPLES_OUT=<folder>` writes elsewhere, and
//! `TRONICCAD_EXAMPLE_NOROUTE=1` stops after placing and lists overlaps.
//! Pictures of the board, placed and routed, go to the temporary folder.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use tronic_pcb::{FootprintInstance, PcbCommand};
use tronic_project::session::{ProjectSession, SaveMode};
use tronic_router::{route_proposals, RouteOptions};
use tronic_schematic::units::UnitSlot;
use tronic_schematic::{EditCommand, ElementId, LabelKind, PinDirection, Point, Rotation, GRID};

use super::designs::{Design, Part, DESIGNS};
use crate::{base_library, sources, AppState};

const SHEET: ElementId = 1;
/// How far a pin's wire reaches out to its net label, in grid units.
const STUB: i64 = 2;
const MM: f64 = 1_000_000.0;
/// Mounting holes are bare holes, as those of the board templates.
const HOLE: &str = "MountingHole_3.2mm_M3";

fn mm(x: f64, y: f64) -> Point {
    Point::new((x * MM).round() as i64, (y * MM).round() as i64)
}

fn state() -> AppState {
    let folder = std::env::var_os(base_library::FOLDER_VARIABLE)
        .expect("TRONICCAD_BASE_LIBRARY names the base library of the setup");
    let mut state = AppState::for_tests().unwrap();
    let data = std::env::temp_dir().join("troniccad-examples-data");
    std::fs::create_dir_all(&data).unwrap();
    state.data_directory = Some(data);
    state.base.set_folder(Some(PathBuf::from(folder)));
    base_library::load_now(&state).expect("the base library is readable");
    state
}

/// Places a part with its footprint and gives each listed pin a short wire
/// with a label naming its net; supply nets get global labels.
fn place(session: &mut ProjectSession, state: &AppState, design: &Design, part: &Part) {
    let symbol = format!("{}{}", base_library::PREFIX, part.symbol);
    if !session.schematic().symbols.contains_key(&symbol) {
        let definition = sources::kicad_symbol(state, &symbol)
            .unwrap()
            .unwrap_or_else(|| panic!("{} is in the base library", part.symbol));
        session.add_symbols([definition]);
    }
    let at = Point::new(part.sheet.0 * GRID, part.sheet.1 * GRID);
    let definition = session.schematic().symbols.get(&symbol).unwrap().clone();
    // A symbol in units is placed unit by unit, each where the whole drawing
    // shows it.
    let slots: Vec<(Option<UnitSlot>, Point)> = if definition.units.is_empty() {
        vec![(None, at)]
    } else {
        definition
            .units
            .iter()
            .map(|unit| {
                let pin = &unit.pins[0];
                let whole = definition
                    .pins
                    .iter()
                    .find(|p| p.number == pin.number)
                    .unwrap();
                let slot = UnitSlot {
                    reference: part.reference.to_owned(),
                    unit: unit.name.clone(),
                };
                let at = Point::new(at.x + whole.at.x - pin.at.x, at.y + whole.at.y - pin.at.y);
                (Some(slot), at)
            })
            .collect()
    };
    let mut ends: Vec<(String, PinDirection, Point)> = Vec::new();
    for (index, (slot, at)) in slots.into_iter().enumerate() {
        let created = session
            .apply(EditCommand::PlaceComponent {
                sheet: SHEET,
                symbol: symbol.clone(),
                at,
                rotation: Rotation::default(),
                mirror: false,
                footprint: (!part.footprint.is_empty())
                    .then(|| format!("{}{}", base_library::PREFIX, part.footprint)),
                // The first unit begins the part, which is then named.
                slot: slot.map(|slot| UnitSlot {
                    reference: if index == 0 {
                        String::new()
                    } else {
                        slot.reference
                    },
                    ..slot
                }),
            })
            .unwrap_or_else(|error| panic!("{}: {error:?}", part.reference));
        let id = created.created[0];
        if index == 0 {
            session
                .apply(EditCommand::SetComponent {
                    sheet: SHEET,
                    id,
                    reference: part.reference.to_owned(),
                    value: part.value.to_owned(),
                })
                .unwrap();
        }
        let doc = session.schematic();
        let component = doc
            .sheet(SHEET)
            .unwrap()
            .components
            .iter()
            .find(|c| c.id == id)
            .unwrap();
        assert_eq!(component.reference, part.reference);
        ends.extend(
            doc.pins_of(component)
                .iter()
                .map(|pin| (pin.number.clone(), pin.direction))
                .zip(doc.pin_points(component))
                .map(|((number, direction), at)| (number, direction, at)),
        );
    }
    for (pin, net) in part.nets {
        if net.is_empty() {
            let (_, _, end) = ends
                .iter()
                .find(|(number, _, _)| number == pin)
                .unwrap_or_else(|| panic!("{} has a pin {pin}", part.reference));
            session
                .apply(EditCommand::AddNoConnect {
                    sheet: SHEET,
                    at: *end,
                })
                .unwrap();
            continue;
        }
        let (_, direction, end) = ends
            .iter()
            .find(|(number, _, _)| number == pin)
            .unwrap_or_else(|| panic!("{} has a pin {pin}", part.reference));
        // Away from the body: the opposite of the pin's direction into it.
        let reach = STUB * GRID;
        let step = match direction {
            PinDirection::Left => Point::new(reach, 0),
            PinDirection::Right => Point::new(-reach, 0),
            PinDirection::Up => Point::new(0, reach),
            PinDirection::Down => Point::new(0, -reach),
        };
        let label = Point::new(end.x + step.x, end.y + step.y);
        session
            .apply(EditCommand::AddWires {
                sheet: SHEET,
                points: vec![*end, label],
            })
            .unwrap();
        session
            .apply(EditCommand::AddLabel {
                sheet: SHEET,
                at: label,
                name: (*net).to_owned(),
                kind: if design.supplies.contains(net) {
                    LabelKind::Global
                } else {
                    LabelKind::Local
                },
            })
            .unwrap();
    }
}

/// Builds one example in `folder` and returns the file.
fn build(state: &AppState, design: &Design, folder: &Path) -> PathBuf {
    let mut session =
        ProjectSession::create_in(folder, design.name, design.description, false).unwrap();
    for part in design.parts {
        place(&mut session, state, design, part);
    }
    let (w, h) = design.size;
    let outline: Vec<Point> = if design.outline.is_empty() {
        vec![mm(0.0, 0.0), mm(w, 0.0), mm(w, h), mm(0.0, h)]
    } else {
        design.outline.iter().map(|(x, y)| mm(*x, *y)).collect()
    };
    session
        .apply_pcb(PcbCommand::SetOutline {
            points: outline.clone(),
        })
        .unwrap();
    if design.layers != 2 {
        session
            .apply_pcb(PcbCommand::SetLayerCount {
                layers: design.layers,
            })
            .unwrap();
    }
    let find = sources::finder(state).unwrap();
    let report = session.sync_board(&find);
    assert!(
        report.no_footprint.is_empty() && report.unknown_footprint.is_empty(),
        "{report:?}"
    );
    if !design.holes.is_empty() {
        let id = format!("{}{}", base_library::PREFIX, HOLE);
        let hole = find(&id).expect("the mounting hole is in the base library");
        let mut board = session.board().clone();
        board.footprint_defs.insert(id.clone(), Arc::new(hole));
        for (index, (x, y)) in design.holes.iter().enumerate() {
            let next = board.next_id;
            board.next_id += 1;
            Arc::make_mut(&mut board.footprints).push(FootprintInstance {
                source: None,
                id: next,
                reference: format!("H{}", index + 1),
                value: "M3".to_owned(),
                footprint: id.clone(),
                at: mm(*x, *y),
                rotation: Default::default(),
                bottom: false,
                pad_nets: BTreeMap::new(),
                locked: true,
                reference_at: None,
            });
        }
        session.commit_board(board);
    }
    for part in design
        .parts
        .iter()
        .filter(|part| !part.reference.starts_with('#'))
    {
        let instance = session
            .board()
            .footprints
            .iter()
            .find(|f| f.reference == part.reference)
            .unwrap_or_else(|| panic!("{} on the board", part.reference))
            .clone();
        for _ in 0..part.turns {
            session
                .apply_pcb(PcbCommand::Rotate {
                    ids: vec![instance.id],
                })
                .unwrap();
        }
        let target = mm(part.board.0, part.board.1);
        let at = session
            .board()
            .footprints
            .iter()
            .find(|f| f.id == instance.id)
            .unwrap()
            .at;
        session
            .apply_pcb(PcbCommand::Move {
                ids: vec![instance.id],
                delta: Point::new(target.x - at.x, target.y - at.y),
            })
            .unwrap();
    }
    preview(&session, &folder.join(format!("{}-placed.svg", design.id)));
    if std::env::var_os("TRONICCAD_EXAMPLE_NOROUTE").is_some_and(|v| !v.is_empty()) {
        for violation in tronic_drc::check(session.board()) {
            if violation.code == "component_overlap" || violation.code == "outside_board" {
                println!("DRC {} {:?}", violation.code, violation.params);
            }
        }
        return session.path().to_owned();
    }
    // Signals first: GND comes from the areas on both layers, so its pads
    // stay obstacles but ask for no track yet.
    let mut signals = session.board().clone();
    for instance in Arc::make_mut(&mut signals.footprints) {
        instance.pad_nets.retain(|_, net| net != "GND");
    }
    if let Some(best) = best_proposal(&signals) {
        println!(
            "{} signals: {} of {} connections left open by {}",
            design.id,
            best.result.remaining.len(),
            best.result.total,
            best.strategy
        );
        if !best.result.tracks.is_empty() {
            session
                .apply_pcb(PcbCommand::AddRoutes {
                    tracks: best.result.tracks,
                    vias: best.result.vias,
                })
                .unwrap();
        }
    }
    // The areas follow the outline; their filling keeps the edge clearance.
    for layer in 0..design.layers {
        session
            .apply_pcb(PcbCommand::AddZone {
                net: "GND".to_owned(),
                layer,
                outline: outline.clone(),
            })
            .unwrap();
    }
    // What the areas do not reach, and what stayed open, is routed after.
    route(&mut session, design.id);
    preview(&session, &folder.join(format!("{}-routed.svg", design.id)));
    let erc = tronic_erc::check(session.schematic());
    for violation in &erc {
        println!(
            "ERC {} {:?} {:?}",
            violation.code, violation.severity, violation.params
        );
    }
    let drc = tronic_drc::check(session.board());
    for violation in &drc {
        println!(
            "DRC {} {:?} {:?} {:?}",
            violation.code, violation.severity, violation.at, violation.params
        );
    }
    let airwires = tronic_pcb::view::board_view(session.board()).airwires.len();
    println!(
        "{}: ERC {}, DRC {}, open {}",
        design.id,
        erc.len(),
        drc.len(),
        airwires
    );
    session.save(SaveMode::IfUnchanged).unwrap();
    session.path().to_owned()
}

/// Outline, pads, courtyards and tracks as SVG, to look at the placement.
fn preview(session: &ProjectSession, file: &Path) {
    let view = tronic_pcb::view::board_view(session.board());
    let s = |v: i64| v as f64 / MM;
    let mut svg = String::new();
    let (mut w, mut h) = (0.0f64, 0.0f64);
    for p in &view.outline {
        w = w.max(s(p.x));
        h = h.max(s(p.y));
    }
    svg.push_str(&format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='-5 -5 {} {}' width='{}' height='{}'><rect x='-5' y='-5' width='100%' height='100%' fill='#123'/>",
        w + 10.0,
        h + 10.0,
        (w + 10.0) * 14.0,
        (h + 10.0) * 14.0
    ));
    let outline: Vec<String> = view
        .outline
        .iter()
        .map(|p| format!("{},{}", s(p.x), s(p.y)))
        .collect();
    svg.push_str(&format!(
        "<polygon points='{}' fill='#1d3a26' stroke='#fd6' stroke-width='0.2'/>",
        outline.join(" ")
    ));
    for f in &view.footprints {
        let (a, b) = (f.courtyard[0], f.courtyard[1]);
        svg.push_str(&format!(
            "<rect x='{}' y='{}' width='{}' height='{}' fill='none' stroke='#889' stroke-width='0.1'/><text x='{}' y='{}' font-size='1.4' fill='#fff'>{}</text>",
            s(a.x), s(a.y), s(b.x - a.x), s(b.y - a.y), s(a.x), s(a.y) - 0.3, f.reference
        ));
    }
    for t in &view.tracks {
        let color = if t.layer == 0 { "#d9534f" } else { "#4a90e2" };
        svg.push_str(&format!(
            "<line x1='{}' y1='{}' x2='{}' y2='{}' stroke='{color}' stroke-width='{}' stroke-linecap='round' opacity='0.85'/>",
            s(t.a.x), s(t.a.y), s(t.b.x), s(t.b.y), s(t.width)
        ));
    }
    for p in &view.pads {
        svg.push_str(&format!(
            "<rect x='{}' y='{}' width='{}' height='{}' fill='#d4a94e'/>",
            s(p.at.x - p.size.x / 2),
            s(p.at.y - p.size.y / 2),
            s(p.size.x),
            s(p.size.y)
        ));
        if p.number == "1" {
            svg.push_str(&format!(
                "<circle cx='{}' cy='{}' r='0.35' fill='#f00'/>",
                s(p.at.x),
                s(p.at.y)
            ));
        }
    }
    for v in &view.vias {
        svg.push_str(&format!(
            "<circle cx='{}' cy='{}' r='{}' fill='#ccc'/>",
            s(v.at.x),
            s(v.at.y),
            s(v.diameter) / 2.0
        ));
    }
    for a in &view.airwires {
        svg.push_str(&format!(
            "<line x1='{}' y1='{}' x2='{}' y2='{}' stroke='#7fe3cf' stroke-width='0.1'/>",
            s(a.a.x),
            s(a.a.y),
            s(a.b.x),
            s(a.b.y)
        ));
    }
    svg.push_str("</svg>");
    std::fs::write(file, svg).unwrap();
}

#[test]
#[ignore = "needs the base library of the setup; writes the shipped examples"]
fn build_shipped_examples() {
    let state = state();
    let out = std::env::var_os("TRONICCAD_EXAMPLES_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join(super::SOURCE_FOLDER));
    let only = std::env::var("TRONICCAD_EXAMPLE").ok();
    let work = std::env::temp_dir().join("troniccad-examples-build");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    for design in DESIGNS
        .iter()
        .filter(|d| only.as_deref().is_none_or(|id| id == d.id))
    {
        let file = build(&state, design, &work);
        std::fs::copy(&file, super::file(&out, design.id)).unwrap();
        println!("written: {}", super::file(&out, design.id).display());
    }
    println!("previews: {}", work.display());
}

/// Routes until nothing is open or a pass brings nothing, like routing again
/// in the program. Then, for what stays open, rips up the tracks around those
/// connections and routes them together with it; kept only if fewer stay
/// open.
fn route(session: &mut ProjectSession, id: &str) {
    passes(session, id);
    let mut margin = 2.0;
    for _ in 0..6 {
        let open = open_connections(session);
        if open.is_empty() {
            break;
        }
        let near = |p: Point| {
            open.iter().any(|wire| {
                let m = (margin * MM) as i64;
                p.x >= wire.a.x.min(wire.b.x) - m
                    && p.x <= wire.a.x.max(wire.b.x) + m
                    && p.y >= wire.a.y.min(wire.b.y) - m
                    && p.y <= wire.a.y.max(wire.b.y) + m
            })
        };
        let board = session.board();
        let ids: Vec<_> = board
            .tracks
            .iter()
            .filter(|t| near(t.a) || near(t.b))
            .map(|t| t.id)
            .chain(board.vias.iter().filter(|v| near(v.at)).map(|v| v.id))
            .collect();
        if ids.is_empty() {
            margin += 2.0;
            continue;
        }
        // Two tries: routing again as it is, then the connections that stayed
        // open first and alone, with the other nets' pads as obstacles only.
        let mut better = false;
        for first_alone in [false, true] {
            session
                .apply_pcb(PcbCommand::Delete { ids: ids.clone() })
                .unwrap();
            let mut applied = 1;
            if first_alone {
                let mut alone = session.board().clone();
                for instance in Arc::make_mut(&mut alone.footprints) {
                    instance
                        .pad_nets
                        .retain(|_, net| open.iter().any(|wire| &wire.net == net));
                }
                if let Some(best) = best_proposal(&alone) {
                    if !best.result.tracks.is_empty() {
                        session
                            .apply_pcb(PcbCommand::AddRoutes {
                                tracks: best.result.tracks,
                                vias: best.result.vias,
                            })
                            .unwrap();
                        applied += 1;
                    }
                }
            }
            applied += passes(session, id);
            let now = open_connections(session).len();
            println!(
                "{id} rip-up {margin} mm (alone first: {first_alone}): {} open before, {now} after",
                open.len()
            );
            if now < open.len() {
                better = true;
                break;
            }
            for _ in 0..applied {
                session.undo_pcb().unwrap();
            }
        }
        if !better {
            margin += 2.0;
        } else {
            margin = 2.0;
        }
    }
}

fn open_connections(session: &ProjectSession) -> Vec<tronic_pcb::Airwire> {
    tronic_pcb::view::board_view(session.board()).airwires
}

/// Returns the number of commands applied.
fn passes(session: &mut ProjectSession, id: &str) -> usize {
    let mut applied = 0;
    for pass in 1..=4 {
        let Some(best) = best_proposal(session.board()) else {
            break;
        };
        println!(
            "{id} pass {pass}: {} of {} connections left open by {}",
            best.result.remaining.len(),
            best.result.total,
            best.strategy
        );
        if best.result.tracks.is_empty() {
            break;
        }
        let done = best.result.remaining.is_empty();
        session
            .apply_pcb(PcbCommand::AddRoutes {
                tracks: best.result.tracks,
                vias: best.result.vias,
            })
            .unwrap();
        applied += 1;
        if done {
            break;
        }
    }
    applied
}

fn best_proposal(board: &tronic_pcb::Board) -> Option<tronic_router::Proposal> {
    let cancel = AtomicBool::new(false);
    route_proposals(
        board,
        &RouteOptions {
            time_limit: Duration::from_secs(120),
            cancel: &cancel,
            progress: &|_, _| {},
        },
    )
    .unwrap()
    .into_iter()
    .min_by_key(|p| (p.result.remaining.len(), p.result.vias.len(), p.length))
}
