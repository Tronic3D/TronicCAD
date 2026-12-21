//! New versions of the TronicCAD library: what is signed, and what is fetched
//! (docs/specs/library-download.md).
//!
//! The signed manifest names the hash of an index, the index names the hash of
//! every file. So everything that is written comes from the release key. The
//! files lie in packs; a pack once published stays, and a new version adds packs
//! with only what changed.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{acceptable_address, unhex, ReleaseKey, SignedManifest, UpdateError, Version, FORMAT};

/// The name of the signed manifest on the server.
pub const MANIFEST_NAME: &str = "library.json";
/// The index, unpacked, is at most this long.
pub const MAX_INDEX_BYTES: u64 = 128 * 1024 * 1024;
/// One file of the library at most; the largest model has some tens of megabytes.
pub const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
const CONTENT: &str = "library";
/// The only places a library has files in.
const FOLDERS: [&str; 5] = [
    "symbols",
    "footprints",
    "3dmodels",
    "datasheets",
    "LIZENZEN",
];
const LIBRARY_FILE: &str = "tronic-library.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Blob {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// What the release key signs for a library version. It has no expiry: unlike a
/// program, an old library is no security risk, and the sequence keeps an older
/// statement from being replayed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryManifest {
    pub format: u32,
    /// Always "library", so that no other signed statement passes for one.
    pub content: String,
    pub sequence: u64,
    pub issued_at: i64,
    /// Counts up with every published library.
    pub version: u32,
    pub name: String,
    /// The oldest TronicCAD that reads this library.
    pub min_app: String,
    /// Change log by language code.
    pub notes: BTreeMap<String, String>,
    /// The index, compressed with gzip.
    pub index: Blob,
}

impl LibraryManifest {
    /// A first manifest for this index; the caller sets the rest.
    #[must_use]
    pub fn new(version: u32, index: Blob) -> Self {
        Self {
            format: FORMAT,
            content: CONTENT.to_owned(),
            sequence: 1,
            issued_at: 0,
            version,
            name: String::new(),
            min_app: "0.0.0".to_owned(),
            notes: BTreeMap::new(),
            index,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackedFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    /// Replaced or removed since the pack was made; only its place in the pack counts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub old: bool,
}

/// The files of a pack follow one another in this order, compressed as one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    pub url: String,
    pub size: u64,
    pub files: Vec<PackedFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryIndex {
    pub format: u32,
    pub version: u32,
    pub packs: Vec<Pack>,
}

impl ReleaseKey {
    /// # Errors
    /// When the manifest cannot be written, which does not happen for valid data.
    pub fn sign_library(&self, manifest: &LibraryManifest) -> Result<SignedManifest, UpdateError> {
        self.sign_payload(manifest)
    }
}

/// A path as it may come from an index: a file in one of the library's folders,
/// with a name every system can store.
fn acceptable_path(path: &str) -> bool {
    if path == LIBRARY_FILE {
        return true;
    }
    let Some((folder, name)) = path.split_once('/') else {
        return false;
    };
    let stem = name.split('.').next().unwrap_or_default().to_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    FOLDERS.contains(&folder)
        && !name.is_empty()
        && name.len() <= 250
        && !device
        && !name.starts_with('.')
        && !name.ends_with(['.', ' '])
        && !name
            .chars()
            .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
}

impl LibraryIndex {
    /// Reads an index whose bytes were checked against the signed manifest.
    ///
    /// # Errors
    /// When it is not an index, or names a file that must not be written.
    pub fn parse(bytes: &[u8]) -> Result<Self, UpdateError> {
        let index: Self = serde_json::from_slice(bytes).map_err(|_| UpdateError::Malformed)?;
        if index.format != FORMAT {
            return Err(UpdateError::UnknownFormat(index.format));
        }
        let mut seen = HashSet::new();
        for pack in &index.packs {
            if !acceptable_address(&pack.url) {
                return Err(UpdateError::BadAddress);
            }
            for file in &pack.files {
                let fine = acceptable_path(&file.path)
                    && file.size <= MAX_FILE_BYTES
                    && unhex::<32>(&file.sha256).is_some()
                    // Two names that differ only in case are one file on Windows.
                    && (file.old || seen.insert(file.path.to_lowercase()));
                if !fine {
                    return Err(UpdateError::Malformed);
                }
            }
        }
        if !seen.contains(LIBRARY_FILE) {
            return Err(UpdateError::Malformed);
        }
        Ok(index)
    }

    /// The files of this version.
    pub fn files(&self) -> impl Iterator<Item = &PackedFile> {
        self.packs
            .iter()
            .flat_map(|pack| &pack.files)
            .filter(|file| !file.old)
    }

    /// How much the library takes on the disk.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.files().map(|file| file.size).sum()
    }

    /// The packs that hold a file of this version that is `missing`.
    #[must_use]
    pub fn packs_for(&self, missing: &dyn Fn(&PackedFile) -> bool) -> Vec<&Pack> {
        self.packs
            .iter()
            .filter(|pack| pack.files.iter().any(|file| !file.old && missing(file)))
            .collect()
    }

    /// What has to be fetched when the files of `local` are there; all of it without.
    #[must_use]
    pub fn download_size(&self, local: Option<&Self>) -> u64 {
        let known: HashMap<&str, &str> = local
            .iter()
            .flat_map(|index| index.files())
            .map(|file| (file.path.as_str(), file.sha256.as_str()))
            .collect();
        self.packs_for(&|file| known.get(file.path.as_str()) != Some(&file.sha256.as_str()))
            .iter()
            .map(|pack| pack.size)
            .sum()
    }
}

#[derive(Debug, Clone)]
pub struct LibraryContext<'a> {
    pub trusted_keys: &'a [String],
    /// The version in use; 0 for none or one from before versions were counted.
    pub current: u32,
    pub app: Version,
    pub seen_sequence: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryDecision {
    UpToDate {
        sequence: u64,
    },
    Available(Box<LibraryManifest>),
    /// Newer, but made for a newer TronicCAD.
    NeedsApp(Box<LibraryManifest>),
}

/// All checks on a library manifest, in one place.
///
/// # Errors
/// When the manifest must not be believed.
pub fn decide_library(
    signed: &SignedManifest,
    context: &LibraryContext<'_>,
) -> Result<LibraryDecision, UpdateError> {
    let manifest: LibraryManifest = signed.verified(context.trusted_keys)?;
    if manifest.format != FORMAT {
        return Err(UpdateError::UnknownFormat(manifest.format));
    }
    if manifest.content != CONTENT {
        return Err(UpdateError::Malformed);
    }
    if manifest.sequence < context.seen_sequence {
        return Err(UpdateError::Replayed {
            seen: context.seen_sequence,
            found: manifest.sequence,
        });
    }
    if manifest.version <= context.current {
        return Ok(LibraryDecision::UpToDate {
            sequence: manifest.sequence,
        });
    }
    if !acceptable_address(&manifest.index.url) {
        return Err(UpdateError::BadAddress);
    }
    if manifest.index.size == 0
        || manifest.index.size > MAX_INDEX_BYTES
        || unhex::<32>(&manifest.index.sha256).is_none()
    {
        return Err(UpdateError::Malformed);
    }
    let needed = Version::parse(&manifest.min_app)?;
    Ok(if needed > context.app {
        LibraryDecision::NeedsApp(Box::new(manifest))
    } else {
        LibraryDecision::Available(Box::new(manifest))
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn key() -> ReleaseKey {
        ReleaseKey::from_bytes([5; 32])
    }

    fn manifest(version: u32) -> LibraryManifest {
        let index = Blob {
            url: "https://example.test/index".to_owned(),
            size: 10,
            sha256: "ab".repeat(32),
        };
        LibraryManifest {
            sequence: 10,
            min_app: "0.4.0".to_owned(),
            ..LibraryManifest::new(version, index)
        }
    }

    fn judge(
        signed: &SignedManifest,
        current: u32,
        app: &str,
        seen_sequence: u64,
    ) -> Result<LibraryDecision, UpdateError> {
        decide_library(
            signed,
            &LibraryContext {
                trusted_keys: &[key().public_hex()],
                current,
                app: Version::parse(app).unwrap(),
                seen_sequence,
            },
        )
    }

    #[test]
    fn only_a_newer_library_signed_by_the_key_is_offered() {
        let signed = key().sign_library(&manifest(3)).unwrap();
        assert!(matches!(
            judge(&signed, 2, "0.4.0", 0),
            Ok(LibraryDecision::Available(_))
        ));
        assert!(matches!(
            judge(&signed, 3, "0.4.0", 0),
            Ok(LibraryDecision::UpToDate { sequence: 10 })
        ));
        assert!(matches!(
            judge(&signed, 2, "0.3.9", 0),
            Ok(LibraryDecision::NeedsApp(_))
        ));
        assert_eq!(
            judge(&signed, 2, "0.4.0", 11),
            Err(UpdateError::Replayed {
                seen: 11,
                found: 10
            })
        );
        let foreign = ReleaseKey::from_bytes([6; 32])
            .sign_library(&manifest(3))
            .unwrap();
        let mut changed = signed;
        changed.payload = changed.payload.replace("\"version\":3", "\"version\":9");
        for wrong in [foreign, changed] {
            assert_eq!(judge(&wrong, 2, "0.4.0", 0), Err(UpdateError::BadSignature));
        }
    }

    #[test]
    fn another_signed_statement_is_no_library() {
        let mut other = manifest(3);
        other.content = "program".to_owned();
        let signed = key().sign_library(&other).unwrap();
        assert_eq!(judge(&signed, 2, "0.4.0", 0), Err(UpdateError::Malformed));
        // Nor is a library one for the program, though the same key signed it.
        let signed = key().sign_library(&manifest(3)).unwrap();
        assert_eq!(
            signed.verify(&[key().public_hex()]),
            Err(UpdateError::Malformed)
        );
        let mut plain = manifest(3);
        plain.index.url = "http://example.test/index".to_owned();
        let signed = key().sign_library(&plain).unwrap();
        assert_eq!(judge(&signed, 2, "0.4.0", 0), Err(UpdateError::BadAddress));
    }

    fn index(paths: &[&str]) -> Vec<u8> {
        let files = paths
            .iter()
            .map(|path| PackedFile {
                path: (*path).to_owned(),
                size: 1,
                sha256: "ab".repeat(32),
                old: false,
            })
            .collect();
        serde_json::to_vec(&LibraryIndex {
            format: FORMAT,
            version: 1,
            packs: vec![Pack {
                url: "https://example.test/1.pack".to_owned(),
                size: 1,
                files,
            }],
        })
        .unwrap()
    }

    #[test]
    fn an_index_cannot_name_files_outside_the_library() {
        let fine = index(&["tronic-library.json", "symbols/a b+c,d.tronicsym"]);
        assert!(LibraryIndex::parse(&fine).is_ok());
        for bad in [
            "../x",
            "symbols/../../x",
            "symbols/a/b",
            "symbols\\x",
            "symbols/..",
            "symbols/",
            "/x",
            "C:/x",
            "symbols/a:b",
            "other/x",
            "symbols/nul.txt",
            "symbols/COM1",
            "symbols/x.",
            "x.json",
        ] {
            let read = LibraryIndex::parse(&index(&["tronic-library.json", bad]));
            assert_eq!(read, Err(UpdateError::Malformed), "{bad}");
        }
        for wrong in [
            index(&["symbols/a"]),
            index(&["tronic-library.json", "symbols/a", "symbols/A"]),
            b"{}".to_vec(),
        ] {
            assert_eq!(LibraryIndex::parse(&wrong), Err(UpdateError::Malformed));
        }
    }
}
