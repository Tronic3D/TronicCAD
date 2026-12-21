//! Makes the release key and signs update manifests. See `docs/RELEASE.md`.
//!
//! `tronic-release generate-key <file>`
//! `tronic-release sign --key <file> --channel stable --version 1.2.0 --kind feature
//!     --previous <manifest or none> --valid-days 90 --notes <json file>
//!     --artifact <platform>=<file>=<url> [--artifact ...] --out <manifest>`
//! `tronic-release verify <manifest> <public key>`
//!
//! The library (docs/specs/library-download.md):
//! `tronic-release pack-library --library <folder> --version 2 --previous <index or none>
//!     --url <address of the packs> --out <folder>`
//! `tronic-release mark-library --library <folder> --index <index>`
//! `tronic-release sign-library --key <file> --index <index> --url <address of the packs>
//!     --name <name> --min-app 0.4.0 --previous <manifest or none> --notes <json file>
//!     --out <manifest>`
//! `tronic-release verify-library <manifest> <public key>`
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tronic_update::library::{
    decide_library, Blob, LibraryContext, LibraryDecision, LibraryIndex, LibraryManifest,
};
use tronic_update::library_files::{differences, make_packs, mark, read_index, write_index};
use tronic_update::{
    sha256_hex, Artifact, Channel, Manifest, ReleaseKey, SignedManifest, UpdateKind, Version,
    FORMAT,
};

fn fail<T>(message: impl std::fmt::Display) -> Result<T, String> {
    Err(message.to_string())
}

/// The whole point of a separate key: it must not be able to end up in the repository.
fn refuse_inside_a_repository(path: &Path) -> Result<(), String> {
    let absolute = match path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        Some(parent) => parent.canonicalize(),
        None => std::env::current_dir(),
    }
    .map_err(|error| format!("{}: {error}", path.display()))?;
    for directory in absolute.ancestors() {
        if directory.join(".git").exists() {
            return fail(format!(
                "{} lies inside the repository {}. Keep the release key elsewhere.",
                path.display(),
                directory.display()
            ));
        }
    }
    Ok(())
}

fn generate_key(path: &Path) -> Result<(), String> {
    use std::io::Write;
    refuse_inside_a_repository(path)?;
    let mut secret = [0_u8; 32];
    getrandom::fill(&mut secret).map_err(|error| error.to_string())?;
    let text: String = secret.iter().map(|byte| format!("{byte:02x}")).collect();
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    file.write_all(text.as_bytes())
        .map_err(|error| format!("{}: {error}", path.display()))?;
    println!(
        "public key: {}",
        ReleaseKey::from_bytes(secret).public_hex()
    );
    Ok(())
}

#[derive(Default)]
struct SignOptions {
    key: Option<PathBuf>,
    channel: Option<String>,
    version: Option<String>,
    kind: Option<String>,
    previous: Option<String>,
    valid_days: Option<i64>,
    notes: Option<PathBuf>,
    artifacts: Vec<String>,
    out: Option<PathBuf>,
}

fn read_options(arguments: &[String]) -> Result<SignOptions, String> {
    let mut options = SignOptions::default();
    let mut rest = arguments.iter();
    while let Some(name) = rest.next() {
        let value = rest
            .next()
            .ok_or_else(|| format!("{name} needs a value"))?
            .clone();
        match name.as_str() {
            "--key" => options.key = Some(value.into()),
            "--channel" => options.channel = Some(value),
            "--version" => options.version = Some(value),
            "--kind" => options.kind = Some(value),
            "--previous" => options.previous = Some(value),
            "--valid-days" => {
                options.valid_days =
                    Some(value.parse().map_err(|_| "--valid-days needs a number")?);
            }
            "--notes" => options.notes = Some(value.into()),
            "--artifact" => options.artifacts.push(value),
            "--out" => options.out = Some(value.into()),
            other => return fail(format!("unknown option {other}")),
        }
    }
    Ok(options)
}

/// Found in every installer the NSIS bundler writes, never in the program.
const INSTALLER_MARK: &[u8] = b"NullsoftInst";

fn artifact(text: &str) -> Result<Artifact, String> {
    let mut parts = text.splitn(3, '=');
    let (Some(platform), Some(file), Some(url)) = (parts.next(), parts.next(), parts.next()) else {
        return fail("--artifact needs platform=file=url");
    };
    let bytes = std::fs::read(file).map_err(|error| format!("{file}: {error}"))?;
    // The updater puts this file in place of the running program and starts it. An
    // installer there breaks the installation, so only the program itself is signed.
    if bytes
        .windows(INSTALLER_MARK.len())
        .any(|part| part == INSTALLER_MARK)
    {
        return fail(format!(
            "{file} is an installer; sign the program itself (target/release/troniccad.exe), see docs/RELEASE.md"
        ));
    }
    Ok(Artifact {
        platform: platform.to_owned(),
        url: url.to_owned(),
        sha256: sha256_hex(&bytes),
        size: bytes.len() as u64,
    })
}

/// Reads a manifest as it is, signature unchecked: only its number is used, and a
/// false one can only make a release fail in the clients' checks.
fn previous_sequence(path: &str) -> Result<u64, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let signed: SignedManifest =
        serde_json::from_str(&text).map_err(|error| format!("{path}: {error}"))?;
    let manifest: Manifest =
        serde_json::from_str(&signed.payload).map_err(|error| format!("{path}: {error}"))?;
    Ok(manifest.sequence)
}

fn read_key(path: &Path) -> Result<ReleaseKey, String> {
    refuse_inside_a_repository(path)?;
    let key =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    ReleaseKey::from_hex(&key).map_err(|error| error.to_string())
}

/// The change log, which must be there in every language of the program.
fn read_notes(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let notes: BTreeMap<String, String> =
        serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    for language in ["de-DE", "en-US", "zh-CN", "fr-FR"] {
        if !notes.contains_key(language) {
            return fail(format!("the change log lacks {language}"));
        }
    }
    Ok(notes)
}

fn sign(arguments: &[String]) -> Result<(), String> {
    let options = read_options(arguments)?;
    let key = read_key(&options.key.ok_or("--key is missing")?)?;
    let channel: Channel = serde_json::from_value(serde_json::Value::String(
        options.channel.ok_or("--channel is missing")?,
    ))
    .map_err(|_| "--channel is stable, beta or developer")?;
    let kind: UpdateKind = serde_json::from_value(serde_json::Value::String(
        options.kind.ok_or("--kind is missing")?,
    ))
    .map_err(|_| "--kind is security or feature")?;
    let version = options.version.ok_or("--version is missing")?;
    Version::parse(&version).map_err(|error| error.to_string())?;
    // Deliberately required: forgetting it would silently restart the numbering, and
    // clients would then refuse every new manifest as a replay.
    let sequence = match options
        .previous
        .ok_or("--previous is missing (a manifest, or none)")?
        .as_str()
    {
        "none" => 1,
        path => previous_sequence(path)? + 1,
    };
    let notes = read_notes(&options.notes.ok_or("--notes is missing")?)?;
    if options.artifacts.is_empty() {
        return fail("--artifact is missing");
    }
    let artifacts = options
        .artifacts
        .iter()
        .map(|text| artifact(text))
        .collect::<Result<Vec<_>, _>>()?;
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let days = options.valid_days.ok_or("--valid-days is missing")?;
    let signed = key
        .sign(&Manifest {
            format: FORMAT,
            channel,
            sequence,
            issued_at: now,
            expires_at: now + days * 86_400,
            version,
            kind,
            notes,
            artifacts,
        })
        .map_err(|error| error.to_string())?;
    let out = options.out.ok_or("--out is missing")?;
    let text = serde_json::to_string_pretty(&signed).map_err(|error| error.to_string())?;
    std::fs::write(&out, text).map_err(|error| format!("{}: {error}", out.display()))?;
    println!("signed: sequence {sequence}");
    Ok(())
}

fn verify(path: &str, key: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let signed: SignedManifest =
        serde_json::from_str(&text).map_err(|error| format!("{path}: {error}"))?;
    let manifest = signed
        .verify(&[key.to_owned()])
        .map_err(|error| error.to_string())?;
    println!(
        "valid: {} {} sequence {}",
        manifest.channel.name(),
        manifest.version,
        manifest.sequence
    );
    Ok(())
}

/// The options of the library commands by name; every one given must be in `known`.
fn named(arguments: &[String], known: &[&str]) -> Result<BTreeMap<String, String>, String> {
    let mut found = BTreeMap::new();
    for pair in arguments.chunks(2) {
        let [name, value] = pair else {
            return fail(format!("{} needs a value", pair.concat()));
        };
        if !known.contains(&name.as_str()) {
            return fail(format!("unknown option {name}"));
        }
        found.insert(name.clone(), value.clone());
    }
    match known.iter().find(|name| !found.contains_key(**name)) {
        Some(name) => fail(format!("{name} is missing")),
        None => Ok(found),
    }
}

fn index_at(path: &str) -> Result<(Vec<u8>, LibraryIndex), String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    let index = read_index(&bytes).map_err(|error| format!("{path}: {error}"))?;
    Ok((bytes, index))
}

fn index_name(version: u32) -> String {
    format!("library-{version}.index.gz")
}

fn pack_library(arguments: &[String]) -> Result<(), String> {
    let options = named(
        arguments,
        &["--library", "--version", "--previous", "--url", "--out"],
    )?;
    let version: u32 = options["--version"]
        .parse()
        .map_err(|_| "--version needs a number")?;
    // Required like in `sign`: without it everything would be fetched again.
    let previous = match options["--previous"].as_str() {
        "none" => None,
        path => Some(index_at(path)?.1),
    };
    if version == 0 || previous.as_ref().is_some_and(|old| old.version >= version) {
        return fail("--version must be higher than that of --previous");
    }
    let out = Path::new(&options["--out"]);
    let index = make_packs(
        Path::new(&options["--library"]),
        previous.as_ref(),
        version,
        &options["--url"],
        out,
    )
    .map_err(|error| error.to_string())?;
    let bytes = write_index(&index).map_err(|error| error.to_string())?;
    std::fs::write(out.join(index_name(version)), bytes).map_err(|error| error.to_string())?;
    println!(
        "library {version}: {} files, {} packs, {} bytes to fetch from the version before",
        index.files().count(),
        index.packs.len(),
        index.download_size(previous.as_ref())
    );
    Ok(())
}

/// Notes in a library folder which version it is, so that the setup's library
/// counts as that version. Every file must be the one of the index.
fn mark_library(arguments: &[String]) -> Result<(), String> {
    let options = named(arguments, &["--library", "--index"])?;
    let (_, index) = index_at(&options["--index"])?;
    let library = Path::new(&options["--library"]);
    let wrong = differences(&index, library).map_err(|error| error.to_string())?;
    if let Some(first) = wrong.first() {
        return fail(format!(
            "{} files differ from library {}, such as {first}",
            wrong.len(),
            index.version
        ));
    }
    mark(&index, library).map_err(|error| error.to_string())?;
    println!("marked as library {}", index.version);
    Ok(())
}

fn library_manifest_at(path: &str) -> Result<(SignedManifest, LibraryManifest), String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let signed: SignedManifest =
        serde_json::from_str(&text).map_err(|error| format!("{path}: {error}"))?;
    let manifest =
        serde_json::from_str(&signed.payload).map_err(|error| format!("{path}: {error}"))?;
    Ok((signed, manifest))
}

fn sign_library(arguments: &[String]) -> Result<(), String> {
    let options = named(
        arguments,
        &[
            "--key",
            "--index",
            "--url",
            "--name",
            "--min-app",
            "--previous",
            "--notes",
            "--out",
        ],
    )?;
    let key = read_key(Path::new(&options["--key"]))?;
    let (bytes, index) = index_at(&options["--index"])?;
    Version::parse(&options["--min-app"]).map_err(|error| error.to_string())?;
    let sequence = match options["--previous"].as_str() {
        "none" => 1,
        path => library_manifest_at(path)?.1.sequence + 1,
    };
    let manifest = LibraryManifest {
        sequence,
        issued_at: time::OffsetDateTime::now_utc().unix_timestamp(),
        name: options["--name"].clone(),
        min_app: options["--min-app"].clone(),
        notes: read_notes(Path::new(&options["--notes"]))?,
        ..LibraryManifest::new(
            index.version,
            Blob {
                url: format!(
                    "{}/{}",
                    options["--url"].trim_end_matches('/'),
                    index_name(index.version)
                ),
                size: bytes.len() as u64,
                sha256: sha256_hex(&bytes),
            },
        )
    };
    let signed = key
        .sign_library(&manifest)
        .map_err(|error| error.to_string())?;
    let out = &options["--out"];
    let text = serde_json::to_string_pretty(&signed).map_err(|error| error.to_string())?;
    std::fs::write(out, text).map_err(|error| format!("{out}: {error}"))?;
    println!("signed: library {}, sequence {sequence}", index.version);
    Ok(())
}

/// Judges the manifest as a program without a library does.
fn verify_library(path: &str, key: &str) -> Result<(), String> {
    let (signed, manifest) = library_manifest_at(path)?;
    let decision = decide_library(
        &signed,
        &LibraryContext {
            trusted_keys: &[key.to_owned()],
            current: 0,
            app: Version::parse(&manifest.min_app).map_err(|error| error.to_string())?,
            seen_sequence: 0,
        },
    )
    .map_err(|error| error.to_string())?;
    match decision {
        LibraryDecision::Available(found) => {
            println!(
                "valid: library {} sequence {}",
                found.version, found.sequence
            );
            Ok(())
        }
        _ => fail("the manifest offers no library"),
    }
}

fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.as_slice() {
        [command, path] if command == "generate-key" => generate_key(Path::new(path)),
        [command, rest @ ..] if command == "sign" => sign(rest),
        [command, path, key] if command == "verify" => verify(path, key),
        [command, rest @ ..] if command == "pack-library" => pack_library(rest),
        [command, rest @ ..] if command == "mark-library" => mark_library(rest),
        [command, rest @ ..] if command == "sign-library" => sign_library(rest),
        [command, path, key] if command == "verify-library" => verify_library(path, key),
        _ => fail(
            "usage: tronic-release generate-key | sign | verify | pack-library | mark-library | sign-library | verify-library, see docs/RELEASE.md",
        ),
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn written(name: &str, bytes: &[u8]) -> (tempfile::TempDir, String) {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        (directory, path.display().to_string())
    }

    // 0.3.0 was first signed with the setup as its file: the updater puts the file
    // in place of the program, so every update from 0.2.0 broke the installation.
    #[test]
    fn an_installer_is_refused_as_the_update_file() {
        let (_dir, file) = written("TronicCAD-Setup-0.3.0.exe", b"MZ....NullsoftInst....");
        let refused = artifact(&format!("windows-x86_64={file}=https://example.org/x.exe"));
        assert!(refused.is_err_and(|message| message.contains("installer")));
    }

    #[test]
    fn every_option_of_a_library_command_is_needed_and_known() {
        let list = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert!(named(&list("--a 1 --b 2"), &["--a", "--b"]).is_ok());
        for wrong in ["--a 1", "--a 1 --b", "--a 1 --b 2 --c 3"] {
            assert!(named(&list(wrong), &["--a", "--b"]).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_program_itself_is_taken() {
        let (_dir, file) = written("troniccad.exe", b"MZ....the program....");
        let taken = artifact(&format!("windows-x86_64={file}=https://example.org/x.exe"));
        assert!(taken.is_ok_and(|artifact| artifact.size == 21));
    }
}
