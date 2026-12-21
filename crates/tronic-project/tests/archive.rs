//! Project archives: a round trip with linked files, missing files and web
//! links, and archives that must be refused.
#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tempfile::{tempdir, TempDir};
use time::OffsetDateTime;
use tronic_library::builtin;
use tronic_project::archive::{
    restore_archive, write_archive, FileKind, Manifest, MissingFile, MANIFEST,
};
use tronic_project::zip::{ZipReader, ZipWriter};
use tronic_project::{ProjectError, ProjectSession};
use tronic_schematic::{EditCommand, Point};

const STAMP: (u16, u8, u8, u8, u8, u8) = (2026, 11, 15, 12, 0, 0);

/// A project with a resistor whose symbol links a datasheet and a 3D model
/// next to the project, and whose part links a datasheet that is gone and
/// one on the web.
struct Setup {
    dir: TempDir,
    session: ProjectSession,
    datasheet: PathBuf,
}

fn setup() -> Setup {
    let dir = tempdir().unwrap();
    let mut session = ProjectSession::create_in(dir.path(), "Netzteil 5V", "", true).unwrap();
    let folder = session.path().parent().unwrap().to_owned();
    let datasheet = folder.join("Datenblatt LM317 (TI).pdf");
    fs::write(&datasheet, b"%PDF-1.4 a datasheet").unwrap();
    fs::create_dir_all(folder.join("modelle")).unwrap();
    fs::write(
        folder.join("modelle").join("r0603.step"),
        b"ISO-10303-21; a model",
    )
    .unwrap();
    let mut resistor = builtin()
        .into_iter()
        .find(|s| s.id == "device:resistor")
        .unwrap();
    resistor.part.datasheet = Some(datasheet.display().to_string());
    // Relative to the project folder.
    resistor.part.model_3d = Some("modelle/r0603.step".to_owned());
    session.add_symbols([resistor]);
    let applied = session
        .apply(EditCommand::PlaceComponent {
            sheet: 1,
            symbol: "device:resistor".to_owned(),
            at: Point::grid(0, 0),
            rotation: Default::default(),
            mirror: false,
            footprint: None,
            slot: None,
        })
        .unwrap();
    let mut doc = session.schematic().clone();
    let id = applied.created[0];
    let sheet = Arc::make_mut(&mut doc.sheets[0]);
    sheet
        .components
        .iter_mut()
        .find(|c| c.id == id)
        .unwrap()
        .datasheet = Some(folder.join("weg.pdf").display().to_string());
    session.commit_schematic(doc);
    // A second part with a web link.
    let applied = session
        .apply(EditCommand::PlaceComponent {
            sheet: 1,
            symbol: "device:resistor".to_owned(),
            at: Point::grid(10, 0),
            rotation: Default::default(),
            mirror: false,
            footprint: None,
            slot: None,
        })
        .unwrap();
    let mut doc = session.schematic().clone();
    let id = applied.created[0];
    Arc::make_mut(&mut doc.sheets[0])
        .components
        .iter_mut()
        .find(|c| c.id == id)
        .unwrap()
        .datasheet = Some("https://www.ti.com/lit/ds/symlink/lm317.pdf".to_owned());
    session.commit_schematic(doc);
    Setup {
        dir,
        session,
        datasheet,
    }
}

fn archive(setup: &Setup) -> PathBuf {
    let target = setup.dir.path().join("Netzteil.zip");
    write_archive(
        setup.session.project(),
        setup.session.schematic(),
        setup.session.board(),
        setup.session.path(),
        &target,
        "TronicCAD test",
        OffsetDateTime::from_unix_timestamp(1_794_744_000).unwrap(),
    )
    .unwrap();
    target
}

fn entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let zip = ZipReader::new(bytes).unwrap();
    zip.entries
        .iter()
        .map(|e| (e.name.clone(), zip.read(e, 1 << 30).unwrap()))
        .collect()
}

fn pack(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(STAMP);
    for (name, data) in entries {
        zip.add(name, data).unwrap();
    }
    zip.finish().unwrap()
}

/// Changes an archive's entries and writes it to a new file.
fn tampered(
    path: &Path,
    change: impl FnOnce(&mut Vec<(String, Vec<u8>)>, &mut Manifest),
) -> PathBuf {
    let mut list = entries(&fs::read(path).unwrap());
    let index = list.iter().position(|(n, _)| n == MANIFEST).unwrap();
    let mut manifest: Manifest = serde_json::from_slice(&list[index].1).unwrap();
    change(&mut list, &mut manifest);
    let index = list.iter().position(|(n, _)| n == MANIFEST).unwrap();
    list[index].1 = serde_json::to_vec(&manifest).unwrap();
    let out = path.with_file_name("tampered.zip");
    fs::write(&out, pack(&list)).unwrap();
    out
}

fn no_leftovers(location: &Path) {
    let left: Vec<String> = fs::read_dir(location)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".tronic-restore"))
        .collect();
    assert!(left.is_empty(), "left behind: {left:?}");
}

#[test]
fn a_project_and_its_files_come_back_relinked() {
    let setup = setup();
    let target = archive(&setup);
    let list = entries(&fs::read(&target).unwrap());
    let names: Vec<&str> = list.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names[0], MANIFEST);
    assert!(names.contains(&"Netzteil 5V.tronic"));
    assert!(names
        .iter()
        .any(|n| n.starts_with("files/datasheets/") && n.ends_with("Datenblatt LM317 _TI_.pdf")));
    assert!(names
        .iter()
        .any(|n| n.starts_with("files/models/") && n.ends_with("r0603.step")));

    let elsewhere = tempdir().unwrap();
    let restored = restore_archive(&target, elsewhere.path()).unwrap();
    assert_eq!(restored.files, 2);
    assert_eq!(
        restored.path,
        elsewhere
            .path()
            .join("Netzteil 5V")
            .join("Netzteil 5V.tronic")
    );
    let reopened = ProjectSession::open(&restored.path).unwrap();
    assert_eq!(reopened.project().id, setup.session.project().id);
    let symbol = &reopened.schematic().symbols["device:resistor"];
    let datasheet = PathBuf::from(symbol.part.datasheet.as_deref().unwrap());
    let model = PathBuf::from(symbol.part.model_3d.as_deref().unwrap());
    assert!(datasheet.starts_with(elsewhere.path()), "{datasheet:?}");
    assert_eq!(
        fs::read(&datasheet).unwrap(),
        fs::read(&setup.datasheet).unwrap()
    );
    assert_eq!(fs::read(&model).unwrap(), b"ISO-10303-21; a model");
    // The rest of the project is unchanged.
    assert_eq!(reopened.board(), setup.session.board());
    assert_eq!(
        reopened.schematic().sheets[0].components.len(),
        setup.session.schematic().sheets[0].components.len()
    );
    no_leftovers(elsewhere.path());
}

#[test]
fn missing_files_are_listed_and_web_links_stay_links() {
    let setup = setup();
    let target = setup.dir.path().join("a.zip");
    let summary = write_archive(
        setup.session.project(),
        setup.session.schematic(),
        setup.session.board(),
        setup.session.path(),
        &target,
        "TronicCAD test",
        OffsetDateTime::from_unix_timestamp(1_794_744_000).unwrap(),
    )
    .unwrap();
    assert_eq!(summary.files, 2);
    let folder = setup.session.path().parent().unwrap();
    assert_eq!(
        summary.missing,
        vec![MissingFile {
            kind: FileKind::Datasheet,
            link: folder.join("weg.pdf").display().to_string()
        }]
    );
    let elsewhere = tempdir().unwrap();
    let restored = restore_archive(&target, elsewhere.path()).unwrap();
    assert_eq!(restored.missing, summary.missing);
    let doc = ProjectSession::open(&restored.path).unwrap();
    let links: Vec<Option<String>> = doc.schematic().sheets[0]
        .components
        .iter()
        .map(|c| c.datasheet.clone())
        .collect();
    assert!(links.contains(&Some(
        "https://www.ti.com/lit/ds/symlink/lm317.pdf".to_owned()
    )));
}

#[test]
fn an_existing_folder_is_never_overwritten() {
    let setup = setup();
    let target = archive(&setup);
    let error = restore_archive(&target, setup.dir.path()).unwrap_err();
    assert!(
        matches!(error, ProjectError::AlreadyExists { .. }),
        "{error}"
    );
    no_leftovers(setup.dir.path());
}

fn refused(path: &Path) -> String {
    let elsewhere = tempdir().unwrap();
    let error = restore_archive(path, elsewhere.path()).unwrap_err();
    assert_eq!(
        fs::read_dir(elsewhere.path()).unwrap().count(),
        0,
        "nothing may be left after {error}"
    );
    match error {
        ProjectError::InvalidArchive { detail, .. } => detail,
        other => other.to_string(),
    }
}

#[test]
fn paths_leaving_the_folder_are_refused() {
    let setup = setup();
    let target = archive(&setup);
    for evil in [
        "../evil.pdf",
        "files/datasheets/../../evil.pdf",
        "files/datasheets/C:evil.pdf",
        "/etc/evil.pdf",
        "files/datasheets/sub/evil.pdf",
        "files/datasheets/CON.pdf",
    ] {
        let path = tampered(&target, |list, manifest| {
            let entry = manifest
                .entries
                .iter_mut()
                .find(|e| e.kind == FileKind::Datasheet)
                .unwrap();
            let old = std::mem::replace(&mut entry.path, evil.to_owned());
            list.iter_mut().find(|(n, _)| *n == old).unwrap().0 = evil.to_owned();
        });
        assert!(refused(&path).contains("unsafe path"), "{evil}");
    }
}

#[test]
fn unlisted_entries_wrong_checksums_and_missing_entries_are_refused() {
    let setup = setup();
    let target = archive(&setup);
    let extra = tampered(&target, |list, _| {
        list.push(("files/datasheets/9-extra.pdf".to_owned(), b"x".to_vec()));
    });
    assert!(refused(&extra).contains("unlisted entry"));
    let changed = tampered(&target, |list, _| {
        let entry = list
            .iter_mut()
            .find(|(n, _)| n.starts_with("files/models/"))
            .unwrap();
        entry.1 = b"ISO-10303-21; a changed model".to_vec();
    });
    let detail = refused(&changed);
    assert!(
        detail.contains("size of") || detail.contains("checksum of"),
        "{detail}"
    );
    let same_size = tampered(&target, |list, _| {
        let entry = list
            .iter_mut()
            .find(|(n, _)| n.starts_with("files/models/"))
            .unwrap();
        entry.1 = b"ISO-10303-21; A model".to_vec();
    });
    assert!(refused(&same_size).contains("checksum of"));
    let gone = tampered(&target, |list, _| {
        list.retain(|(n, _)| !n.starts_with("files/models/"));
    });
    assert!(refused(&gone).contains("missing entry"));
    let not_an_archive = setup.dir.path().join("x.zip");
    fs::write(&not_an_archive, b"not a zip at all").unwrap();
    assert!(refused(&not_an_archive).contains("ZIP"));
    let foreign = setup.dir.path().join("foreign.zip");
    fs::write(&foreign, pack(&[("readme.txt".to_owned(), b"hi".to_vec())])).unwrap();
    assert!(refused(&foreign).contains("list of contents"));
}

#[test]
fn an_entry_larger_than_it_claims_is_not_unpacked() {
    // A highly compressible entry whose stated size is patched to be small.
    let data = vec![b'a'; 1 << 20];
    let mut bytes = pack(&[("files/datasheets/1-a.pdf".to_owned(), data)]);
    let central = bytes
        .windows(4)
        .position(|w| w == [0x50, 0x4b, 0x01, 0x02])
        .unwrap();
    bytes[central + 24..central + 28].copy_from_slice(&10u32.to_le_bytes());
    let zip = ZipReader::new(&bytes).unwrap();
    let entry = &zip.entries[0];
    assert_eq!(entry.size, 10);
    assert!(zip.read(entry, 1 << 30).is_err());
}

#[test]
fn other_programs_can_read_the_archive() {
    let Some(python) = std::env::var_os("TRONICCAD_VERIFY_PYTHON") else {
        println!("skipped: TRONICCAD_VERIFY_PYTHON not set");
        return;
    };
    let setup = setup();
    let target = archive(&setup);
    let output = std::process::Command::new(python)
        .args([
            "-c",
            "import sys, zipfile; z = zipfile.ZipFile(sys.argv[1]); \
             assert z.testzip() is None; print(len(z.namelist()))",
        ])
        .arg(&target)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "4");
}
