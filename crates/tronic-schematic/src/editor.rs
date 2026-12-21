//! All changes to a schematic, as atomic commands with undo.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use thiserror::Error;

use crate::connectivity::{parse_bus_name, SegmentIndex};
use crate::geometry::{Point, Rotation, Transform, GRID};
use crate::model::*;
use crate::normalize::normalize_segments;
use crate::units::{share_fields, PartGroups, PartKey, UnitSlot};

const MAX_UNDO: usize = 200;
const MAX_TEXT_CHARS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EditError {
    #[error("unknown sheet")]
    UnknownSheet,
    #[error("unknown element")]
    UnknownElement,
    #[error("unknown symbol {0}")]
    UnknownSymbol(String),
    #[error("segment is not horizontal or vertical")]
    NotOrthogonal,
    #[error("text must not be empty")]
    EmptyText,
    #[error("text is too long or contains control characters")]
    InvalidText,
    #[error("the only top-level sheet cannot be deleted")]
    LastSheet,
    #[error("a sheet with a block is deleted by deleting the block")]
    SheetHasBlock,
    #[error("a sheet with this name exists")]
    DuplicateSheetName,
    #[error("nothing to undo or redo")]
    NothingToRestore,
    #[error("a datasheet is a web address (http or https) or a complete file path")]
    InvalidLink,
    #[error("a text of a part must stay within 100 mm of it")]
    TextTooFar,
    #[error("the drawing frame is not valid: {0}")]
    Frame(crate::frame::FrameError),
    #[error("the pins of the old symbol do not all have a pin in the new one")]
    PinMap,
    #[error("the symbol has no such unit")]
    UnknownUnit,
    #[error("the units have different pins and cannot stand in for each other")]
    UnitsDiffer,
}

/// How far the reference or value may be moved from its part.
pub const MAX_TEXT_OFFSET: i64 = 100_000_000;

/// The texts of a part that can be moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextField {
    Reference,
    Value,
}

/// Elements on the clipboard. Ids and references are reassigned on paste.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    #[serde(default)]
    pub components: Vec<Component>,
    #[serde(default)]
    pub wires: Vec<Segment>,
    #[serde(default)]
    pub buses: Vec<Segment>,
    #[serde(default)]
    pub labels: Vec<Label>,
    #[serde(default)]
    pub no_connects: Vec<Marker>,
    #[serde(default)]
    pub junctions: Vec<Marker>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EditCommand {
    PlaceComponent {
        sheet: ElementId,
        symbol: String,
        at: Point,
        #[serde(default)]
        rotation: Rotation,
        #[serde(default)]
        mirror: bool,
        /// Places the part in this package instead of the symbol's default,
        /// in the same undo step.
        #[serde(default)]
        footprint: Option<String>,
        /// Which unit of which part, for a symbol drawn in units. Without
        /// one, or when it is taken, the next free unit is placed.
        #[serde(default)]
        slot: Option<UnitSlot>,
    },
    /// Makes a placed unit another one of its kind, also of another part with
    /// the same symbol. The wires stay; if the place is taken, both swap.
    SetUnit {
        sheet: ElementId,
        id: ElementId,
        slot: UnitSlot,
    },
    /// Draws a unit in its second form (De Morgan) or back in its first.
    SetAlternate {
        sheet: ElementId,
        id: ElementId,
        alternate: bool,
    },
    AddWires {
        sheet: ElementId,
        points: Vec<Point>,
    },
    AddBuses {
        sheet: ElementId,
        points: Vec<Point>,
    },
    AddLabel {
        sheet: ElementId,
        at: Point,
        name: String,
        kind: LabelKind,
    },
    AddNoConnect {
        sheet: ElementId,
        at: Point,
    },
    AddJunction {
        sheet: ElementId,
        at: Point,
    },
    AddSheet {
        name: String,
    },
    AddBlock {
        sheet: ElementId,
        at: Point,
        name: String,
    },
    RenameSheet {
        sheet: ElementId,
        name: String,
    },
    /// Sets or removes the drawing frame of all sheets.
    SetFrame {
        frame: Option<crate::frame::DrawingFrame>,
    },
    /// Gives one sheet a paper format of its own, or takes it back.
    SetSheetFormat {
        sheet: ElementId,
        format: Option<crate::frame::PaperFormat>,
    },
    DeleteSheet {
        sheet: ElementId,
    },
    Move {
        sheet: ElementId,
        ids: Vec<ElementId>,
        delta: Point,
    },
    Rotate {
        sheet: ElementId,
        ids: Vec<ElementId>,
    },
    Mirror {
        sheet: ElementId,
        ids: Vec<ElementId>,
    },
    Delete {
        sheet: ElementId,
        ids: Vec<ElementId>,
    },
    SetComponent {
        sheet: ElementId,
        id: ElementId,
        reference: String,
        value: String,
    },
    SetFootprint {
        sheet: ElementId,
        id: ElementId,
        footprint: Option<String>,
    },
    /// The footprints of many parts at once, as the footprint assignment
    /// applies them: one step to undo. None goes back to the symbol's own.
    AssignFootprints {
        assignments: Vec<FootprintAssignment>,
    },
    /// Links a datasheet to a part, or removes the link with None.
    SetDatasheet {
        sheet: ElementId,
        id: ElementId,
        datasheet: Option<String>,
    },
    /// Sets manufacturer and part number of one part; empty text removes them.
    SetPartNumber {
        sheet: ElementId,
        id: ElementId,
        manufacturer: Option<String>,
        part_number: Option<String>,
    },
    SetLabel {
        sheet: ElementId,
        id: ElementId,
        name: String,
    },
    /// Moves the reference or the value of a part, so that it covers nothing.
    /// `offset` is where the text starts, from the part's origin; None puts it
    /// back beside the symbol.
    MoveText {
        sheet: ElementId,
        id: ElementId,
        field: TextField,
        offset: Option<Point>,
    },
    /// Swaps the symbols of parts for others, keeping their connections
    /// (`crate::replace`): one step to undo.
    ReplaceSymbols {
        replacements: Vec<crate::replace::SymbolReplacement>,
    },
    Paste {
        sheet: ElementId,
        clip: Clip,
        delta: Point,
    },
    Annotate,
}

/// One part's footprint in `EditCommand::AssignFootprints`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintAssignment {
    pub sheet: ElementId,
    pub id: ElementId,
    pub footprint: Option<String>,
}

/// Longest footprint id a part can be given.
const MAX_FOOTPRINT_ID: usize = 300;

/// What a command produced, for selecting new elements.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Applied {
    pub created: Vec<ElementId>,
}

/// A schematic with its undo history.
#[derive(Debug, Clone, Default)]
pub struct Editor {
    doc: Schematic,
    undo: Vec<Schematic>,
    redo: Vec<Schematic>,
}

impl Editor {
    pub fn new(doc: Schematic) -> Self {
        Self {
            doc,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn doc(&self) -> &Schematic {
        &self.doc
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Makes symbols available to the document. Not an undo step: an unused
    /// symbol changes nothing electrically.
    pub fn add_symbols(&mut self, symbols: impl IntoIterator<Item = SymbolDef>) {
        for symbol in symbols {
            self.doc.symbols.insert(symbol.id.clone(), Arc::new(symbol));
        }
    }

    /// Runs a command. On error the document is unchanged.
    pub fn apply(&mut self, command: EditCommand) -> Result<Applied, EditError> {
        let before = self.doc.clone();
        match run(&mut self.doc, command) {
            Ok(applied) => {
                if self.doc != before {
                    self.undo.push(before);
                    if self.undo.len() > MAX_UNDO {
                        self.undo.remove(0);
                    }
                    self.redo.clear();
                }
                Ok(applied)
            }
            Err(error) => {
                self.doc = before;
                Err(error)
            }
        }
    }

    /// Takes over a document worked out elsewhere, as one undo step.
    pub fn commit(&mut self, doc: Schematic) {
        if doc != self.doc {
            self.undo.push(std::mem::replace(&mut self.doc, doc));
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    pub fn undo(&mut self) -> Result<(), EditError> {
        let state = self.undo.pop().ok_or(EditError::NothingToRestore)?;
        self.redo.push(std::mem::replace(&mut self.doc, state));
        Ok(())
    }

    pub fn redo(&mut self) -> Result<(), EditError> {
        let state = self.redo.pop().ok_or(EditError::NothingToRestore)?;
        self.undo.push(std::mem::replace(&mut self.doc, state));
        Ok(())
    }
}

fn check_text(text: &str) -> Result<String, EditError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(EditError::EmptyText);
    }
    if text.chars().count() > MAX_TEXT_CHARS || text.chars().any(char::is_control) {
        return Err(EditError::InvalidText);
    }
    Ok(text.to_owned())
}

const MAX_LINK_CHARS: usize = 2000;

/// A datasheet link: a web address, or a complete path on Windows, macOS or
/// Linux. Anything else, such as `file:` or `javascript:`, is refused,
/// because the link is opened by the system.
pub fn check_link(link: &str) -> Result<String, EditError> {
    let link = link.trim();
    let lower = link.to_ascii_lowercase();
    let web = (lower.starts_with("https://") || lower.starts_with("http://"))
        && link.len() > "http://".len() + 1;
    let bytes = link.as_bytes();
    let drive = bytes.len() > 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    let path = drive || link.starts_with('/') || link.starts_with("\\\\");
    if link.chars().count() > MAX_LINK_CHARS || link.chars().any(char::is_control) || !(web || path)
    {
        return Err(EditError::InvalidLink);
    }
    Ok(link.to_owned())
}

/// Sheet names appear in net names, which must stay unique.
fn check_sheet_name(
    doc: &Schematic,
    name: &str,
    own: Option<ElementId>,
) -> Result<String, EditError> {
    let name = check_text(name)?;
    if doc
        .sheets
        .iter()
        .any(|sheet| sheet.name == name && Some(sheet.id) != own)
    {
        return Err(EditError::DuplicateSheetName);
    }
    Ok(name)
}

fn allocate_id(doc: &mut Schematic) -> ElementId {
    let id = doc.next_id;
    doc.next_id += 1;
    id
}

fn sheet_mut(doc: &mut Schematic, id: ElementId) -> Result<&mut Sheet, EditError> {
    doc.sheets
        .iter_mut()
        .find(|sheet| sheet.id == id)
        .map(Arc::make_mut)
        .ok_or(EditError::UnknownSheet)
}

/// Hands out the lowest free number per prefix.
struct ReferenceAllocator(HashMap<String, HashSet<u64>>);

impl ReferenceAllocator {
    fn new(doc: &Schematic) -> Self {
        let mut used: HashMap<String, HashSet<u64>> = HashMap::new();
        for sheet in &doc.sheets {
            for component in &sheet.components {
                if let Some((prefix, number)) = split_reference(&component.reference) {
                    used.entry(prefix.to_owned()).or_default().insert(number);
                }
            }
        }
        Self(used)
    }

    fn next(&mut self, prefix: &str) -> String {
        let used = self.0.entry(prefix.to_owned()).or_default();
        let number = (1u64..).find(|n| !used.contains(n)).unwrap_or(1);
        used.insert(number);
        format!("{prefix}{number}")
    }
}

fn split_reference(reference: &str) -> Option<(&str, u64)> {
    let digits = reference.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = reference[digits.len()..].parse().ok()?;
    Some((digits, number))
}

fn run(doc: &mut Schematic, command: EditCommand) -> Result<Applied, EditError> {
    let mut applied = Applied::default();
    let mut touched = None;
    match command {
        EditCommand::PlaceComponent {
            sheet,
            symbol,
            at,
            rotation,
            mirror,
            footprint,
            slot,
        } => {
            let footprint = footprint.as_deref().map(check_text).transpose()?;
            let definition = doc
                .symbols
                .get(&symbol)
                .cloned()
                .ok_or(EditError::UnknownSymbol(symbol.clone()))?;
            let slot = unit_to_place(doc, &definition, footprint.as_deref(), slot)?;
            // A further unit takes over what belongs to the whole part.
            let part = slot
                .as_ref()
                .and_then(|slot| unit_of_part(doc, &slot.reference, &symbol))
                .cloned();
            let reference = match &slot {
                Some(slot) => slot.reference.clone(),
                None => ReferenceAllocator::new(doc).next(&definition.reference_prefix),
            };
            let id = allocate_id(doc);
            sheet_mut(doc, sheet)?.components.push(Component {
                reference_at: None,
                value_at: None,
                id,
                symbol,
                reference,
                value: part
                    .as_ref()
                    .map_or_else(|| definition.default_value.clone(), |p| p.value.clone()),
                at,
                rotation,
                mirror,
                footprint: part.as_ref().map_or(footprint, |p| p.footprint.clone()),
                datasheet: part.as_ref().and_then(|p| p.datasheet.clone()),
                manufacturer: part.as_ref().and_then(|p| p.manufacturer.clone()),
                part_number: part.as_ref().and_then(|p| p.part_number.clone()),
                unit: slot.map(|slot| slot.unit),
                alternate: false,
            });
            applied.created.push(id);
            touched = Some(sheet);
        }
        EditCommand::AddWires { sheet, points } => {
            applied.created = add_segments(doc, sheet, &points, false)?;
            touched = Some(sheet);
        }
        EditCommand::AddBuses { sheet, points } => {
            applied.created = add_segments(doc, sheet, &points, true)?;
            touched = Some(sheet);
        }
        EditCommand::AddLabel {
            sheet,
            at,
            name,
            kind,
        } => {
            let name = check_text(&name)?;
            let rotation = label_direction(doc, sheet, at)?;
            let id = allocate_id(doc);
            sheet_mut(doc, sheet)?.labels.push(Label {
                id,
                at,
                name,
                kind,
                rotation,
            });
            applied.created.push(id);
        }
        EditCommand::AddNoConnect { sheet, at } => {
            let id = allocate_id(doc);
            sheet_mut(doc, sheet)?.no_connects.push(Marker { id, at });
            applied.created.push(id);
        }
        EditCommand::AddJunction { sheet, at } => {
            let id = allocate_id(doc);
            sheet_mut(doc, sheet)?.junctions.push(Marker { id, at });
            applied.created.push(id);
        }
        EditCommand::AddSheet { name } => {
            let name = check_sheet_name(doc, &name, None)?;
            let id = allocate_id(doc);
            doc.sheets.push(Arc::new(Sheet {
                id,
                name,
                ..Sheet::default()
            }));
            applied.created.push(id);
        }
        EditCommand::AddBlock { sheet, at, name } => {
            let name = check_sheet_name(doc, &name, None)?;
            doc.sheet(sheet).ok_or(EditError::UnknownSheet)?;
            let child = allocate_id(doc);
            let block = allocate_id(doc);
            doc.sheets.push(Arc::new(Sheet {
                id: child,
                name,
                parent: Some(sheet),
                ..Sheet::default()
            }));
            sheet_mut(doc, sheet)?.instances.push(SheetInstance {
                id: block,
                sheet: child,
                at,
                size: Point::grid(16, 12),
                ports: Vec::new(),
            });
            applied.created.push(block);
        }
        EditCommand::SetFrame { frame } => {
            if let Some(frame) = &frame {
                frame.check().map_err(EditError::Frame)?;
                for sheet in &doc.sheets {
                    if let Some(format) = sheet.format {
                        crate::frame::check_template(&frame.template, format)
                            .map_err(EditError::Frame)?;
                    }
                }
            }
            doc.frame = frame;
        }
        EditCommand::SetSheetFormat { sheet, format } => {
            if let (Some(format), Some(frame)) = (format, &doc.frame) {
                crate::frame::check_template(&frame.template, format).map_err(EditError::Frame)?;
            }
            sheet_mut(doc, sheet)?.format = format;
        }
        EditCommand::RenameSheet { sheet, name } => {
            let name = check_sheet_name(doc, &name, Some(sheet))?;
            sheet_mut(doc, sheet)?.name = name;
        }
        EditCommand::DeleteSheet { sheet } => {
            let target = doc.sheet(sheet).ok_or(EditError::UnknownSheet)?;
            if target.parent.is_some() {
                return Err(EditError::SheetHasBlock);
            }
            if doc.sheets.iter().filter(|s| s.parent.is_none()).count() <= 1 {
                return Err(EditError::LastSheet);
            }
            remove_sheet_tree(doc, sheet);
        }
        EditCommand::Move { sheet, ids, delta } => {
            if delta != Point::default() {
                transform(doc, sheet, &ids, Transform::Translate(delta))?;
                touched = Some(sheet);
            }
        }
        EditCommand::Rotate { sheet, ids } => {
            let pivot = pivot_of(doc, sheet, &ids)?;
            transform(doc, sheet, &ids, Transform::RotateClockwise(pivot))?;
            touched = Some(sheet);
        }
        EditCommand::Mirror { sheet, ids } => {
            let pivot = pivot_of(doc, sheet, &ids)?;
            transform(doc, sheet, &ids, Transform::MirrorX(pivot))?;
            touched = Some(sheet);
        }
        EditCommand::Delete { sheet, ids } => {
            delete_elements(doc, sheet, &ids)?;
        }
        EditCommand::SetComponent {
            sheet,
            id,
            reference,
            value,
        } => {
            let reference = check_text(&reference)?;
            if value.chars().count() > MAX_TEXT_CHARS || value.chars().any(char::is_control) {
                return Err(EditError::InvalidText);
            }
            let component = sheet_mut(doc, sheet)?
                .components
                .iter_mut()
                .find(|component| component.id == id)
                .ok_or(EditError::UnknownElement)?;
            let old = std::mem::replace(&mut component.reference, reference.clone());
            component.value = value.trim().to_owned();
            let symbol = component.symbol.clone();
            // The other units of the part are renamed with it.
            if component.unit.is_some() && old != reference && !old.contains('?') {
                for sheet in &mut doc.sheets {
                    let same = |c: &Component| {
                        c.unit.is_some() && c.reference == old && c.symbol == symbol
                    };
                    if sheet.components.iter().any(same) {
                        for component in &mut Arc::make_mut(sheet).components {
                            if same(component) {
                                component.reference.clone_from(&reference);
                            }
                        }
                    }
                }
            }
            share_fields(doc, id);
        }
        EditCommand::SetUnit { sheet, id, slot } => {
            set_unit(doc, sheet, id, slot)?;
        }
        EditCommand::SetAlternate {
            sheet,
            id,
            alternate,
        } => {
            set_alternate(doc, sheet, id, alternate)?;
            touched = Some(sheet);
        }
        EditCommand::MoveText {
            sheet,
            id,
            field,
            offset,
        } => {
            if let Some(offset) = offset {
                if offset.x.abs() > MAX_TEXT_OFFSET || offset.y.abs() > MAX_TEXT_OFFSET {
                    return Err(EditError::TextTooFar);
                }
            }
            let component = sheet_mut(doc, sheet)?
                .components
                .iter_mut()
                .find(|component| component.id == id)
                .ok_or(EditError::UnknownElement)?;
            match field {
                TextField::Reference => component.reference_at = offset,
                TextField::Value => component.value_at = offset,
            }
        }
        EditCommand::ReplaceSymbols { replacements } => {
            for replacement in &replacements {
                if let Some(footprint) = replacement.footprint.as_deref() {
                    check_text(footprint)?;
                }
            }
            crate::replace::replace_symbols(doc, &replacements).map_err(|error| match error {
                crate::replace::ReplaceError::UnknownSheet => EditError::UnknownSheet,
                crate::replace::ReplaceError::UnknownElement => EditError::UnknownElement,
                crate::replace::ReplaceError::UnknownSymbol(id) => EditError::UnknownSymbol(id),
                crate::replace::ReplaceError::PinMap => EditError::PinMap,
                crate::replace::ReplaceError::Unit => EditError::UnknownUnit,
            })?;
            let sheets: BTreeSet<ElementId> = replacements.iter().map(|r| r.sheet).collect();
            for sheet in sheets {
                let target = sheet_mut(doc, sheet)?;
                normalize_segments(&mut target.wires);
            }
        }
        EditCommand::SetFootprint {
            sheet,
            id,
            footprint,
        } => {
            sheet_mut(doc, sheet)?
                .components
                .iter_mut()
                .find(|component| component.id == id)
                .ok_or(EditError::UnknownElement)?
                .footprint = footprint;
            share_fields(doc, id);
        }
        EditCommand::AssignFootprints { assignments } => {
            for assignment in assignments {
                let footprint = match assignment.footprint {
                    Some(id) => {
                        let id = id.trim().to_owned();
                        if id.is_empty()
                            || id.chars().count() > MAX_FOOTPRINT_ID
                            || id.chars().any(char::is_control)
                        {
                            return Err(EditError::InvalidText);
                        }
                        Some(id)
                    }
                    None => None,
                };
                sheet_mut(doc, assignment.sheet)?
                    .components
                    .iter_mut()
                    .find(|component| component.id == assignment.id)
                    .ok_or(EditError::UnknownElement)?
                    .footprint = footprint;
                share_fields(doc, assignment.id);
            }
        }
        EditCommand::SetPartNumber {
            sheet,
            id,
            manufacturer,
            part_number,
        } => {
            let clean = |text: Option<String>| {
                text.map(|text| text.trim().to_owned())
                    .filter(|text| !text.is_empty())
            };
            let component = sheet_mut(doc, sheet)?
                .components
                .iter_mut()
                .find(|component| component.id == id)
                .ok_or(EditError::UnknownElement)?;
            component.manufacturer = clean(manufacturer);
            component.part_number = clean(part_number);
            share_fields(doc, id);
        }
        EditCommand::SetDatasheet {
            sheet,
            id,
            datasheet,
        } => {
            let datasheet = datasheet
                .as_deref()
                .map(str::trim)
                .filter(|link| !link.is_empty())
                .map(check_link)
                .transpose()?;
            sheet_mut(doc, sheet)?
                .components
                .iter_mut()
                .find(|component| component.id == id)
                .ok_or(EditError::UnknownElement)?
                .datasheet = datasheet;
            share_fields(doc, id);
        }
        EditCommand::SetLabel { sheet, id, name } => {
            let name = check_text(&name)?;
            sheet_mut(doc, sheet)?
                .labels
                .iter_mut()
                .find(|label| label.id == id)
                .ok_or(EditError::UnknownElement)?
                .name = name;
        }
        EditCommand::Paste { sheet, clip, delta } => {
            applied.created = paste(doc, sheet, clip, delta)?;
            touched = Some(sheet);
        }
        EditCommand::Annotate => annotate(doc),
    }
    if let Some(sheet) = touched {
        let target = sheet_mut(doc, sheet)?;
        normalize_segments(&mut target.wires);
        normalize_segments(&mut target.buses);
    }
    sync_ports(doc);
    Ok(applied)
}

fn add_segments(
    doc: &mut Schematic,
    sheet: ElementId,
    points: &[Point],
    bus: bool,
) -> Result<Vec<ElementId>, EditError> {
    doc.sheet(sheet).ok_or(EditError::UnknownSheet)?;
    let mut created = Vec::new();
    for pair in points.windows(2) {
        let id = allocate_id(doc);
        let segment = Segment {
            id,
            a: pair[0],
            b: pair[1],
        };
        if !segment.is_orthogonal() {
            return Err(EditError::NotOrthogonal);
        }
        let target = sheet_mut(doc, sheet)?;
        if bus {
            target.buses.push(segment);
        } else {
            target.wires.push(segment);
        }
        created.push(id);
    }
    Ok(created)
}

fn remove_sheet_tree(doc: &mut Schematic, root: ElementId) {
    let mut remove = HashSet::from([root]);
    loop {
        let before = remove.len();
        for sheet in &doc.sheets {
            if sheet.parent.is_some_and(|parent| remove.contains(&parent)) {
                remove.insert(sheet.id);
            }
        }
        if remove.len() == before {
            break;
        }
    }
    doc.sheets.retain(|sheet| !remove.contains(&sheet.id));
    for sheet in &mut doc.sheets {
        if sheet.instances.iter().any(|i| remove.contains(&i.sheet)) {
            Arc::make_mut(sheet)
                .instances
                .retain(|instance| !remove.contains(&instance.sheet));
        }
    }
}

fn delete_elements(
    doc: &mut Schematic,
    sheet: ElementId,
    ids: &[ElementId],
) -> Result<(), EditError> {
    let ids: HashSet<ElementId> = ids.iter().copied().collect();
    let blocks: Vec<ElementId> = doc
        .sheet(sheet)
        .ok_or(EditError::UnknownSheet)?
        .instances
        .iter()
        .filter(|instance| ids.contains(&instance.id))
        .map(|instance| instance.sheet)
        .collect();
    let target = sheet_mut(doc, sheet)?;
    target.components.retain(|e| !ids.contains(&e.id));
    target.wires.retain(|e| !ids.contains(&e.id));
    target.buses.retain(|e| !ids.contains(&e.id));
    target.labels.retain(|e| !ids.contains(&e.id));
    target.no_connects.retain(|e| !ids.contains(&e.id));
    target.junctions.retain(|e| !ids.contains(&e.id));
    for child in blocks {
        remove_sheet_tree(doc, child);
    }
    Ok(())
}

/// The grid point nearest to the centre of the selected elements.
/// The direction a new label grows in: away from the part when it sits on a
/// pin end, along the wire at a wire end, to the right elsewhere.
fn label_direction(doc: &Schematic, sheet: ElementId, at: Point) -> Result<Rotation, EditError> {
    let sheet = doc.sheet(sheet).ok_or(EditError::UnknownSheet)?;
    let along = |v: Point| match (v.x.signum(), v.y.signum()) {
        (1, 0) => Some(Rotation::R0),
        (0, 1) => Some(Rotation::R90),
        (-1, 0) => Some(Rotation::R180),
        (0, -1) => Some(Rotation::R270),
        _ => None,
    };
    for component in &sheet.components {
        let Some(symbol) = doc.symbols.get(&component.symbol) else {
            continue;
        };
        for pin in symbol.pins_of(component) {
            if crate::geometry::place(pin.at, component.at, component.rotation, component.mirror)
                != at
            {
                continue;
            }
            // The pin direction points into the body; the label points out.
            let outward = match pin.direction {
                PinDirection::Left => Point::new(1, 0),
                PinDirection::Right => Point::new(-1, 0),
                PinDirection::Up => Point::new(0, 1),
                PinDirection::Down => Point::new(0, -1),
            };
            let outward = crate::geometry::place(
                outward,
                Point::default(),
                component.rotation,
                component.mirror,
            );
            if let Some(rotation) = along(outward) {
                return Ok(rotation);
            }
        }
    }
    let mut ends = sheet.wires.iter().filter_map(|wire| {
        if wire.a == at {
            Some(Point::new(at.x - wire.b.x, at.y - wire.b.y))
        } else if wire.b == at {
            Some(Point::new(at.x - wire.a.x, at.y - wire.a.y))
        } else {
            None
        }
    });
    if let (Some(only), None) = (ends.next(), ends.next()) {
        if let Some(rotation) = along(only) {
            return Ok(rotation);
        }
    }
    Ok(Rotation::R0)
}

fn pivot_of(doc: &Schematic, sheet: ElementId, ids: &[ElementId]) -> Result<Point, EditError> {
    let sheet = doc.sheet(sheet).ok_or(EditError::UnknownSheet)?;
    let ids: HashSet<ElementId> = ids.iter().copied().collect();
    let mut points = Vec::new();
    points.extend(
        sheet
            .components
            .iter()
            .filter(|e| ids.contains(&e.id))
            .map(|e| e.at),
    );
    for segment in sheet.wires.iter().chain(&sheet.buses) {
        if ids.contains(&segment.id) {
            points.push(segment.a);
            points.push(segment.b);
        }
    }
    points.extend(
        sheet
            .labels
            .iter()
            .filter(|e| ids.contains(&e.id))
            .map(|e| e.at),
    );
    for marker in sheet.no_connects.iter().chain(&sheet.junctions) {
        if ids.contains(&marker.id) {
            points.push(marker.at);
        }
    }
    if points.is_empty() {
        return Err(EditError::UnknownElement);
    }
    let count = points.len() as i64;
    let sum = points
        .iter()
        .fold((0i64, 0i64), |acc, p| (acc.0 + p.x, acc.1 + p.y));
    Ok(Point::new(sum.0 / count, sum.1 / count).snapped())
}

/// Moves, rotates or mirrors the selection. Where a moved pin or wire end
/// touched something that stays in place, a new wire keeps the connection.
fn transform(
    doc: &mut Schematic,
    sheet_id: ElementId,
    ids: &[ElementId],
    transformation: Transform,
) -> Result<(), EditError> {
    let ids: HashSet<ElementId> = ids.iter().copied().collect();
    let sheet = doc.sheet(sheet_id).ok_or(EditError::UnknownSheet)?.clone();

    let staying_wires = sheet.wires.iter().filter(|wire| !ids.contains(&wire.id));
    let staying_index = SegmentIndex::new(staying_wires);
    let mut staying_pins: HashSet<Point> = HashSet::new();
    let mut moved_pins: Vec<(ElementId, Vec<Point>)> = Vec::new();
    for component in &sheet.components {
        let pins = doc.pin_points(component);
        if ids.contains(&component.id) {
            moved_pins.push((component.id, pins));
        } else {
            staying_pins.extend(pins);
        }
    }
    let touches_staying =
        |p: Point| staying_pins.contains(&p) || staying_index.at(p).next().is_some();

    // Old connection points with their new position.
    let mut bridges: Vec<(Point, Point)> = Vec::new();
    for wire in sheet.wires.iter().filter(|wire| ids.contains(&wire.id)) {
        for end in [wire.a, wire.b] {
            if touches_staying(end) {
                bridges.push((end, transformation.point(end)));
            }
        }
    }

    {
        let target = sheet_mut(doc, sheet_id)?;
        for component in &mut target.components {
            if ids.contains(&component.id) {
                component.at = transformation.point(component.at);
                let (rotation, mirror) =
                    transformation.orientation(component.rotation, component.mirror);
                // Texts moved by hand go back beside the turned or mirrored
                // symbol; a move takes them along.
                if (rotation, mirror) != (component.rotation, component.mirror) {
                    component.reference_at = None;
                    component.value_at = None;
                }
                component.rotation = rotation;
                component.mirror = mirror;
            }
        }
        for segment in target.wires.iter_mut().chain(target.buses.iter_mut()) {
            if ids.contains(&segment.id) {
                segment.a = transformation.point(segment.a);
                segment.b = transformation.point(segment.b);
            }
        }
        for label in &mut target.labels {
            if ids.contains(&label.id) {
                label.at = transformation.point(label.at);
                label.rotation = transformation.orientation(label.rotation, false).0;
            }
        }
        for marker in target
            .no_connects
            .iter_mut()
            .chain(target.junctions.iter_mut())
        {
            if ids.contains(&marker.id) {
                marker.at = transformation.point(marker.at);
            }
        }
        if let Transform::Translate(delta) = transformation {
            for instance in &mut target.instances {
                if ids.contains(&instance.id) {
                    instance.at = instance.at.offset(delta);
                }
            }
        }
    }

    for (id, old_pins) in &moved_pins {
        let new_pins = doc
            .sheet(sheet_id)
            .and_then(|s| s.components.iter().find(|c| c.id == *id))
            .map(|component| doc.pin_points(component))
            .unwrap_or_default();
        for (old, new) in old_pins.iter().zip(new_pins) {
            if touches_staying(*old) {
                bridges.push((*old, new));
            }
        }
    }

    add_bridges(doc, sheet_id, bridges)
}

/// Wires from where connections were to where they are now.
fn add_bridges(
    doc: &mut Schematic,
    sheet_id: ElementId,
    bridges: Vec<(Point, Point)>,
) -> Result<(), EditError> {
    for (old, new) in bridges {
        if old == new {
            continue;
        }
        let corner = Point::new(new.x, old.y);
        let path = if corner == old || corner == new {
            vec![old, new]
        } else {
            vec![old, corner, new]
        };
        add_segments(doc, sheet_id, &path, false)?;
    }
    Ok(())
}

fn paste(
    doc: &mut Schematic,
    sheet: ElementId,
    clip: Clip,
    delta: Point,
) -> Result<Vec<ElementId>, EditError> {
    doc.sheet(sheet).ok_or(EditError::UnknownSheet)?;
    let mut allocator = ReferenceAllocator::new(doc);
    let mut created = Vec::new();
    let mut components = Vec::with_capacity(clip.components.len());
    let mut groups = PartGroups::default();
    let keys: Vec<Option<PartKey>> = clip.components.iter().map(|c| groups.key(c)).collect();
    let mut references = returning_parts(doc, &clip.components, &keys);
    let joined: Vec<(String, String)> = references
        .iter()
        .map(|((_, symbol, _), reference)| (reference.clone(), symbol.clone()))
        .collect();
    for (mut component, key) in clip.components.into_iter().zip(keys) {
        let symbol = doc
            .symbols
            .get(&component.symbol)
            .ok_or_else(|| EditError::UnknownSymbol(component.symbol.clone()))?;
        component.reference = match key {
            // Units copied together stay one part.
            Some(key) => references
                .entry(key)
                .or_insert_with(|| allocator.next(&symbol.reference_prefix))
                .clone(),
            None => allocator.next(&symbol.reference_prefix),
        };
        component.at = component.at.offset(delta);
        component.id = allocate_id(doc);
        created.push(component.id);
        components.push(component);
    }
    let mut segments = |list: Vec<Segment>| -> Result<Vec<Segment>, EditError> {
        list.into_iter()
            .map(|mut segment| {
                if !segment.is_orthogonal() {
                    return Err(EditError::NotOrthogonal);
                }
                segment.id = allocate_id(doc);
                segment.a = segment.a.offset(delta);
                segment.b = segment.b.offset(delta);
                created.push(segment.id);
                Ok(segment)
            })
            .collect()
    };
    let wires = segments(clip.wires)?;
    let buses = segments(clip.buses)?;
    let mut labels = Vec::with_capacity(clip.labels.len());
    for mut label in clip.labels {
        label.name = check_text(&label.name)?;
        label.id = allocate_id(doc);
        label.at = label.at.offset(delta);
        created.push(label.id);
        labels.push(label);
    }
    let mut markers = |list: Vec<Marker>| -> Vec<Marker> {
        list.into_iter()
            .map(|mut marker| {
                marker.id = allocate_id(doc);
                marker.at = marker.at.offset(delta);
                created.push(marker.id);
                marker
            })
            .collect()
    };
    let no_connects = markers(clip.no_connects);
    let junctions = markers(clip.junctions);

    let target = sheet_mut(doc, sheet)?;
    target.components.extend(components);
    target.wires.extend(wires);
    target.buses.extend(buses);
    target.labels.extend(labels);
    target.no_connects.extend(no_connects);
    target.junctions.extend(junctions);
    // Units that went back to a part take its value and footprint.
    for (reference, symbol) in joined {
        let other = doc
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.components)
            .find(|c| {
                c.unit.is_some()
                    && c.reference == reference
                    && c.symbol == symbol
                    && !created.contains(&c.id)
            })
            .map(|c| c.id);
        if let Some(other) = other {
            share_fields(doc, other);
        }
    }
    Ok(created)
}

/// Copied units whose place in their part is free: they go back to it, as
/// after cutting and pasting. The others become parts of their own.
fn returning_parts(
    doc: &Schematic,
    components: &[Component],
    keys: &[Option<PartKey>],
) -> HashMap<PartKey, String> {
    let placed: HashSet<(&str, &str, &str)> = doc
        .sheets
        .iter()
        .flat_map(|sheet| &sheet.components)
        .filter_map(|c| Some((c.reference.as_str(), c.symbol.as_str(), c.unit.as_deref()?)))
        .collect();
    let mut out: HashMap<PartKey, String> = HashMap::new();
    let mut taken: HashSet<PartKey> = HashSet::new();
    for (component, key) in components.iter().zip(keys) {
        let (Some(key), Some(unit)) = (key, component.unit.as_deref()) else {
            continue;
        };
        let (reference, symbol) = (component.reference.as_str(), component.symbol.as_str());
        if key.2 > 0
            || reference.contains('?')
            || unit_of_part(doc, reference, symbol).is_none()
            || placed.contains(&(reference, symbol, unit))
        {
            taken.insert(key.clone());
        } else {
            out.insert(key.clone(), reference.to_owned());
        }
    }
    out.retain(|key, _| !taken.contains(key));
    out
}

/// Any placed unit of a part.
fn unit_of_part<'a>(doc: &'a Schematic, reference: &str, symbol: &str) -> Option<&'a Component> {
    doc.sheets
        .iter()
        .flat_map(|sheet| &sheet.components)
        .find(|c| c.unit.is_some() && c.reference == reference && c.symbol == symbol)
}

fn placed_unit<'a>(doc: &'a Schematic, symbol: &str, slot: &UnitSlot) -> Option<&'a Component> {
    doc.sheets
        .iter()
        .flat_map(|sheet| &sheet.components)
        .find(|c| {
            c.reference == slot.reference
                && c.symbol == symbol
                && c.unit.as_deref() == Some(slot.unit.as_str())
        })
}

/// The unit a new component draws: the asked one if it is free, else the next
/// free one, else the first of a new part. None for a symbol without units.
fn unit_to_place(
    doc: &Schematic,
    symbol: &SymbolDef,
    footprint: Option<&str>,
    asked: Option<UnitSlot>,
) -> Result<Option<UnitSlot>, EditError> {
    let Some(first) = symbol.units.first() else {
        return Ok(None);
    };
    if let Some(asked) = asked {
        if symbol.unit(&asked.unit).is_none() {
            return Err(EditError::UnknownUnit);
        }
        // Without a reference a new part begins with this unit.
        let reference = if asked.reference.trim().is_empty() {
            ReferenceAllocator::new(doc).next(&symbol.reference_prefix)
        } else {
            check_text(&asked.reference)?
        };
        let slot = UnitSlot { reference, ..asked };
        if placed_unit(doc, &symbol.id, &slot).is_none() {
            return Ok(Some(slot));
        }
    }
    Ok(Some(
        crate::units::free_slot(doc, symbol, footprint).unwrap_or_else(|| UnitSlot {
            reference: ReferenceAllocator::new(doc).next(&symbol.reference_prefix),
            unit: first.name.clone(),
        }),
    ))
}

fn set_unit(
    doc: &mut Schematic,
    sheet: ElementId,
    id: ElementId,
    slot: UnitSlot,
) -> Result<(), EditError> {
    let component = doc
        .sheet(sheet)
        .ok_or(EditError::UnknownSheet)?
        .components
        .iter()
        .find(|component| component.id == id)
        .cloned()
        .ok_or(EditError::UnknownElement)?;
    let symbol = doc
        .symbols
        .get(&component.symbol)
        .cloned()
        .ok_or_else(|| EditError::UnknownSymbol(component.symbol.clone()))?;
    let slot = UnitSlot {
        // Without a reference the unit becomes a part of its own.
        reference: if slot.reference.trim().is_empty() {
            ReferenceAllocator::new(doc).next(&symbol.reference_prefix)
        } else {
            check_text(&slot.reference)?
        },
        ..slot
    };
    let units = component
        .unit
        .as_deref()
        .and_then(|name| symbol.unit(name))
        .zip(symbol.unit(&slot.unit));
    let (from, to) = units.ok_or(EditError::UnknownUnit)?;
    if !crate::units::alike(from, to) {
        return Err(EditError::UnitsDiffer);
    }
    let other = placed_unit(doc, &component.symbol, &slot).map(|c| c.id);
    if other == Some(id) {
        return Ok(());
    }
    // What belongs to the part: from the part moved to, if it exists.
    let fields = unit_of_part(doc, &slot.reference, &component.symbol)
        .cloned()
        .unwrap_or_else(|| component.clone());
    let take = |target: &mut Component, part: &Component, unit: &SymbolUnit, reference: &str| {
        target.reference = reference.to_owned();
        target.unit = Some(unit.name.clone());
        target.alternate &= unit.alternate.is_some();
        target.value.clone_from(&part.value);
        target.footprint.clone_from(&part.footprint);
        target.datasheet.clone_from(&part.datasheet);
        target.manufacturer.clone_from(&part.manufacturer);
        target.part_number.clone_from(&part.part_number);
    };
    for sheet in &mut doc.sheets {
        if !sheet
            .components
            .iter()
            .any(|c| c.id == id || Some(c.id) == other)
        {
            continue;
        }
        for target in &mut Arc::make_mut(sheet).components {
            if target.id == id {
                take(target, &fields, to, &slot.reference);
            } else if Some(target.id) == other {
                take(target, &component, from, &component.reference);
            }
        }
    }
    Ok(())
}

fn set_alternate(
    doc: &mut Schematic,
    sheet_id: ElementId,
    id: ElementId,
    alternate: bool,
) -> Result<(), EditError> {
    let sheet = doc.sheet(sheet_id).ok_or(EditError::UnknownSheet)?.clone();
    let component = sheet
        .components
        .iter()
        .find(|component| component.id == id)
        .ok_or(EditError::UnknownElement)?;
    let has = component
        .unit
        .as_deref()
        .zip(doc.symbols.get(&component.symbol))
        .and_then(|(unit, symbol)| symbol.unit(unit))
        .is_some_and(|unit| unit.alternate.is_some());
    if !has {
        return Err(EditError::UnknownUnit);
    }
    let mut changed = component.clone();
    changed.alternate = alternate;
    let places = |c: &Component| -> HashMap<String, Point> {
        let numbers = doc.pins_of(c).iter().map(|pin| pin.number.clone());
        numbers.zip(doc.pin_points(c)).collect()
    };
    let now = places(&changed);
    let wires = SegmentIndex::new(&sheet.wires);
    let others: HashSet<Point> = sheet
        .components
        .iter()
        .filter(|other| other.id != id)
        .flat_map(|other| doc.pin_points(other))
        .chain(sheet.labels.iter().map(|label| label.at))
        .collect();
    let mut bridges = Vec::new();
    let mut marks = HashMap::new();
    for (number, old) in places(component) {
        let Some(&new) = now.get(&number) else {
            continue;
        };
        if old == new {
            continue;
        }
        if others.contains(&old) || wires.at(old).next().is_some() {
            bridges.push((old, new));
        } else {
            marks.insert(old, new);
        }
    }
    // Ids of new wires must not depend on the order of a hash map.
    bridges.sort_unstable();
    let target = sheet_mut(doc, sheet_id)?;
    for component in target.components.iter_mut().filter(|c| c.id == id) {
        component.alternate = alternate;
    }
    for marker in &mut target.no_connects {
        if let Some(new) = marks.get(&marker.at) {
            marker.at = *new;
        }
    }
    add_bridges(doc, sheet_id, bridges)
}

/// Renumbers all parts in sheet order, top to bottom, left to right.
fn annotate(doc: &mut Schematic) {
    let order: Vec<ElementId> = doc
        .sheets_in_tree_order()
        .into_iter()
        .map(|(_, sheet)| sheet.id)
        .collect();
    let symbols = doc.symbols.clone();
    let mut counters: BTreeMap<String, u64> = BTreeMap::new();
    let mut groups = PartGroups::default();
    let mut numbered: HashMap<PartKey, String> = HashMap::new();
    for id in order {
        let Ok(sheet) = sheet_mut(doc, id) else {
            continue;
        };
        let mut indices: Vec<usize> = (0..sheet.components.len()).collect();
        indices.sort_by_key(|&i| (sheet.components[i].at.y, sheet.components[i].at.x));
        for index in indices {
            let component = &mut sheet.components[index];
            let Some(symbol) = symbols.get(&component.symbol) else {
                continue;
            };
            let mut next = || {
                let counter = counters.entry(symbol.reference_prefix.clone()).or_default();
                *counter += 1;
                format!("{}{}", symbol.reference_prefix, counter)
            };
            component.reference = match groups.key(component) {
                Some(key) => numbered.entry(key).or_insert_with(next).clone(),
                None => next(),
            };
        }
    }
}

/// Keeps block ports in line with the hierarchical labels of their sub-sheet.
/// Existing ports stay where they are so that wires do not come off.
fn sync_ports(doc: &mut Schematic) {
    let mut wanted: HashMap<ElementId, Vec<String>> = HashMap::new();
    for sheet in &doc.sheets {
        if sheet.parent.is_some() {
            let mut names: Vec<String> = sheet
                .labels
                .iter()
                // Bus ports carry their member signals; a malformed bus name gets none.
                .filter(|label| {
                    label.kind == LabelKind::Hierarchical
                        && parse_bus_name(&label.name).is_none_or(|parsed| parsed.is_ok())
                })
                .map(|label| label.name.clone())
                .collect();
            names.sort();
            names.dedup();
            wanted.insert(sheet.id, names);
        }
    }
    for sheet in &mut doc.sheets {
        let up_to_date = sheet.instances.iter().all(|instance| {
            let names = wanted.get(&instance.sheet);
            let names = names.map_or(&[][..], Vec::as_slice);
            instance.ports.len() == names.len()
                && instance.ports.iter().all(|port| names.contains(&port.name))
        });
        if up_to_date {
            continue;
        }
        for instance in &mut Arc::make_mut(sheet).instances {
            let names = wanted.get(&instance.sheet).cloned().unwrap_or_default();
            instance.ports.retain(|port| names.contains(&port.name));
            for name in names {
                if instance.ports.iter().any(|port| port.name == name) {
                    continue;
                }
                let slot = (1i64..)
                    .map(|i| Point::new(0, i * 2 * GRID))
                    .find(|at| instance.ports.iter().all(|port| port.at != *at))
                    .unwrap_or_default();
                instance.ports.push(SheetPort { name, at: slot });
                instance.size.y = instance.size.y.max(slot.y + 2 * GRID);
            }
        }
    }
}
