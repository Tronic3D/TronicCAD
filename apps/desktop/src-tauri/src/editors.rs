//! The symbol editor, the footprint editor and the footprint assignment, after
//! KiCad (docs/specs/symbol-footprint-editors.md). Symbols and footprints are
//! saved on their own into the user's TronicCAD libraries; the assignment
//! writes the footprints of the schematic's parts as one undo step.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use tauri::State;
use tronic_library::{
    build_footprint, builtin, check_drawn, compose_units, footprint_group, mount_of, BodySpec,
    DrawnSymbol, FootprintDesign, Mount, PackageGroup, TablePackage, TightPads,
};
use tronic_pcb::{graphics_or_legacy, FootprintDef, FootprintGraphic, Opening, PadDef};
use tronic_project::library_folder::{self, Contents, ModelSource};
use tronic_schematic::{
    check_link, usable_filter, validate_symbol, EditCommand, ElementId, FootprintAssignment,
    Graphic, PartInfo, SymbolDef, SymbolKind, SymbolUnit, MAX_FILTERS, MAX_KEYWORDS,
};

use crate::error::CommandError;
use crate::own_library::{
    drawn_error, library_name, part_id, proposal_provenance, provenance, read_model, writable,
    writable_libraries, Writable, LAST_KEY,
};
use crate::{locked, AppState};

const MM: i64 = 1_000_000;
const MAX_PREFIX: usize = 16;
const MAX_VALUE: usize = 100;
const MAX_DESCRIPTION: usize = 500;
/// Most assignments in one go; a schematic has far fewer parts.
const MAX_ASSIGNMENTS: usize = 10_000;
/// Far more pads than any footprint has.
const MAX_GROUP_PADS: usize = 5_000;

/// The library to save into, made if it is the own library and not there yet.
fn target_library(state: &AppState, library: Option<String>) -> Result<Writable, CommandError> {
    let key = match library {
        Some(key) => key,
        None => writable_libraries(state)?.last,
    };
    let target = writable(state)?
        .into_iter()
        .find(|entry| entry.key == key)
        .ok_or_else(|| CommandError::new("designer.unknownLibrary"))?;
    if !target.present {
        if !target.own {
            return Err(
                CommandError::new("library.notALibraryFolder").with("path", target.path.display())
            );
        }
        library_folder::create(&target.path, "")?;
    }
    Ok(target)
}

fn contents_of(library: &Writable) -> Option<Contents> {
    library_folder::read(&library.path).ok()
}

fn path_text(path: PathBuf) -> String {
    path.display().to_string()
}

// ---------------------------------------------------------------- symbols

/// A symbol of the user's libraries, as the symbol editor lists it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SymbolListEntry {
    id: String,
    name: String,
    library: String,
    pins: usize,
    footprint: Option<String>,
    description: String,
    /// Where the symbol file is.
    file: String,
}

fn symbol_list(state: &AppState) -> Result<Vec<SymbolListEntry>, CommandError> {
    let mut list = Vec::new();
    for library in writable(state)? {
        let Some(contents) = contents_of(&library) else {
            continue;
        };
        for symbol in &contents.symbols {
            let file = contents
                .symbol_files
                .get(&symbol.id)
                .map(|file| path_text(library.path.join(library_folder::SYMBOLS_DIR).join(file)))
                .unwrap_or_default();
            list.push(SymbolListEntry {
                id: symbol.id.clone(),
                name: symbol.name.clone(),
                library: library.key.clone(),
                pins: symbol.pins.len(),
                footprint: symbol.part.footprint.clone(),
                description: symbol.description.clone(),
                file,
            });
        }
    }
    Ok(list)
}

#[tauri::command(async)]
pub fn symbol_editor_list(
    state: State<'_, AppState>,
) -> Result<Vec<SymbolListEntry>, CommandError> {
    symbol_list(&state)
}

/// A symbol opened in the editor: one of the user's, or a copy of another.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditedSymbol {
    symbol: SymbolDef,
    /// The library it is in when it is one of the user's; None for a copy.
    library: Option<String>,
    file: Option<String>,
}

impl EditedSymbol {
    /// One of the user's own symbols, not a copy of another.
    pub(crate) fn is_own(&self) -> bool {
        self.library.is_some()
    }

    pub(crate) fn into_symbol(self) -> SymbolDef {
        self.symbol
    }
}

pub(crate) fn symbol_editor_load_in(
    state: &AppState,
    id: &str,
) -> Result<Option<EditedSymbol>, CommandError> {
    for library in writable(state)? {
        let Some(contents) = contents_of(&library) else {
            continue;
        };
        if let Some(symbol) = contents.symbols.iter().find(|symbol| symbol.id == id) {
            let file = contents
                .symbol_files
                .get(id)
                .map(|file| path_text(library.path.join(library_folder::SYMBOLS_DIR).join(file)));
            return Ok(Some(EditedSymbol {
                symbol: symbol.clone(),
                library: Some(library.key.clone()),
                file,
            }));
        }
    }
    let found = match builtin().into_iter().find(|symbol| symbol.id == id) {
        Some(symbol) => Some(symbol),
        None => crate::sources::kicad_symbol(state, id)?,
    };
    // A symbol kept only in the open project, such as one that came with an
    // import: opened, it is a copy, as with footprints.
    let found = match found {
        Some(symbol) => Some(symbol),
        None => locked(&state.session)?
            .as_ref()
            .and_then(|session| session.schematic().symbols.get(id))
            .map(|symbol| symbol.as_ref().clone()),
    };
    Ok(found.map(|symbol| EditedSymbol {
        symbol,
        library: None,
        file: None,
    }))
}

#[tauri::command(async)]
pub fn symbol_editor_load(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<EditedSymbol>, CommandError> {
    symbol_editor_load_in(&state, &id)
}

/// A symbol as the symbol editor sends it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SymbolSpec {
    name: String,
    reference_prefix: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    keywords: String,
    #[serde(default)]
    footprint_filters: Vec<String>,
    #[serde(default)]
    datasheet: Option<String>,
    #[serde(default)]
    footprint: Option<String>,
    /// The whole symbol; made from the units where there are any.
    symbol: DrawnSymbol,
    #[serde(default)]
    units: Vec<SymbolUnit>,
    /// The user has checked a model's proposal it came from.
    #[serde(default)]
    checked_proposal: bool,
}

fn plain_text(text: &str, max: usize) -> bool {
    text.chars().count() <= max && !text.chars().any(char::is_control)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SymbolSaved {
    id: String,
    symbols: Vec<SymbolListEntry>,
}

/// Checks one unit as it was drawn, both forms, and trims its names.
fn check_unit(unit: &mut SymbolUnit) -> Result<(), CommandError> {
    let name = unit.name.trim().to_owned();
    let bad = || CommandError::new("designer.badUnit").with("unit", name.as_str());
    if name.is_empty() || !plain_text(&name, 16) || name.contains(char::is_whitespace) {
        return Err(bad());
    }
    let tidy = |graphics: &[Graphic], pins: &mut Vec<tronic_schematic::PinDef>| {
        for pin in pins.iter_mut() {
            pin.number = pin.number.trim().to_owned();
        }
        check_drawn(&DrawnSymbol {
            graphics: graphics.to_vec(),
            pins: pins.clone(),
        })
        .map_err(|error| drawn_error(error).with("unit", name.as_str()))
    };
    tidy(&unit.graphics, &mut unit.pins)?;
    if let Some(alternate) = &mut unit.alternate {
        tidy(&alternate.graphics, &mut alternate.pins)?;
        let numbers = |pins: &[tronic_schematic::PinDef]| -> BTreeSet<String> {
            pins.iter().map(|pin| pin.number.clone()).collect()
        };
        if numbers(&alternate.pins) != numbers(&unit.pins) {
            return Err(CommandError::new("designer.alternatePins").with("unit", name.as_str()));
        }
    }
    unit.name = name;
    Ok(())
}

/// Every pin of a symbol needs its pad.
fn pins_have_pads(symbol: &DrawnSymbol, footprint: &FootprintDef) -> Result<(), CommandError> {
    for pin in &symbol.pins {
        let number = pin.number.trim();
        if footprint.pad_of_pin(number, symbol.pins.len()).is_none() {
            return Err(CommandError::new("designer.pinWithoutPad").with("number", number));
        }
    }
    Ok(())
}

pub(crate) fn symbol_editor_save_in(
    state: &AppState,
    mut spec: SymbolSpec,
    library: Option<String>,
    replace: bool,
) -> Result<SymbolSaved, CommandError> {
    if !spec.units.is_empty() {
        for unit in &mut spec.units {
            check_unit(unit)?;
        }
        spec.symbol = compose_units(&spec.units);
    }
    let id = part_id(&spec.name)?;
    let prefix = spec.reference_prefix.trim();
    if prefix.is_empty()
        || prefix.chars().count() > MAX_PREFIX
        || prefix.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(CommandError::new("library.partIncomplete"));
    }
    if !plain_text(&spec.value, MAX_VALUE) || !plain_text(&spec.description, MAX_DESCRIPTION) {
        return Err(CommandError::new("schematic.invalidText"));
    }
    if !plain_text(&spec.keywords, MAX_KEYWORDS) {
        return Err(CommandError::new("designer.badKeywords"));
    }
    let filters: Vec<String> = spec
        .footprint_filters
        .iter()
        .map(|filter| filter.trim().to_owned())
        .filter(|filter| !filter.is_empty())
        .collect();
    if filters.len() > MAX_FILTERS || !filters.iter().all(|filter| usable_filter(filter)) {
        return Err(CommandError::new("designer.badFilter"));
    }
    // Units beside each other may reach further than one drawing.
    if spec.units.is_empty() {
        check_drawn(&spec.symbol).map_err(drawn_error)?;
    }
    let footprint = match spec.footprint.as_deref().map(str::trim) {
        Some(footprint) if !footprint.is_empty() => {
            let find = crate::sources::finder_with(state, false)?;
            let found = find(footprint).ok_or_else(|| {
                CommandError::new("designer.unknownFootprint").with("id", footprint)
            })?;
            pins_have_pads(&spec.symbol, &found)?;
            Some(footprint.to_owned())
        }
        _ => None,
    };
    let datasheet = match spec.datasheet.as_deref().map(str::trim) {
        Some(link) if !link.is_empty() => Some(check_link(link)?),
        _ => None,
    };
    let name = spec.name.trim().to_owned();
    let value = spec.value.trim();
    let symbol = SymbolDef {
        units: spec.units,
        id: id.clone(),
        name: name.clone(),
        category: "custom".to_owned(),
        kind: SymbolKind::Part,
        reference_prefix: prefix.to_owned(),
        default_value: if value.is_empty() {
            name.clone()
        } else {
            value.to_owned()
        },
        description: spec.description.trim().to_owned(),
        graphics: spec.symbol.graphics,
        pins: spec
            .symbol
            .pins
            .into_iter()
            .map(|pin| tronic_schematic::PinDef {
                number: pin.number.trim().to_owned(),
                ..pin
            })
            .collect(),
        part: PartInfo {
            footprint,
            datasheet,
            keywords: spec.keywords.trim().to_owned(),
            footprint_filters: filters,
            ..PartInfo::default()
        },
        provenance: proposal_provenance(spec.checked_proposal),
    };
    validate_symbol(&symbol).map_err(|detail| CommandError::invalid_library(&detail))?;

    let target = target_library(state, library)?;
    for other in writable(state)?
        .iter()
        .filter(|other| other.key != target.key)
    {
        let taken = contents_of(other)
            .is_some_and(|contents| contents.symbols.iter().any(|known| known.id == id));
        if taken {
            return Err(CommandError::new("designer.nameInOtherLibrary")
                .with("name", name.as_str())
                .with("library", library_name(other)));
        }
    }
    let exists = contents_of(&target)
        .is_some_and(|contents| contents.symbols.iter().any(|known| known.id == id));
    if exists && !replace {
        return Err(CommandError::new("designer.partExists").with("name", name.as_str()));
    }
    library_folder::save_symbol(&target.path, &symbol)?;
    locked(&state.data)?.set_setting(LAST_KEY, &target.key)?;
    // An open project that already uses the symbol gets the new one.
    let _ = state.with_session(|session| {
        if session.schematic().symbols.contains_key(&id) {
            session.add_symbols([symbol]);
        }
        Ok(())
    });
    Ok(SymbolSaved {
        id,
        symbols: symbol_list(state)?,
    })
}

#[tauri::command(async)]
pub fn symbol_editor_save(
    state: State<'_, AppState>,
    symbol: SymbolSpec,
    library: Option<String>,
    replace: Option<bool>,
) -> Result<SymbolSaved, CommandError> {
    symbol_editor_save_in(&state, symbol, library, replace.unwrap_or(false))
}

fn library_by_key(state: &AppState, key: &str) -> Result<Writable, CommandError> {
    writable(state)?
        .into_iter()
        .find(|entry| entry.key == key)
        .ok_or_else(|| CommandError::new("designer.unknownLibrary"))
}

#[tauri::command(async)]
pub fn symbol_editor_delete(
    state: State<'_, AppState>,
    id: String,
    library: String,
) -> Result<Vec<SymbolListEntry>, CommandError> {
    let target = library_by_key(&state, &library)?;
    library_folder::remove_symbol(&target.path, &id)?;
    symbol_list(&state)
}

// ------------------------------------------------------------- footprints

fn mount_text(mount: Mount) -> &'static str {
    match mount {
        Mount::Smd => "smd",
        Mount::Tht => "tht",
        Mount::Mechanical => "mechanical",
    }
}

fn kicad_mount_text(mount: tronic_kicad::Mount) -> &'static str {
    match mount {
        tronic_kicad::Mount::Smd => "smd",
        tronic_kicad::Mount::Tht => "tht",
        tronic_kicad::Mount::Mechanical => "mechanical",
    }
}

/// Numbered pads, each number once.
fn pad_count(footprint: &FootprintDef) -> usize {
    footprint
        .pads
        .iter()
        .filter(|pad| !pad.number.is_empty())
        .map(|pad| pad.number.as_str())
        .collect::<BTreeSet<_>>()
        .len()
}

/// A footprint of the user's libraries, as the footprint editor lists it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FootprintListEntry {
    id: String,
    name: String,
    library: String,
    group: PackageGroup,
    mount: &'static str,
    pads: usize,
    /// Where its 3D model file is, if it has one.
    model: Option<String>,
    file: String,
}

fn footprint_list(state: &AppState) -> Result<Vec<FootprintListEntry>, CommandError> {
    let mut list = Vec::new();
    for library in writable(state)? {
        let Some(contents) = contents_of(&library) else {
            continue;
        };
        for stored in &contents.footprints {
            let footprint = &stored.footprint;
            list.push(FootprintListEntry {
                id: footprint.id.clone(),
                name: footprint.name.clone(),
                library: library.key.clone(),
                group: footprint_group(footprint),
                mount: mount_text(mount_of(footprint)),
                pads: pad_count(footprint),
                model: stored
                    .model
                    .as_ref()
                    .map(|model| path_text(Contents::model_path(&library.path, model))),
                file: path_text(
                    library
                        .path
                        .join(library_folder::FOOTPRINTS_DIR)
                        .join(&stored.file),
                ),
            });
        }
    }
    list.sort_by_key(|entry| entry.name.to_lowercase());
    Ok(list)
}

#[tauri::command(async)]
pub fn footprint_editor_list(
    state: State<'_, AppState>,
) -> Result<Vec<FootprintListEntry>, CommandError> {
    footprint_list(&state)
}

/// Where a footprint's model is and how it sits.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelPlacement {
    pub(crate) path: PathBuf,
    scale: f32,
    z_offset: f32,
    /// Shift in millimetres, x and y with Y up, z upwards.
    #[serde(default)]
    offset: [f32; 3],
    /// Turn in degrees about X, then Y, then Z.
    #[serde(default)]
    rotate: [f32; 3],
}

impl ModelPlacement {
    fn of(path: PathBuf, model: &library_folder::ModelRef) -> Self {
        // A packed file is shown as it is on the disk.
        let path = crate::own_library::model_file(path.clone()).map_or(path, |(found, _)| found);
        Self {
            path,
            scale: model.scale,
            z_offset: model.z_offset,
            offset: model.offset,
            rotate: model.rotate,
        }
    }

    fn reference(&self) -> library_folder::ModelRef {
        library_folder::ModelRef {
            file: self
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            scale: self.scale,
            z_offset: self.z_offset,
            offset: self.offset,
            rotate: self.rotate,
        }
    }

    /// Checks the numbers and the path, and reads the model once, so that
    /// one that cannot be used is reported here.
    fn check(&self) -> Result<(), CommandError> {
        let finite = self
            .offset
            .iter()
            .chain(&self.rotate)
            .all(|value| value.is_finite() && value.abs() <= MAX_PLACEMENT);
        if !(self.scale.is_finite() && self.scale > 0.0 && self.z_offset.is_finite() && finite) {
            return Err(CommandError::new("model.invalidPlacement"));
        }
        if !self.path.is_absolute() {
            return Err(CommandError::new("designer.modelPath"));
        }
        read_model(&self.path)?;
        Ok(())
    }
}

/// Larger shifts (mm) and turns (degrees) are typing errors.
const MAX_PLACEMENT: f32 = 1000.0;

/// A footprint opened in the editor.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditedFootprint {
    id: String,
    name: String,
    /// The library it is in when it is one of the user's; None for a copy.
    library: Option<String>,
    file: Option<String>,
    pads: Vec<PadDef>,
    graphics: Vec<FootprintGraphic>,
    openings: Vec<Opening>,
    body: BodySpec,
    /// Whether the footprint has a 3D body; otherwise `body` only suggests a
    /// size.
    has_body: bool,
    /// Whether the 3D body is more than a plain box, such as leads from a
    /// dimension table; it is kept unless the body is changed.
    shaped_body: bool,
    model: Option<ModelPlacement>,
    group: PackageGroup,
    mount: &'static str,
}

/// The box around a footprint's 3D body, or around its courtyard.
fn body_of(footprint: &FootprintDef) -> BodySpec {
    let least = MM / 10;
    if let Some(first) = footprint.body.first() {
        let (mut min_x, mut min_y, mut max_x, mut max_y, mut top) =
            (i64::MAX, i64::MAX, i64::MIN, i64::MIN, 0);
        for part in &footprint.body {
            min_x = min_x.min(part.center.x - part.size.x / 2);
            max_x = max_x.max(part.center.x + part.size.x / 2);
            min_y = min_y.min(part.center.y - part.size.y / 2);
            max_y = max_y.max(part.center.y + part.size.y / 2);
            top = top.max(part.z + part.height);
        }
        return BodySpec {
            width: (max_x - min_x).max(least),
            length: (max_y - min_y).max(least),
            height: top.max(least),
            color: first.color,
        };
    }
    let [a, b] = footprint.courtyard;
    BodySpec {
        width: (b.x - a.x).abs().max(least),
        length: (b.y - a.y).abs().max(least),
        height: MM,
        color: [32, 32, 36],
    }
}

fn edited(
    footprint: FootprintDef,
    library: Option<String>,
    file: Option<String>,
    model: Option<ModelPlacement>,
) -> EditedFootprint {
    let solids = footprint.solids();
    let has_body = !solids.is_empty();
    let shaped_body = solids.len() > 1 || solids.iter().any(|part| part.shape.is_some());
    EditedFootprint {
        graphics: graphics_or_legacy(&footprint),
        body: body_of(&footprint),
        has_body,
        shaped_body,
        group: footprint_group(&footprint),
        mount: mount_text(mount_of(&footprint)),
        id: footprint.id,
        name: footprint.name,
        library,
        file,
        pads: footprint.pads,
        openings: footprint.openings,
        model,
    }
}

pub(crate) fn footprint_editor_load_in(
    state: &AppState,
    id: &str,
) -> Result<Option<EditedFootprint>, CommandError> {
    for library in writable(state)? {
        let Some(contents) = contents_of(&library) else {
            continue;
        };
        if let Some(stored) = contents
            .footprints
            .into_iter()
            .find(|stored| stored.footprint.id == id)
        {
            let model = stored
                .model
                .as_ref()
                .map(|model| ModelPlacement::of(Contents::model_path(&library.path, model), model));
            let file = path_text(
                library
                    .path
                    .join(library_folder::FOOTPRINTS_DIR)
                    .join(&stored.file),
            );
            return Ok(Some(edited(
                stored.footprint,
                Some(library.key.clone()),
                Some(file),
                model,
            )));
        }
    }
    let find = crate::sources::finder_with(state, false)?;
    if let Some(footprint) = find(id) {
        // A footprint of the TronicCAD library keeps its model in the copy.
        let model = crate::base_library::index(state)
            .and_then(|base| crate::base_library::model_ref(&base, id))
            .map(|(path, model)| ModelPlacement::of(path, &model));
        return Ok(Some(edited(footprint, None, None, model)));
    }
    // A footprint kept only in the open project, such as one that came with an
    // import: read from it, never written. Opened, it is a copy.
    let session = locked(&state.session)?;
    Ok(session
        .as_ref()
        .and_then(|session| session.board().footprint_defs.get(id))
        .map(|footprint| edited(footprint.as_ref().clone(), None, None, None)))
}

#[tauri::command(async)]
pub fn footprint_editor_load(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<EditedFootprint>, CommandError> {
    footprint_editor_load_in(&state, &id)
}

/// A footprint as the footprint editor sends it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FootprintSpec {
    name: String,
    pads: Vec<PadDef>,
    #[serde(default)]
    graphics: Vec<FootprintGraphic>,
    #[serde(default)]
    openings: Vec<Opening>,
    body: BodySpec,
    /// Without a 3D body: the part shows as its footprint only.
    #[serde(default)]
    outline_only: bool,
    /// Keeps the shaped 3D body of the footprint it was opened from.
    #[serde(default)]
    keep_body_of: Option<String>,
    /// A datasheet's dimension table: the 3D body comes from it.
    #[serde(default)]
    package: Option<TablePackage>,
    #[serde(default)]
    pub(crate) model: Option<ModelPlacement>,
    /// The user has checked a model's proposal it came from.
    #[serde(default)]
    checked_proposal: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FootprintSaved {
    id: String,
    tight: Vec<TightPads>,
    footprints: Vec<FootprintListEntry>,
}

pub(crate) fn footprint_editor_save_in(
    state: &AppState,
    spec: FootprintSpec,
    library: Option<String>,
    replace: bool,
) -> Result<FootprintSaved, CommandError> {
    let id = part_id(&spec.name)?;
    let design = FootprintDesign {
        name: spec.name.trim().to_owned(),
        pads: spec.pads,
        body: spec.body,
        outline_only: spec.outline_only,
        package: spec.package,
        graphics: spec.graphics,
        openings: spec.openings,
    };
    let (mut footprint, tight) =
        build_footprint(&id, &design, proposal_provenance(spec.checked_proposal))?;
    if let Some(original) = spec.keep_body_of.as_deref() {
        let find = crate::sources::finder_with(state, false)?;
        if let Some(found) = find(original).filter(|found| !found.solids().is_empty()) {
            footprint.body = found.body;
        }
    }
    if let Some(model) = &spec.model {
        model.check()?;
    }
    let target = target_library(state, library)?;
    for other in writable(state)?
        .iter()
        .filter(|other| other.key != target.key)
    {
        let taken = contents_of(other).is_some_and(|contents| {
            contents
                .footprints
                .iter()
                .any(|known| known.footprint.id == id)
        });
        if taken {
            return Err(CommandError::new("designer.nameInOtherLibrary")
                .with("name", footprint.name.as_str())
                .with("library", library_name(other)));
        }
    }
    let exists = contents_of(&target).is_some_and(|contents| {
        contents
            .footprints
            .iter()
            .any(|known| known.footprint.id == id)
    });
    if exists && !replace {
        return Err(
            CommandError::new("designer.footprintExists").with("name", footprint.name.as_str())
        );
    }
    let model = match &spec.model {
        Some(placement) => ModelSource::File {
            path: &placement.path,
            scale: placement.scale,
            z_offset: placement.z_offset,
            offset: placement.offset,
            rotate: placement.rotate,
        },
        None => ModelSource::None,
    };
    library_folder::save_footprint(&target.path, &footprint, model)?;
    locked(&state.data)?.set_setting(LAST_KEY, &target.key)?;
    Ok(FootprintSaved {
        id,
        tight,
        footprints: footprint_list(state)?,
    })
}

#[tauri::command(async)]
pub fn footprint_editor_save(
    state: State<'_, AppState>,
    footprint: FootprintSpec,
    library: Option<String>,
    replace: Option<bool>,
) -> Result<FootprintSaved, CommandError> {
    footprint_editor_save_in(&state, footprint, library, replace.unwrap_or(false))
}

/// What the footprint editor shows of a footprint in 3D: the part with its
/// model or body on a plate, and the pads and print for that plate's face.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FootprintPreview {
    scene: tronic_3d::Scene,
    board: tronic_pcb::BoardView,
    /// The model could not be read; the body shows instead, if there is one.
    model_failed: bool,
}

pub(crate) fn footprint_editor_preview_in(
    state: &AppState,
    spec: FootprintSpec,
) -> Result<FootprintPreview, CommandError> {
    if spec.pads.len() > MAX_GROUP_PADS {
        return Err(CommandError::new("designer.tooManyPads"));
    }
    let id = "preview".to_owned();
    let design = FootprintDesign {
        name: spec.name.trim().to_owned(),
        pads: spec.pads,
        body: spec.body,
        outline_only: spec.outline_only,
        package: spec.package,
        graphics: spec.graphics,
        openings: spec.openings,
    };
    let (mut footprint, _) = build_footprint(&id, &design, provenance())?;
    if let Some(original) = spec.keep_body_of.as_deref() {
        let find = crate::sources::finder_with(state, false)?;
        if let Some(found) = find(original).filter(|found| !found.solids().is_empty()) {
            footprint.body = found.body;
        }
    }
    let mut model_failed = false;
    if let Some(placement) = &spec.model {
        let usable = placement
            .offset
            .iter()
            .chain(&placement.rotate)
            .all(|value| value.is_finite() && value.abs() <= MAX_PLACEMENT)
            && placement.scale.is_finite()
            && placement.scale > 0.0
            && placement.z_offset.is_finite();
        footprint.model = usable
            .then(|| crate::own_library::model_at(placement.path.clone(), &placement.reference()))
            .flatten();
        model_failed = footprint.model.is_none();
    }
    let mut board = tronic_pcb::Board::default();
    board
        .footprint_defs
        .insert(id.clone(), std::sync::Arc::new(footprint));
    board.footprints = std::sync::Arc::new(vec![tronic_pcb::FootprintInstance {
        source: None,
        reference_at: None,
        id: board.next_id,
        reference: String::new(),
        value: String::new(),
        footprint: id,
        at: tronic_schematic::Point::default(),
        rotation: tronic_schematic::Rotation::R0,
        bottom: false,
        pad_nets: BTreeMap::new(),
        locked: false,
    }]);
    board.next_id += 1;
    Ok(FootprintPreview {
        scene: tronic_3d::build_scene(&board),
        board: tronic_pcb::board_view(&board),
        model_failed,
    })
}

#[tauri::command(async)]
pub fn footprint_editor_preview(
    state: State<'_, AppState>,
    footprint: FootprintSpec,
) -> Result<FootprintPreview, CommandError> {
    footprint_editor_preview_in(&state, footprint)
}

/// The group and mount the pads of a footprint being drawn give, shown while
/// drawing. Only the pads count; at most `MAX_GROUP_PADS` of them.
#[tauri::command(async)]
pub fn footprint_editor_group(
    pads: Vec<PadDef>,
) -> Result<(PackageGroup, &'static str), CommandError> {
    if pads.len() > MAX_GROUP_PADS {
        return Err(CommandError::new("designer.tooManyPads"));
    }
    let footprint = FootprintDef {
        openings: Vec::new(),
        id: String::new(),
        name: String::new(),
        pads,
        silk: Vec::new(),
        courtyard: [tronic_schematic::Point::default(); 2],
        provenance: provenance(),
        body: Vec::new(),
        model: None,
        graphics: Vec::new(),
    };
    Ok((
        footprint_group(&footprint),
        mount_text(mount_of(&footprint)),
    ))
}

pub(crate) fn footprint_editor_delete_in(
    state: &AppState,
    id: &str,
    library: &str,
) -> Result<Vec<FootprintListEntry>, CommandError> {
    let target = library_by_key(state, library)?;
    if let Some(contents) = contents_of(&target) {
        let users: Vec<&str> = contents
            .symbols
            .iter()
            .filter(|symbol| symbol.part.footprint.as_deref() == Some(id))
            .map(|symbol| symbol.name.as_str())
            .collect();
        if !users.is_empty() {
            return Err(
                CommandError::new("designer.footprintInUse").with("symbols", users.join(", "))
            );
        }
    }
    library_folder::remove_footprint(&target.path, id)?;
    footprint_list(state)
}

#[tauri::command(async)]
pub fn footprint_editor_delete(
    state: State<'_, AppState>,
    id: String,
    library: String,
) -> Result<Vec<FootprintListEntry>, CommandError> {
    footprint_editor_delete_in(&state, &id, &library)
}

// ------------------------------------------------------------- assignment

/// A footprint library as the assignment lists it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignLibrary {
    key: String,
    name: String,
    /// "builtin" (the TronicCAD library), "own" or "kicad".
    kind: &'static str,
    count: usize,
}

const BUILTIN_KEY: &str = "tronic";

fn own_key(library: &Writable) -> String {
    format!("own:{}", library.key)
}

#[tauri::command(async)]
pub fn assign_libraries(state: State<'_, AppState>) -> Result<Vec<AssignLibrary>, CommandError> {
    // The TronicCAD library is the base library that comes with the program.
    let mut list = vec![AssignLibrary {
        key: BUILTIN_KEY.to_owned(),
        name: String::new(),
        kind: "builtin",
        count: crate::base_library::index(&state).map_or(0, |base| base.footprints()),
    }];
    for library in writable(&state)? {
        if let Some(contents) = contents_of(&library) {
            list.push(AssignLibrary {
                key: own_key(&library),
                name: if library.own {
                    String::new()
                } else {
                    library_name(&library)
                },
                kind: "own",
                count: contents.footprints.len(),
            });
        }
    }
    let mut kicad: BTreeMap<String, usize> = BTreeMap::new();
    for index in crate::sources::enabled_indexes(&state)? {
        for footprint in index.footprints() {
            *kicad.entry(footprint.library.clone()).or_default() += 1;
        }
    }
    list.extend(kicad.into_iter().map(|(name, count)| AssignLibrary {
        key: format!("kicad:{name}"),
        name,
        kind: "kicad",
        count,
    }));
    Ok(list)
}

/// A footprint as the assignment offers it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignFootprint {
    id: String,
    name: String,
    /// The key of its library in `assign_libraries`.
    library: String,
    /// The library it comes from, such as "Capacitor_SMD", for the category of
    /// a reference designator; empty for own footprints, which have none.
    category: String,
    pads: usize,
    mount: Option<&'static str>,
    /// Known for TronicCAD and own footprints; KiCad ones are read only
    /// when shown.
    group: Option<PackageGroup>,
}

fn known_footprint(footprint: &FootprintDef, library: String) -> AssignFootprint {
    AssignFootprint {
        id: footprint.id.clone(),
        name: footprint.name.clone(),
        library,
        category: String::new(),
        pads: pad_count(footprint),
        mount: Some(mount_text(mount_of(footprint))),
        group: Some(footprint_group(footprint)),
    }
}

/// The footprints of one library, or of all with None.
#[tauri::command(async)]
pub fn assign_footprints(
    state: State<'_, AppState>,
    library: Option<String>,
) -> Result<Vec<AssignFootprint>, CommandError> {
    let wanted = |key: &str| library.as_deref().is_none_or(|chosen| chosen == key);
    let mut list = Vec::new();
    if let Some(base) = crate::base_library::index(&state).filter(|_| wanted(BUILTIN_KEY)) {
        list.extend(base.index.footprints().map(|footprint| AssignFootprint {
            id: crate::base_library::id(&footprint.name),
            name: footprint.name.clone(),
            library: BUILTIN_KEY.to_owned(),
            category: footprint.library.clone(),
            pads: footprint.pads.len(),
            mount: footprint.mount().map(kicad_mount_text),
            group: None,
        }));
    }
    for own in writable(&state)? {
        let key = own_key(&own);
        if !wanted(&key) {
            continue;
        }
        if let Some(contents) = contents_of(&own) {
            list.extend(
                contents
                    .footprints
                    .iter()
                    .map(|stored| known_footprint(&stored.footprint, key.clone())),
            );
        }
    }
    let kicad_wanted = library
        .as_deref()
        .is_none_or(|chosen| chosen.starts_with("kicad:"));
    if kicad_wanted {
        for index in crate::sources::enabled_indexes(&state)? {
            for footprint in index.footprints() {
                let key = format!("kicad:{}", footprint.library);
                if !wanted(&key) {
                    continue;
                }
                list.push(AssignFootprint {
                    id: footprint.id(),
                    name: footprint.name.clone(),
                    library: key,
                    category: footprint.library.clone(),
                    pads: footprint.pads.len(),
                    mount: footprint.mount().map(kicad_mount_text),
                    group: None,
                });
            }
        }
    }
    Ok(list)
}

/// The definition of a footprint the project holds itself, such as one that
/// came with an imported design: the copy on the board.
fn project_footprint(state: &AppState, id: &str) -> Result<FootprintDef, CommandError> {
    state
        .with_session(|session| {
            Ok(session
                .board()
                .footprint_defs
                .get(id)
                .map(|def| (**def).clone()))
        })?
        .or_else(|| {
            crate::sources::finder_with(state, false)
                .ok()
                .and_then(|find| find(id))
        })
        .ok_or_else(|| CommandError::new("designer.unknownFootprint").with("id", id))
}

/// Footprints of the TronicCAD and the user's libraries with the same pad
/// count, pitch and about the same size as `footprint`, the nearest first.
#[tauri::command(async)]
pub fn assign_similar(
    state: State<'_, AppState>,
    footprint: String,
) -> Result<Vec<AssignFootprint>, CommandError> {
    const LIMIT: usize = 40;
    let wanted = project_footprint(&state, &footprint)?;
    let Some(pattern) = tronic_kicad::index::pad_pattern(&wanted) else {
        return Ok(Vec::new());
    };
    let mut found: Vec<(f64, AssignFootprint)> = Vec::new();
    if let Some(base) = crate::base_library::index(&state) {
        for entry in base.index.footprints() {
            let Some(distance) = entry.pattern.and_then(|other| pattern.distance(&other)) else {
                continue;
            };
            found.push((
                distance,
                AssignFootprint {
                    id: crate::base_library::id(&entry.name),
                    name: entry.name.clone(),
                    library: BUILTIN_KEY.to_owned(),
                    category: entry.library.clone(),
                    pads: entry.pads.len(),
                    mount: entry.mount().map(kicad_mount_text),
                    group: None,
                },
            ));
        }
    }
    for own in writable(&state)? {
        let key = own_key(&own);
        if let Some(contents) = contents_of(&own) {
            for stored in &contents.footprints {
                let other = tronic_kicad::index::pad_pattern(&stored.footprint);
                if let Some(distance) = other.and_then(|other| pattern.distance(&other)) {
                    found.push((distance, known_footprint(&stored.footprint, key.clone())));
                }
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
    Ok(found
        .into_iter()
        .take(LIMIT)
        .map(|(_, entry)| entry)
        .collect())
}

/// Copies a footprint the project holds itself into the user's library, so
/// that other projects can use it. Returns its new id there.
#[tauri::command(async)]
pub fn assign_adopt(
    state: State<'_, AppState>,
    footprint: String,
    library: Option<String>,
) -> Result<String, CommandError> {
    let mut definition = project_footprint(&state, &footprint)?;
    let name = footprint
        .split_once(':')
        .map_or(footprint.as_str(), |(_, name)| name)
        .to_owned();
    let id = part_id(&name)?;
    let target = target_library(&state, library)?;
    let taken = writable(&state)?.iter().any(|other| {
        contents_of(other).is_some_and(|contents| {
            contents
                .footprints
                .iter()
                .any(|known| known.footprint.id == id)
        })
    });
    if taken {
        return Err(CommandError::new("designer.footprintExists").with("name", name.as_str()));
    }
    definition.id = id.clone();
    definition.name = name;
    library_folder::save_footprint(&target.path, &definition, ModelSource::None)?;
    Ok(id)
}

/// A part of the schematic in the assignment.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignPart {
    sheet: ElementId,
    id: ElementId,
    reference: String,
    value: String,
    symbol: String,
    symbol_name: String,
    /// Distinct pin numbers of the symbol.
    pins: usize,
    filters: Vec<String>,
    /// Chosen for this part; None uses the symbol's own.
    footprint: Option<String>,
    symbol_footprint: Option<String>,
}

/// "R10" after "R9": the letters, then the number.
pub(crate) fn reference_key(reference: &str) -> (String, u64, String) {
    let letters: String = reference
        .chars()
        .take_while(|c| !c.is_ascii_digit())
        .collect();
    let rest = &reference[letters.len()..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let number = digits.parse().unwrap_or(u64::MAX);
    (letters, number, rest[digits.len()..].to_owned())
}

pub(crate) fn assign_parts_in(state: &AppState) -> Result<Vec<AssignPart>, CommandError> {
    state.with_session(|session| {
        let schematic = session.schematic();
        let mut list = Vec::new();
        // A part drawn in units has one footprint.
        let mut seen = BTreeSet::new();
        for sheet in &schematic.sheets {
            for component in &sheet.components {
                let Some(symbol) = schematic.symbols.get(&component.symbol) else {
                    continue;
                };
                if symbol.kind == SymbolKind::SupplyPort || component.reference.starts_with('#') {
                    continue;
                }
                if component.unit.is_some()
                    && !seen.insert((&component.reference, &component.symbol))
                {
                    continue;
                }
                let pins: BTreeSet<&str> =
                    symbol.pins.iter().map(|pin| pin.number.as_str()).collect();
                list.push(AssignPart {
                    sheet: sheet.id,
                    id: component.id,
                    reference: component.reference.clone(),
                    value: component.value.clone(),
                    symbol: symbol.id.clone(),
                    symbol_name: symbol.name.clone(),
                    pins: pins.len(),
                    filters: symbol.part.footprint_filters.clone(),
                    footprint: component.footprint.clone(),
                    symbol_footprint: symbol.part.footprint.clone(),
                });
            }
        }
        list.sort_by_key(|part| reference_key(&part.reference));
        Ok(list)
    })
}

#[tauri::command(async)]
pub fn assign_parts(state: State<'_, AppState>) -> Result<Vec<AssignPart>, CommandError> {
    assign_parts_in(&state)
}

/// Writes the footprints of the assignment into the schematic as one undo
/// step. Every footprint must be known.
pub(crate) fn assign_apply_in(
    state: &AppState,
    assignments: Vec<FootprintAssignment>,
) -> Result<Vec<AssignPart>, CommandError> {
    if assignments.len() > MAX_ASSIGNMENTS {
        return Err(CommandError::new("schematic.invalidText"));
    }
    let find = crate::sources::finder_with(state, false)?;
    for assignment in &assignments {
        if let Some(id) = assignment.footprint.as_deref() {
            if find(id.trim()).is_none() {
                return Err(CommandError::new("designer.unknownFootprint").with("id", id));
            }
        }
    }
    state.with_session(|session| {
        session.apply(EditCommand::AssignFootprints { assignments })?;
        Ok(())
    })?;
    assign_parts_in(state)
}

#[tauri::command(async)]
pub fn assign_apply(
    state: State<'_, AppState>,
    assignments: Vec<FootprintAssignment>,
) -> Result<Vec<AssignPart>, CommandError> {
    assign_apply_in(&state, assignments)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use tronic_project::ProjectSession;
    use tronic_schematic::Rotation;

    #[test]
    fn references_sort_by_letters_then_number() {
        let mut list = vec!["R10", "C1", "R9", "R1A", "U2", "R1"];
        list.sort_by_key(|reference| reference_key(reference));
        assert_eq!(list, vec!["C1", "R1", "R1A", "R9", "R10", "U2"]);
    }

    struct Setup {
        state: AppState,
        dir: tempfile::TempDir,
    }

    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let mut state = AppState::for_tests().unwrap();
        state.data_directory = Some(dir.path().join("data"));
        state.library_home = Some(dir.path().join("Bibliotheken").join("Eigene"));
        Setup { state, dir }
    }

    fn footprint(name: &str, numbers: &[&str]) -> FootprintSpec {
        let pads: Vec<serde_json::Value> = numbers
            .iter()
            .enumerate()
            .map(|(index, number)| {
                serde_json::json!({
                    "number": number,
                    "at": { "x": index as i64 * 2_540_000, "y": 0 },
                    "size": { "x": 1_600_000, "y": 1_600_000 },
                    "shape": "round",
                    "drill": 800_000,
                    "plated": true
                })
            })
            .collect();
        serde_json::from_value(serde_json::json!({
            "name": name,
            "pads": pads,
            "graphics": [
                { "layer": "silk", "width": 120_000,
                  "shape": { "type": "circle", "center": { "x": 0, "y": 0 }, "radius": 2_000_000 } },
                { "layer": "fab", "width": 100_000,
                  "shape": { "type": "text", "at": { "x": 0, "y": 3_000_000 }, "text": "REF", "height": 1_000_000 } }
            ],
            "body": { "width": 5_000_000, "length": 3_000_000, "height": 4_000_000, "color": [20, 20, 20] }
        }))
        .unwrap()
    }

    fn symbol(name: &str, numbers: &[&str], footprint: Option<&str>) -> SymbolSpec {
        let pins: Vec<serde_json::Value> = numbers
            .iter()
            .enumerate()
            .map(|(index, number)| {
                serde_json::json!({
                    "number": number, "name": format!("P{number}"), "kind": "passive",
                    "at": { "x": -7_620_000, "y": index as i64 * 2_540_000 },
                    "direction": "right", "length": 7_620_000, "style": "inverted"
                })
            })
            .collect();
        serde_json::from_value(serde_json::json!({
            "name": name,
            "referencePrefix": "Q",
            "value": "",
            "description": "Ein Transistor",
            "keywords": "npn schalter",
            "footprintFilters": [" TO?92* ", ""],
            "footprint": footprint,
            "symbol": { "graphics": [], "pins": pins }
        }))
        .unwrap()
    }

    #[test]
    fn a_symbol_in_units_is_saved_with_a_wide_drawing_made_from_them() {
        let s = setup();
        let pin = |number: &str, x: i64| {
            serde_json::json!({ "number": number, "name": "", "kind": "passive",
                "at": { "x": x * 1_270_000, "y": 0 }, "direction": "right", "length": 2_540_000 })
        };
        let spec = |units: serde_json::Value| -> SymbolSpec {
            serde_json::from_value(serde_json::json!({
                "name": "Dual", "referencePrefix": "U",
                "symbol": { "graphics": [], "pins": [] }, "units": units
            }))
            .unwrap()
        };
        let save = |units| symbol_editor_save_in(&s.state, spec(units), None, false);
        let error = save(serde_json::json!([
            { "name": "A", "graphics": [], "pins": [pin("1", 0)] },
            { "name": "B 2", "graphics": [], "pins": [pin("2", 0)] }
        ]))
        .unwrap_err();
        assert_eq!(error.code, "designer.badUnit");
        // The second form must show the same pins.
        let error = save(serde_json::json!([
            { "name": "A", "graphics": [], "pins": [pin("1", 0)],
              "alternate": { "graphics": [], "pins": [pin("9", 0)] } }
        ]))
        .unwrap_err();
        assert_eq!(error.code, "designer.alternatePins");
        assert_eq!(error.params.get("unit").map(String::as_str), Some("A"));

        save(serde_json::json!([
            { "name": "A", "graphics": [], "pins": [pin("1", 0), pin("8", 4)],
              "alternate": { "graphics": [], "pins": [pin("1", 2), pin("8", 4)] } },
            { "name": " B ", "graphics": [], "pins": [pin("2", 0), pin("8", 4)] }
        ]))
        .unwrap();
        let symbol = symbol_editor_load_in(&s.state, "own:Dual")
            .unwrap()
            .unwrap()
            .symbol;
        let names: Vec<&str> = symbol.units.iter().map(|unit| unit.name.as_str()).collect();
        assert_eq!(names, ["A", "B"]);
        assert!(symbol.units[0].alternate.is_some());
        let mut numbers: Vec<&str> = symbol.pins.iter().map(|pin| pin.number.as_str()).collect();
        numbers.sort_unstable();
        assert_eq!(numbers, ["1", "2", "8"]);
    }

    #[test]
    fn symbol_and_footprint_are_saved_apart_and_refer_to_each_other() {
        let s = setup();
        let saved = footprint_editor_save_in(
            &s.state,
            footprint("TO-92 eigen", &["1", "2", "3"]),
            None,
            false,
        )
        .unwrap();
        assert_eq!(saved.id, "own:TO-92 eigen");
        let listed = &saved.footprints[0];
        // Three round pads 2.54 mm apart in a row: a header, not a TO-92 (1.27 mm).
        assert_eq!(listed.group, PackageGroup::Header);
        assert_eq!(listed.mount, "tht");
        assert!(
            listed.file.ends_with("TO-92 eigen.tronicfp"),
            "{}",
            listed.file
        );

        // A pin without its pad is refused, an unknown footprint too.
        let error = symbol_editor_save_in(
            &s.state,
            symbol("BC547", &["1", "4"], Some("own:TO-92 eigen")),
            None,
            false,
        )
        .unwrap_err();
        assert_eq!(error.code, "designer.pinWithoutPad");
        let error = symbol_editor_save_in(
            &s.state,
            symbol("BC547", &["1"], Some("own:nichts")),
            None,
            false,
        )
        .unwrap_err();
        assert_eq!(error.code, "designer.unknownFootprint");

        let saved = symbol_editor_save_in(
            &s.state,
            symbol("BC547", &["1", "2", "3"], Some("own:TO-92 eigen")),
            None,
            false,
        )
        .unwrap();
        let entry = &saved.symbols[0];
        assert_eq!(entry.footprint.as_deref(), Some("own:TO-92 eigen"));
        assert!(entry.file.ends_with("BC547.tronicsym"));
        let loaded = symbol_editor_load_in(&s.state, "own:BC547")
            .unwrap()
            .unwrap();
        assert_eq!(loaded.library.as_deref(), Some("own"));
        assert_eq!(loaded.symbol.part.keywords, "npn schalter");
        assert_eq!(
            loaded.symbol.part.footprint_filters,
            vec!["TO?92*".to_owned()]
        );
        assert_eq!(
            loaded.symbol.pins[0].style,
            tronic_schematic::PinStyle::Inverted
        );
        assert_eq!(loaded.symbol.default_value, "BC547");

        // Saving the same name again asks first.
        let error = symbol_editor_save_in(
            &s.state,
            symbol("BC547", &["1", "2", "3"], None),
            None,
            false,
        )
        .unwrap_err();
        assert_eq!(error.code, "designer.partExists");
        symbol_editor_save_in(
            &s.state,
            symbol("BC547", &["1", "2", "3"], Some("own:TO-92 eigen")),
            None,
            true,
        )
        .unwrap();

        // The footprint stays while a symbol uses it.
        let error = footprint_editor_delete_in(&s.state, "own:TO-92 eigen", "own").unwrap_err();
        assert_eq!(error.code, "designer.footprintInUse");
        assert_eq!(
            error.params.get("symbols").map(String::as_str),
            Some("BC547")
        );
        library_folder::remove_symbol(
            &s.dir.path().join("Bibliotheken").join("Eigene"),
            "own:BC547",
        )
        .unwrap();
        assert!(
            footprint_editor_delete_in(&s.state, "own:TO-92 eigen", "own")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_hole_is_saved_though_pin_and_pad_have_different_numbers() {
        let s = setup();
        // The only pin of a hole goes to its only pad, whatever their numbers.
        footprint_editor_save_in(&s.state, footprint("Bohrung", &["1"]), None, false).unwrap();
        symbol_editor_save_in(
            &s.state,
            symbol("Bohrung", &["MP"], Some("own:Bohrung")),
            None,
            false,
        )
        .unwrap();
    }

    #[test]
    fn a_drawn_footprint_prints_its_silkscreen_and_opens_with_its_drawing() {
        let s = setup();
        footprint_editor_save_in(&s.state, footprint("Rund", &["1", "2"]), None, false).unwrap();
        let loaded = footprint_editor_load_in(&s.state, "own:Rund")
            .unwrap()
            .unwrap();
        assert_eq!(loaded.graphics.len(), 2);
        assert_eq!(loaded.library.as_deref(), Some("own"));
        assert_eq!(loaded.body.height, 4_000_000);
        let find = crate::sources::finder_with(&s.state, false).unwrap();
        let stored = find("own:Rund").unwrap();
        // The circle on the silkscreen, the fab text not.
        assert_eq!(stored.silk.len(), 36);
        // A built-in footprint opens as a copy, its print as lines.
        let copy = footprint_editor_load_in(&s.state, "chip:0805")
            .unwrap()
            .unwrap();
        assert_eq!(copy.library, None);
        assert!(!copy.graphics.is_empty());
        assert_eq!(copy.group, PackageGroup::TwoPad);
        // Bad drawings are refused with their number.
        let mut bad = footprint("Schlecht", &["1"]);
        bad.graphics.push(serde_json::from_value(serde_json::json!({
            "layer": "silk", "width": 100_000,
            "shape": { "type": "line", "points": [{ "x": 0, "y": 0 }, { "x": 200_000_000, "y": 0 }] }
        })).unwrap());
        let error = footprint_editor_save_in(&s.state, bad, None, false).unwrap_err();
        assert_eq!(error.code, "designer.graphicTooFar");
        assert_eq!(error.params.get("index").map(String::as_str), Some("3"));
    }

    #[test]
    fn a_footprint_saved_without_a_body_shows_nothing_in_3d() {
        let s = setup();
        let mut spec = footprint("Bohrung", &["1"]);
        spec.outline_only = true;
        footprint_editor_save_in(&s.state, spec, None, false).unwrap();
        let loaded = footprint_editor_load_in(&s.state, "own:Bohrung")
            .unwrap()
            .unwrap();
        assert!(!loaded.has_body && !loaded.shaped_body);
        let find = crate::sources::finder_with(&s.state, false).unwrap();
        assert!(!find("own:Bohrung").unwrap().has_3d());
        let mut spec = footprint("Bohrung", &["1"]);
        spec.outline_only = true;
        let preview = footprint_editor_preview_in(&s.state, spec).unwrap();
        assert!(preview.scene.parts[0].meshes.is_empty());
    }

    #[test]
    fn a_footprint_kept_only_in_the_project_opens_for_the_preview() {
        let s = setup();
        // Unknown everywhere and no project open: nothing, and no error.
        assert!(footprint_editor_load_in(&s.state, "lfs:cp10")
            .unwrap()
            .is_none());
        let path = s.dir.path().join("Projekt.tronic");
        let session = ProjectSession::create(&path, "Projekt", "").unwrap();
        *locked(&s.state.session).unwrap() = Some(session);
        let find = crate::sources::finder_with(&s.state, false).unwrap();
        let mut own = find("chip:0805").unwrap();
        own.id = "lfs:cp10".to_owned();
        own.name = "CP10".to_owned();
        s.state
            .with_session(|session| {
                let mut board = session.board().clone();
                board
                    .footprint_defs
                    .insert(own.id.clone(), std::sync::Arc::new(own.clone()));
                session.commit_board(board);
                Ok(())
            })
            .unwrap();
        let loaded = footprint_editor_load_in(&s.state, "lfs:cp10")
            .unwrap()
            .expect("the project's own footprint");
        assert_eq!(loaded.id, "lfs:cp10");
        assert_eq!(loaded.pads.len(), 2);
        // It is no library's: opened, it is a copy, as a built-in one.
        assert_eq!(loaded.library, None);
        // The library still wins where both have the id.
        let builtin = footprint_editor_load_in(&s.state, "chip:0805")
            .unwrap()
            .unwrap();
        assert_eq!(builtin.id, "chip:0805");
    }

    #[test]
    fn a_symbol_kept_only_in_the_project_opens_as_a_copy() {
        let s = setup();
        assert!(symbol_editor_load_in(&s.state, "easyeda:Sensor")
            .unwrap()
            .is_none());
        let path = s.dir.path().join("Projekt.tronic");
        let session = ProjectSession::create(&path, "Projekt", "").unwrap();
        *locked(&s.state.session).unwrap() = Some(session);
        s.state
            .with_session(|session| {
                let mut schematic = session.schematic().clone();
                let mut symbol = builtin().remove(0);
                symbol.id = "easyeda:Sensor".to_owned();
                schematic
                    .symbols
                    .insert(symbol.id.clone(), std::sync::Arc::new(symbol));
                session.commit_schematic(schematic);
                Ok(())
            })
            .unwrap();
        let loaded = symbol_editor_load_in(&s.state, "easyeda:Sensor")
            .unwrap()
            .expect("the project's own symbol");
        assert!(!loaded.is_own());
        assert_eq!(loaded.into_symbol().id, "easyeda:Sensor");
    }

    #[test]
    fn assignments_reach_the_schematic_as_one_undo_step() {
        let s = setup();
        let path = s.dir.path().join("Projekt.tronic");
        let session = ProjectSession::create(&path, "Projekt", "").unwrap();
        *locked(&s.state.session).unwrap() = Some(session);
        let sheet = s
            .state
            .with_session(|session| {
                let sheet = session.schematic().sheets[0].id;
                session.add_symbols(
                    builtin()
                        .into_iter()
                        .filter(|symbol| symbol.id == "device:resistor"),
                );
                for x in [0, 10] {
                    session.apply(EditCommand::PlaceComponent {
                        sheet,
                        symbol: "device:resistor".to_owned(),
                        at: tronic_schematic::Point::grid(x, 0),
                        rotation: Rotation::R0,
                        mirror: false,
                        footprint: None,
                        slot: None,
                    })?;
                }
                Ok(sheet)
            })
            .unwrap();
        let parts = assign_parts_in(&s.state).unwrap();
        assert_eq!(
            parts
                .iter()
                .map(|p| p.reference.as_str())
                .collect::<Vec<_>>(),
            vec!["R1", "R2"]
        );
        assert_eq!(parts[0].pins, 2);

        let error = assign_apply_in(
            &s.state,
            vec![FootprintAssignment {
                sheet,
                id: parts[0].id,
                footprint: Some("kicad:Nirgends:Nichts".to_owned()),
            }],
        )
        .unwrap_err();
        assert_eq!(error.code, "designer.unknownFootprint");

        let after = assign_apply_in(
            &s.state,
            vec![
                FootprintAssignment {
                    sheet,
                    id: parts[0].id,
                    footprint: Some("chip:0805".to_owned()),
                },
                FootprintAssignment {
                    sheet,
                    id: parts[1].id,
                    footprint: Some("chip:0603".to_owned()),
                },
            ],
        )
        .unwrap();
        assert_eq!(after[0].footprint.as_deref(), Some("chip:0805"));
        assert_eq!(after[1].footprint.as_deref(), Some("chip:0603"));
        s.state.with_session(|session| Ok(session.undo()?)).unwrap();
        let undone = assign_parts_in(&s.state).unwrap();
        assert!(undone.iter().all(|part| part.footprint.is_none()));
    }
}
