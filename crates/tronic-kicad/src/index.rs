//! A search index over a KiCad library folder. Reading all of KiCad's symbols
//! takes seconds, so the index is built once and kept; files that did not
//! change since are not read again.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::footprints::import_footprint;
use crate::sexpr::parse;
use crate::symbols::{import_library, SymbolSource};

/// Deepest folder level searched below the chosen folder.
const MAX_DEPTH: usize = 3;
/// Largest library file read.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
pub const INDEX_VERSION: u32 = 3;
/// Folders of a KiCad installation that hold no part libraries, only
/// examples, 3D models or program files.
const SKIPPED_FOLDERS: [&str; 6] = [
    "demos",
    "3dmodels",
    "template",
    "scripting",
    "resources",
    "internat",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SymbolEntry {
    pub library: String,
    pub name: String,
    pub description: String,
    pub keywords: String,
    pub footprint: Option<String>,
    /// KiCad's patterns of the footprints that fit, such as "R_*".
    #[serde(default)]
    pub footprint_filters: Vec<String>,
    /// The pin numbers, sorted, each once.
    #[serde(default)]
    pub pins: Vec<String>,
    /// Why the symbol cannot be used, if it cannot.
    pub skipped: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FootprintEntry {
    pub library: String,
    pub name: String,
    /// Why the footprint cannot be used, if it cannot. A footprint of drawings
    /// only, such as a logo, is readable but not a part yet.
    #[serde(default)]
    pub skipped: Option<String>,
    /// The pad numbers, sorted, each once; pads without a number, such as
    /// mounting holes, left out.
    #[serde(default)]
    pub pads: Vec<String>,
}

impl FootprintEntry {
    /// The TronicCAD id, such as "kicad:Resistor_SMD:R_0805_2012Metric".
    pub fn id(&self) -> String {
        format!("kicad:{}:{}", self.library, self.name)
    }

    /// How the footprint is mounted, as far as KiCad's names tell: its
    /// libraries end in "_SMD" or "_THT", and many names say it too.
    pub fn mount(&self) -> Option<Mount> {
        let library = self.library.to_ascii_lowercase();
        let name = self.name.to_ascii_lowercase();
        if library.starts_with("mountinghole") || library.starts_with("fiducial") {
            Some(Mount::Mechanical)
        } else if library.ends_with("_smd") || name.contains("_smd") || name.contains("smd_") {
            Some(Mount::Smd)
        } else if library.ends_with("_tht") || name.contains("_tht") || name.contains("tht_") {
            Some(Mount::Tht)
        } else {
            None
        }
    }
}

/// How a footprint is mounted on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mount {
    Smd,
    Tht,
    Mechanical,
}

/// What was read of one file, and when the file was last changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileEntry {
    pub stamp: (u64, u64),
    pub symbols: Vec<SymbolEntry>,
    pub footprints: Vec<FootprintEntry>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Index {
    pub version: u32,
    pub root: PathBuf,
    /// Relative path of each library file or footprint.
    pub files: BTreeMap<String, FileEntry>,
}

impl Index {
    pub fn symbols(&self) -> impl Iterator<Item = &SymbolEntry> {
        self.files.values().flat_map(|file| file.symbols.iter())
    }

    /// The footprints that can be used.
    pub fn footprints(&self) -> impl Iterator<Item = &FootprintEntry> {
        self.all_footprints()
            .filter(|footprint| footprint.skipped.is_none())
    }

    /// Every footprint read, also those that cannot be used.
    pub fn all_footprints(&self) -> impl Iterator<Item = &FootprintEntry> {
        self.files.values().flat_map(|file| file.footprints.iter())
    }

    pub fn symbol(&self, library: &str, name: &str) -> Option<&SymbolEntry> {
        self.symbols()
            .find(|entry| entry.library == library && entry.name == name)
    }

    /// The file a symbol library is stored in, relative to the root.
    pub fn symbol_file(&self, library: &str) -> Option<PathBuf> {
        self.files
            .iter()
            .find(|(_, file)| {
                file.symbols
                    .first()
                    .is_some_and(|symbol| symbol.library == library)
            })
            .map(|(relative, _)| self.root.join(relative))
    }

    pub fn footprint_file(&self, library: &str, name: &str) -> Option<PathBuf> {
        self.files
            .iter()
            .find(|(_, file)| {
                file.footprints
                    .iter()
                    .any(|f| f.library == library && f.name == name && f.skipped.is_none())
            })
            .map(|(relative, _)| self.root.join(relative))
    }

    /// Usable footprints whose library and name hold every word of the query,
    /// those starting with the first word first, then the shorter names, at
    /// most `limit`.
    pub fn search_footprints(&self, query: &str, limit: usize) -> Vec<&FootprintEntry> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<(u8, &FootprintEntry)> = self
            .footprints()
            .filter_map(|entry| {
                let name = entry.name.to_lowercase();
                let text = format!("{}:{}", entry.library.to_lowercase(), name);
                if !words.iter().all(|word| text.contains(word.as_str())) {
                    return None;
                }
                let rank = if name.starts_with(words[0].as_str()) {
                    0
                } else if name.contains(words[0].as_str()) {
                    1
                } else {
                    2
                };
                Some((rank, entry))
            })
            .collect();
        found.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.name.len().cmp(&b.1.name.len()))
                .then_with(|| a.1.name.cmp(&b.1.name))
        });
        found
            .into_iter()
            .take(limit)
            .map(|(_, entry)| entry)
            .collect()
    }

    /// Symbols whose name, description or keywords hold every word of the
    /// query, the usable ones first, at most `limit`.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&SymbolEntry> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let mut found: Vec<(u8, &SymbolEntry)> = self
            .symbols()
            .filter(|entry| {
                let text = format!(
                    "{} {} {} {}",
                    entry.library, entry.name, entry.description, entry.keywords
                )
                .to_lowercase();
                words.iter().all(|word| text.contains(word))
            })
            .map(|entry| {
                // Best first: the name itself, a keyword, part of the name, the rest.
                let first = words.first().map(String::as_str).unwrap_or("");
                let name = entry.name.to_lowercase();
                let keyword = entry
                    .keywords
                    .to_lowercase()
                    .split_whitespace()
                    .any(|word| word == first);
                let rank = if name == first {
                    0
                } else if keyword {
                    1
                } else if name.contains(first) {
                    2
                } else {
                    3
                };
                (rank + 10 * u8::from(entry.skipped.is_some()), entry)
            })
            .collect();
        found.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.name.len().cmp(&b.1.name.len()))
                .then_with(|| a.1.name.cmp(&b.1.name))
        });
        found
            .into_iter()
            .take(limit)
            .map(|(_, entry)| entry)
            .collect()
    }
}

fn stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some((modified, meta.len()))
}

/// Every `.kicad_sym` file and every footprint in `.pretty` folders below
/// `root`, as paths relative to it.
fn library_files(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![(root.to_path_buf(), 0)];
    while let Some((directory, depth)) = pending.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if is_dir && name.ends_with(".pretty") {
                if let Ok(footprints) = fs::read_dir(&path) {
                    for footprint in footprints.flatten() {
                        if footprint
                            .file_name()
                            .to_string_lossy()
                            .ends_with(".kicad_mod")
                        {
                            if let Ok(relative) = footprint.path().strip_prefix(root) {
                                found.push(relative.to_string_lossy().into_owned());
                            }
                        }
                    }
                }
            } else if is_dir && depth < MAX_DEPTH && !SKIPPED_FOLDERS.contains(&name.as_str()) {
                pending.push((path, depth + 1));
            } else if name.ends_with(".kicad_sym") {
                if let Ok(relative) = path.strip_prefix(root) {
                    found.push(relative.to_string_lossy().into_owned());
                }
            }
        }
    }
    found.sort();
    found
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn read_file(path: &Path) -> Result<String, String> {
    let size = fs::metadata(path).map_err(|error| error.to_string())?.len();
    if size > MAX_FILE_BYTES {
        return Err("file too large".to_owned());
    }
    fs::read_to_string(path).map_err(|error| error.to_string())
}

fn index_file(root: &Path, relative: &str, source: &str, license: &str) -> FileEntry {
    let path = root.join(relative);
    let mut entry = FileEntry {
        stamp: stamp(&path).unwrap_or((0, 0)),
        symbols: Vec::new(),
        footprints: Vec::new(),
        error: None,
    };
    let text = match read_file(&path) {
        Ok(text) => text,
        Err(error) => {
            entry.error = Some(error);
            return entry;
        }
    };
    let tree = match parse(&text) {
        Ok(tree) => tree,
        Err(error) => {
            entry.error = Some(error.to_string());
            return entry;
        }
    };
    if relative.ends_with(".kicad_mod") {
        let library = path.parent().map(stem).unwrap_or_default();
        match import_footprint(&tree, &library, source, license) {
            Ok(imported) => entry.footprints.push(FootprintEntry {
                library,
                name: stem(&path),
                skipped: None,
                pads: imported
                    .footprint
                    .pads
                    .iter()
                    .map(|pad| pad.number.clone())
                    .filter(|number| !number.is_empty())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
            }),
            Err(reason @ "no pads") => entry.footprints.push(FootprintEntry {
                library,
                name: stem(&path),
                skipped: Some(reason.to_owned()),
                pads: Vec::new(),
            }),
            Err(error) => entry.error = Some(error.to_owned()),
        }
    } else {
        let library = stem(&path);
        let import = import_library(
            &tree,
            &SymbolSource {
                library: &library,
                source,
                license,
            },
        );
        entry.symbols = import
            .symbols
            .iter()
            .map(|imported| SymbolEntry {
                library: library.clone(),
                name: imported.symbol.name.clone(),
                description: imported.symbol.description.clone(),
                keywords: imported.keywords.clone(),
                footprint: imported.symbol.part.footprint.clone(),
                footprint_filters: imported.footprint_filters.clone(),
                pins: imported
                    .symbol
                    .pins
                    .iter()
                    .map(|pin| pin.number.clone())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
                skipped: None,
            })
            .chain(import.skipped.iter().map(|(name, reason)| SymbolEntry {
                library: library.clone(),
                name: name.clone(),
                description: String::new(),
                keywords: String::new(),
                footprint: None,
                footprint_filters: Vec::new(),
                pins: Vec::new(),
                skipped: Some(reason.clone()),
            }))
            .collect();
    }
    entry
}

/// Builds or refreshes the index of a folder. Unchanged files keep their entry.
pub fn build_index(root: &Path, previous: Option<&Index>, source: &str, license: &str) -> Index {
    let previous = previous.filter(|index| index.version == INDEX_VERSION && index.root == root);
    let mut files = BTreeMap::new();
    for relative in library_files(root) {
        let current = stamp(&root.join(&relative));
        let kept = previous
            .and_then(|index| index.files.get(&relative))
            .filter(|entry| Some(entry.stamp) == current);
        let entry = match kept {
            Some(entry) => entry.clone(),
            None => index_file(root, &relative, source, license),
        };
        files.insert(relative, entry);
    }
    Index {
        version: INDEX_VERSION,
        root: root.to_path_buf(),
        files,
    }
}

/// KiCad's wildcards: `*` for any text, `?` for one character, letter case
/// not counted.
fn wildcard(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let (mut p, mut t) = (0, 0);
    // Where the last `*` was, and the text position it stands for up to now.
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, t));
            p += 1;
        } else if let Some((at, from)) = star {
            p = at + 1;
            t = from + 1;
            star = Some((at, from + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&rest| rest == '*')
}

/// Whether a footprint fits one of a symbol's filters. A filter with a colon
/// names the library too.
fn fits(filters: &[String], footprint: &FootprintEntry) -> bool {
    filters.iter().any(|filter| {
        if filter.contains(':') {
            wildcard(filter, &format!("{}:{}", footprint.library, footprint.name))
        } else {
            wildcard(filter, &footprint.name)
        }
    })
}

/// The usable footprints that fit a symbol's filters, sorted by library and
/// name. When some have exactly one pad for each pin number, the others are
/// left out.
pub fn footprint_candidates<'a>(
    indexes: &[&'a Index],
    symbol: &SymbolEntry,
) -> Vec<&'a FootprintEntry> {
    if symbol.footprint_filters.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<&FootprintEntry> = indexes
        .iter()
        .flat_map(|index| index.footprints())
        .filter(|footprint| fits(&symbol.footprint_filters, footprint))
        .collect();
    if !symbol.pins.is_empty() && found.iter().any(|footprint| footprint.pads == symbol.pins) {
        found.retain(|footprint| footprint.pads == symbol.pins);
    }
    found.sort_by(|a, b| a.library.cmp(&b.library).then_with(|| a.name.cmp(&b.name)));
    found.dedup_by(|a, b| a.library == b.library && a.name == b.name);
    found
}

/// How plain a footprint is, lower first: the size TronicCAD's own
/// resistors, capacitors, coils and LEDs have; a standing 2.54 mm pin header,
/// for generic connectors; then the base form of a package, without long
/// pads, socket or hand soldering pads.
fn plainness(footprint: &FootprintEntry) -> (u8, u8, usize, &str) {
    let name = footprint.name.as_str();
    let preferred = if name.contains("_0805_") {
        0
    } else if name.starts_with("PinHeader_") && name.ends_with("_P2.54mm_Vertical") {
        1
    } else {
        2
    };
    let variant = ["LongPads", "Socket", "HandSolder", "SMD_Pin1", "Pad"]
        .iter()
        .any(|word| name.contains(word));
    (preferred, u8::from(variant), name.len(), name)
}

/// The footprint a symbol gets when placed: its own, if it exists. Otherwise,
/// of the footprints with a pad for each pin, those of the first filter that
/// has any, and of them the plainest. Otherwise its own as named, or none.
pub fn default_footprint(indexes: &[&Index], symbol: &SymbolEntry) -> Option<String> {
    let exists = |id: &str| {
        id.strip_prefix("kicad:")
            .and_then(|rest| rest.split_once(':'))
            .is_some_and(|(library, name)| {
                indexes
                    .iter()
                    .any(|index| index.footprint_file(library, name).is_some())
            })
    };
    if let Some(own) = symbol.footprint.as_deref().filter(|id| exists(id)) {
        return Some(own.to_owned());
    }
    let fitting: Vec<&FootprintEntry> = footprint_candidates(indexes, symbol)
        .into_iter()
        .filter(|footprint| footprint.pads == symbol.pins)
        .collect();
    symbol
        .footprint_filters
        .iter()
        .find_map(|filter| {
            fitting
                .iter()
                .filter(|footprint| fits(std::slice::from_ref(filter), footprint))
                .min_by_key(|footprint| plainness(footprint))
        })
        .map(|footprint| footprint.id())
        .or_else(|| symbol.footprint.clone())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const LIBRARY: &str = r#"(kicad_symbol_lib (version 20251024)
  (symbol "R" (property "Reference" "R") (property "Value" "R") (property "Footprint" "")
    (property "Description" "Resistor") (property "ki_keywords" "R res resistor")
    (symbol "R_0_1" (rectangle (start -1.016 -2.54) (end 1.016 2.54)))
    (symbol "R_1_1"
      (pin passive line (at 0 3.81 270) (length 1.27) (name "~") (number "1"))
      (pin passive line (at 0 -3.81 90) (length 1.27) (name "~") (number "2"))))
  (symbol "Dual" (property "Reference" "U")
    (symbol "Dual_1_1" (pin input line (at -5.08 0 0) (length 2.54) (name "A") (number "1")))
    (symbol "Dual_2_1" (pin input line (at -5.08 0 0) (length 2.54) (name "B") (number "2")))))"#;

    #[test]
    fn the_mount_follows_the_names_of_kicad() {
        let entry = |library: &str, name: &str| FootprintEntry {
            library: library.into(),
            name: name.into(),
            skipped: None,
            pads: Vec::new(),
        };
        assert_eq!(
            entry("Capacitor_THT", "C_Disc_D3.0mm").mount(),
            Some(Mount::Tht)
        );
        assert_eq!(entry("Package_SO", "SOIC-8_3.9x4.9mm").mount(), None);
        assert_eq!(
            entry(
                "Connector_PinHeader_2.54mm",
                "PinHeader_1x02_P2.54mm_Vertical_SMD_Pin1Left"
            )
            .mount(),
            Some(Mount::Smd)
        );
        assert_eq!(
            entry("MountingHole", "MountingHole_3.2mm_M3").mount(),
            Some(Mount::Mechanical)
        );
    }

    #[test]
    fn a_folder_is_indexed_and_searched_and_kept_until_it_changes() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("symbols")).unwrap();
        fs::write(
            root.path().join("symbols").join("Device.kicad_sym"),
            LIBRARY,
        )
        .unwrap();
        let pretty = root.path().join("footprints").join("Resistor_SMD.pretty");
        fs::create_dir_all(&pretty).unwrap();
        fs::write(pretty.join("R_0805.kicad_mod"), r#"(footprint "R_0805" (pad "1" smd rect (at -0.9 0) (size 1 1.4) (layers "F.Cu")) (pad "2" smd rect (at 0.9 0) (size 1 1.4) (layers "F.Cu")))"#).unwrap();
        fs::write(pretty.join("Broken.kicad_mod"), "(footprint").unwrap();
        // A logo: only drawings. Readable, but not usable as a part yet.
        fs::write(
            pretty.join("Logo.kicad_mod"),
            r#"(footprint "Logo" (fp_line (start 0 0) (end 1 1) (layer "F.SilkS") (width 0.1)))"#,
        )
        .unwrap();

        let index = build_index(root.path(), None, "KiCad", "CC-BY-SA-4.0");
        assert_eq!(index.symbols().count(), 2);
        let found = index.search("resistor", 10);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "R");
        let dual = index.symbols().find(|entry| entry.name == "Dual").unwrap();
        assert_eq!(dual.skipped, None, "units are placed side by side");
        assert_eq!(
            index
                .footprints()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>(),
            ["R_0805"]
        );
        assert_eq!(
            index
                .files
                .iter()
                .filter(|(_, file)| file.error.is_some())
                .map(|(path, _)| path.replace('\\', "/"))
                .collect::<Vec<_>>(),
            ["footprints/Resistor_SMD.pretty/Broken.kicad_mod"],
            "only the broken file is unreadable, not the logo"
        );
        let logo = index
            .all_footprints()
            .find(|footprint| footprint.name == "Logo")
            .unwrap();
        assert_eq!(logo.skipped.as_deref(), Some("no pads"));
        assert_eq!(index.footprint_file("Resistor_SMD", "Logo"), None);
        // Footprints are searched by library and name; the logo is no part.
        let names = |query: &str| {
            index
                .search_footprints(query, 10)
                .into_iter()
                .map(|f| f.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names("0805"), ["R_0805"]);
        assert_eq!(names("resistor_smd r_"), ["R_0805"]);
        assert!(names("logo").is_empty());
        assert!(names("  ").is_empty());
        assert_eq!(index.footprints().next().unwrap().mount(), Some(Mount::Smd));
        assert_eq!(
            index.footprint_file("Resistor_SMD", "R_0805").unwrap(),
            pretty.join("R_0805.kicad_mod")
        );

        // Unchanged files are taken over; a changed one is read again.
        let again = build_index(root.path(), Some(&index), "KiCad", "CC-BY-SA-4.0");
        assert_eq!(again, index);
        fs::write(
            root.path().join("symbols").join("Device.kicad_sym"),
            LIBRARY.replace("Resistor", "Widerstand"),
        )
        .unwrap();
        let changed = build_index(root.path(), Some(&index), "KiCad", "CC-BY-SA-4.0");
        assert_eq!(changed.search("widerstand", 10).len(), 1);
    }

    /// A symbol of `pins` pins with the given footprint and filters.
    fn symbol(name: &str, footprint: &str, filters: &str, pins: usize) -> String {
        let pins: String = (1..=pins)
            .map(|number| {
                format!(
                    r#"(pin passive line (at 0 {} 0) (length 2.54) (name "P{number}") (number "{number}"))"#,
                    number as f64 * 2.54
                )
            })
            .collect();
        format!(
            r#"(symbol "{name}" (property "Reference" "U") (property "Footprint" "{footprint}")
    (property "ki_fp_filters" "{filters}")
    (symbol "{name}_1_1" {pins}))"#
        )
    }

    /// A footprint of `pads` numbered surface pads.
    fn footprint(name: &str, pads: usize) -> String {
        let pads: String = (1..=pads)
            .map(|number| {
                format!(
                    r#"(pad "{number}" smd rect (at {} 0) (size 0.5 1) (layers "F.Cu"))"#,
                    number as f64
                )
            })
            .collect();
        format!(r#"(footprint "{name}" {pads})"#)
    }

    #[test]
    fn symbols_without_a_footprint_get_one_from_their_filters() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("symbols")).unwrap();
        let library = [
            // KiCad's generic parts name no footprint, only the fitting ones.
            symbol("R", "", "R_*", 2),
            // Of two fitting packages only one has a pad for each pin.
            symbol("Opamp", "", "SOIC*3.9x4.9mm*", 8),
            // A footprint that does not exist in this KiCad.
            symbol("Moved", "Package_SO:SOIC-8_Gone", "SOIC*3.9x4.9mm*", 8),
            symbol("Fixed", "Resistor_SMD:R_0603_1608Metric", "R_*", 2),
            symbol("Odd", "", "Nothing_Like_It*", 2),
            symbol("Plain", "", "", 2),
            // The library's order of filters counts, then the plain variant.
            symbol("Gate", "", "SO14* DIP*W7.62mm*", 14),
            symbol("Conn_01x02", "", "Connector*:*_1x??_*", 2),
            // Fits by name, but not one pad for each pin.
            symbol("Shielded", "", "*_1x??-1SH*", 3),
        ]
        .join("\n");
        fs::write(
            root.path().join("symbols").join("Device.kicad_sym"),
            format!("(kicad_symbol_lib (version 20251024)\n{library})"),
        )
        .unwrap();
        for (folder, name, pads) in [
            ("Resistor_SMD", "R_0603_1608Metric", 2),
            ("Resistor_SMD", "R_0805_2012Metric", 2),
            (
                "Resistor_SMD",
                "R_0805_2012Metric_Pad1.20x1.40mm_HandSolder",
                2,
            ),
            ("Resistor_SMD", "R_Array_Convex_4x0603", 8),
            ("Package_SO", "SOIC-8_3.9x4.9mm_P1.27mm", 8),
            ("Package_SO", "SOIC-8-1EP_3.9x4.9mm_P1.27mm", 9),
            ("Package_DIP", "DIP-14_W7.62mm_LongPads", 14),
            ("Package_DIP", "DIP-14_W7.62mm", 14),
            ("Package_DIP", "DIP-14_W7.62mm_Socket", 14),
            ("Connector_AMASS", "XT30_1x02_P5mm", 2),
            (
                "Connector_PinHeader_2.54mm",
                "PinHeader_1x02_P2.54mm_Horizontal",
                2,
            ),
            (
                "Connector_PinHeader_2.54mm",
                "PinHeader_1x02_P2.54mm_Vertical",
                2,
            ),
            (
                "Connector_Molex",
                "Molex_502231-1500_1x15-1SH_P0.5mm_Vertical",
                16,
            ),
        ] {
            let pretty = root
                .path()
                .join("footprints")
                .join(format!("{folder}.pretty"));
            fs::create_dir_all(&pretty).unwrap();
            fs::write(
                pretty.join(format!("{name}.kicad_mod")),
                footprint(name, pads),
            )
            .unwrap();
        }
        let index = build_index(root.path(), None, "KiCad", "CC-BY-SA-4.0");
        let indexes = [&index];
        let entry = |name: &str| index.symbols().find(|entry| entry.name == name).unwrap();
        let chosen = |name: &str| default_footprint(&indexes, entry(name));

        // Several fit: the size TronicCAD's own parts use, in its plain form.
        assert_eq!(
            chosen("R").as_deref(),
            Some("kicad:Resistor_SMD:R_0805_2012Metric")
        );
        assert_eq!(
            footprint_candidates(&indexes, entry("R"))
                .iter()
                .map(|footprint| footprint.name.as_str())
                .collect::<Vec<_>>(),
            [
                "R_0603_1608Metric",
                "R_0805_2012Metric",
                "R_0805_2012Metric_Pad1.20x1.40mm_HandSolder"
            ],
            "the array has more pads than the resistor has pins"
        );
        assert_eq!(
            chosen("Opamp").as_deref(),
            Some("kicad:Package_SO:SOIC-8_3.9x4.9mm_P1.27mm")
        );
        assert_eq!(
            chosen("Moved").as_deref(),
            Some("kicad:Package_SO:SOIC-8_3.9x4.9mm_P1.27mm")
        );
        assert_eq!(
            chosen("Fixed").as_deref(),
            Some("kicad:Resistor_SMD:R_0603_1608Metric")
        );
        assert_eq!(
            chosen("Gate").as_deref(),
            Some("kicad:Package_DIP:DIP-14_W7.62mm")
        );
        assert_eq!(
            chosen("Conn_01x02").as_deref(),
            Some("kicad:Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical")
        );
        assert_eq!(chosen("Shielded"), None);
        assert_eq!(footprint_candidates(&indexes, entry("Shielded")).len(), 1);
        assert_eq!(chosen("Odd"), None);
        assert_eq!(chosen("Plain"), None);
        assert!(footprint_candidates(&indexes, entry("Plain")).is_empty());
    }
}
