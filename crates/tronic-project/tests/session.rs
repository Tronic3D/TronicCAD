//! Integration tests against the real file system.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;
use tempfile::tempdir;
use tronic_project::store::backup_path;
use tronic_project::{ProjectError, ProjectSession, SaveMode};

#[test]
fn create_save_and_reopen_preserve_the_project() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("Netzteil.tronic");

    let mut session = ProjectSession::create(&path, "Netzteil", "Erste Fassung").unwrap();
    assert!(!session.is_dirty());
    let id = session.project().id;
    let created = session.project().created_at;

    session
        .update_metadata("Netzteil 电源", "Zweite Fassung")
        .unwrap();
    assert!(session.is_dirty());
    session.save(SaveMode::IfUnchanged).unwrap();
    assert!(!session.is_dirty());

    let reopened = ProjectSession::open(&path).unwrap();
    assert_eq!(reopened.project().id, id);
    assert_eq!(reopened.project().name, "Netzteil 电源");
    assert_eq!(reopened.project().description, "Zweite Fassung");
    assert_eq!(reopened.project().created_at, created);
    assert!(reopened.project().modified_at >= created);
}

#[test]
fn create_appends_the_extension() {
    let dir = tempdir().unwrap();
    let session = ProjectSession::create(&dir.path().join("Projekt"), "P", "").unwrap();
    assert_eq!(session.path(), dir.path().join("Projekt.tronic"));
    assert!(session.path().is_file());
}

#[test]
fn create_refuses_to_replace_an_existing_file() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("a.tronic");
    fs::write(&path, b"keep me").unwrap();
    assert!(matches!(
        ProjectSession::create(&path, "A", ""),
        Err(ProjectError::AlreadyExists { .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), b"keep me");
}

#[test]
fn create_in_makes_a_folder_for_the_project() {
    let dir = tempdir().unwrap();
    let session = ProjectSession::create_in(dir.path(), "Blinker", "", true).unwrap();
    let expected = dir.path().join("Blinker").join("Blinker.tronic");
    assert_eq!(session.path(), expected);
    assert!(expected.is_file());
    let flat = ProjectSession::create_in(dir.path(), "Flach", "", false).unwrap();
    assert_eq!(flat.path(), dir.path().join("Flach.tronic"));
}

#[test]
fn a_board_given_at_creation_is_saved_and_not_undoable() {
    let dir = tempdir().unwrap();
    let mm = 1_000_000;
    let board = tronic_pcb::Board {
        outline: vec![
            tronic_schematic::Point { x: 0, y: 0 },
            tronic_schematic::Point { x: 100 * mm, y: 0 },
            tronic_schematic::Point {
                x: 100 * mm,
                y: 80 * mm,
            },
            tronic_schematic::Point { x: 0, y: 80 * mm },
        ],
        ..Default::default()
    };
    let session = ProjectSession::create_in_with(
        dir.path(),
        "Platine",
        "",
        true,
        Default::default(),
        board.clone(),
    )
    .unwrap();
    assert_eq!(session.board().outline, board.outline);
    assert!(!session.pcb_can_undo(), "the outline is no step to undo");
    assert!(!session.is_dirty(), "nothing unsaved");
    let reopened = ProjectSession::open(session.path()).unwrap();
    assert_eq!(reopened.board().outline, board.outline);
}

#[test]
fn create_in_leaves_no_folder_behind_when_it_fails() {
    let dir = tempdir().unwrap();
    assert!(matches!(
        ProjectSession::create_in(dir.path(), "   ", "", true),
        Err(ProjectError::Validation(_))
    ));
    assert!(matches!(
        ProjectSession::create_in(dir.path(), "CON", "", true),
        Err(ProjectError::InvalidFileName { .. })
    ));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    // A second project of the same name does not touch the first.
    ProjectSession::create_in(dir.path(), "Zweimal", "", true).unwrap();
    assert!(matches!(
        ProjectSession::create_in(dir.path(), "Zweimal", "", true),
        Err(ProjectError::AlreadyExists { .. })
    ));
}

#[test]
fn create_with_invalid_name_writes_nothing() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("a.tronic");
    assert!(matches!(
        ProjectSession::create(&path, "   ", ""),
        Err(ProjectError::Validation(_))
    ));
    assert!(!path.exists());
}

#[test]
fn external_change_is_detected_and_not_overwritten() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("a.tronic");

    let mut mine = ProjectSession::create(&path, "Original", "").unwrap();
    let mut theirs = ProjectSession::open(&path).unwrap();
    theirs.update_metadata("Ihre Fassung", "").unwrap();
    theirs.save(SaveMode::IfUnchanged).unwrap();

    mine.update_metadata("Meine Fassung", "").unwrap();
    assert!(matches!(
        mine.save(SaveMode::IfUnchanged),
        Err(ProjectError::Conflict { .. })
    ));
    assert!(mine.is_dirty(), "unsaved work must stay marked");
    assert_eq!(
        ProjectSession::open(&path).unwrap().project().name,
        "Ihre Fassung"
    );

    mine.save(SaveMode::Overwrite).unwrap();
    assert_eq!(
        ProjectSession::open(&path).unwrap().project().name,
        "Meine Fassung"
    );
    // The overwritten version stays recoverable.
    assert_eq!(
        ProjectSession::open(&backup_path(&path))
            .unwrap()
            .project()
            .name,
        "Ihre Fassung"
    );
}

#[test]
fn save_recreates_a_file_deleted_externally() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("a.tronic");
    let mut session = ProjectSession::create(&path, "A", "").unwrap();
    fs::remove_file(&path).unwrap();
    session.save(SaveMode::IfUnchanged).unwrap();
    assert!(ProjectSession::open(&path).is_ok());
}

#[test]
fn save_keeps_previous_version_as_backup() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("a.tronic");
    let mut session = ProjectSession::create(&path, "Eins", "").unwrap();
    assert!(!backup_path(&path).exists());

    session.update_metadata("Zwei", "").unwrap();
    session.save(SaveMode::IfUnchanged).unwrap();
    assert_eq!(
        ProjectSession::open(&backup_path(&path))
            .unwrap()
            .project()
            .name,
        "Eins"
    );
}

#[test]
fn save_leaves_no_temporary_files() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("a.tronic");
    let mut session = ProjectSession::create(&path, "A", "").unwrap();
    session.update_metadata("B", "").unwrap();
    session.save(SaveMode::IfUnchanged).unwrap();
    let mut names: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["a.tronic", "a.tronic.bak"]);
}

#[test]
fn failed_save_keeps_the_work_in_memory() {
    let dir = tempdir().unwrap();
    let sub = dir.path().join("sub");
    fs::create_dir(&sub).unwrap();
    let path = sub.join("a.tronic");
    let mut session = ProjectSession::create(&path, "A", "").unwrap();
    session.update_metadata("B", "").unwrap();
    let before = session.project().modified_at;

    fs::remove_dir_all(&sub).unwrap();
    assert!(matches!(
        session.save(SaveMode::IfUnchanged),
        Err(ProjectError::Io { .. })
    ));
    assert!(session.is_dirty());
    assert_eq!(session.project().name, "B");
    assert_eq!(session.project().modified_at, before);
}

#[test]
fn save_as_switches_the_session_to_the_new_file() {
    let dir = tempdir().unwrap();
    let first = dir.path().join("a.tronic");
    let second = dir.path().join("b");
    let mut session = ProjectSession::create(&first, "A", "").unwrap();
    session.update_metadata("B", "").unwrap();
    session.save_as(&second).unwrap();

    assert_eq!(session.path(), dir.path().join("b.tronic"));
    assert!(!session.is_dirty());
    assert_eq!(ProjectSession::open(&first).unwrap().project().name, "A");
    assert_eq!(
        ProjectSession::open(session.path()).unwrap().project().name,
        "B"
    );
}

#[test]
fn open_reports_missing_and_corrupted_files() {
    let dir = tempdir().unwrap();
    let missing = dir.path().join("missing.tronic");
    assert!(matches!(
        ProjectSession::open(&missing),
        Err(ProjectError::Io { .. })
    ));

    let path = dir.path().join("a.tronic");
    ProjectSession::create(&path, "Original", "").unwrap();
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace("Original", "Verändert")).unwrap();
    assert!(matches!(
        ProjectSession::open(&path),
        Err(ProjectError::ChecksumMismatch { .. })
    ));

    fs::write(&path, &text[..text.len() / 2]).unwrap();
    assert!(matches!(
        ProjectSession::open(&path),
        Err(ProjectError::NotAProject { .. })
    ));
}

#[test]
fn paths_with_non_ascii_characters_work() {
    let dir = tempdir().unwrap();
    let sub = dir.path().join("Übersicht 电路 é");
    fs::create_dir(&sub).unwrap();
    let path = sub.join("Größe 电源.tronic");
    ProjectSession::create(&path, "X", "").unwrap();
    assert!(ProjectSession::open(&path).is_ok());
}

/// The project file rewritten as format 1 wrote it: no schematic, no board.
fn write_format_1(path: &std::path::Path) -> Vec<u8> {
    let full: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let mut body = full["project"].clone();
    let fields = body.as_object_mut().unwrap();
    fields.remove("schematic");
    fields.remove("board");
    let text = serde_json::to_string(&body).unwrap();
    let file = format!(
        "{{\"format\":\"{}\",\"format_version\":1,\"checksum\":{{\"algorithm\":\"sha-256\",\"value\":\"{}\"}},\"project\":{text}}}\n",
        tronic_project::format::FORMAT_ID,
        tronic_project::format::sha256_hex(text.as_bytes())
    );
    fs::write(path, &file).unwrap();
    file.into_bytes()
}

#[test]
fn an_older_project_is_saved_in_the_current_format_and_the_old_file_kept() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("Alt.tronic");
    ProjectSession::create(&path, "Alt", "aus Format 1").unwrap();
    let old = write_format_1(&path);

    let (mut session, upgrade) = ProjectSession::open_checked(&path).unwrap();
    let upgrade = upgrade.unwrap();
    assert_eq!(
        (upgrade.from, upgrade.to),
        (1, tronic_project::FORMAT_VERSION)
    );
    session.upgrade_file().unwrap();
    assert!(!session.is_dirty());

    assert_eq!(
        fs::read(backup_path(&path)).unwrap(),
        old,
        "the old file is kept as .bak"
    );
    let (reopened, again) = ProjectSession::open_checked(&path).unwrap();
    assert!(again.is_none(), "saved in the current format");
    assert_eq!(reopened.project().description, "aus Format 1");
}

#[test]
fn a_current_project_is_not_rewritten_on_opening() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("Neu.tronic");
    ProjectSession::create(&path, "Neu", "").unwrap();
    let before = fs::read(&path).unwrap();
    let (_, upgrade) = ProjectSession::open_checked(&path).unwrap();
    assert!(upgrade.is_none());
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn an_upgrade_that_cannot_be_written_leaves_the_project_unsaved() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("Schreibgeschützt.tronic");
    ProjectSession::create(&path, "S", "").unwrap();
    let old = write_format_1(&path);
    let (mut session, upgrade) = ProjectSession::open_checked(&path).unwrap();
    assert!(upgrade.is_some());
    // Someone else changed the file meanwhile: the upgrade must not overwrite it.
    fs::write(&path, [old.as_slice(), b" "].concat()).unwrap();
    assert!(matches!(
        session.upgrade_file(),
        Err(ProjectError::Conflict { .. })
    ));
    assert!(
        session.is_dirty(),
        "the filled-in project counts as unsaved"
    );
}
