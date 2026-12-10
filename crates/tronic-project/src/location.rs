//! Where a new project is stored: by default in a folder of its own.

use std::path::{Path, PathBuf};

use crate::format::EXTENSION;
use crate::ProjectError;

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// A file and folder name made from a project name, valid on Windows, macOS
/// and Linux. Characters no file system accepts become an underscore.
pub fn file_stem(name: &str) -> Result<String, ProjectError> {
    let replaced: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    // Windows drops trailing dots and spaces, which would change the name.
    let stem = replaced.trim_end_matches(['.', ' ']).to_owned();
    let base = stem.split('.').next().unwrap_or("").to_ascii_uppercase();
    if stem.is_empty() || stem.chars().all(|c| c == '_') || RESERVED.contains(&base.as_str()) {
        return Err(ProjectError::InvalidFileName {
            name: name.to_owned(),
        });
    }
    Ok(stem)
}

/// The file of a new project in `location`. With `own_folder`, the project
/// gets a folder named after it, which must not exist yet or be empty.
pub fn new_project_path(
    location: &Path,
    name: &str,
    own_folder: bool,
) -> Result<PathBuf, ProjectError> {
    let stem = file_stem(name)?;
    let directory = if own_folder {
        let folder = location.join(&stem);
        let occupied = folder
            .read_dir()
            .map(|mut entries| entries.next().is_some())
            .unwrap_or(folder.exists());
        if occupied {
            return Err(ProjectError::AlreadyExists { path: folder });
        }
        folder
    } else {
        location.to_owned()
    };
    Ok(directory.join(format!("{stem}.{EXTENSION}")))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn names_become_valid_file_names() {
        assert_eq!(file_stem("  Netzteil 5V ").unwrap(), "Netzteil 5V");
        assert_eq!(file_stem("A/B: C?").unwrap(), "A_B_ C_");
        assert_eq!(file_stem("Version 1.").unwrap(), "Version 1");
        assert_eq!(file_stem("电源板").unwrap(), "电源板");
        for bad in ["", "   ", "CON", "nul.txt", "???", "..."] {
            assert!(
                matches!(file_stem(bad), Err(ProjectError::InvalidFileName { .. })),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_project_gets_a_folder_of_its_own() {
        let root = tempfile::tempdir().unwrap();
        let path = new_project_path(root.path(), "Blinker", true).unwrap();
        assert_eq!(path, root.path().join("Blinker").join("Blinker.tronic"));
        let flat = new_project_path(root.path(), "Blinker", false).unwrap();
        assert_eq!(flat, root.path().join("Blinker.tronic"));
    }

    #[test]
    fn an_occupied_folder_is_refused_and_an_empty_one_used() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("Leer")).unwrap();
        assert!(new_project_path(root.path(), "Leer", true).is_ok());
        std::fs::create_dir(root.path().join("Voll")).unwrap();
        std::fs::write(root.path().join("Voll").join("x.txt"), "x").unwrap();
        assert!(matches!(
            new_project_path(root.path(), "Voll", true),
            Err(ProjectError::AlreadyExists { .. })
        ));
    }
}
