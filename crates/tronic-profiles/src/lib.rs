//! Manufacturer profiles: the published limits of a board house as data.
//! A profile sets the design rules, the layer count and the thickness of a
//! board in one step that can be undone. Every value carries the words of
//! its source, and the profile names that source and the day it was read.
//! The manufacturer's own figures stay authoritative; they can change.
//! Specification: `docs/specs/next-version.md`, section N2.

use serde::{Deserialize, Serialize};
use tronic_pcb::{AppliedProfile, Board, DesignRules, PcbCommand, ALLOWED_LAYER_COUNTS};

/// Version of the profile file format.
pub const FORMAT: u32 = 1;

/// Largest length a profile may set, in millimetres. Anything above is a typo.
const MAX_MM: f64 = 100.0;

const NM_PER_MM: f64 = 1_000_000.0;

/// One value of a profile, in millimetres, with the words of its source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Value {
    pub mm: f64,
    /// The source's own words for this value, so a person can check it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
}

impl Value {
    pub fn nm(&self) -> i64 {
        (self.mm * NM_PER_MM).round() as i64
    }
}

/// The rules a profile sets. A missing rule leaves the board's value as it is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_clearance: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_track_width: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_width: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via_drill: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via_diameter: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_drill: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_drill: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_annular_ring: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_via_drill: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_via_annular_ring: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_hole_spacing: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_clearance: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_margin: Option<Value>,
}

/// Names of the rules, as the UI translates them (`pcb.rules.<key>`).
pub const RULE_KEYS: [&str; 13] = [
    "min_clearance",
    "min_track_width",
    "track_width",
    "via_drill",
    "via_diameter",
    "min_drill",
    "max_drill",
    "min_annular_ring",
    "min_via_drill",
    "min_via_annular_ring",
    "min_hole_spacing",
    "edge_clearance",
    "mask_margin",
];

impl Rules {
    /// Every rule with its key, in the order of `RULE_KEYS`.
    pub fn entries(&self) -> [(&'static str, Option<&Value>); 13] {
        [
            ("min_clearance", self.min_clearance.as_ref()),
            ("min_track_width", self.min_track_width.as_ref()),
            ("track_width", self.track_width.as_ref()),
            ("via_drill", self.via_drill.as_ref()),
            ("via_diameter", self.via_diameter.as_ref()),
            ("min_drill", self.min_drill.as_ref()),
            ("max_drill", self.max_drill.as_ref()),
            ("min_annular_ring", self.min_annular_ring.as_ref()),
            ("min_via_drill", self.min_via_drill.as_ref()),
            ("min_via_annular_ring", self.min_via_annular_ring.as_ref()),
            ("min_hole_spacing", self.min_hole_spacing.as_ref()),
            ("edge_clearance", self.edge_clearance.as_ref()),
            ("mask_margin", self.mask_margin.as_ref()),
        ]
    }
}

/// A profile as stored in its JSON file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub format: u32,
    /// Lower-case letters, digits and hyphens; also the file name.
    pub id: String,
    /// Goes up whenever the values change.
    pub revision: u32,
    pub name: String,
    pub manufacturer: String,
    /// Where the values come from: a web address, or the user's own note.
    pub source: String,
    /// Day the values were read, `YYYY-MM-DD`.
    pub retrieved: String,
    /// A person checked every value against the source.
    #[serde(default)]
    pub reviewed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layers: Option<u8>,
    /// Thickness the profile sets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness: Option<Value>,
    /// Thicknesses the manufacturer offers, in millimetres.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thicknesses: Vec<f64>,
    pub rules: Rules,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ProfileError {
    #[error("not a profile file: {0}")]
    InvalidFile(String),
    #[error("profile format {0} is not supported")]
    UnsupportedFormat(u32),
    #[error("the id must be lower-case letters, digits and hyphens")]
    InvalidId,
    #[error("the profile needs a name and a manufacturer")]
    MissingName,
    #[error("the profile needs a source")]
    MissingSource,
    #[error("the date must be YYYY-MM-DD")]
    InvalidDate,
    #[error("{0} must be a positive length up to 100 mm")]
    InvalidValue(&'static str),
    #[error("the smallest drill is larger than the largest")]
    DrillRange,
    #[error("the via drill is not smaller than the via")]
    HoleLargerThanPad,
    #[error("{0} is below its own minimum")]
    BelowMinimum(&'static str),
    #[error("{0} copper layers are not supported")]
    InvalidLayers(u8),
    #[error("the thickness is not a valid board thickness")]
    InvalidThickness,
}

impl ProfileError {
    /// Error code for the UI, which translates it.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidFile(_) => "profile.invalidFile",
            Self::UnsupportedFormat(_) => "profile.unsupportedFormat",
            Self::InvalidId => "profile.invalidId",
            Self::MissingName => "profile.missingName",
            Self::MissingSource => "profile.missingSource",
            Self::InvalidDate => "profile.invalidDate",
            Self::InvalidValue(_) => "profile.invalidValue",
            Self::DrillRange => "profile.drillRange",
            Self::HoleLargerThanPad => "profile.holeLargerThanPad",
            Self::BelowMinimum(_) => "profile.belowMinimum",
            Self::InvalidLayers(_) => "profile.invalidLayers",
            Self::InvalidThickness => "profile.invalidThickness",
        }
    }

    /// Parameters of the message.
    pub fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::InvalidFile(detail) => vec![("detail", detail.clone())],
            Self::UnsupportedFormat(format) => vec![("format", format.to_string())],
            Self::InvalidValue(rule) | Self::BelowMinimum(rule) => {
                vec![("rule", (*rule).to_owned())]
            }
            Self::InvalidLayers(layers) => vec![("layers", layers.to_string())],
            _ => Vec::new(),
        }
    }
}

/// Reads and checks a profile file.
pub fn parse(bytes: &[u8]) -> Result<Profile, ProfileError> {
    let profile: Profile = serde_json::from_slice(bytes)
        .map_err(|error| ProfileError::InvalidFile(error.to_string()))?;
    validate(&profile)?;
    Ok(profile)
}

/// The profile as a file, ready to pass on.
pub fn to_json(profile: &Profile) -> Vec<u8> {
    let mut bytes = serde_json::to_vec_pretty(profile).unwrap_or_default();
    bytes.push(b'\n');
    bytes
}

fn valid_length(value: &Value, zero_allowed: bool) -> bool {
    value.mm.is_finite()
        && value.mm <= MAX_MM
        && (value.mm > 0.0 || (zero_allowed && value.mm == 0.0))
}

/// `YYYY-MM-DD`, and a day that exists.
fn valid_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let [year, month, day] = parts.as_slice() else {
        return false;
    };
    let digits =
        |part: &str, len: usize| part.len() == len && part.bytes().all(|b| b.is_ascii_digit());
    if !(digits(year, 4) && digits(month, 2) && digits(day, 2)) {
        return false;
    }
    let (Ok(year), Ok(month), Ok(day)) =
        (year.parse::<i32>(), month.parse::<u8>(), day.parse::<u8>())
    else {
        return false;
    };
    time::Month::try_from(month)
        .and_then(|month| time::Date::from_calendar_date(year, month, day))
        .is_ok()
}

/// Checks a profile on its own, without a board.
pub fn validate(profile: &Profile) -> Result<(), ProfileError> {
    if profile.format != FORMAT {
        return Err(ProfileError::UnsupportedFormat(profile.format));
    }
    let id_ok = !profile.id.is_empty()
        && profile.id.len() <= 64
        && profile
            .id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !profile.id.starts_with('-');
    if !id_ok {
        return Err(ProfileError::InvalidId);
    }
    if profile.name.trim().is_empty() || profile.manufacturer.trim().is_empty() {
        return Err(ProfileError::MissingName);
    }
    if profile.source.trim().is_empty() {
        return Err(ProfileError::MissingSource);
    }
    if !valid_date(&profile.retrieved) {
        return Err(ProfileError::InvalidDate);
    }
    for (key, value) in profile.rules.entries() {
        if let Some(value) = value {
            if !valid_length(value, key == "mask_margin") {
                return Err(ProfileError::InvalidValue(key));
            }
        }
    }
    let rules = &profile.rules;
    let nm = |value: &Option<Value>| value.as_ref().map(Value::nm);
    if let (Some(min), Some(max)) = (nm(&rules.min_drill), nm(&rules.max_drill)) {
        if min > max {
            return Err(ProfileError::DrillRange);
        }
    }
    if let (Some(drill), Some(diameter)) = (nm(&rules.via_drill), nm(&rules.via_diameter)) {
        if drill >= diameter {
            return Err(ProfileError::HoleLargerThanPad);
        }
    }
    let pairs = [
        (
            "track_width",
            nm(&rules.track_width),
            nm(&rules.min_track_width),
        ),
        (
            "via_drill",
            nm(&rules.via_drill),
            nm(&rules.min_via_drill).or(nm(&rules.min_drill)),
        ),
    ];
    for (key, value, minimum) in pairs {
        if let (Some(value), Some(minimum)) = (value, minimum) {
            if value < minimum {
                return Err(ProfileError::BelowMinimum(key));
            }
        }
    }
    if let Some(layers) = profile.layers {
        if !ALLOWED_LAYER_COUNTS.contains(&layers) {
            return Err(ProfileError::InvalidLayers(layers));
        }
    }
    let thickness_ok = |mm: f64| mm.is_finite() && mm > 0.0 && mm <= 10.0;
    if !profile.thicknesses.iter().all(|mm| thickness_ok(*mm)) {
        return Err(ProfileError::InvalidThickness);
    }
    if let Some(thickness) = &profile.thickness {
        let offered = profile.thicknesses.is_empty()
            || profile
                .thicknesses
                .iter()
                .any(|mm| (mm - thickness.mm).abs() < 1e-9);
        if !thickness_ok(thickness.mm) || !offered {
            return Err(ProfileError::InvalidThickness);
        }
    }
    Ok(())
}

const BUILTIN: [&str; 5] = [
    include_str!("../profiles/jlcpcb-2l.json"),
    include_str!("../profiles/jlcpcb-4l.json"),
    include_str!("../profiles/pcbway-standard.json"),
    include_str!("../profiles/aisler-2l-35um-enig.json"),
    include_str!("../profiles/aisler-4l-35um-enig.json"),
];

/// The profiles shipped with TronicCAD.
pub fn builtin() -> Vec<Profile> {
    BUILTIN
        .iter()
        .filter_map(|text| parse(text.as_bytes()).ok())
        .collect()
}

/// Where a value of the preview comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// Set by the profile.
    Profile,
    /// A default for new copper, raised to meet a minimum of the profile.
    Adjusted,
    /// The manufacturer gives no value; the board keeps its own.
    NotStated,
}

/// One line of the preview. Lengths in nanometres, layers as a count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    /// A rule key, `layers` or `thickness`.
    pub key: &'static str,
    pub old: Option<i64>,
    pub new: Option<i64>,
    pub origin: Origin,
}

/// What applying a profile would do to a board.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Plan {
    pub rules: DesignRules,
    pub layers: Option<u8>,
    pub thickness: Option<i64>,
    /// Changed values and values the manufacturer does not state.
    pub changes: Vec<Change>,
    pub applied: AppliedProfile,
}

impl Plan {
    /// The one editor step that applies the profile.
    pub fn command(&self) -> PcbCommand {
        PcbCommand::ApplyProfile {
            rules: self.rules.clone(),
            layers: self.layers,
            thickness: self.thickness,
            profile: Some(Box::new(self.applied.clone())),
        }
    }
}

fn slot<'a>(rules: &'a mut DesignRules, key: &str) -> Option<&'a mut i64> {
    Some(match key {
        "min_clearance" => &mut rules.min_clearance,
        "min_track_width" => &mut rules.min_track_width,
        "track_width" => &mut rules.track_width,
        "via_drill" => &mut rules.via_drill,
        "via_diameter" => &mut rules.via_diameter,
        "min_drill" => &mut rules.min_drill,
        "max_drill" => &mut rules.max_drill,
        "min_annular_ring" => &mut rules.min_annular_ring,
        "min_hole_spacing" => &mut rules.min_hole_spacing,
        "edge_clearance" => &mut rules.edge_clearance,
        "mask_margin" => &mut rules.mask_margin,
        _ => return None,
    })
}

fn rule_value(rules: &DesignRules, key: &str) -> Option<i64> {
    match key {
        "min_via_drill" => rules.min_via_drill,
        "min_via_annular_ring" => rules.min_via_annular_ring,
        _ => slot(&mut rules.clone(), key).map(|value| *value),
    }
}

/// Defaults for new copper are not limits; they are raised where a profile's
/// minimum would make them fail the check.
const DEFAULTS: [&str; 3] = ["track_width", "via_drill", "via_diameter"];

/// What the profile would change on the board.
pub fn plan(board: &Board, profile: &Profile, builtin: bool) -> Plan {
    let old = &board.rules;
    let mut rules = old.clone();
    let mut changes = Vec::new();
    for (key, value) in profile.rules.entries() {
        match (key, value) {
            // Without values of their own, vias follow the general rules, also
            // when an earlier profile had set them apart.
            ("min_via_drill", value) => rules.min_via_drill = value.map(Value::nm),
            ("min_via_annular_ring", value) => rules.min_via_annular_ring = value.map(Value::nm),
            (key, Some(value)) => {
                if let Some(slot) = slot(&mut rules, key) {
                    *slot = value.nm();
                }
            }
            (key, None) if !DEFAULTS.contains(&key) => changes.push(Change {
                key,
                old: rule_value(old, key),
                new: rule_value(old, key),
                origin: Origin::NotStated,
            }),
            _ => {}
        }
    }
    let stated = |key: &str| {
        profile
            .rules
            .entries()
            .iter()
            .any(|(k, value)| *k == key && value.is_some())
    };
    if !stated("track_width") {
        rules.track_width = rules.track_width.max(rules.min_track_width);
    }
    if !stated("via_drill") {
        rules.via_drill = rules.via_drill.max(rules.via_drill_minimum());
    }
    if !stated("via_diameter") {
        rules.via_diameter = rules
            .via_diameter
            .max(rules.via_drill + 2 * rules.via_ring_minimum());
    }
    for key in RULE_KEYS {
        let (before, after) = (rule_value(old, key), rule_value(&rules, key));
        if before != after {
            let origin = if stated(key) {
                Origin::Profile
            } else {
                Origin::Adjusted
            };
            changes.push(Change {
                key,
                old: before,
                new: after,
                origin,
            });
        }
    }
    let layers = profile.layers;
    if let Some(layers) = layers.filter(|layers| *layers != board.copper_layers) {
        changes.push(Change {
            key: "layers",
            old: Some(i64::from(board.copper_layers)),
            new: Some(i64::from(layers)),
            origin: Origin::Profile,
        });
    }
    let thickness = profile.thickness.as_ref().map(Value::nm);
    if let Some(thickness) = thickness.filter(|t| *t != board.mechanics.thickness) {
        changes.push(Change {
            key: "thickness",
            old: Some(board.mechanics.thickness),
            new: Some(thickness),
            origin: Origin::Profile,
        });
    }
    // Not-stated lines after the changes.
    changes.sort_by_key(|change| change.origin == Origin::NotStated);
    let applied = AppliedProfile {
        id: profile.id.clone(),
        name: profile.name.clone(),
        manufacturer: profile.manufacturer.clone(),
        source: profile.source.clone(),
        retrieved: profile.retrieved.clone(),
        revision: profile.revision,
        builtin,
        reviewed: profile.reviewed,
        rules: rules.clone(),
        layers: layers.or(Some(board.copper_layers)),
        thickness: thickness.or(Some(board.mechanics.thickness)),
    };
    Plan {
        rules,
        layers,
        thickness,
        changes,
        applied,
    }
}

fn value(nm: i64) -> Value {
    Value {
        mm: nm as f64 / NM_PER_MM,
        quote: None,
    }
}

/// The user's details of an own profile.
#[derive(Debug, Clone, Deserialize)]
pub struct OwnDetails {
    pub name: String,
    pub manufacturer: String,
    pub source: String,
    pub retrieved: String,
}

/// An own profile with all values of the board.
pub fn from_board(board: &Board, id: String, revision: u32, details: OwnDetails) -> Profile {
    let r = &board.rules;
    Profile {
        format: FORMAT,
        id,
        revision,
        name: details.name.trim().to_owned(),
        manufacturer: details.manufacturer.trim().to_owned(),
        source: details.source.trim().to_owned(),
        retrieved: details.retrieved,
        reviewed: false,
        layers: Some(board.copper_layers),
        thickness: Some(value(board.mechanics.thickness)),
        thicknesses: Vec::new(),
        rules: Rules {
            min_clearance: Some(value(r.min_clearance)),
            min_track_width: Some(value(r.min_track_width)),
            track_width: Some(value(r.track_width)),
            via_drill: Some(value(r.via_drill)),
            via_diameter: Some(value(r.via_diameter)),
            min_drill: Some(value(r.min_drill)),
            max_drill: Some(value(r.max_drill)),
            min_annular_ring: Some(value(r.min_annular_ring)),
            min_via_drill: r.min_via_drill.map(value),
            min_via_annular_ring: r.min_via_annular_ring.map(value),
            min_hole_spacing: Some(value(r.min_hole_spacing)),
            edge_clearance: Some(value(r.edge_clearance)),
            mask_margin: Some(value(r.mask_margin)),
        },
    }
}

/// A free id for an own profile, made from its name.
pub fn own_id(name: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug: String = slug.trim_matches('-').chars().take(48).collect();
    let base = if slug.is_empty() {
        "own".to_owned()
    } else {
        format!("own-{slug}")
    };
    let base = base.trim_end_matches('-').to_owned();
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken(id))
        .unwrap_or(base)
}

/// How the board stands with its profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    pub applied: AppliedProfile,
    /// Rules, layers or thickness were changed after the profile was applied.
    pub changed: bool,
    /// A newer revision of the profile is available.
    pub update: Option<u32>,
    /// The profile is no longer available.
    pub missing: bool,
}

/// The board's profile, if one was applied, compared with what is available.
pub fn status(board: &Board, available: &[(Profile, bool)]) -> Option<Status> {
    let applied = board.profile.clone()?;
    let current = available
        .iter()
        .find(|(profile, builtin)| profile.id == applied.id && *builtin == applied.builtin);
    Some(Status {
        changed: applied.changed_on(board),
        update: current
            .map(|(profile, _)| profile.revision)
            .filter(|revision| *revision > applied.revision),
        missing: current.is_none(),
        applied,
    })
}
