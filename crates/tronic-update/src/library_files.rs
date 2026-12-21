//! The files of a library version: making packs of them, and writing them again.
//! Nothing is kept that does not match its hash in the index.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use sha2::{Digest, Sha256};

use crate::library::{LibraryIndex, Pack, PackedFile, MAX_INDEX_BYTES};
use crate::{hex, UpdateError, FORMAT};

/// The index as it lies beside the files of a library, to know them later.
pub const LOCAL_INDEX: &str = "tronic-library-index.json.gz";
/// Holds only the version, which is asked at every start.
pub const LOCAL_VERSION: &str = "tronic-library-version";
/// A pack is closed once it holds this much, before compression.
const PACK_BYTES: u64 = 64 * 1024 * 1024;
const BUFFER: usize = 128 * 1024;

fn broken(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

/// Copies `from` to `to` and returns size and hash of what passed.
fn copy_hashed(from: &mut dyn Read, to: &mut dyn Write) -> io::Result<(u64, String)> {
    let mut hash = Sha256::new();
    let mut size = 0;
    let mut buffer = vec![0_u8; BUFFER];
    loop {
        let count = from.read(&mut buffer)?;
        if count == 0 {
            return Ok((size, hex(&hash.finalize())));
        }
        let part = buffer.get(..count).unwrap_or_default();
        hash.update(part);
        to.write_all(part)?;
        size += count as u64;
    }
}

fn same_size(path: &Path, file: &PackedFile) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() == file.size)
}

/// Whether the file is there with exactly the content the index names.
#[must_use]
pub fn matches(root: &Path, file: &PackedFile) -> bool {
    let path = root.join(&file.path);
    same_size(&path, file)
        && File::open(path)
            .and_then(|mut open| copy_hashed(&mut open, &mut io::sink()))
            .is_ok_and(|(_, hash)| hash == file.sha256)
}

fn remove_if_there(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Writes one file, and keeps it only if it is the one the index names.
fn write_checked(from: &mut dyn Read, root: &Path, file: &PackedFile) -> io::Result<bool> {
    let target = root.join(&file.path);
    // A link to another version's file must not be written through.
    remove_if_there(&target)?;
    let mut written = File::create(&target)?;
    let passed = copy_hashed(from, &mut written);
    drop(written);
    let fine = matches!(&passed, Ok((size, hash)) if *size == file.size && *hash == file.sha256);
    if !fine {
        fs::remove_file(&target)?;
        passed?;
    }
    Ok(fine)
}

/// Takes a file over from a library that is already here. `own` is one this
/// program wrote and never changes again: its files are linked and take no room
/// of their own. Returns false when the file there is another one.
///
/// # Errors
/// When the target cannot be written.
pub fn take_over(from: &Path, to: &Path, file: &PackedFile, own: bool) -> io::Result<bool> {
    let source = from.join(&file.path);
    if !same_size(&source, file) {
        return Ok(false);
    }
    if own && matches(from, file) {
        let target = to.join(&file.path);
        remove_if_there(&target)?;
        if fs::hard_link(&source, &target).is_ok() {
            return Ok(true);
        }
    }
    let Ok(mut open) = File::open(&source) else {
        return Ok(false);
    };
    write_checked(&mut open, to, file)
}

/// Makes the folders the files of an index need.
///
/// # Errors
/// When they cannot be made.
pub fn make_folders(index: &LibraryIndex, root: &Path) -> io::Result<()> {
    fs::create_dir_all(root)?;
    let folders: HashSet<&str> = index
        .files()
        .filter_map(|file| Some(file.path.split_once('/')?.0))
        .collect();
    for folder in folders {
        fs::create_dir_all(root.join(folder))?;
    }
    Ok(())
}

/// Reads a pack as it comes and writes the files of it that are `wanted`.
/// `step` hears the size of each file passed and says whether to go on.
///
/// # Errors
/// When the pack is not what the index says (`InvalidData` or `UnexpectedEof`), a
/// file cannot be written, or `step` ended it (`Interrupted`). Files written
/// until then are complete.
pub fn unpack(
    packed: impl Read,
    pack: &Pack,
    wanted: &dyn Fn(&PackedFile) -> bool,
    root: &Path,
    step: &mut dyn FnMut(u64) -> bool,
) -> io::Result<()> {
    let mut content = GzDecoder::new(BufReader::with_capacity(BUFFER, packed.take(pack.size)));
    for file in &pack.files {
        let mut part = (&mut content).take(file.size);
        if file.old || !wanted(file) {
            if io::copy(&mut part, &mut io::sink())? != file.size {
                return Err(broken("the pack is too short"));
            }
        } else if !write_checked(&mut part, root, file)? {
            return Err(broken("a file of the pack is not the signed one"));
        }
        if !step(file.size) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
        }
    }
    Ok(())
}

/// Removes what the index does not name, and puts index and version beside the files.
///
/// # Errors
/// When the folder cannot be changed.
pub fn finish(index: &LibraryIndex, root: &Path) -> io::Result<()> {
    let wanted: HashSet<&str> = index.files().map(|file| file.path.as_str()).collect();
    for (path, full) in list(root)? {
        if !wanted.contains(path.as_str()) {
            fs::remove_file(full)?;
        }
    }
    mark(index, root)
}

/// Puts index and version beside the files of a library.
///
/// # Errors
/// When they cannot be written.
pub fn mark(index: &LibraryIndex, root: &Path) -> io::Result<()> {
    fs::write(root.join(LOCAL_INDEX), write_index(index)?)?;
    fs::write(root.join(LOCAL_VERSION), index.version.to_string())
}

/// The index as it is published, compressed.
///
/// # Errors
/// When compressing fails, which it does not in memory.
pub fn write_index(index: &LibraryIndex) -> io::Result<Vec<u8>> {
    let mut packed = GzEncoder::new(Vec::new(), Compression::default());
    packed.write_all(&serde_json::to_vec(index)?)?;
    packed.finish()
}

/// # Errors
/// When these are not the compressed bytes of an index.
pub fn read_index(packed: &[u8]) -> Result<LibraryIndex, UpdateError> {
    let mut bytes = Vec::new();
    GzDecoder::new(packed)
        .take(MAX_INDEX_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|_| UpdateError::Malformed)?;
    LibraryIndex::parse(&bytes)
}

/// The version of a library folder; 0 for one that has none.
#[must_use]
pub fn version_of(root: &Path) -> u32 {
    fs::read_to_string(root.join(LOCAL_VERSION))
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
}

/// The index kept beside a library, if it is there and readable.
#[must_use]
pub fn local_index(root: &Path) -> Option<LibraryIndex> {
    read_index(&fs::read(root.join(LOCAL_INDEX)).ok()?).ok()
}

/// The files of a library folder by their path in an index, without index, version
/// and hidden files.
fn list(root: &Path) -> io::Result<BTreeMap<String, PathBuf>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type()?.is_dir() {
            for inner in fs::read_dir(entry.path())? {
                let inner = inner?;
                let file = inner.file_name().to_string_lossy().into_owned();
                if inner.file_type()?.is_file() && !file.starts_with('.') {
                    found.insert(format!("{name}/{file}"), inner.path());
                }
            }
        } else if !name.starts_with('.') && name != LOCAL_INDEX && name != LOCAL_VERSION {
            found.insert(name, entry.path());
        }
    }
    Ok(found)
}

/// Makes the packs of a new library version in `out`, and its index. What is
/// unchanged since `previous` stays in the packs already published. A pack of
/// which less than half is still used is not carried on: its files come anew.
///
/// # Errors
/// When a file cannot be read or written, or may not be in a library.
pub fn make_packs(
    library: &Path,
    previous: Option<&LibraryIndex>,
    version: u32,
    base_url: &str,
    out: &Path,
) -> io::Result<LibraryIndex> {
    fs::create_dir_all(out)?;
    let mut left: BTreeMap<String, (PathBuf, u64, String)> = BTreeMap::new();
    for (path, full) in list(library)? {
        let (size, hash) = copy_hashed(&mut File::open(&full)?, &mut io::sink())?;
        left.insert(path, (full, size, hash));
    }
    let mut packs = Vec::new();
    for pack in previous
        .map(|index| index.packs.as_slice())
        .unwrap_or_default()
    {
        let mut pack = pack.clone();
        for file in &mut pack.files {
            let now = left.get(&file.path).map(|(_, _, hash)| hash);
            file.old = file.old || now != Some(&file.sha256);
        }
        let all: u64 = pack.files.iter().map(|file| file.size).sum();
        let used: u64 = pack
            .files
            .iter()
            .filter(|file| !file.old)
            .map(|file| file.size)
            .sum();
        if used > 0 && used * 2 >= all {
            for file in pack.files.iter().filter(|file| !file.old) {
                left.remove(&file.path);
            }
            packs.push(pack);
        }
    }
    let mut waiting = left.into_iter().peekable();
    let mut number = 1;
    while waiting.peek().is_some() {
        let name = format!("library-{version}-{number:03}.pack");
        let target = out.join(&name);
        let mut packed = GzEncoder::new(
            BufWriter::new(File::create(&target)?),
            Compression::default(),
        );
        let mut files = Vec::new();
        let mut held = 0;
        while held < PACK_BYTES {
            let Some((path, (full, size, sha256))) = waiting.next() else {
                break;
            };
            let passed = copy_hashed(&mut File::open(&full)?, &mut packed)?;
            if passed != (size, sha256.clone()) {
                return Err(broken("a file changed while it was packed"));
            }
            held += size;
            files.push(PackedFile {
                path,
                size,
                sha256,
                old: false,
            });
        }
        packed.finish()?.flush()?;
        packs.push(Pack {
            url: format!("{}/{name}", base_url.trim_end_matches('/')),
            size: fs::metadata(&target)?.len(),
            files,
        });
        number += 1;
    }
    let index = LibraryIndex {
        format: FORMAT,
        version,
        packs,
    };
    // What a program would refuse must not be published.
    LibraryIndex::parse(&serde_json::to_vec(&index)?)
        .map_err(|error| broken(&format!("not a library to publish: {error}")))
}

/// The files of `index` that `root` lacks or has otherwise, and those it has besides.
///
/// # Errors
/// When the folder cannot be read.
pub fn differences(index: &LibraryIndex, root: &Path) -> io::Result<Vec<String>> {
    let mut there = list(root)?;
    let mut wrong: Vec<String> = index
        .files()
        .filter(|file| there.remove(&file.path).is_none() || !matches(root, file))
        .map(|file| file.path.clone())
        .collect();
    wrong.extend(there.into_keys());
    Ok(wrong)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const URL: &str = "https://example.test/v";

    fn library(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("tronic-library.json"), "{}").unwrap();
        fs::create_dir(dir.path().join("symbols")).unwrap();
        for (name, text) in files {
            fs::write(dir.path().join("symbols").join(name), text).unwrap();
        }
        dir
    }

    fn unpack_all(index: &LibraryIndex, packs: &Path, to: &Path) {
        make_folders(index, to).unwrap();
        for pack in &index.packs {
            let name = pack.url.rsplit('/').next().unwrap();
            let file = File::open(packs.join(name)).unwrap();
            unpack(file, pack, &|_| true, to, &mut |_| true).unwrap();
        }
        finish(index, to).unwrap();
    }

    fn folder() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn a_library_comes_back_as_it_was() {
        let source = library(&[
            ("a.tronicsym", "eins"),
            ("b.tronicsym", ""),
            (".versteckt", "x"),
        ]);
        let (out, to) = (folder(), folder());
        let index = make_packs(source.path(), None, 1, URL, out.path()).unwrap();
        fs::create_dir(to.path().join("symbols")).unwrap();
        fs::write(to.path().join("symbols/alt.tronicsym"), "weg").unwrap();
        unpack_all(&index, out.path(), to.path());
        assert!(differences(&index, to.path()).unwrap().is_empty());
        assert!(!to.path().join("symbols/.versteckt").exists());
        assert_eq!(version_of(to.path()), 1);
        assert_eq!(local_index(to.path()), Some(index));
        assert_eq!(version_of(source.path()), 0);
    }

    #[test]
    fn a_new_version_adds_only_what_changed() {
        let big = "x".repeat(1000);
        let source = library(&[("a", &big), ("b", &big), ("c", "alt"), ("d", "geht")]);
        let out = folder();
        let first = make_packs(source.path(), None, 1, URL, out.path()).unwrap();
        let symbols = source.path().join("symbols");
        fs::write(symbols.join("c"), "neu").unwrap();
        fs::remove_file(symbols.join("d")).unwrap();
        let second = make_packs(source.path(), Some(&first), 2, URL, out.path()).unwrap();
        assert_eq!(second.packs.len(), 2);
        assert_eq!(second.packs[0].url, first.packs[0].url);
        assert_eq!(second.packs[1].files.len(), 1);
        assert_eq!(second.download_size(Some(&first)), second.packs[1].size);
        assert_eq!(
            second.download_size(None),
            second.packs.iter().map(|pack| pack.size).sum::<u64>()
        );
        // From nothing, both packs make the second version, without the old files.
        let to = folder();
        unpack_all(&second, out.path(), to.path());
        assert!(differences(&second, source.path()).unwrap().is_empty());
        assert!(differences(&second, to.path()).unwrap().is_empty());

        // Once most of a pack is outdated, the rest of it is packed anew.
        fs::write(symbols.join("a"), "kurz").unwrap();
        fs::write(symbols.join("b"), "kurz").unwrap();
        let third = make_packs(source.path(), Some(&second), 3, URL, out.path()).unwrap();
        assert!(third
            .packs
            .iter()
            .all(|pack| pack.url != first.packs[0].url));
    }

    #[test]
    fn a_changed_or_short_pack_writes_nothing_wrong() {
        let source = library(&[("a", "eins"), ("b", "zwei")]);
        let (out, to) = (folder(), folder());
        let index = make_packs(source.path(), None, 1, URL, out.path()).unwrap();
        make_folders(&index, to.path()).unwrap();
        let pack = &index.packs[0];
        let bytes = fs::read(out.path().join("library-1-001.pack")).unwrap();
        let mut claimed = pack.clone();
        claimed.files[0].sha256 = "00".repeat(32);
        let changed = unpack(&bytes[..], &claimed, &|_| true, to.path(), &mut |_| true);
        assert_eq!(changed.unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert!(!to.path().join(&claimed.files[0].path).exists());
        let half = &bytes[..bytes.len() / 2];
        assert!(unpack(half, pack, &|_| true, to.path(), &mut |_| true).is_err());
        let stopped = unpack(&bytes[..], pack, &|_| true, to.path(), &mut |_| false);
        assert_eq!(stopped.unwrap_err().kind(), io::ErrorKind::Interrupted);
        for file in index.files() {
            assert!(!to.path().join(&file.path).exists() || matches(to.path(), file));
        }
    }

    #[test]
    fn files_here_are_taken_over_only_when_they_are_the_same() {
        let source = library(&[("a", "eins"), ("b", "zwei")]);
        let (out, to) = (folder(), folder());
        let index = make_packs(source.path(), None, 1, URL, out.path()).unwrap();
        make_folders(&index, to.path()).unwrap();
        fs::write(source.path().join("symbols/b"), "ZWEI").unwrap();
        for own in [false, true] {
            for file in index.files() {
                let taken = take_over(source.path(), to.path(), file, own).unwrap();
                assert_eq!(taken, file.path != "symbols/b");
            }
        }
        assert!(!to.path().join("symbols/b").exists());
        // Writing a linked file anew leaves the one it was linked to alone.
        let a = index
            .files()
            .find(|file| file.path == "symbols/a")
            .unwrap()
            .clone();
        let other = PackedFile {
            sha256: "00".repeat(32),
            ..a
        };
        assert!(!write_checked(&mut &b"fremd"[..], to.path(), &other).unwrap());
        assert_eq!(
            fs::read_to_string(source.path().join("symbols/a")).unwrap(),
            "eins"
        );
    }
}
