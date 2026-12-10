//! A gzip-compressed tar archive (`.tar.gz`), as far as fabrication data
//! needs it: regular files in one folder, names up to 100 bytes, POSIX ustar
//! headers. Only writing.

use std::io::Write;

use flate2::write::GzEncoder;
use flate2::Compression;

const BLOCK: usize = 512;
const NAME: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TarError {
    #[error("the name {0} does not fit a tar header")]
    Name(String),
    #[error("could not compress: {0}")]
    Compress(String),
}

/// An octal number of `width` bytes, ended by a NUL, as ustar wants it.
fn octal(field: &mut [u8], value: u64) {
    let width = field.len() - 1;
    let text = format!("{value:0width$o}");
    let digits = text.as_bytes();
    let start = digits.len().saturating_sub(width);
    field[..width].copy_from_slice(&digits[start..]);
    field[width] = 0;
}

fn header(name: &str, size: usize, modified: u64) -> Result<[u8; BLOCK], TarError> {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > NAME || name.contains('/') || name.contains('\\') {
        return Err(TarError::Name(name.to_owned()));
    }
    let mut block = [0u8; BLOCK];
    block[..bytes.len()].copy_from_slice(bytes);
    octal(&mut block[100..108], 0o644);
    octal(&mut block[108..116], 0);
    octal(&mut block[116..124], 0);
    octal(&mut block[124..136], size as u64);
    octal(&mut block[136..148], modified);
    block[156] = b'0';
    block[257..263].copy_from_slice(b"ustar\0");
    block[263..265].copy_from_slice(b"00");
    // The checksum counts its own field as spaces.
    block[148..156].copy_from_slice(b"        ");
    let sum: u64 = block.iter().map(|&byte| u64::from(byte)).sum();
    let text = format!("{sum:06o}\0 ");
    block[148..156].copy_from_slice(text.as_bytes());
    Ok(block)
}

/// Packs files into a `.tar.gz`, in the given order. `modified` is the time of
/// every entry in seconds since 1970.
pub fn tar_gz(files: &[(String, Vec<u8>)], modified: u64) -> Result<Vec<u8>, TarError> {
    let mut tar = Vec::new();
    for (name, data) in files {
        tar.extend_from_slice(&header(name, data.len(), modified)?);
        tar.extend_from_slice(data);
        let rest = (BLOCK - data.len() % BLOCK) % BLOCK;
        tar.extend(std::iter::repeat_n(0u8, rest));
    }
    // Two empty blocks end the archive.
    tar.extend(std::iter::repeat_n(0u8, 2 * BLOCK));
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&tar)
        .map_err(|error| TarError::Compress(error.to_string()))?;
    encoder
        .finish()
        .map_err(|error| TarError::Compress(error.to_string()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use flate2::read::GzDecoder;
    use std::io::Read;

    fn files() -> Vec<(String, Vec<u8>)> {
        vec![
            (
                "Blinker-copper-l1-top.gbr".to_owned(),
                b"G04 top*\nM02*\n".to_vec(),
            ),
            ("Blinker-bom.csv".to_owned(), vec![b'x'; 700]),
        ]
    }

    #[test]
    fn files_are_packed_as_ustar_and_gzip() {
        let packed = tar_gz(&files(), 1_700_000_000).unwrap();
        assert_eq!(&packed[..2], &[0x1f, 0x8b], "gzip");
        let mut tar = Vec::new();
        GzDecoder::new(&packed[..]).read_to_end(&mut tar).unwrap();
        // Header, one block of data; header, two blocks; two end blocks.
        assert_eq!(tar.len(), BLOCK * (2 + 3 + 2));
        let first = &tar[..BLOCK];
        assert_eq!(&first[..25], b"Blinker-copper-l1-top.gbr");
        assert_eq!(&first[257..263], b"ustar\0");
        assert_eq!(&first[124..136], b"00000000016\0", "14 bytes, octal");
        let stated =
            u64::from_str_radix(std::str::from_utf8(&first[148..154]).unwrap(), 8).unwrap();
        let counted: u64 = first
            .iter()
            .enumerate()
            .map(|(i, &b)| {
                if (148..156).contains(&i) {
                    32
                } else {
                    u64::from(b)
                }
            })
            .sum();
        assert_eq!(stated, counted, "checksum");
        assert_eq!(&tar[BLOCK..BLOCK + 14], b"G04 top*\nM02*\n");
        assert!(tar[tar.len() - 2 * BLOCK..].iter().all(|&b| b == 0));
    }

    #[test]
    fn names_that_do_not_fit_are_refused() {
        for name in ["", "folder/file.gbr", &"x".repeat(101)] {
            assert!(
                tar_gz(&[(name.to_owned(), Vec::new())], 0).is_err(),
                "{name}"
            );
        }
    }

    /// Where the system has a tar program, it reads the archive as written.
    #[test]
    fn the_system_tar_reads_it() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fab.tar.gz");
        std::fs::write(&path, tar_gz(&files(), 1_700_000_000).unwrap()).unwrap();
        let Ok(output) = std::process::Command::new("tar")
            .arg("-xzf")
            .arg("fab.tar.gz")
            .current_dir(folder.path())
            .output()
        else {
            return;
        };
        assert!(output.status.success(), "{output:?}");
        for (name, data) in files() {
            assert_eq!(std::fs::read(folder.path().join(&name)).unwrap(), data);
        }
    }
}
