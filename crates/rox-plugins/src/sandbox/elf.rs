//! What a program names before it runs: the loader and library folders in its ELF headers, or a
//! script's interpreter. The file can be a package's own, so nothing in it is trusted: each read
//! is bounded, and what doesn't parse names nothing.

use std::ffi::OsStr;
use std::fs::File;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

const TEXT_MAX: u64 = 64 * 1024;
const HEADERS_MAX: usize = 128;
const DYNAMIC_MAX: u64 = 64 * 1024;

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_INTERP: u32 = 3;

const DT_STRTAB: u64 = 5;
const DT_RPATH: u64 = 15;
const DT_RUNPATH: u64 = 29;

struct Segment {
    kind: u32,
    offset: u64,
    address: u64,
    size: u64,
}

pub(super) fn named(program: &Path) -> Vec<PathBuf> {
    // A fifo would hold the open.
    if !program.is_file() {
        return Vec::new();
    }
    let Ok(file) = File::open(program) else {
        return Vec::new();
    };

    let mut magic = [0u8; 4];
    let read = file.read_at(&mut magic, 0).unwrap_or(0);
    match &magic[..read] {
        [0x7f, b'E', b'L', b'F'] => elf(&file).unwrap_or_default(),
        [b'#', b'!', ..] => script(&file).into_iter().collect(),
        _ => Vec::new(),
    }
}

fn script(file: &File) -> Option<PathBuf> {
    let line = text(file, 2, 4096, b'\n')?;
    let program = line
        .split(|b| b.is_ascii_whitespace())
        .find(|word| !word.is_empty())?;

    Some(PathBuf::from(OsStr::from_bytes(program)))
}

/// 64-bit and little-endian, as both architectures the sandbox runs on are.
fn elf(file: &File) -> Option<Vec<PathBuf>> {
    let header = bytes(file, 0, 64)?;
    if header[4] != 2 || header[5] != 1 {
        return None;
    }

    let table = u64_at(&header, 32)?;
    let size = usize::from(u16_at(&header, 54)?);
    let count = usize::from(u16_at(&header, 56)?);
    if !(56..=4096).contains(&size) || count > HEADERS_MAX {
        return None;
    }

    let table = bytes(file, table, size * count)?;
    let segments: Vec<Segment> = table
        .chunks_exact(size)
        .filter_map(|entry| {
            Some(Segment {
                kind: u32_at(entry, 0)?,
                offset: u64_at(entry, 8)?,
                address: u64_at(entry, 16)?,
                size: u64_at(entry, 32)?,
            })
        })
        .collect();

    let mut named = Vec::new();
    for segment in segments.iter().filter(|segment| segment.kind == PT_INTERP) {
        let loader = text(file, segment.offset, segment.size, 0)?;
        named.push(PathBuf::from(OsStr::from_bytes(&loader)));
    }

    // A static program has no dynamic segment.
    let Some(dynamic) = segments.iter().find(|segment| segment.kind == PT_DYNAMIC) else {
        return Some(named);
    };
    let dynamic = bytes(file, dynamic.offset, dynamic.size.min(DYNAMIC_MAX) as usize)?;
    let entries: Vec<(u64, u64)> = dynamic
        .as_chunks::<16>()
        .0
        .iter()
        .filter_map(|entry| Some((u64_at(entry, 0)?, u64_at(entry, 8)?)))
        .take_while(|(tag, _)| *tag != 0)
        .collect();

    let strings = entries
        .iter()
        .find(|(tag, _)| *tag == DT_STRTAB)
        .and_then(|(_, address)| {
            let held = segments.iter().find(|segment| {
                segment.kind == PT_LOAD
                    && *address >= segment.address
                    && address - segment.address < segment.size
            })?;
            held.offset.checked_add(address - held.address)
        });
    let Some(strings) = strings else {
        return Some(named);
    };

    for (tag, at) in entries {
        if tag != DT_RPATH && tag != DT_RUNPATH {
            continue;
        }
        let folders = text(file, strings.checked_add(at)?, TEXT_MAX, 0)?;
        named.extend(std::env::split_paths(OsStr::from_bytes(&folders)));
    }

    Some(named)
}

fn bytes(file: &File, at: u64, len: usize) -> Option<Vec<u8>> {
    let mut read = vec![0u8; len];
    file.read_exact_at(&mut read, at).ok()?;
    Some(read)
}

fn text(file: &File, at: u64, max: u64, end: u8) -> Option<Vec<u8>> {
    let mut read = vec![0u8; max.min(TEXT_MAX) as usize];
    let got = file.read_at(&mut read, at).ok()?;
    read.truncate(got);

    let len = read.iter().position(|b| *b == end).unwrap_or(read.len());
    read.truncate(len);
    Some(read)
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}
