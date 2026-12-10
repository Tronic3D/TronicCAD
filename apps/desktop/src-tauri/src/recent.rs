//! The projects on the start page: the recently opened ones together with the
//! projects found in the projects folder of the settings, so a new version or
//! a fresh data folder still shows the user's work.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use time::OffsetDateTime;

/// At most this many projects are shown on the start page.
pub const SHOWN: usize = 5;
/// At most this many folders are looked into, so a huge folder stays quick.
const MAX_FOLDERS: usize = 2000;

/// A project on the start page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub path: String,
    pub name: String,
    /// When it was last opened, or for a found project when its file changed.
    pub at: OffsetDateTime,
    /// Found in the projects folder rather than in the recent list.
    pub found: bool,
}

/// The project files in `folder` and one level of subfolders below it, the
/// way TronicCAD lays them out (`<folder>/<name>/<name>.tronic`), with the
/// time each file was last changed. Unreadable entries are passed over.
pub fn projects_in(folder: &Path) -> Vec<(PathBuf, SystemTime)> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    if let Ok(entries) = std::fs::read_dir(folder) {
        folders.extend(
            entries
                .flatten()
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                .map(|entry| entry.path())
                .take(MAX_FOLDERS),
        );
    }
    for dir in folders {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_project = path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case(tronic_project::EXTENSION));
            if !is_project {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    found.push((path, meta.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
                }
            }
        }
    }
    found
}

/// The recent projects and the found ones together, newest first, each path
/// once (a recent entry wins over a found one), at most `SHOWN`.
pub fn merge(recent: Vec<Shown>, found: Vec<(PathBuf, SystemTime)>) -> Vec<Shown> {
    let key = |path: &str| path.replace('\\', "/").to_lowercase();
    let mut all = recent;
    for (path, modified) in found {
        let text = path.display().to_string();
        if all.iter().any(|shown| key(&shown.path) == key(&text)) {
            continue;
        }
        let name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| text.clone());
        all.push(Shown {
            path: text,
            name,
            at: OffsetDateTime::from(modified),
            found: true,
        });
    }
    all.sort_by_key(|shown| std::cmp::Reverse(shown.at));
    all.truncate(SHOWN);
    all
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn touch(path: &Path, seconds: u64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "{}").unwrap();
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + seconds))
            .unwrap();
    }

    fn recent(path: &str, seconds: i64) -> Shown {
        Shown {
            path: path.to_owned(),
            name: "Recent".to_owned(),
            at: OffsetDateTime::from_unix_timestamp(1_700_000_000 + seconds).unwrap(),
            found: false,
        }
    }

    #[test]
    fn finds_projects_in_the_folder_and_one_level_below() {
        let dir = tempfile::tempdir().unwrap();
        touch(&dir.path().join("Top.tronic"), 1);
        touch(&dir.path().join("Netzteil").join("Netzteil.tronic"), 2);
        touch(&dir.path().join("Netzteil").join("Netzteil.tronic.bak"), 3);
        touch(&dir.path().join("a").join("b").join("Deep.tronic"), 4);
        touch(&dir.path().join("Notes.txt"), 5);
        let mut names: Vec<String> = projects_in(dir.path())
            .into_iter()
            .map(|(path, _)| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["Netzteil.tronic", "Top.tronic"]);
    }

    #[test]
    fn a_missing_folder_finds_nothing() {
        assert!(projects_in(Path::new("Z:/does/not/exist/at/all")).is_empty());
    }

    #[test]
    fn shows_the_five_newest_of_both_lists_each_path_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut found = Vec::new();
        for (index, name) in ["A", "B", "C", "D", "E", "F"].iter().enumerate() {
            let path = dir.path().join(name).join(format!("{name}.tronic"));
            touch(&path, 10 * index as u64);
            found.push((
                path,
                SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + 10 * index as u64),
            ));
        }
        // B was opened recently: it keeps its recent entry and comes first.
        let opened = dir.path().join("B").join("B.tronic").display().to_string();
        let shown = merge(vec![recent(&opened, 100)], found);
        let names: Vec<&str> = shown.iter().map(|shown| shown.name.as_str()).collect();
        assert_eq!(names, ["Recent", "F", "E", "D", "C"]);
        assert!(!shown[0].found && shown[1].found);
    }

    #[test]
    fn the_same_file_in_another_spelling_is_listed_once() {
        let found = vec![(
            PathBuf::from("C:/Projekte/Netz/Netz.tronic"),
            SystemTime::UNIX_EPOCH,
        )];
        let shown = merge(vec![recent("c:\\projekte\\netz\\Netz.tronic", 1)], found);
        assert_eq!(shown.len(), 1);
    }
}
