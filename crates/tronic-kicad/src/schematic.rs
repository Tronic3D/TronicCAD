//! KiCad schematics (`.kicad_sch`) to a TronicCAD schematic.
//!
//! The files are only read. Sub-sheets used more than once become a sheet of
//! their own for each use, with the references of that use. Parts of several
//! units keep them where they are. Where the units of a part do not fit
//! together, such as with a changed copy of the symbol for one of them, the
//! part becomes one symbol beside the sheet, its pins joined to their wires by
//! labels, so that no connection is lost.
//! What is left out or changed is counted in the notes.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tronic_schematic::{
    geometry::place, Component, ElementId, Label, LabelKind, Marker, PinDef, PinKind, Point,
    Rotation, Schematic, Segment, Sheet, SheetInstance, SheetPort, SymbolKind,
};

use crate::sexpr::Sexpr;
use crate::symbols::{import_library, Doubled, ImportedSymbol, SymbolSource};
use crate::KicadError;

/// Deepest sheet nesting followed; deeper means a loop in the files.
const MAX_SHEET_DEPTH: usize = 16;
const MAX_SHEETS: usize = 500;

fn nm(mm: f64) -> i64 {
    (mm * 1_000_000.0).round() as i64
}

fn point(item: &Sexpr) -> Option<Point> {
    Some(Point::new(nm(item.number(0)?), nm(item.number(1)?)))
}

/// KiCad writes some characters in names as words in braces, such as
/// "VPP{slash}MCLR" for "VPP/MCLR". Names must match in plain form.
pub fn unescape(name: &str) -> String {
    const WORDS: [(&str, &str); 11] = [
        ("{slash}", "/"),
        ("{backslash}", "\\"),
        ("{lt}", "<"),
        ("{gt}", ">"),
        ("{colon}", ":"),
        ("{dblquote}", "\""),
        ("{quote}", "'"),
        ("{space}", " "),
        ("{tab}", "\t"),
        ("{return}", "\n"),
        ("{brace}", "{"),
    ];
    let mut plain = name.to_owned();
    for (word, character) in WORDS {
        plain = plain.replace(word, character);
    }
    plain
}

/// Where the members of a group bus name begin. Braces after `_`, `^` or `~`
/// are KiCad's text markup (subscript, superscript, overbar), as in
/// `I2C_{SYS}{I2C}`, and are part of the name.
fn group_brace(name: &str) -> Option<usize> {
    let mut markup = 0usize;
    let mut previous = None;
    for (index, c) in name.char_indices() {
        match c {
            '{' if matches!(previous, Some('_' | '^' | '~')) || markup > 0 => markup += 1,
            '{' => return name.ends_with('}').then_some(index),
            '}' => markup = markup.saturating_sub(1),
            _ => {}
        }
        previous = Some(c);
    }
    None
}

/// The members written inside a group bus, such as `SCL, SDA`, `D5 D6 D[9..13]`
/// or `~{RESET}, SWDIO`: separated by commas or spaces outside braces, with
/// vector ranges spelled out.
fn group_members(inner: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    for c in inner.chars() {
        match c {
            '{' => {
                depth += 1;
                current.push(c);
            }
            '}' => {
                depth = depth.saturating_sub(1);
                current.push(c);
            }
            ',' | ' ' | '\t' if depth == 0 => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(c),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
        .into_iter()
        .flat_map(|token| match vector_members(&token) {
            Some(members) => members,
            None => vec![token],
        })
        .collect()
}

/// `A[0..3]` as A0, A1, A2, A3.
fn vector_members(name: &str) -> Option<Vec<String>> {
    let (base, range) = vector_range(name)?;
    Some(range.into_iter().map(|i| format!("{base}{i}")).collect())
}

/// `A[0..3]` as ("A", [0, 1, 2, 3]).
fn vector_range(name: &str) -> Option<(String, Vec<u32>)> {
    let open = name.find('[')?;
    let (start, end) = name.get(open + 1..)?.strip_suffix(']')?.split_once("..")?;
    let (start, end): (u32, u32) = (start.parse().ok()?, end.parse().ok()?);
    let base = &name[..open];
    if base.is_empty() || start.abs_diff(end) >= 1024 {
        return None;
    }
    let range: Vec<u32> = if start <= end {
        (start..=end).collect()
    } else {
        (end..=start).rev().collect()
    };
    Some((base.to_owned(), range))
}

/// KiCad turns counter-clockwise on screen, TronicCAD clockwise.
fn rotation(angle: f64) -> Rotation {
    match angle.rem_euclid(360.0).round() as i64 {
        90 => Rotation::R270,
        180 => Rotation::R180,
        270 => Rotation::R90,
        _ => Rotation::R0,
    }
}

fn add_quarter_turns(rotation: Rotation, half_turn: bool) -> Rotation {
    if !half_turn {
        return rotation;
    }
    match rotation {
        Rotation::R0 => Rotation::R180,
        Rotation::R90 => Rotation::R270,
        Rotation::R180 => Rotation::R0,
        Rotation::R270 => Rotation::R90,
    }
}

/// What the import did, for the report: keys the interface translates, with counts.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Notes(pub BTreeMap<String, usize>);

impl Notes {
    pub(crate) fn add(&mut self, key: &str) {
        *self.0.entry(key.to_owned()).or_default() += 1;
    }
}

#[derive(Debug)]
pub struct SchematicImport {
    pub schematic: Schematic,
    pub notes: Notes,
    /// Every file that was read.
    pub files: Vec<PathBuf>,
}

/// The members of a bus name: the vector base, if it is a vector bus, and
/// each member as (what it is matched by, net name).
type BusMembers = (Option<String>, Vec<(String, String)>);

/// A placed unit of a part, remembered until all sheets are read.
struct UnitUse {
    sheet: ElementId,
    /// The symbol this unit is drawn with: the units of one part may come
    /// from changed copies of its symbol, each with its own drawing.
    symbol: String,
    unit: u32,
    /// Drawn in the De Morgan form.
    second: bool,
    at: Point,
    rotation: Rotation,
    mirror: bool,
}

struct Builder {
    doc: Schematic,
    notes: Notes,
    files: Vec<PathBuf>,
    symbols: HashMap<String, ImportedSymbol>,
    /// Parts of several units: their uses by reference, with symbol and value.
    unit_uses: BTreeMap<String, (String, String, Option<String>, Vec<UnitUse>)>,
    /// Slanted wires and buses, (sheet, start, end, bus), drawn last.
    slanted: Vec<(ElementId, Point, Point, bool)>,
    /// KiCad bus aliases: name to member names.
    aliases: HashMap<String, Vec<String>>,
}

impl Builder {
    /// KiCad joins a label or a pin anywhere along a wire, TronicCAD at its
    /// ends. Wires are cut where a label or pin sits on them.
    fn split_wires(&mut self) {
        let symbols = self.doc.symbols.clone();
        for index in 0..self.doc.sheets.len() {
            let sheet = &self.doc.sheets[index];
            let mut points: Vec<Point> = sheet.labels.iter().map(|label| label.at).collect();
            for component in &sheet.components {
                if let Some(symbol) = symbols.get(&component.symbol) {
                    points.extend(symbol.pins_of(component).iter().map(|pin| {
                        place(pin.at, component.at, component.rotation, component.mirror)
                    }));
                }
            }
            let mut wires = sheet.wires.clone();
            let mut cut = 0;
            for point in points {
                let Some(position) = wires
                    .iter()
                    .position(|wire| wire.contains(point) && wire.a != point && wire.b != point)
                else {
                    continue;
                };
                let wire = wires.remove(position);
                let id = self.doc.next_id;
                self.doc.next_id += 1;
                wires.push(Segment {
                    id: wire.id,
                    a: wire.a,
                    b: point,
                });
                wires.push(Segment {
                    id,
                    a: point,
                    b: wire.b,
                });
                cut += 1;
            }
            if cut > 0 {
                for _ in 0..cut {
                    self.notes.add("wireSplit");
                }
                Arc::make_mut(&mut self.doc.sheets[index]).wires = wires;
            }
        }
    }

    /// The members of a group bus name such as `ETH_C{ETH}` or `{SDA SCL}`,
    /// as (prefix, members), with the members of a bus alias looked up.
    fn group_bus(&self, name: &str) -> Option<(String, Vec<String>)> {
        let open = group_brace(name)?;
        let inner = name.get(open + 1..)?.strip_suffix('}')?;
        let prefix = name[..open].to_owned();
        let members = match self.aliases.get(inner.trim()) {
            // An alias may list ranges such as `DQ[31..0]`.
            Some(members) => members
                .iter()
                .flat_map(|member| vector_members(member).unwrap_or_else(|| vec![member.clone()]))
                .collect(),
            None => group_members(inner),
        };
        (!members.is_empty()).then_some((prefix, members))
    }

    /// The members of a bus name as (what they are matched by, net name),
    /// with the base name for a vector bus. Group members match by name,
    /// vector members by their place in the range: KiCad joins
    /// `USERIO.IO[8..15]` with `OUT[0..7]` as IO8 to OUT0.
    fn bus_members(&self, name: &str) -> Option<BusMembers> {
        if let Some((prefix, members)) = self.group_bus(name) {
            let members = members
                .into_iter()
                .map(|member| {
                    let net = if prefix.is_empty() {
                        member.clone()
                    } else {
                        format!("{prefix}.{member}")
                    };
                    (member, net)
                })
                .collect();
            return Some((None, members));
        }
        let (base, range) = vector_range(name)?;
        let members = range
            .into_iter()
            .enumerate()
            .map(|(place, i)| (format!("#{place}"), format!("{base}{i}")))
            .collect();
        Some((Some(base), members))
    }

    /// KiCad joins, on one run of bus, the members of group buses by name
    /// (`ETH_PI.TRD0_N` with `ETH_C.TRD0_N` in the sheet behind the port
    /// `ETH_C{ETH}`) and those of differently named vector buses by place
    /// in the range. TronicCAD has neither rule, so each such joined member
    /// is tied to one global name: the member's name on the highest sheet
    /// where it is written.
    fn join_bus_members(&mut self) {
        // (sheet, name): sheet 0 for global names.
        type Key = (ElementId, String);
        let mut parent: HashMap<Key, Key> = HashMap::new();
        fn find(parent: &mut HashMap<Key, Key>, key: &Key) -> Key {
            let mut root = key.clone();
            while let Some(next) = parent.get(&root) {
                if *next == root {
                    break;
                }
                root = next.clone();
            }
            parent.insert(key.clone(), root.clone());
            root
        }
        let mut rename_ports: Vec<(ElementId, usize)> = Vec::new();
        let member_key = |sheet: ElementId, kind: LabelKind, net: &str| {
            (
                if kind == LabelKind::Global { 0 } else { sheet },
                net.to_owned(),
            )
        };
        for sheet in &self.doc.sheets {
            // Runs of bus: segments that touch.
            let buses = &sheet.buses;
            let mut run: Vec<usize> = (0..buses.len()).collect();
            let top = |run: &mut Vec<usize>, mut i: usize| {
                while run[i] != i {
                    run[i] = run[run[i]];
                    i = run[i];
                }
                i
            };
            for i in 0..buses.len() {
                for j in i + 1..buses.len() {
                    let (a, b) = (buses[i], buses[j]);
                    if a.contains(b.a) || a.contains(b.b) || b.contains(a.a) || b.contains(a.b) {
                        let (ri, rj) = (top(&mut run, i), top(&mut run, j));
                        run[ri] = rj;
                    }
                }
            }
            // What hangs on each run: (match, key, vector base, port).
            // The port is set for the name a port gives on this sheet.
            type Entry = (String, Key, Option<String>, Option<(ElementId, usize)>);
            let mut port_on_run: HashMap<usize, Vec<(ElementId, usize)>> = HashMap::new();
            let mut labelled: std::collections::HashSet<usize> = std::collections::HashSet::new();
            let mut on_run: HashMap<usize, Vec<Entry>> = HashMap::new();
            let run_at = |run: &mut Vec<usize>, p: Point| {
                buses
                    .iter()
                    .position(|s| s.contains(p))
                    .map(|i| top(run, i))
            };
            for label in &sheet.labels {
                let Some((base, members)) = self.bus_members(&label.name) else {
                    continue;
                };
                let Some(r) = run_at(&mut run, label.at) else {
                    continue;
                };
                labelled.insert(r);
                for (matched, net) in members {
                    let key = member_key(sheet.id, label.kind, &net);
                    on_run
                        .entry(r)
                        .or_default()
                        .push((matched, key, base.clone(), None));
                }
            }
            for instance in &sheet.instances {
                for (index, port) in instance.ports.iter().enumerate() {
                    let Some((base, members)) = self.bus_members(&port.name) else {
                        continue;
                    };
                    let Some(r) = run_at(&mut run, instance.at.offset(port.at)) else {
                        continue;
                    };
                    if base.is_some() {
                        port_on_run.entry(r).or_default().push((instance.id, index));
                    }
                    // The port names its members in the sheet behind it, and
                    // on this sheet when no label names the run.
                    for (matched, net) in members {
                        let entries = on_run.entry(r).or_default();
                        let behind = member_key(instance.sheet, LabelKind::Local, &net);
                        entries.push((matched.clone(), behind, base.clone(), None));
                        let here = member_key(sheet.id, LabelKind::Local, &net);
                        entries.push((matched, here, base.clone(), Some((instance.id, index))));
                    }
                }
            }
            for (r, mut entries) in on_run {
                // A label names the run; then a port's own names do not count
                // on this sheet: KiCad joins by name only through labels.
                if labelled.contains(&r) {
                    entries.retain(|(_, _, _, port)| port.is_none());
                }
                // Vector buses whose members have the same names in the same
                // places TronicCAD joins itself; only runs where a place
                // carries different names, such as IO[8..15] on a port
                // IO[0..7], need the rule by place.
                let mut names_at: HashMap<&str, std::collections::HashSet<&str>> = HashMap::new();
                for (place, key, base, _) in &entries {
                    if base.is_some() {
                        names_at.entry(place).or_default().insert(key.1.as_str());
                    }
                }
                if names_at.values().all(|names| names.len() < 2) {
                    entries.retain(|(_, _, base, _)| base.is_none());
                } else {
                    // TronicCAD would also join such a port by its own name with
                    // every port of that name on this sheet; it gets a name of
                    // its own, and the members are joined here instead.
                    rename_ports.extend(port_on_run.remove(&r).unwrap_or_default());
                }
                let mut first: HashMap<&str, &Key> = HashMap::new();
                for (member, key, _, _) in &entries {
                    match first.get(member.as_str()) {
                        Some(other) => {
                            let (a, b) = (find(&mut parent, other), find(&mut parent, key));
                            parent.insert(a, b);
                        }
                        None => {
                            find(&mut parent, key);
                            first.insert(member, key);
                        }
                    }
                }
            }
        }
        // Classes of more than one name get one global name.
        let keys: Vec<Key> = parent.keys().cloned().collect();
        let mut classes: HashMap<Key, Vec<Key>> = HashMap::new();
        for key in keys {
            let root = find(&mut parent, &key);
            classes.entry(root).or_default().push(key);
        }
        let depth = |doc: &Schematic, mut sheet: ElementId| {
            let mut level = 0;
            while let Some(up) = doc
                .sheets
                .iter()
                .find(|s| s.id == sheet)
                .and_then(|s| s.parent)
            {
                sheet = up;
                level += 1;
            }
            level
        };
        let sheet_name = |doc: &Schematic, sheet: ElementId| {
            doc.sheets
                .iter()
                .find(|s| s.id == sheet)
                .map(|s| s.name.clone())
                .unwrap_or_default()
        };
        let mut taken: std::collections::HashSet<String> = self
            .doc
            .sheets
            .iter()
            .flat_map(|s| s.labels.iter())
            .filter(|l| l.kind == LabelKind::Global)
            .map(|l| l.name.clone())
            .collect();
        // Names that are on a sheet as a label.
        let present: std::collections::HashSet<Key> = self
            .doc
            .sheets
            .iter()
            .flat_map(|s| {
                s.labels.iter().map(move |l| {
                    let scope = if l.kind == LabelKind::Global { 0 } else { s.id };
                    (scope, l.name.clone())
                })
            })
            .collect();
        let mut rename: HashMap<Key, String> = HashMap::new();
        let mut classes: Vec<Vec<Key>> = classes.into_values().filter(|c| c.len() > 1).collect();
        classes.iter_mut().for_each(|c| c.sort());
        classes.sort();
        for class in classes {
            let Some(top) = class.iter().min_by_key(|key| {
                let (sheet, name) = key;
                (
                    !present.contains(*key),
                    *sheet != 0,
                    depth(&self.doc, *sheet),
                    name.clone(),
                )
            }) else {
                continue;
            };
            let base = if top.0 == 0 {
                top.1.clone()
            } else {
                format!("/{}/{}", sheet_name(&self.doc, top.0), top.1)
            };
            let mut name = base.clone();
            let mut n = 2;
            while !(top.0 == 0 && name == base) && taken.contains(&name) {
                name = format!("{base}_{n}");
                n += 1;
            }
            taken.insert(name.clone());
            for key in class {
                rename.insert(key, name.clone());
            }
        }
        // Each member name is tied to the joined global name at a free point
        // right of its sheet: its own label and the global one, one on the
        // other. The member's labels stay as they are, so that TronicCAD still
        // joins vector buses through ports by them.
        const MARGIN: i64 = 50_800_000;
        const STEP: i64 = 2_540_000;
        let mut ties: Vec<(Key, String)> = rename.into_iter().collect();
        ties.sort();
        let mut cursor: HashMap<ElementId, (i64, i64)> = HashMap::new();
        for ((sheet, member), name) in ties {
            if sheet == 0 && member == name {
                continue;
            }
            let on = if sheet == 0 { 1 } else { sheet };
            let (edge, top) = self.sheet_extent(on);
            let (x, y) = cursor.entry(on).or_insert((
                (edge + MARGIN).div_euclid(STEP) * STEP,
                top.div_euclid(STEP) * STEP,
            ));
            let at = Point::new(*x, *y);
            *y += STEP;
            let kind = if sheet == 0 {
                LabelKind::Global
            } else {
                LabelKind::Local
            };
            for (name, kind) in [(member, kind), (name, LabelKind::Global)] {
                let id = self.next_id();
                self.sheet_mut(on).labels.push(Label {
                    id,
                    at,
                    name,
                    kind,
                    rotation: Rotation::R0,
                });
            }
            self.notes.add("busMemberJoined");
        }
        for (instance_id, index) in rename_ports {
            for position in 0..self.doc.sheets.len() {
                if !self.doc.sheets[position]
                    .instances
                    .iter()
                    .any(|i| i.id == instance_id)
                {
                    continue;
                }
                let sheet = Arc::make_mut(&mut self.doc.sheets[position]);
                if let Some(port) = sheet
                    .instances
                    .iter_mut()
                    .find(|i| i.id == instance_id)
                    .and_then(|i| i.ports.get_mut(index))
                {
                    port.name = port.name.replacen('[', &format!("@{instance_id}["), 1);
                }
            }
        }
    }

    /// KiCad joins a local label with a power net of the same name on its
    /// sheet. TronicCAD joins power nets with global labels, so such a label
    /// becomes global.
    fn labels_on_power_nets(&mut self) {
        for index in 0..self.doc.sheets.len() {
            let sheet = &self.doc.sheets[index];
            let power: std::collections::HashSet<&str> = sheet
                .components
                .iter()
                .filter(|component| {
                    self.doc
                        .symbols
                        .get(&component.symbol)
                        .is_some_and(|symbol| symbol.kind == SymbolKind::SupplyPort)
                })
                .map(|component| component.value.as_str())
                .collect();
            let changed: Vec<usize> = sheet
                .labels
                .iter()
                .enumerate()
                .filter(|(_, label)| {
                    label.kind == LabelKind::Local && power.contains(label.name.as_str())
                })
                .map(|(position, _)| position)
                .collect();
            if changed.is_empty() {
                continue;
            }
            let sheet = Arc::make_mut(&mut self.doc.sheets[index]);
            for position in changed {
                sheet.labels[position].kind = LabelKind::Global;
                self.notes.add("labelOnPowerNet");
            }
        }
    }

    fn next_id(&mut self) -> ElementId {
        let id = self.doc.next_id;
        self.doc.next_id += 1;
        id
    }

    fn sheet_mut(&mut self, id: ElementId) -> &mut Sheet {
        let index = self
            .doc
            .sheets
            .iter()
            .position(|sheet| sheet.id == id)
            .unwrap_or(0);
        Arc::make_mut(&mut self.doc.sheets[index])
    }

    fn read(&mut self, path: &Path) -> Result<Sexpr, KicadError> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| KicadError::Io(format!("{}: {error}", path.display())))?;
        let tree = crate::sexpr::parse(&text)
            .map_err(|error| KicadError::Parse(format!("{}: {error}", path.display())))?;
        if tree.head() != Some("kicad_sch") {
            return Err(KicadError::Parse(format!(
                "{}: not a KiCad schematic",
                path.display()
            )));
        }
        self.files.push(path.to_path_buf());
        // Each file brings the symbols it uses.
        if let Some(library) = tree.child("lib_symbols") {
            let imported = import_library(
                library,
                &SymbolSource {
                    library: "project",
                    source: "KiCad project",
                    license: "From the imported project",
                },
            );
            for symbol in imported.symbols {
                self.symbols
                    .entry(symbol.symbol.name.clone())
                    .or_insert(symbol);
            }
            for _ in imported.skipped {
                self.notes.add("symbolUnreadable");
            }
        }
        Ok(tree)
    }

    fn wire(&mut self, sheet: ElementId, item: &Sexpr, bus: bool) {
        let points: Vec<Point> = item
            .child("pts")
            .map(|pts| pts.children("xy").filter_map(point).collect())
            .unwrap_or_default();
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a == b {
                continue;
            }
            if a.x != b.x && a.y != b.y {
                // TronicCAD draws wires straight. The corners are chosen once
                // everything else is on the sheet, so that they touch nothing.
                self.notes.add("slantedWire");
                self.slanted.push((sheet, a, b, bus));
                continue;
            }
            self.push_segment(sheet, a, b, bus);
        }
    }

    fn push_segment(&mut self, sheet: ElementId, a: Point, b: Point, bus: bool) {
        let id = self.next_id();
        let segment = Segment { id, a, b };
        let target = self.sheet_mut(sheet);
        if bus {
            target.buses.push(segment);
        } else {
            target.wires.push(segment);
        }
    }

    /// Every point where something connects on a sheet.
    fn connection_points(&self, sheet: &Sheet) -> Vec<Point> {
        let mut points: Vec<Point> = Vec::new();
        for segment in sheet.wires.iter().chain(&sheet.buses) {
            points.extend([segment.a, segment.b]);
        }
        points.extend(sheet.labels.iter().map(|label| label.at));
        points.extend(sheet.junctions.iter().map(|marker| marker.at));
        points.extend(sheet.no_connects.iter().map(|marker| marker.at));
        for component in &sheet.components {
            points.extend(self.doc.pin_points(component));
        }
        for instance in &sheet.instances {
            points.extend(
                instance
                    .ports
                    .iter()
                    .map(|port| instance.at.offset(port.at)),
            );
        }
        points
    }

    /// Slanted wires become an L or a Z of straight pieces. The first shape
    /// whose new corners and pieces touch nothing but the wire's own ends is
    /// taken: a corner on another wire or pin would join two nets.
    fn route_slanted(&mut self) {
        let slanted = std::mem::take(&mut self.slanted);
        for (sheet_id, a, b, bus) in slanted {
            let Some(sheet) = self.doc.sheets.iter().find(|s| s.id == sheet_id) else {
                continue;
            };
            let points = self.connection_points(sheet);
            let segments: Vec<Segment> = sheet.wires.iter().chain(&sheet.buses).copied().collect();
            let mut shapes: Vec<Vec<Point>> = vec![
                vec![a, Point::new(b.x, a.y), b],
                vec![a, Point::new(a.x, b.y), b],
            ];
            for (n, d) in [(1, 2), (1, 4), (3, 4)] {
                let x = a.x + (b.x - a.x) * n / d;
                shapes.push(vec![a, Point::new(x, a.y), Point::new(x, b.y), b]);
                let y = a.y + (b.y - a.y) * n / d;
                shapes.push(vec![a, Point::new(a.x, y), Point::new(b.x, y), b]);
            }
            let free = |shape: &Vec<Point>| {
                let corners_free = shape[1..shape.len() - 1].iter().all(|corner| {
                    !segments.iter().any(|s| s.contains(*corner)) && !points.contains(corner)
                });
                let pieces_free = shape.windows(2).all(|pair| {
                    let piece = Segment {
                        id: 0,
                        a: pair[0],
                        b: pair[1],
                    };
                    points
                        .iter()
                        .all(|p| *p == a || *p == b || !piece.contains(*p))
                });
                corners_free && pieces_free
            };
            let shape = match shapes.iter().position(free) {
                Some(index) => shapes.swap_remove(index),
                None => {
                    self.notes.add("slantedWireTouches");
                    shapes.swap_remove(0)
                }
            };
            for pair in shape.windows(2) {
                self.push_segment(sheet_id, pair[0], pair[1], bus);
            }
        }
    }

    fn label(&mut self, sheet: ElementId, item: &Sexpr, kind: LabelKind) {
        let (Some(name), Some(at)) = (item.arg(0), item.child("at")) else {
            return;
        };
        let Some(position) = point(at) else { return };
        let id = self.next_id();
        let label = Label {
            id,
            at: position,
            name: unescape(name),
            kind,
            rotation: rotation(at.number(2).unwrap_or(0.0)),
        };
        self.sheet_mut(sheet).labels.push(label);
    }

    /// The reference and unit of a placed symbol in this use of the sheet.
    fn reference(item: &Sexpr, path: &str) -> (Option<String>, Option<u32>) {
        let from_instances = item.child("instances").and_then(|instances| {
            instances
                .children("project")
                .flat_map(|project| project.children("path"))
                .find(|entry| entry.arg(0) == Some(path))
                .map(|entry| {
                    (
                        entry
                            .child("reference")
                            .and_then(|r| r.arg(0))
                            .map(str::to_owned),
                        entry
                            .child("unit")
                            .and_then(|u| u.number(0))
                            .map(|u| u as u32),
                    )
                })
        });
        let property = item
            .children("property")
            .find(|property| property.arg(0) == Some("Reference"))
            .and_then(|property| property.arg(1))
            .map(str::to_owned);
        match from_instances {
            Some((reference, unit)) => (reference.or(property), unit),
            None => (property, None),
        }
    }

    fn component(&mut self, sheet: ElementId, item: &Sexpr, path: &str) {
        // A symbol changed in the schematic only is stored under its own name.
        let Some(lib_id) = item
            .child("lib_name")
            .or_else(|| item.child("lib_id"))
            .and_then(|id| id.arg(0))
        else {
            return;
        };
        let Some(imported) = self.symbols.get(lib_id).cloned() else {
            self.notes.add("symbolMissing");
            return;
        };
        let Some(at) = item.child("at") else { return };
        let Some(position) = point(at) else { return };
        let angle = at.number(2).unwrap_or(0.0);
        // KiCad mirrors after turning, TronicCAD before: a mirrored part turns
        // the other way round. "y" flips left and right as TronicCAD does, "x"
        // flips up and down, which is the same plus half a turn.
        let (turn, mirror) = match item.child("mirror").and_then(|mirror| mirror.arg(0)) {
            Some("y") => (rotation(-angle), true),
            Some("x") => (add_quarter_turns(rotation(-angle), true), true),
            _ => (rotation(angle), false),
        };
        let property = |name: &str| {
            item.children("property")
                .find(|property| property.arg(0) == Some(name))
                .and_then(|property| property.arg(1))
                .filter(|value| !value.is_empty() && *value != "~")
        };
        let (reference, instance_unit) = Self::reference(item, path);
        let unit = instance_unit
            .or_else(|| {
                item.child("unit")
                    .and_then(|u| u.number(0))
                    .map(|u| u as u32)
            })
            .unwrap_or(1);
        let second = ["body_style", "convert"]
            .iter()
            .find_map(|name| item.child(name))
            .and_then(|style| style.number(0))
            == Some(2.0);
        let symbol_id = imported.symbol.id.clone();
        let value = property("Value")
            .unwrap_or(&imported.symbol.default_value)
            .to_owned();
        // A part marked "not on board" stays in the drawing but gets no
        // footprint, so that no update puts it on the board.
        let on_board = item.child("on_board").and_then(|flag| flag.arg(0)) != Some("no");
        let footprint = property("Footprint")
            .filter(|_| on_board)
            .map(|id| format!("kicad:{id}"));
        if !on_board && imported.symbol.kind != SymbolKind::SupplyPort {
            self.notes.add("notOnBoard");
        }
        let reference =
            reference.unwrap_or_else(|| format!("{}?", imported.symbol.reference_prefix));

        if !imported.units.is_empty() {
            let entry = self
                .unit_uses
                .entry(reference)
                .or_insert_with(|| (symbol_id, value, footprint, Vec::new()));
            entry.3.push(UnitUse {
                sheet,
                symbol: lib_id.to_owned(),
                unit,
                second,
                at: position,
                rotation: turn,
                mirror,
            });
            return;
        }
        if imported.symbol.kind == SymbolKind::SupplyPort {
            // Only a power input names a net in KiCad. PWR_FLAG and the like,
            // with an output, only tell the electrical check that a net is
            // driven; taken over, they would join every net they mark.
            if !imported
                .symbol
                .pins
                .iter()
                .all(|pin| pin.kind == PinKind::PowerIn)
            {
                self.notes.add("powerFlag");
                return;
            }
            self.notes.add("powerSymbol");
        }
        let id = self.next_id();
        self.doc
            .symbols
            .entry(symbol_id.clone())
            .or_insert_with(|| Arc::new(imported.symbol.clone()));
        // A symbol of one unit with a second drawing.
        let drawn = imported.symbol.units.first().filter(|_| second);
        let component = Component {
            reference_at: None,
            value_at: None,
            unit: drawn.map(|unit| unit.name.clone()),
            alternate: drawn.is_some(),
            id,
            symbol: symbol_id,
            reference,
            value,
            at: position,
            rotation: turn,
            mirror,
            footprint,
            datasheet: None,
            manufacturer: None,
            part_number: None,
        };
        let reference = component.reference.clone();
        let pins = imported.symbol.pins_of(&component).to_vec();
        self.sheet_mut(sheet).components.push(component);
        if drawn.is_some() {
            self.hidden_power_labels(sheet, &imported, &pins, position, turn, mirror);
            for single in &imported.singles {
                self.join_doubled(
                    sheet,
                    &reference,
                    &single.doubled_alternate,
                    position,
                    turn,
                    mirror,
                );
            }
            return;
        }
        // A power symbol names its net by its value alone. Its own invisible
        // pin keeps the library's name, such as "+1V8" on a symbol set to
        // "+12V": a label of that name would join two supplies.
        if imported.symbol.kind != SymbolKind::SupplyPort {
            self.hidden_power_labels(sheet, &imported, &pins, position, turn, mirror);
        }
        let doubled: Doubled = imported
            .stacked
            .iter()
            .filter_map(|stacked| {
                let kept = pins.iter().find(|pin| pin.number == stacked.number)?;
                (kept.at != stacked.at).then(|| (stacked.number.clone(), kept.at, stacked.at))
            })
            .collect();
        self.join_doubled(sheet, &reference, &doubled, position, turn, mirror);
    }

    /// Two places of one pin number are one pad: a pair of labels joins them.
    fn join_doubled(
        &mut self,
        sheet: ElementId,
        reference: &str,
        doubled: &Doubled,
        position: Point,
        turn: Rotation,
        mirror: bool,
    ) {
        for (number, kept, again) in doubled {
            for at in [*kept, *again] {
                let id = self.next_id();
                self.sheet_mut(sheet).labels.push(Label {
                    id,
                    at: place(at, position, turn, mirror),
                    name: format!("{reference}_{number}"),
                    kind: LabelKind::Local,
                    rotation: Rotation::R0,
                });
            }
            self.notes.add("stackedPin");
        }
    }

    /// A global label on each invisible power input, named like it: KiCad
    /// joins such pins to that net without a wire, TronicCAD by the label.
    fn hidden_power_labels(
        &mut self,
        sheet: ElementId,
        imported: &ImportedSymbol,
        pins: &[PinDef],
        at: Point,
        turn: Rotation,
        mirror: bool,
    ) {
        for (number, name) in &imported.hidden_power {
            let Some(pin) = pins.iter().find(|pin| &pin.number == number) else {
                continue;
            };
            self.notes.add("hiddenPowerPin");
            let id = self.next_id();
            let label = Label {
                id,
                at: place(pin.at, at, turn, mirror),
                name: unescape(name),
                kind: LabelKind::Global,
                rotation: Rotation::R0,
            };
            self.sheet_mut(sheet).labels.push(label);
        }
    }

    fn sheet_block(
        &mut self,
        sheet: ElementId,
        item: &Sexpr,
        directory: &Path,
        path: &str,
        depth: usize,
    ) -> Result<(), KicadError> {
        let property = |name: &str| {
            item.children("property")
                .find(|property| property.arg(0) == Some(name))
                .and_then(|property| property.arg(1))
        };
        let (Some(file), Some(at), Some(size)) = (
            property("Sheetfile").or_else(|| property("Sheet file")),
            item.child("at").and_then(point),
            item.child("size").and_then(point),
        ) else {
            self.notes.add("sheetUnreadable");
            return Ok(());
        };
        let name = property("Sheetname")
            .or_else(|| property("Sheet name"))
            .unwrap_or(file)
            .to_owned();
        let uuid = item
            .child("uuid")
            .and_then(|uuid| uuid.arg(0))
            .unwrap_or("");
        let ports = item
            .children("pin")
            .filter_map(|pin| {
                let position = pin.child("at").and_then(point)?;
                Some(SheetPort {
                    name: unescape(pin.arg(0)?),
                    at: Point::new(position.x - at.x, position.y - at.y),
                })
            })
            .collect();
        if depth >= MAX_SHEET_DEPTH || self.doc.sheets.len() >= MAX_SHEETS {
            return Err(KicadError::Unsupported(
                "sheets nested too deeply or too many".to_owned(),
            ));
        }
        // A sheet used several times gets a name for each use.
        let mut unique = name.clone();
        let mut n = 2;
        while self
            .doc
            .sheets
            .iter()
            .any(|existing| existing.name == unique)
        {
            unique = format!("{name} {n}");
            n += 1;
        }
        let child = self.next_id();
        self.doc.sheets.push(Arc::new(Sheet {
            id: child,
            name: unique,
            parent: Some(sheet),
            ..Sheet::default()
        }));
        let block = self.next_id();
        self.sheet_mut(sheet).instances.push(SheetInstance {
            id: block,
            sheet: child,
            at,
            size,
            ports,
        });
        let child_path = format!("{path}/{uuid}");
        self.sheet_file(child, &directory.join(file), &child_path, depth + 1)
    }

    fn sheet_file(
        &mut self,
        sheet: ElementId,
        path: &Path,
        instance: &str,
        depth: usize,
    ) -> Result<(), KicadError> {
        let tree = self.read(path)?;
        let directory = path.parent().map(Path::to_path_buf).unwrap_or_default();
        for item in tree.args() {
            match item.head() {
                Some("symbol") => self.component(sheet, item, instance),
                Some("wire") => self.wire(sheet, item, false),
                Some("bus") => self.wire(sheet, item, true),
                Some("junction") => {
                    if let Some(at) = item.child("at").and_then(point) {
                        let id = self.next_id();
                        self.sheet_mut(sheet).junctions.push(Marker { id, at });
                    }
                }
                Some("no_connect") => {
                    if let Some(at) = item.child("at").and_then(point) {
                        let id = self.next_id();
                        self.sheet_mut(sheet).no_connects.push(Marker { id, at });
                    }
                }
                Some("label") => self.label(sheet, item, LabelKind::Local),
                Some("global_label") => self.label(sheet, item, LabelKind::Global),
                Some("hierarchical_label") => self.label(sheet, item, LabelKind::Hierarchical),
                Some("sheet") => self.sheet_block(sheet, item, &directory, instance, depth)?,
                Some("bus_entry") => self.notes.add("busEntry"),
                Some("bus_alias") => {
                    if let Some(name) = item.arg(0) {
                        let members = item
                            .child("members")
                            .map(|m| {
                                m.args()
                                    .iter()
                                    .filter_map(|a| a.atom())
                                    .map(unescape)
                                    .collect()
                            })
                            .unwrap_or_default();
                        self.aliases.insert(name.to_owned(), members);
                    }
                }
                Some(
                    "text" | "text_box" | "polyline" | "rectangle" | "circle" | "arc" | "image"
                    | "table",
                ) => self.notes.add("drawing"),
                Some("netclass_flag" | "directive_label" | "rule_area") => {
                    self.notes.add("directive")
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The right edge and top of everything on a sheet.
    fn sheet_extent(&self, sheet: ElementId) -> (i64, i64) {
        let Some(sheet) = self.doc.sheets.iter().find(|s| s.id == sheet) else {
            return (0, 0);
        };
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        let mut add = |p: Point| {
            xs.push(p.x);
            ys.push(p.y);
        };
        // The pins too: a large symbol reaches far beyond its origin.
        for component in &sheet.components {
            add(component.at);
            for pin in self.doc.pin_points(component) {
                add(pin);
            }
        }
        for segment in sheet.wires.iter().chain(&sheet.buses) {
            add(segment.a);
            add(segment.b);
        }
        for label in &sheet.labels {
            add(label.at);
        }
        for block in &sheet.instances {
            add(block.at);
            add(Point::new(
                block.at.x + block.size.x,
                block.at.y + block.size.y,
            ));
        }
        (
            xs.into_iter().max().unwrap_or(0),
            ys.into_iter().min().unwrap_or(0),
        )
    }

    /// Places the units of a part one by one, where they are in KiCad. False,
    /// with nothing changed, if they do not make up one part here: a unit
    /// placed twice, or drawn with another copy of the symbol.
    fn place_units(
        &mut self,
        reference: &str,
        value: &str,
        footprint: Option<&String>,
        imported: &ImportedSymbol,
        placed: &[UnitUse],
    ) -> bool {
        let mut taken = std::collections::HashSet::new();
        let mut found = Vec::new();
        for use_ in placed {
            let same = self
                .symbols
                .get(&use_.symbol)
                .is_some_and(|s| s.symbol.id == imported.symbol.id);
            let Some(index) = imported.singles.iter().position(|s| s.unit == use_.unit) else {
                return false;
            };
            let Some(unit) = imported.symbol.units.get(index) else {
                return false;
            };
            if !same || !taken.insert(use_.unit) || (use_.second && unit.alternate.is_none()) {
                return false;
            }
            found.push((use_, unit, &imported.singles[index]));
        }
        self.doc
            .symbols
            .entry(imported.symbol.id.clone())
            .or_insert_with(|| Arc::new(imported.symbol.clone()));
        for (use_, unit, single) in found {
            let id = self.next_id();
            let component = Component {
                reference_at: None,
                value_at: None,
                unit: Some(unit.name.clone()),
                alternate: use_.second,
                id,
                symbol: imported.symbol.id.clone(),
                reference: reference.to_owned(),
                value: value.to_owned(),
                at: use_.at,
                rotation: use_.rotation,
                mirror: use_.mirror,
                footprint: footprint.cloned(),
                datasheet: None,
                manufacturer: None,
                part_number: None,
            };
            let pins = imported.symbol.pins_of(&component);
            self.sheet_mut(use_.sheet).components.push(component);
            self.hidden_power_labels(
                use_.sheet,
                imported,
                pins,
                use_.at,
                use_.rotation,
                use_.mirror,
            );
            let doubled = if use_.second {
                &single.doubled_alternate
            } else {
                &single.doubled
            };
            self.join_doubled(
                use_.sheet,
                reference,
                doubled,
                use_.at,
                use_.rotation,
                use_.mirror,
            );
        }
        true
    }

    /// Other parts of several units are drawn once, unturned, in a free area to the
    /// right of the sheet. Every pin of every unit is joined to its place in
    /// the KiCad drawing by a pair of labels: nothing can touch a wrong wire.
    fn join_units(&mut self) {
        const MARGIN: i64 = 25_400_000;
        const GAP: i64 = 10_160_000;
        const STEP: i64 = 2_540_000;
        let uses = std::mem::take(&mut self.unit_uses);
        let mut parking: HashMap<ElementId, (i64, i64)> = HashMap::new();
        for (reference, (symbol_id, value, footprint, mut placed)) in uses {
            let Some(imported) = self
                .symbols
                .values()
                .find(|s| s.symbol.id == symbol_id)
                .cloned()
            else {
                continue;
            };
            placed.sort_by_key(|use_| use_.unit);
            if self.place_units(&reference, &value, footprint.as_ref(), &imported, &placed) {
                continue;
            }
            let Some(carrier_sheet) = placed.first().map(|use_| use_.sheet) else {
                continue;
            };
            let (edge, top) = self.sheet_extent(carrier_sheet);
            let (park_x, cursor) = *parking.entry(carrier_sheet).or_insert((
                (edge + MARGIN).div_euclid(STEP) * STEP + STEP,
                top.div_euclid(STEP) * STEP,
            ));
            let pin_ys = imported.symbol.pins.iter().map(|pin| pin.at.y);
            let pin_xs = imported.symbol.pins.iter().map(|pin| pin.at.x);
            let (min_x, min_y, max_y) = (
                pin_xs.min().unwrap_or(0),
                pin_ys.clone().min().unwrap_or(0),
                pin_ys.max().unwrap_or(0),
            );
            let snap = |v: i64| v.div_euclid(STEP) * STEP;
            let at = Point::new(
                snap(park_x - min_x + 2 * STEP),
                snap(cursor - min_y + 2 * STEP),
            );
            parking.insert(carrier_sheet, (park_x, at.y + max_y + GAP));

            let id = self.next_id();
            self.doc
                .symbols
                .entry(symbol_id.clone())
                .or_insert_with(|| Arc::new(imported.symbol.clone()));
            self.sheet_mut(carrier_sheet).components.push(Component {
                reference_at: None,
                value_at: None,
                unit: None,
                alternate: false,
                id,
                symbol: symbol_id.clone(),
                reference: reference.clone(),
                value: value.clone(),
                at,
                rotation: Rotation::R0,
                mirror: false,
                footprint: footprint.clone(),
                datasheet: None,
                manufacturer: None,
                part_number: None,
            });
            self.notes.add("unitsParked");
            self.hidden_power_labels(
                carrier_sheet,
                &imported,
                &imported.symbol.pins,
                at,
                Rotation::R0,
                false,
            );
            let kind = if placed.iter().all(|use_| use_.sheet == carrier_sheet) {
                LabelKind::Local
            } else {
                LabelKind::Global
            };
            let mut joined = std::collections::HashSet::new();
            for use_ in &placed {
                // Where the pins of this unit are drawn comes from the copy of
                // the symbol it was placed with.
                let drawn_with = self
                    .symbols
                    .get(&use_.symbol)
                    .cloned()
                    .unwrap_or_else(|| imported.clone());
                let shift_of = |unit: Option<u32>| {
                    unit.and_then(|u| drawn_with.units.iter().find(|p| p.unit == u))
                        .map_or(0, |p| p.shift)
                };
                let in_unit: HashMap<&str, u32> = drawn_with
                    .units
                    .iter()
                    .flat_map(|unit| unit.pins.iter().map(move |pin| (pin.as_str(), unit.unit)))
                    .collect();
                // The kept pins, and the further pins of a number already there.
                let mut places: Vec<(String, Point, Option<u32>)> = drawn_with
                    .symbol
                    .pins
                    .iter()
                    .map(|pin| {
                        (
                            pin.number.clone(),
                            pin.at,
                            in_unit.get(pin.number.as_str()).copied(),
                        )
                    })
                    .collect();
                let first_stacked = places.len();
                places.extend(
                    drawn_with
                        .stacked
                        .iter()
                        .map(|s| (s.number.clone(), s.at, s.unit)),
                );
                for (index, (number, at_in_symbol, unit)) in places.into_iter().enumerate() {
                    // A pin belongs to one unit, or to all of them.
                    if unit.is_some_and(|u| u != use_.unit) {
                        continue;
                    }
                    let own = Point::new(at_in_symbol.x - shift_of(unit), at_in_symbol.y);
                    let name = format!("{reference}_{number}");
                    let id = self.next_id();
                    self.sheet_mut(use_.sheet).labels.push(Label {
                        id,
                        at: place(own, use_.at, use_.rotation, use_.mirror),
                        name: name.clone(),
                        kind,
                        rotation: Rotation::R0,
                    });
                    if index >= first_stacked {
                        self.notes.add("stackedPin");
                    }
                    if !joined.insert(number.clone()) {
                        continue;
                    }
                    // Its counterpart on the parked symbol.
                    let Some(parked) = imported.symbol.pins.iter().find(|pin| pin.number == number)
                    else {
                        continue;
                    };
                    let id = self.next_id();
                    self.sheet_mut(carrier_sheet).labels.push(Label {
                        id,
                        at: place(parked.at, at, Rotation::R0, false),
                        name,
                        kind,
                        rotation: Rotation::R0,
                    });
                }
            }
        }
    }
}

/// Reads a KiCad schematic with all its sub-sheets.
pub fn import_schematic(root: &Path) -> Result<SchematicImport, KicadError> {
    let mut builder = Builder {
        doc: Schematic {
            frame: None,
            next_id: 2,
            sheets: Vec::new(),
            symbols: BTreeMap::new(),
        },
        notes: Notes::default(),
        files: Vec::new(),
        symbols: HashMap::new(),
        unit_uses: BTreeMap::new(),
        slanted: Vec::new(),
        aliases: HashMap::new(),
    };
    let name = root
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "1".to_owned());
    builder.doc.sheets.push(Arc::new(Sheet {
        id: 1,
        name,
        parent: None,
        ..Sheet::default()
    }));
    let text = std::fs::read_to_string(root).map_err(|error| KicadError::Io(error.to_string()))?;
    let tree = crate::sexpr::parse(&text).map_err(|error| KicadError::Parse(error.to_string()))?;
    let root_uuid = tree
        .child("uuid")
        .and_then(|uuid| uuid.arg(0))
        .unwrap_or("")
        .to_owned();
    builder.sheet_file(1, root, &format!("/{root_uuid}"), 0)?;
    builder.join_units();
    builder.route_slanted();
    builder.join_bus_members();
    builder.labels_on_power_nets();
    builder.split_wires();
    builder
        .doc
        .validate()
        .map_err(|error| KicadError::Unsupported(error.to_string()))?;
    Ok(SchematicImport {
        schematic: builder.doc,
        notes: builder.notes,
        files: builder.files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_members_are_split_outside_braces_and_ranges_spelled_out() {
        assert_eq!(group_members("SCL, SDA"), ["SCL", "SDA"]);
        assert_eq!(
            group_members("D5 D6 D[9..11]"),
            ["D5", "D6", "D9", "D10", "D11"]
        );
        assert_eq!(group_members("~{RESET}, SWDIO"), ["~{RESET}", "SWDIO"]);
    }

    #[test]
    fn markup_braces_are_part_of_the_name() {
        assert_eq!(group_brace("I2C_{SYS}{I2C}"), Some(9));
        assert_eq!(group_brace("ETH{ETH}"), Some(3));
        assert_eq!(group_brace("{SDA SCL}"), Some(0));
        assert_eq!(group_brace("~{RESET}"), None);
        assert_eq!(group_brace("USBC4_TX_{2}-"), None);
    }

    #[test]
    fn vector_ranges_keep_their_direction() {
        assert_eq!(
            vector_range("DQ[3..1]"),
            Some(("DQ".to_owned(), vec![3, 2, 1]))
        );
        assert_eq!(vector_range("[0..1]"), None);
        assert_eq!(vector_range("D0"), None);
    }
}
