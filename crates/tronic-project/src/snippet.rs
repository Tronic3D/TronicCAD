//! Snippets: parts of a schematic kept for later, one file each in a folder.
//!
//! ```text
//! <folder>/<name>.tronicsnippet   JSON: name, description, date, the elements
//!                                 and the symbols of their parts
//! ```
//!
//! A snippet carries the symbols of its parts, so it can be placed in any
//! project. Its elements start at the origin; references are given anew when
//! it is placed, as with pasting. Specification: `docs/specs/snippets.md`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use thiserror::Error;
use tronic_schematic::{validate_symbol, Clip, Point, Schematic, SymbolDef, GRID};

use crate::location::file_stem;
use crate::store::{read_file, replace_atomic};
use crate::ProjectError;

pub const SNIPPET_EXTENSION: &str = "tronicsnippet";
pub const SNIPPET_FORMAT: &str = "tronic-snippet";
pub const SNIPPET_VERSION: u32 = 1;
pub const MAX_NAME: usize = 80;
pub const MAX_DESCRIPTION: usize = 2000;
/// Most elements in one snippet; a whole large sheet still fits.
pub const MAX_ELEMENTS: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snippet {
    pub format: String,
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Day it was made, `YYYY-MM-DD`, or empty.
    #[serde(default)]
    pub created: String,
    /// Program that wrote it, for the information shown with it.
    #[serde(default)]
    pub program: String,
    pub clip: Clip,
    pub symbols: Vec<SymbolDef>,
}

/// A snippet and the file it is in, as listed from the folder.
#[derive(Debug, Clone, Serialize)]
pub struct SnippetEntry {
    pub file: String,
    pub snippet: Snippet,
}

/// The folder's snippets and the files that could not be read.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SnippetList {
    pub snippets: Vec<SnippetEntry>,
    pub unreadable: Vec<String>,
}

#[derive(Debug, Error)]
pub enum SnippetError {
    #[error("a snippet needs a name of 1 to {MAX_NAME} characters without line breaks")]
    InvalidName,
    #[error("the description is longer than {MAX_DESCRIPTION} characters")]
    InvalidDescription,
    #[error("nothing is selected")]
    Empty,
    #[error("the snippet has more than {MAX_ELEMENTS} elements")]
    TooLarge,
    #[error("the symbol {0} of a part is missing")]
    UnknownSymbol(String),
    #[error("{0} is not a snippet of this folder")]
    NotASnippet(String),
    #[error("the file is not a snippet: {0}")]
    Unreadable(String),
    #[error("the snippet was written by a newer version ({0})")]
    NewerFormat(u32),
    #[error(transparent)]
    Project(#[from] ProjectError),
}

fn check_name(name: &str) -> Result<String, SnippetError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
        return Err(SnippetError::InvalidName);
    }
    Ok(name.to_owned())
}

fn check_description(description: &str) -> Result<String, SnippetError> {
    let description = description.trim();
    if description.chars().count() > MAX_DESCRIPTION
        || description
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(SnippetError::InvalidDescription);
    }
    Ok(description.to_owned())
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| match i {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        })
}

fn element_count(clip: &Clip) -> usize {
    clip.components.len()
        + clip.wires.len()
        + clip.buses.len()
        + clip.labels.len()
        + clip.no_connects.len()
        + clip.junctions.len()
}

fn clip_points(clip: &Clip) -> Vec<Point> {
    let mut points: Vec<Point> = clip.components.iter().map(|c| c.at).collect();
    for segment in clip.wires.iter().chain(&clip.buses) {
        points.push(segment.a);
        points.push(segment.b);
    }
    points.extend(clip.labels.iter().map(|l| l.at));
    points.extend(clip.no_connects.iter().chain(&clip.junctions).map(|m| m.at));
    points
}

/// Moves the elements so that their top left corner lies at the origin, on the grid.
fn at_origin(mut clip: Clip) -> Clip {
    let points = clip_points(&clip);
    let min_x = points.iter().map(|p| p.x).min().unwrap_or(0);
    let min_y = points.iter().map(|p| p.y).min().unwrap_or(0);
    let delta = Point::new(
        -min_x.div_euclid(GRID) * GRID,
        -min_y.div_euclid(GRID) * GRID,
    );
    for component in &mut clip.components {
        component.at = component.at.offset(delta);
    }
    for segment in clip.wires.iter_mut().chain(clip.buses.iter_mut()) {
        segment.a = segment.a.offset(delta);
        segment.b = segment.b.offset(delta);
    }
    for label in &mut clip.labels {
        label.at = label.at.offset(delta);
    }
    for marker in clip.no_connects.iter_mut().chain(clip.junctions.iter_mut()) {
        marker.at = marker.at.offset(delta);
    }
    clip
}

/// A new snippet of elements of `doc`, with the symbols of their parts.
pub fn make(
    doc: &Schematic,
    clip: Clip,
    name: &str,
    description: &str,
    created: &str,
    program: &str,
) -> Result<Snippet, SnippetError> {
    let name = check_name(name)?;
    let description = check_description(description)?;
    if element_count(&clip) == 0 {
        return Err(SnippetError::Empty);
    }
    if element_count(&clip) > MAX_ELEMENTS {
        return Err(SnippetError::TooLarge);
    }
    let mut symbols: Vec<SymbolDef> = Vec::new();
    for component in &clip.components {
        if symbols.iter().any(|s| s.id == component.symbol) {
            continue;
        }
        let symbol = doc
            .symbols
            .get(&component.symbol)
            .ok_or_else(|| SnippetError::UnknownSymbol(component.symbol.clone()))?;
        symbols.push((**symbol).clone());
    }
    symbols.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(Snippet {
        format: SNIPPET_FORMAT.to_owned(),
        version: SNIPPET_VERSION,
        name,
        description,
        created: if is_date(created) {
            created.to_owned()
        } else {
            String::new()
        },
        program: program.chars().take(MAX_NAME).collect(),
        clip: at_origin(clip),
        symbols,
    })
}

/// Reads a snippet file's content and checks everything in it.
pub fn parse(bytes: &[u8]) -> Result<Snippet, SnippetError> {
    let snippet: Snippet = serde_json::from_slice(bytes)
        .map_err(|error| SnippetError::Unreadable(error.to_string()))?;
    if snippet.format != SNIPPET_FORMAT {
        return Err(SnippetError::Unreadable(format!(
            "format {}",
            snippet.format
        )));
    }
    if snippet.version > SNIPPET_VERSION {
        return Err(SnippetError::NewerFormat(snippet.version));
    }
    check_name(&snippet.name)?;
    check_description(&snippet.description)?;
    if element_count(&snippet.clip) == 0 {
        return Err(SnippetError::Empty);
    }
    if element_count(&snippet.clip) > MAX_ELEMENTS {
        return Err(SnippetError::TooLarge);
    }
    for symbol in &snippet.symbols {
        validate_symbol(symbol).map_err(SnippetError::Unreadable)?;
    }
    for component in &snippet.clip.components {
        if !snippet.symbols.iter().any(|s| s.id == component.symbol) {
            return Err(SnippetError::UnknownSymbol(component.symbol.clone()));
        }
    }
    Ok(snippet)
}

pub fn to_bytes(snippet: &Snippet) -> Vec<u8> {
    let mut bytes = serde_json::to_vec_pretty(snippet).unwrap_or_default();
    bytes.push(b'\n');
    bytes
}

/// The path of a snippet file named by the user interface: only a plain file
/// name with the snippet extension, so that nothing outside the folder is touched.
pub fn file_in(folder: &Path, file: &str) -> Result<PathBuf, SnippetError> {
    let plain = !file.is_empty()
        && !file.contains(['/', '\\', ':'])
        && file != "."
        && file != ".."
        && Path::new(file).extension().and_then(|e| e.to_str()) == Some(SNIPPET_EXTENSION);
    if !plain {
        return Err(SnippetError::NotASnippet(file.to_owned()));
    }
    Ok(folder.join(file))
}

/// All snippets of the folder, by name. A missing folder has none.
pub fn list(folder: &Path) -> Result<SnippetList, SnippetError> {
    let mut result = SnippetList::default();
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(result),
        Err(error) => {
            return Err(ProjectError::Io {
                path: folder.to_owned(),
                source: error,
            }
            .into())
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some(SNIPPET_EXTENSION) || !path.is_file() {
            continue;
        }
        let file = entry.file_name().to_string_lossy().into_owned();
        match read_file(&path)
            .map_err(SnippetError::from)
            .and_then(|bytes| parse(&bytes))
        {
            Ok(snippet) => result.snippets.push(SnippetEntry { file, snippet }),
            Err(_) => result.unreadable.push(file),
        }
    }
    result.snippets.sort_by(|a, b| {
        a.snippet
            .name
            .to_lowercase()
            .cmp(&b.snippet.name.to_lowercase())
            .then(a.file.cmp(&b.file))
    });
    result.unreadable.sort();
    Ok(result)
}

/// One snippet of the folder.
pub fn load(folder: &Path, file: &str) -> Result<Snippet, SnippetError> {
    parse(&read_file(&file_in(folder, file)?)?)
}

/// A free file name for a snippet name: `Name.tronicsnippet`, else `Name (2)…`.
fn free_file(folder: &Path, name: &str, keep: Option<&str>) -> Result<String, SnippetError> {
    let stem = file_stem(name).map_err(|_| SnippetError::InvalidName)?;
    for number in 1..1000 {
        let file = if number == 1 {
            format!("{stem}.{SNIPPET_EXTENSION}")
        } else {
            format!("{stem} ({number}).{SNIPPET_EXTENSION}")
        };
        if Some(file.as_str()) == keep || !folder.join(&file).exists() {
            return Ok(file);
        }
    }
    Err(SnippetError::InvalidName)
}

/// Writes a new snippet into the folder, creating it if needed. Returns the file name.
pub fn save_new(folder: &Path, snippet: &Snippet) -> Result<String, SnippetError> {
    fs::create_dir_all(folder).map_err(|source| ProjectError::Io {
        path: folder.to_owned(),
        source,
    })?;
    let file = free_file(folder, &snippet.name, None)?;
    replace_atomic(&folder.join(&file), &to_bytes(snippet))?;
    Ok(file)
}

/// Changes name and description. A new name renames the file. Returns the file name.
pub fn rename(
    folder: &Path,
    file: &str,
    name: &str,
    description: &str,
) -> Result<String, SnippetError> {
    let mut snippet = load(folder, file)?;
    snippet.name = check_name(name)?;
    snippet.description = check_description(description)?;
    let target = free_file(folder, &snippet.name, Some(file))?;
    replace_atomic(&folder.join(&target), &to_bytes(&snippet))?;
    if target != file {
        fs::remove_file(folder.join(file)).map_err(|source| ProjectError::Io {
            path: folder.join(file),
            source,
        })?;
    }
    Ok(target)
}

/// Removes a snippet file for good.
pub fn delete(folder: &Path, file: &str) -> Result<(), SnippetError> {
    let path = file_in(folder, file)?;
    fs::remove_file(&path).map_err(|source| ProjectError::Io { path, source })?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use tronic_schematic::{Component, Segment};

    fn doc() -> Schematic {
        let mut doc = Schematic::default();
        let symbol = tronic_library::builtin()
            .into_iter()
            .find(|s| s.reference_prefix == "R")
            .unwrap();
        doc.symbols
            .insert(symbol.id.clone(), std::sync::Arc::new(symbol));
        doc
    }

    fn clip(doc: &Schematic) -> Clip {
        let symbol = doc.symbols.keys().next().unwrap().clone();
        Clip {
            components: vec![Component {
                id: 7,
                symbol,
                reference: "R4".to_owned(),
                value: "10k".to_owned(),
                at: Point::grid(10, 12),
                rotation: Default::default(),
                mirror: false,
                footprint: None,
                datasheet: None,
                manufacturer: None,
                part_number: None,
                reference_at: None,
                value_at: None,
                unit: None,
                alternate: false,
            }],
            wires: vec![Segment {
                id: 8,
                a: Point::grid(12, 12),
                b: Point::grid(16, 12),
            }],
            ..Clip::default()
        }
    }

    #[test]
    fn a_snippet_carries_its_symbols_and_starts_at_the_origin() {
        let doc = doc();
        let snippet = make(
            &doc,
            clip(&doc),
            " Pull-up ",
            "4k7 nach 5 V",
            "2026-12-05",
            "TronicCAD 0.1.0",
        )
        .unwrap();
        assert_eq!(snippet.name, "Pull-up");
        assert_eq!(snippet.symbols.len(), 1);
        assert_eq!(snippet.clip.components[0].at, Point::grid(0, 0));
        assert_eq!(snippet.clip.wires[0].b, Point::grid(6, 0));
        assert_eq!(parse(&to_bytes(&snippet)).unwrap(), snippet);
    }

    #[test]
    fn bad_input_is_refused() {
        let doc = doc();
        assert!(matches!(
            make(&doc, clip(&doc), "", "", "", ""),
            Err(SnippetError::InvalidName)
        ));
        assert!(matches!(
            make(&doc, clip(&doc), "a\nb", "", "", ""),
            Err(SnippetError::InvalidName)
        ));
        assert!(matches!(
            make(&doc, Clip::default(), "x", "", "", ""),
            Err(SnippetError::Empty)
        ));
        assert!(matches!(
            make(
                &doc,
                clip(&doc),
                "x",
                &"d".repeat(MAX_DESCRIPTION + 1),
                "",
                ""
            ),
            Err(SnippetError::InvalidDescription)
        ));
        let mut other = clip(&doc);
        other.components[0].symbol = "nowhere".to_owned();
        assert!(matches!(
            make(&doc, other, "x", "", "", ""),
            Err(SnippetError::UnknownSymbol(_))
        ));
        assert!(matches!(parse(b"{}"), Err(SnippetError::Unreadable(_))));
        let mut newer = make(&doc, clip(&doc), "x", "", "", "").unwrap();
        newer.version = SNIPPET_VERSION + 1;
        assert!(matches!(
            parse(&to_bytes(&newer)),
            Err(SnippetError::NewerFormat(_))
        ));
        // A snippet whose part has no symbol in it cannot be placed.
        let mut lost = make(&doc, clip(&doc), "x", "", "", "").unwrap();
        lost.symbols.clear();
        assert!(matches!(
            parse(&to_bytes(&lost)),
            Err(SnippetError::UnknownSymbol(_))
        ));
    }

    #[test]
    fn only_plain_snippet_file_names_reach_the_folder() {
        let folder = Path::new("snippets");
        assert!(file_in(folder, "Pull-up.tronicsnippet").is_ok());
        for bad in [
            "",
            "..",
            "../x.tronicsnippet",
            "a\\b.tronicsnippet",
            "C:x.tronicsnippet",
            "x.tronic",
            "x",
        ] {
            assert!(
                matches!(file_in(folder, bad), Err(SnippetError::NotASnippet(_))),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_folder_is_listed_renamed_and_cleaned_up() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Snippets");
        assert!(
            list(&path).unwrap().snippets.is_empty(),
            "a missing folder has none"
        );
        let doc = doc();
        let snippet = make(&doc, clip(&doc), "Pull-up", "", "", "").unwrap();
        let first = save_new(&path, &snippet).unwrap();
        let second = save_new(&path, &snippet).unwrap();
        assert_eq!(first, "Pull-up.tronicsnippet");
        assert_eq!(second, "Pull-up (2).tronicsnippet");
        fs::write(path.join("broken.tronicsnippet"), b"nonsense").unwrap();
        let listed = list(&path).unwrap();
        assert_eq!(listed.snippets.len(), 2);
        assert_eq!(listed.unreadable, vec!["broken.tronicsnippet".to_owned()]);

        let renamed = rename(&path, &second, "Spannungsteiler", "zwei Widerstände").unwrap();
        assert_eq!(renamed, "Spannungsteiler.tronicsnippet");
        assert!(!path.join(&second).exists());
        assert_eq!(
            load(&path, &renamed).unwrap().description,
            "zwei Widerstände"
        );
        // Keeping the name keeps the file.
        assert_eq!(
            rename(&path, &renamed, "Spannungsteiler", "neu").unwrap(),
            renamed
        );

        delete(&path, &first).unwrap();
        assert!(!path.join(&first).exists());
        assert!(delete(&path, "../outside.tronicsnippet").is_err());
    }
}
