//! The ZIP format, as far as project archives need it: files packed with
//! Deflate or stored, UTF-8 names, no ZIP64, no encryption. Reading accepts
//! any archive in that form, not only TronicCAD's own, and trusts nothing in
//! it: sizes are limited and checked, names are checked by the caller.

use std::io::{Read, Write};

use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;

const LOCAL_HEADER: u32 = 0x0403_4b50;
const CENTRAL_HEADER: u32 = 0x0201_4b50;
const END_OF_CENTRAL: u32 = 0x0605_4b50;
/// General purpose flag: the name is UTF-8.
const UTF8: u16 = 1 << 11;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;
/// Version 2.0: Deflate, no ZIP64.
const VERSION: u16 = 20;
/// At most this many entries are read.
pub const MAX_ENTRIES: usize = 10_000;
/// The largest size the format holds without ZIP64.
const LIMIT_32: u64 = u32::MAX as u64;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ZipError {
    #[error("not a ZIP archive or damaged: {0}")]
    Damaged(&'static str),
    #[error("entry {0} uses a method or feature that is not supported")]
    Unsupported(String),
    #[error("entry {0} is larger than allowed")]
    TooLarge(String),
    #[error("entry {0} does not have the size it states")]
    Size(String),
    #[error("entry {0} does not match its checksum")]
    Crc(String),
    #[error("the archive would need ZIP64")]
    NeedsZip64,
}

/// Writes an archive into memory.
pub struct ZipWriter {
    out: Vec<u8>,
    central: Vec<u8>,
    entries: u16,
    /// MS-DOS time and date of every entry.
    stamp: (u16, u16),
}

fn u16_le(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn u32_le(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn small(value: usize) -> Result<u32, ZipError> {
    u32::try_from(value).map_err(|_| ZipError::NeedsZip64)
}

impl ZipWriter {
    /// `stamp` is the time of every entry: year, month, day, hour, minute, second.
    pub fn new(stamp: (u16, u8, u8, u8, u8, u8)) -> Self {
        let (year, month, day, hour, minute, second) = stamp;
        let date = (year.clamp(1980, 2107) - 1980) << 9 | u16::from(month) << 5 | u16::from(day);
        let time = u16::from(hour) << 11 | u16::from(minute) << 5 | u16::from(second / 2);
        Self {
            out: Vec::new(),
            central: Vec::new(),
            entries: 0,
            stamp: (time, date),
        }
    }

    pub fn add(&mut self, name: &str, data: &[u8]) -> Result<(), ZipError> {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder
            .write_all(data)
            .map_err(|_| ZipError::Damaged("deflate"))?;
        let packed = encoder.finish().map_err(|_| ZipError::Damaged("deflate"))?;
        // Data that does not shrink is stored as it is.
        let (method, body) = if packed.len() < data.len() {
            (DEFLATED, packed.as_slice())
        } else {
            (STORED, data)
        };
        let crc = crc32fast::hash(data);
        let (offset, packed_size, size) = (
            small(self.out.len())?,
            small(body.len())?,
            small(data.len())?,
        );
        let name_length = u16::try_from(name.len()).map_err(|_| ZipError::Damaged("name"))?;
        self.entries = self.entries.checked_add(1).ok_or(ZipError::NeedsZip64)?;
        let header = |out: &mut Vec<u8>, central: bool| {
            u32_le(
                out,
                if central {
                    CENTRAL_HEADER
                } else {
                    LOCAL_HEADER
                },
            );
            if central {
                u16_le(out, VERSION);
            }
            u16_le(out, VERSION);
            u16_le(out, UTF8);
            u16_le(out, method);
            u16_le(out, self.stamp.0);
            u16_le(out, self.stamp.1);
            u32_le(out, crc);
            u32_le(out, packed_size);
            u32_le(out, size);
            u16_le(out, name_length);
            u16_le(out, 0); // extra field
            if central {
                u16_le(out, 0); // comment
                u16_le(out, 0); // disk
                u16_le(out, 0); // internal attributes
                u32_le(out, 0); // external attributes
                u32_le(out, offset);
            }
            out.extend_from_slice(name.as_bytes());
        };
        let mut local = Vec::new();
        header(&mut local, false);
        let mut central = Vec::new();
        header(&mut central, true);
        self.out.extend_from_slice(&local);
        self.out.extend_from_slice(body);
        self.central.extend_from_slice(&central);
        if self.out.len() as u64 + self.central.len() as u64 + 22 > LIMIT_32 {
            return Err(ZipError::NeedsZip64);
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<Vec<u8>, ZipError> {
        let start = small(self.out.len())?;
        let size = small(self.central.len())?;
        self.out.extend_from_slice(&self.central);
        u32_le(&mut self.out, END_OF_CENTRAL);
        u16_le(&mut self.out, 0);
        u16_le(&mut self.out, 0);
        u16_le(&mut self.out, self.entries);
        u16_le(&mut self.out, self.entries);
        u32_le(&mut self.out, size);
        u32_le(&mut self.out, start);
        u16_le(&mut self.out, 0);
        Ok(self.out)
    }
}

/// One entry as the central directory describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    method: u16,
    crc: u32,
    packed: u64,
    offset: u64,
}

/// Reads archives held in memory.
pub struct ZipReader<'a> {
    bytes: &'a [u8],
    pub entries: Vec<Entry>,
}

fn read_u16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

impl<'a> ZipReader<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Self, ZipError> {
        let damaged = ZipError::Damaged;
        // The end record is at most 22 bytes plus a comment of up to 64 KiB from the end.
        let lowest = bytes.len().saturating_sub(22 + 65_535);
        let end = (lowest..=bytes.len().saturating_sub(22))
            .rev()
            .find(|&at| read_u32(bytes, at) == Some(END_OF_CENTRAL))
            .ok_or(damaged("no end record"))?;
        let count = read_u16(bytes, end + 10).ok_or(damaged("end record"))? as usize;
        let start = read_u32(bytes, end + 16).ok_or(damaged("end record"))? as usize;
        if count == 0xffff || start == u32::MAX as usize {
            return Err(ZipError::NeedsZip64);
        }
        if count > MAX_ENTRIES {
            return Err(ZipError::TooLarge(format!("{count} entries")));
        }
        let mut entries = Vec::with_capacity(count);
        let mut at = start;
        for _ in 0..count {
            if read_u32(bytes, at) != Some(CENTRAL_HEADER) {
                return Err(damaged("central directory"));
            }
            let field =
                |offset: usize| read_u16(bytes, at + offset).ok_or(damaged("central directory"));
            let field32 =
                |offset: usize| read_u32(bytes, at + offset).ok_or(damaged("central directory"));
            let flags = field(8)?;
            let method = field(10)?;
            let crc = field32(16)?;
            let packed = field32(20)?;
            let size = field32(24)?;
            let name_length = field(28)? as usize;
            let extra = field(30)? as usize;
            let comment = field(32)? as usize;
            let offset = field32(42)?;
            let name = bytes
                .get(at + 46..at + 46 + name_length)
                .ok_or(damaged("name"))?;
            let name = String::from_utf8(name.to_vec()).map_err(|_| damaged("name not UTF-8"))?;
            if flags & 1 != 0 {
                return Err(ZipError::Unsupported(name));
            }
            if packed == u32::MAX || size == u32::MAX || offset == u32::MAX {
                return Err(ZipError::NeedsZip64);
            }
            entries.push(Entry {
                name,
                size: u64::from(size),
                method,
                crc,
                packed: u64::from(packed),
                offset: u64::from(offset),
            });
            at += 46 + name_length + extra + comment;
        }
        Ok(Self { bytes, entries })
    }

    /// The content of an entry, at most `limit` bytes; the size and checksum
    /// written in the archive must both hold.
    pub fn read(&self, entry: &Entry, limit: u64) -> Result<Vec<u8>, ZipError> {
        let damaged = ZipError::Damaged;
        if entry.size > limit {
            return Err(ZipError::TooLarge(entry.name.clone()));
        }
        let at = usize::try_from(entry.offset).map_err(|_| damaged("offset"))?;
        if read_u32(self.bytes, at) != Some(LOCAL_HEADER) {
            return Err(damaged("local header"));
        }
        let name_length = read_u16(self.bytes, at + 26).ok_or(damaged("local header"))? as usize;
        let extra = read_u16(self.bytes, at + 28).ok_or(damaged("local header"))? as usize;
        let start = at + 30 + name_length + extra;
        let packed = usize::try_from(entry.packed).map_err(|_| damaged("size"))?;
        let body = self
            .bytes
            .get(start..start.checked_add(packed).ok_or(damaged("size"))?)
            .ok_or(damaged("entry cut off"))?;
        let mut out = Vec::new();
        match entry.method {
            STORED => out.extend_from_slice(body),
            DEFLATED => {
                // One byte more than allowed shows an entry that lies about its size.
                DeflateDecoder::new(body)
                    .take(entry.size + 1)
                    .read_to_end(&mut out)
                    .map_err(|_| damaged("deflate"))?;
            }
            _ => return Err(ZipError::Unsupported(entry.name.clone())),
        }
        if out.len() as u64 != entry.size {
            return Err(ZipError::Size(entry.name.clone()));
        }
        if crc32fast::hash(&out) != entry.crc {
            return Err(ZipError::Crc(entry.name.clone()));
        }
        Ok(out)
    }
}
