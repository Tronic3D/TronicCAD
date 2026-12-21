//! Design rule check. Rules and severities: `docs/specs/pcb.md`.

use serde::Serialize;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use tronic_pcb::copper::{analyze, copper_drawings, copper_items, pad_shapes, CopperItem};
use tronic_pcb::geom::polygon_is_invalid;
use tronic_pcb::*;
use tronic_schematic::{ElementId, Point};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Violation {
    /// Stable identifier, also the key of the translated message.
    pub code: &'static str,
    pub severity: Severity,
    pub at: Point,
    pub layer: Option<u8>,
    pub elements: Vec<ElementId>,
    pub params: BTreeMap<&'static str, String>,
}

struct Report(Vec<Violation>);

impl Report {
    fn add(
        &mut self,
        code: &'static str,
        severity: Severity,
        at: Point,
        layer: Option<u8>,
        elements: Vec<ElementId>,
        params: &[(&'static str, String)],
    ) {
        self.0.push(Violation {
            code,
            severity,
            at,
            layer,
            elements,
            params: params.iter().cloned().collect(),
        });
    }
}

/// A length for messages, in millimetres.
fn mm(nm: f64) -> String {
    format!("{:.3}", nm / 1_000_000.0)
}

fn point_of(p: (f64, f64)) -> Point {
    Point::new(p.0.round() as i64, p.1.round() as i64)
}

/// Checks a board. The result is deterministic.
pub fn check(board: &Board) -> Vec<Violation> {
    let mut report = Report(Vec::new());
    check_outline(board, &mut report);
    check_copper_spacing(board, &mut report);
    check_inside_copper_graphics(board, &mut report);
    check_sizes(board, &mut report);
    check_holes(board, &mut report);
    check_edge(board, &mut report);
    check_placement(board, &mut report);
    check_nets(board, &mut report);
    check_keepouts(board, &mut report);
    report.0.sort_by(|a, b| {
        (a.severity, a.at, a.code, &a.elements).cmp(&(b.severity, b.at, b.code, &b.elements))
    });
    report.0.dedup();
    report.0
}

/// Copper inside or across a keepout, on any layer.
fn check_keepouts(board: &Board, report: &mut Report) {
    let keepouts: Vec<(ElementId, Vec<Point>)> = board
        .drawings
        .iter()
        .filter(|drawing| drawing.layer == DrawLayer::Keepout)
        .filter_map(|drawing| {
            let area = drawing.shape.area()?;
            (!polygon_is_invalid(&area)).then_some((drawing.id, area))
        })
        .collect();
    if keepouts.is_empty() {
        return;
    }
    let pads = board.resolved_pads();
    let items = copper_items(board, &pads);
    // A copper drawing consists of many pieces; it is reported once per keepout.
    let mut reported: HashSet<(ElementId, ElementId)> = HashSet::new();
    for (keepout, area) in &keepouts {
        let contour: Vec<[f64; 2]> = area.iter().map(|p| [p.x as f64, p.y as f64]).collect();
        let contours = [contour];
        let n = area.len();
        for item in &items {
            let (cx, cy) = item.shape.center();
            let inside = tronic_pcb::geom::in_polygons((cx, cy), &contours);
            let crosses =
                (0..n).any(|i| item.shape.distance_to_segment(area[i], area[(i + 1) % n]) <= 0.0);
            if (inside || crosses) && reported.insert((item.element(), *keepout)) {
                report.add(
                    "keepout",
                    Severity::Error,
                    item.at,
                    item.layer,
                    vec![item.element(), *keepout],
                    &[("net", item.net.clone().unwrap_or_default())],
                );
            }
        }
        for zone in board.zones.iter() {
            if zone
                .outline
                .iter()
                .any(|p| tronic_pcb::geom::in_polygons((p.x as f64, p.y as f64), &contours))
            {
                // A zone fills around a keepout; only its own outline reaching in is worth a note.
                report.add(
                    "keepout_zone",
                    Severity::Warning,
                    zone.outline[0],
                    Some(zone.layer),
                    vec![zone.id, *keepout],
                    &[("net", zone.net.clone())],
                );
            }
        }
    }
}

fn check_outline(board: &Board, report: &mut Report) {
    if board.outline.is_empty() {
        report.add(
            "outline_missing",
            Severity::Error,
            Point::default(),
            None,
            vec![],
            &[],
        );
    } else if polygon_is_invalid(&board.outline) {
        report.add(
            "outline_invalid",
            Severity::Error,
            board.outline[0],
            None,
            vec![],
            &[],
        );
    }
}

fn check_copper_spacing(board: &Board, report: &mut Report) {
    let pads = board.resolved_pads();
    let items = copper_items(board, &pads);
    let clearance = board.rules.min_clearance as f64;
    let mut grid = Grid::new(5_000_000.0);
    for (index, item) in items.iter().enumerate() {
        grid.insert(index, item.shape.bounds());
    }
    let shared_layer = |a: &CopperItem, b: &CopperItem| a.layer.or(b.layer);
    // Copper drawings consist of many pieces: one finding per pair of elements.
    let mut reported: HashSet<(ElementId, ElementId)> = HashSet::new();
    let mut pair = |a: ElementId, b: ElementId| reported.insert((a.min(b), a.max(b)));
    let graphics: BTreeMap<ElementId, _> = copper_drawings(board)
        .into_iter()
        .filter(|drawing| !drawing.areas.is_empty())
        .map(|drawing| (drawing.id, drawing))
        .collect();
    // Copper wholly or partly inside a graphic is a short, found by
    // `check_inside_copper_graphics`; its distance to an edge does not matter.
    let inside_graphic = |drawing: &CopperItem, other: &CopperItem| match drawing.kind {
        ItemKind::Drawing(id) => graphics
            .get(&id)
            .is_some_and(|graphic| graphic.covers(other.shape.center())),
        _ => false,
    };
    // A composed pad consists of many pieces too; the closest ones count.
    let mut close: Vec<(f64, usize, usize)> = Vec::new();
    let mut place: HashMap<(ItemKind, ItemKind), usize> = HashMap::new();
    for (index, item) in items.iter().enumerate() {
        let (x0, y0, x1, y1) = item.shape.bounds();
        let search = (
            x0 - clearance,
            y0 - clearance,
            x1 + clearance,
            y1 + clearance,
        );
        for other in grid.query(search) {
            if other <= index {
                continue;
            }
            let candidate = &items[other];
            if !item.shares_layer(candidate) {
                continue;
            }
            // Pads without a net never conflict with their own footprint's copper.
            if item.net == candidate.net && item.net.is_some() {
                continue;
            }
            if item.element() == candidate.element() {
                continue;
            }
            let gap = item.shape.gap(&candidate.shape);
            if gap >= clearance {
                continue;
            }
            let is_drawing = |item: &CopperItem| matches!(item.kind, ItemKind::Drawing(_));
            // Text and graphics in copper have no net; touching each other they just merge.
            if is_drawing(item) && is_drawing(candidate) {
                continue;
            }
            let drawing = is_drawing(item) || is_drawing(candidate);
            if drawing
                && (inside_graphic(item, candidate)
                    || inside_graphic(candidate, item)
                    || !pair(item.element(), candidate.element()))
            {
                continue;
            }
            match place.entry((item.kind, candidate.kind)) {
                Entry::Occupied(found) => {
                    let known = &mut close[*found.get()];
                    if gap < known.0 {
                        *known = (gap, index, other);
                    }
                }
                Entry::Vacant(free) => {
                    free.insert(close.len());
                    close.push((gap, index, other));
                }
            }
        }
    }
    for (gap, index, other) in close {
        let (item, candidate) = (&items[index], &items[other]);
        let center_a = item.shape.center();
        let center_b = candidate.shape.center();
        let at = point_of((
            (center_a.0 + center_b.0) / 2.0,
            (center_a.1 + center_b.1) / 2.0,
        ));
        let net_a = item.net.clone().unwrap_or_default();
        let net_b = candidate.net.clone().unwrap_or_default();
        let elements = vec![item.element(), candidate.element()];
        let layer = shared_layer(item, candidate);
        if gap <= 0.0 {
            report.add(
                "short",
                Severity::Error,
                at,
                layer,
                elements,
                &[("a", net_a), ("b", net_b)],
            );
        } else {
            report.add(
                "clearance",
                Severity::Error,
                at,
                layer,
                elements,
                &[
                    ("a", net_a),
                    ("b", net_b),
                    ("actual", mm(gap)),
                    ("required", mm(clearance)),
                ],
            );
        }
    }
}

/// Copper that lies wholly inside a graphic in copper touches none of its
/// edges, so the pair check above does not see it.
fn check_inside_copper_graphics(board: &Board, report: &mut Report) {
    let drawings: Vec<_> = copper_drawings(board)
        .into_iter()
        .filter(|drawing| !drawing.areas.is_empty())
        .collect();
    if drawings.is_empty() {
        return;
    }
    let pads = board.resolved_pads();
    let items = copper_items(board, &pads);
    let mut reported: HashSet<(ElementId, ElementId)> = HashSet::new();
    for drawing in &drawings {
        let (x0, y0, x1, y1) = drawing.bounds();
        for item in &items {
            let (a0, b0, a1, b1) = item.shape.bounds();
            let overlaps = a0 <= x1 && a1 >= x0 && b0 <= y1 && b1 >= y0;
            if !overlaps
                || matches!(item.kind, ItemKind::Drawing(_))
                || !item.layer.is_none_or(|layer| layer == drawing.layer)
                || !drawing.covers(item.shape.center())
                || !reported.insert((item.element(), drawing.id))
            {
                continue;
            }
            report.add(
                "short",
                Severity::Error,
                item.at,
                Some(drawing.layer),
                vec![item.element(), drawing.id],
                &[
                    ("a", item.net.clone().unwrap_or_default()),
                    ("b", String::new()),
                ],
            );
        }
    }
}

fn check_sizes(board: &Board, report: &mut Report) {
    let rules = &board.rules;
    for track in board.tracks.iter() {
        if track.width < rules.min_track_width {
            report.add(
                "track_width",
                Severity::Error,
                track.a,
                Some(track.layer),
                vec![track.id],
                &[
                    ("actual", mm(track.width as f64)),
                    ("required", mm(rules.min_track_width as f64)),
                ],
            );
        }
        if track.layer >= board.copper_layers {
            report.add(
                "invalid_layer",
                Severity::Error,
                track.a,
                Some(track.layer),
                vec![track.id],
                &[("layer", (track.layer + 1).to_string())],
            );
        }
    }
    for zone in board.zones.iter() {
        if zone.layer >= board.copper_layers {
            report.add(
                "invalid_layer",
                Severity::Error,
                zone.outline.first().copied().unwrap_or_default(),
                Some(zone.layer),
                vec![zone.id],
                &[("layer", (zone.layer + 1).to_string())],
            );
        }
    }
    for via in board.vias.iter() {
        if via.drill < rules.via_drill_minimum() {
            report.add(
                "via_drill",
                Severity::Error,
                via.at,
                None,
                vec![via.id],
                &[
                    ("actual", mm(via.drill as f64)),
                    ("required", mm(rules.via_drill_minimum() as f64)),
                ],
            );
        }
        let ring = (via.diameter - via.drill) as f64 / 2.0;
        if ring < rules.via_ring_minimum() as f64 {
            report.add(
                "annular_ring",
                Severity::Error,
                via.at,
                None,
                vec![via.id],
                &[
                    ("actual", mm(ring)),
                    ("required", mm(rules.via_ring_minimum() as f64)),
                ],
            );
        }
    }
}

fn check_holes(board: &Board, report: &mut Report) {
    let rules = &board.rules;
    // (position, area, element)
    let mut holes: Vec<(Point, Shape, ElementId)> = board
        .vias
        .iter()
        .map(|v| (v.at, Shape::circle(v.at, v.drill), v.id))
        .collect();
    for pad in board.resolved_pads() {
        let (Some(drill), Some(hole)) = (pad.drill, pad.hole()) else {
            continue;
        };
        holes.push((pad.at, hole, pad.instance));
        if drill < rules.min_drill {
            report.add(
                "pad_drill",
                Severity::Error,
                pad.at,
                None,
                vec![pad.instance],
                &[
                    ("actual", mm(drill as f64)),
                    ("required", mm(rules.min_drill as f64)),
                ],
            );
        }
        if drill > rules.max_drill {
            report.add(
                "drill_too_large",
                Severity::Error,
                pad.at,
                None,
                vec![pad.instance],
                &[
                    ("actual", mm(drill as f64)),
                    ("required", mm(rules.max_drill as f64)),
                ],
            );
        }
        if let (true, Some(ring)) = (pad.plated, pad.ring()) {
            if ring < rules.min_annular_ring as f64 {
                report.add(
                    "annular_ring",
                    Severity::Error,
                    pad.at,
                    None,
                    vec![pad.instance],
                    &[
                        ("actual", mm(ring)),
                        ("required", mm(rules.min_annular_ring as f64)),
                    ],
                );
            }
        }
    }
    for via in board.vias.iter() {
        if via.drill > rules.max_drill {
            report.add(
                "drill_too_large",
                Severity::Error,
                via.at,
                None,
                vec![via.id],
                &[
                    ("actual", mm(via.drill as f64)),
                    ("required", mm(rules.max_drill as f64)),
                ],
            );
        }
    }
    holes.sort_by(|a, b| a.1.bounds().0.total_cmp(&b.1.bounds().0));
    for (i, a) in holes.iter().enumerate() {
        for b in &holes[i + 1..] {
            if b.1.bounds().0 - a.1.bounds().2 > rules.min_hole_spacing as f64 {
                break;
            }
            let spacing = a.1.gap(&b.1);
            if spacing < rules.min_hole_spacing as f64 {
                report.add(
                    "hole_spacing",
                    Severity::Error,
                    a.0,
                    None,
                    vec![a.2, b.2],
                    &[
                        ("actual", mm(spacing)),
                        ("required", mm(rules.min_hole_spacing as f64)),
                    ],
                );
            }
        }
    }
}

fn outline_segments(board: &Board) -> Vec<(Point, Point)> {
    let n = board.outline.len();
    (0..n)
        .map(|i| (board.outline[i], board.outline[(i + 1) % n]))
        .collect()
}

fn in_outline(board: &Board, p: Point) -> bool {
    let contour: Vec<[f64; 2]> = board
        .outline
        .iter()
        .map(|q| [q.x as f64, q.y as f64])
        .collect();
    tronic_pcb::geom::in_polygons((p.x as f64, p.y as f64), &[contour])
}

fn check_edge(board: &Board, report: &mut Report) {
    if board.outline.len() < 3 || polygon_is_invalid(&board.outline) {
        return;
    }
    let edge = board.rules.edge_clearance as f64;
    let segments = outline_segments(board);
    let pads = board.resolved_pads();
    let items = copper_items(board, &pads);
    let mut pieces_reported: HashSet<ItemKind> = HashSet::new();
    for item in &items {
        // A part still parked outside the board is reported as such.
        if let ItemKind::Pad { .. } = item.kind {
            let center = item.shape.center();
            if !in_outline(board, point_of(center)) {
                continue;
            }
        }
        let distance = segments
            .iter()
            .map(|(a, b)| item.shape.distance_to_segment(*a, *b))
            .fold(f64::MAX, f64::min);
        let center = point_of(item.shape.center());
        let outside = !in_outline(board, center);
        let violated = distance < edge || outside;
        let repeated = violated && !pieces_reported.insert(item.kind);
        if violated && !repeated {
            report.add(
                "board_edge",
                Severity::Error,
                center,
                item.layer,
                vec![item.element()],
                &[
                    ("actual", mm(if outside { 0.0 } else { distance.max(0.0) })),
                    ("required", mm(edge)),
                ],
            );
        }
    }
    // Bare holes carry no copper but must keep their distance as well.
    for pad in pads.iter().filter(|pad| !pad.plated) {
        if !in_outline(board, pad.at) {
            continue;
        }
        let shape = pad_shapes(pad)[0];
        let distance = segments
            .iter()
            .map(|(a, b)| shape.distance_to_segment(*a, *b))
            .fold(f64::MAX, f64::min);
        if distance < edge {
            report.add(
                "board_edge",
                Severity::Error,
                pad.at,
                None,
                vec![pad.instance],
                &[("actual", mm(distance.max(0.0))), ("required", mm(edge))],
            );
        }
    }
}

fn check_placement(board: &Board, report: &mut Report) {
    let mechanical = |instance: &FootprintInstance| {
        board
            .footprint_defs
            .get(&instance.footprint)
            .is_some_and(|definition| definition.is_mechanical())
    };
    let pads = board.resolved_pads();
    let boxes: Vec<(&FootprintInstance, Point, Point)> = board
        .footprints
        .iter()
        .filter_map(|instance| {
            // A mounting hole is measured by its hole and land, not by its
            // keep-out: it may sit close to the edge.
            if mechanical(instance) {
                let bounds = pads
                    .iter()
                    .filter(|pad| pad.instance == instance.id)
                    .map(|pad| {
                        if pad.plated {
                            pad.bounds()
                        } else {
                            pad_shapes(pad)[0].bounds()
                        }
                    })
                    .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))?;
                return Some((
                    instance,
                    Point::new(bounds.0.round() as i64, bounds.1.round() as i64),
                    Point::new(bounds.2.round() as i64, bounds.3.round() as i64),
                ));
            }
            let (min, max) = board.courtyard(instance)?;
            Some((instance, min, max))
        })
        .collect();
    let has_outline = board.outline.len() >= 3 && !polygon_is_invalid(&board.outline);
    for (index, (a, a_min, a_max)) in boxes.iter().enumerate() {
        if has_outline {
            let corners = [
                *a_min,
                Point::new(a_max.x, a_min.y),
                *a_max,
                Point::new(a_min.x, a_max.y),
            ];
            if !corners.iter().all(|corner| in_outline(board, *corner)) {
                report.add(
                    "outside_board",
                    Severity::Error,
                    a.at,
                    None,
                    vec![a.id],
                    &[("reference", a.reference.clone())],
                );
            }
        }
        for (b, b_min, b_max) in &boxes[index + 1..] {
            // A hole between the rows of a part is no overlap; copper
            // clearance and hole spacing check it.
            if mechanical(a) || mechanical(b) {
                continue;
            }
            if a.bottom == b.bottom
                && a_min.x < b_max.x
                && b_min.x < a_max.x
                && a_min.y < b_max.y
                && b_min.y < a_max.y
            {
                report.add(
                    "component_overlap",
                    Severity::Error,
                    a.at,
                    None,
                    vec![a.id, b.id],
                    &[("a", a.reference.clone()), ("b", b.reference.clone())],
                );
            }
        }
    }
}

fn check_nets(board: &Board, report: &mut Report) {
    let analysis = analyze(board);
    for wire in &analysis.airwires {
        report.add(
            "unconnected",
            Severity::Error,
            wire.a,
            None,
            vec![],
            &[("net", wire.net.clone())],
        );
    }
    let pad_nets: HashSet<String> = board
        .resolved_pads()
        .into_iter()
        .filter_map(|pad| pad.net)
        .collect();
    for track in board.tracks.iter() {
        if !pad_nets.contains(&track.net) {
            report.add(
                "unknown_net",
                Severity::Warning,
                track.a,
                Some(track.layer),
                vec![track.id],
                &[("net", track.net.clone())],
            );
        }
    }
    for via in board.vias.iter() {
        if !pad_nets.contains(&via.net) {
            report.add(
                "unknown_net",
                Severity::Warning,
                via.at,
                None,
                vec![via.id],
                &[("net", via.net.clone())],
            );
        }
    }
}
