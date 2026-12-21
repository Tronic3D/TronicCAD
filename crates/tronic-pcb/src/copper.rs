//! Copper as electrical items: what touches what, and what is still open.

use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use tronic_schematic::{ElementId, Point};

use crate::geom::{in_polygons, polygon_pieces, Grid, Shape};
use crate::model::*;
use crate::zones::{fill_zones, ZoneFill};

const GRID_CELL: f64 = 5_000_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ItemKind {
    Pad {
        instance: ElementId,
        pad: usize,
    },
    Track(ElementId),
    Via(ElementId),
    /// Text or a graphic in copper, without a net.
    Drawing(ElementId),
}

/// One piece of copper.
#[derive(Debug, Clone, PartialEq)]
pub struct CopperItem {
    pub kind: ItemKind,
    pub net: Option<String>,
    /// None means all layers.
    pub layer: Option<u8>,
    pub shape: Shape,
    pub at: Point,
}

impl CopperItem {
    pub fn shares_layer(&self, other: &CopperItem) -> bool {
        match (self.layer, other.layer) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        }
    }

    pub fn element(&self) -> ElementId {
        match self.kind {
            ItemKind::Pad { instance, .. } => instance,
            ItemKind::Track(id) | ItemKind::Via(id) | ItemKind::Drawing(id) => id,
        }
    }
}

/// The area of a pad in convex pieces; the first one holds its middle.
pub fn pad_shapes(pad: &ResolvedPad) -> Vec<Shape> {
    // What matters about a bare hole is the hole itself.
    if let (false, Some(hole)) = (pad.plated, pad.hole()) {
        return vec![hole];
    }
    let mut shapes = vec![pad.area()];
    for polygon in pad.extra_on_board() {
        shapes.extend(polygon_pieces(&polygon));
    }
    shapes
}

/// Text or a graphic in copper, as the board is made: text as strokes, a
/// graphic as filled areas, both mirrored on the bottom like on silkscreen.
#[derive(Debug, Clone, PartialEq)]
pub struct CopperDrawing {
    pub id: ElementId,
    pub layer: u8,
    /// Strokes of text: capsules with the letter width.
    pub strokes: Vec<Shape>,
    /// Areas of a graphic: per piece the outer contour, then its holes.
    pub areas: Vec<Vec<Vec<[f64; 2]>>>,
}

impl CopperDrawing {
    /// Whether a point lies in the filled area of the graphic.
    pub fn covers(&self, p: (f64, f64)) -> bool {
        self.areas.iter().any(|area| in_polygons(p, area))
    }

    /// Edges of the graphic as lines without width, for distances.
    pub fn edges(&self) -> impl Iterator<Item = Shape> + '_ {
        self.areas.iter().flatten().flat_map(|contour| {
            (0..contour.len()).map(move |i| {
                let (a, b) = (contour[i], contour[(i + 1) % contour.len()]);
                Shape::Capsule {
                    a: (a[0], a[1]),
                    b: (b[0], b[1]),
                    r: 0.0,
                }
            })
        })
    }

    /// (min x, min y, max x, max y) of everything.
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        let mut bounds = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        let mut grow = |(x0, y0, x1, y1): (f64, f64, f64, f64)| {
            bounds = (
                bounds.0.min(x0),
                bounds.1.min(y0),
                bounds.2.max(x1),
                bounds.3.max(y1),
            );
        };
        for stroke in &self.strokes {
            grow(stroke.bounds());
        }
        for p in self.areas.iter().flatten().flatten() {
            grow((p[0], p[1], p[0], p[1]));
        }
        bounds
    }
}

/// The middle of a graphic from left to right, about which it is mirrored.
pub fn mirror_axis(shapes: &[Vec<Vec<Point>>]) -> i64 {
    let xs = shapes.iter().flatten().flatten().map(|p| p.x);
    let (min, max) = xs.fold((i64::MAX, i64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
    if min > max {
        0
    } else {
        min + (max - min) / 2
    }
}

/// All text and graphics in copper, with their real geometry.
pub fn copper_drawings(board: &Board) -> Vec<CopperDrawing> {
    let mut out = Vec::new();
    for drawing in board.drawings.iter() {
        let Some(layer) = drawing.layer.copper_layer(board.copper_layers) else {
            continue;
        };
        let mirrored = drawing.layer.is_bottom();
        let mut copper = CopperDrawing {
            id: drawing.id,
            layer,
            strokes: Vec::new(),
            areas: Vec::new(),
        };
        match &drawing.shape {
            DrawShape::Text { at, text, height } => {
                copper.strokes = crate::font::text_strokes(text, *at, *height, mirrored)
                    .into_iter()
                    .map(|(a, b)| Shape::track(a, b, drawing.width))
                    .collect();
            }
            DrawShape::Graphic { shapes } => {
                let axis = mirror_axis(shapes) as f64;
                copper.areas = shapes
                    .iter()
                    .map(|shape| {
                        shape
                            .iter()
                            .map(|contour| {
                                contour
                                    .iter()
                                    .map(|p| {
                                        let x = p.x as f64;
                                        [if mirrored { 2.0 * axis - x } else { x }, p.y as f64]
                                    })
                                    .collect()
                            })
                            .collect()
                    })
                    .collect();
            }
            // Other shapes are refused on copper by the editor.
            _ => continue,
        }
        out.push(copper);
    }
    out
}

/// All copper of a board apart from zones.
pub fn copper_items(board: &Board, pads: &[ResolvedPad]) -> Vec<CopperItem> {
    let mut items = Vec::with_capacity(pads.len() + board.tracks.len() + board.vias.len());
    for (pad_index, pad) in pads.iter().enumerate() {
        if !pad.plated {
            continue; // A bare mounting hole carries no copper.
        }
        // A composed pad is several items of the same kind.
        for shape in pad_shapes(pad) {
            items.push(CopperItem {
                kind: ItemKind::Pad {
                    instance: pad.instance,
                    pad: pad_index,
                },
                net: pad.net.clone(),
                layer: pad.layer,
                shape,
                at: pad.at,
            });
        }
    }
    for track in board.tracks.iter() {
        items.push(CopperItem {
            kind: ItemKind::Track(track.id),
            net: Some(track.net.clone()),
            layer: Some(track.layer),
            shape: Shape::track(track.a, track.b, track.width),
            at: track.a,
        });
    }
    for via in board.vias.iter() {
        items.push(CopperItem {
            kind: ItemKind::Via(via.id),
            net: Some(via.net.clone()),
            layer: None,
            shape: Shape::circle(via.at, via.diameter),
            at: via.at,
        });
    }
    // Copper drawings as their strokes and outline edges; what lies wholly
    // inside a graphic is found with `CopperDrawing::covers`.
    for drawing in copper_drawings(board) {
        let pieces = drawing.strokes.iter().copied().chain(drawing.edges());
        for shape in pieces {
            let (cx, cy) = shape.center();
            items.push(CopperItem {
                kind: ItemKind::Drawing(drawing.id),
                net: None,
                layer: Some(drawing.layer),
                shape,
                at: Point::new(cx.round() as i64, cy.round() as i64),
            });
        }
    }
    items
}

/// A missing connection, shown as a straight line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Airwire {
    pub net: String,
    pub a: Point,
    pub b: Point,
}

#[derive(Debug, Clone)]
pub struct CopperAnalysis {
    pub items: Vec<CopperItem>,
    pub fills: Vec<ZoneFill>,
    pub airwires: Vec<Airwire>,
    /// Sum of track lengths per net, in nanometres.
    pub net_lengths: BTreeMap<String, i64>,
}

struct UnionFind(Vec<usize>);

impl UnionFind {
    fn find(&mut self, mut a: usize) -> usize {
        while self.0[a] != a {
            self.0[a] = self.0[self.0[a]];
            a = self.0[a];
        }
        a
    }

    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[a.max(b)] = a.min(b);
        }
    }
}

/// Finds connected copper per net and the connections that are still missing.
pub fn analyze(board: &Board) -> CopperAnalysis {
    let pads = board.resolved_pads();
    let items = copper_items(board, &pads);
    let fills = fill_zones(board);

    let mut groups = UnionFind((0..items.len()).collect());
    let mut grid = Grid::new(GRID_CELL);
    for (index, item) in items.iter().enumerate() {
        grid.insert(index, item.shape.bounds());
    }
    for (index, item) in items.iter().enumerate() {
        if index > 0
            && matches!(item.kind, ItemKind::Pad { .. })
            && items[index - 1].kind == item.kind
        {
            groups.union(index - 1, index);
        }
        if item.net.is_none() {
            continue;
        }
        for other in grid.query(item.shape.bounds()) {
            if other <= index {
                continue;
            }
            let candidate = &items[other];
            if candidate.net == item.net
                && item.shares_layer(candidate)
                && item.shape.gap(&candidate.shape) <= 0.0
            {
                groups.union(index, other);
            }
        }
    }

    // Zones join everything of their net that touches them: a track that
    // ends inside a zone is joined, even if its middle lies outside.
    for fill in &fills {
        for shape in &fill.shapes {
            let contours: Vec<Vec<[f64; 2]>> = shape
                .iter()
                .map(|contour| contour.iter().map(|p| [p.x as f64, p.y as f64]).collect())
                .collect();
            let mut edges = Grid::new(GRID_CELL);
            let mut edge_list = Vec::new();
            for contour in shape {
                for (i, &a) in contour.iter().enumerate() {
                    let b = contour[(i + 1) % contour.len()];
                    let edge = Shape::track(a, b, 0);
                    edges.insert(edge_list.len(), edge.bounds());
                    edge_list.push(edge);
                }
            }
            let touches = |item: &CopperItem| {
                in_polygons(item.shape.center(), &contours)
                    || edges
                        .query(item.shape.bounds())
                        .into_iter()
                        .any(|edge| item.shape.gap(&edge_list[edge]) <= 0.0)
            };
            let mut first = None;
            for (index, item) in items.iter().enumerate() {
                let on_layer = item.layer.is_none_or(|layer| layer == fill.layer);
                if on_layer && item.net.as_deref() == Some(fill.net.as_str()) && touches(item) {
                    match first {
                        None => first = Some(index),
                        Some(anchor) => groups.union(anchor, index),
                    }
                }
            }
        }
    }

    let mut by_net: BTreeMap<&str, HashMap<usize, Vec<Point>>> = BTreeMap::new();
    for (index, item) in items.iter().enumerate() {
        let Some(net) = item.net.as_deref() else {
            continue;
        };
        let root = groups.find(index);
        let points = by_net.entry(net).or_default().entry(root).or_default();
        points.push(item.at);
        if let ItemKind::Track(id) = item.kind {
            if let Some(track) = board.tracks.iter().find(|t| t.id == id) {
                points.push(track.b);
            }
        }
    }

    let mut airwires = Vec::new();
    for (net, clusters) in &by_net {
        airwires.extend(connect_clusters(net, clusters.values().collect()));
    }

    let mut net_lengths: BTreeMap<String, i64> = BTreeMap::new();
    for track in board.tracks.iter() {
        let length = ((track.b.x - track.a.x) as f64).hypot((track.b.y - track.a.y) as f64);
        *net_lengths.entry(track.net.clone()).or_default() += length.round() as i64;
    }

    CopperAnalysis {
        items,
        fills,
        airwires,
        net_lengths,
    }
}

/// Minimal spanning connection between clusters, nearest points first.
fn connect_clusters(net: &str, mut clusters: Vec<&Vec<Point>>) -> Vec<Airwire> {
    let mut wires = Vec::new();
    if clusters.len() < 2 {
        return wires;
    }
    // Stable result, independent of hash order.
    clusters.sort_by_key(|points| points.iter().min().copied());
    let mut connected: Vec<Point> = clusters.remove(0).clone();
    while !clusters.is_empty() {
        let mut best: Option<(f64, usize, Point, Point)> = None;
        for (index, cluster) in clusters.iter().enumerate() {
            for b in cluster.iter() {
                for a in &connected {
                    let distance = ((a.x - b.x) as f64).hypot((a.y - b.y) as f64);
                    if best.as_ref().is_none_or(|current| distance < current.0) {
                        best = Some((distance, index, *a, *b));
                    }
                }
            }
        }
        let Some((_, index, a, b)) = best else {
            break;
        };
        wires.push(Airwire {
            net: net.to_owned(),
            a,
            b,
        });
        connected.extend(clusters.remove(index).iter().copied());
    }
    wires
}
