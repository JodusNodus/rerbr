//! The game's containers (Unreal's IoStore): a `.utoc` with the table of contents and `.ucas` files with the data in
//! compressed blocks. A container is a flat list of chunks; the directory index names those that are files. The layout
//! and its evidence: `notes/acr.md`, "Containers".
use oozextract::Extractor;
use rbr_formats::le::Reader;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAGIC: &[u8; 16] = b"-==--==--==--==-";
/// The table's versions read: 8 is the game's (Unreal 5.6).
const VERSION: u8 = 8;
const COMPRESSED: u8 = 1;
const ENCRYPTED: u8 = 2;
const SIGNED: u8 = 4;
/// No next entry in the directory index.
const NONE: u32 = u32::MAX;

/// A block of the data: where it lies in the `.ucas`, its packed and unpacked size, and whether Oodle packed it.
#[derive(Clone, Copy)]
struct Block {
    offset: u64,
    packed: usize,
    size: usize,
    oodle: bool,
}

/// The parsed `.utoc`.
struct Toc {
    block_size: usize,
    /// Bytes of data a `.ucas` partition holds.
    partition: u64,
    partitions: u32,
    /// Each chunk's offset and length in the unpacked data.
    chunks: Vec<(u64, u64)>,
    blocks: Vec<Block>,
    /// Each named file's path and its chunk.
    files: Vec<(String, u32)>,
}

pub struct Container {
    pub path: PathBuf,
    toc: Toc,
    data: Vec<Mutex<File>>,
}

fn big_endian(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |v, &b| v << 8 | u64::from(b))
}

fn little_endian(bytes: &[u8]) -> u64 {
    bytes.iter().rev().fold(0, |v, &b| v << 8 | u64::from(b))
}

impl Toc {
    fn parse(bytes: &[u8]) -> Result<Toc, String> {
        let mut r = Reader::<String>::new(bytes);
        if r.take(16)? != MAGIC {
            return Err("not a container's table of contents".into());
        }
        let version = r.u8()?;
        if version != VERSION {
            return Err(format!("container version {version}; this reads {VERSION}"));
        }
        r.take(3)?;
        let [header, entries, blocks, _, methods, method_size, block_size, directory, partitions] = r.words::<9>()?;
        r.take(8 + 16)?;
        let flags = r.u8()?;
        r.take(3)?;
        let seeds = r.u32()?;
        let partition = little_endian(r.take(8)?);
        let unhashed = r.u32()?;
        if flags & ENCRYPTED != 0 {
            return Err("the container is encrypted".into());
        }
        if block_size == 0 {
            return Err("the container's block size is 0".into());
        }
        let mut r = Reader::<String>::at(bytes, header as usize)?;
        let entries = entries as usize;
        r.require(entries, 22)?;
        r.take(entries * 12)?;
        let chunks =
            r.take(entries * 10)?.chunks_exact(10).map(|c| (big_endian(&c[..5]), big_endian(&c[5..]))).collect();
        r.take((seeds as usize + unhashed as usize) * 4)?;
        let blocks = r.take(blocks as usize * 12)?;
        let mut oodle = vec![false];
        for _ in 0..methods {
            let name = rbr_formats::le::c_str(r.take(method_size as usize)?);
            if !name.eq_ignore_ascii_case("oodle") {
                return Err(format!("the container is packed with {name}; this reads Oodle"));
            }
            oodle.push(true);
        }
        let blocks: Vec<Block> = blocks
            .chunks_exact(12)
            .map(|b| {
                let oodle = *oodle.get(usize::from(b[11])).ok_or("a block names no compression method")?;
                Ok(Block {
                    offset: little_endian(&b[..5]),
                    packed: little_endian(&b[5..8]) as usize,
                    size: little_endian(&b[8..11]) as usize,
                    oodle: oodle && flags & COMPRESSED != 0,
                })
            })
            .collect::<Result<_, String>>()?;
        if flags & SIGNED != 0 {
            let hash = r.u32()? as usize;
            r.take(2 * hash + 20 * blocks.len())?;
        }
        let files = directory_index(r.take(directory as usize)?)?;
        Ok(Toc { block_size: block_size as usize, partition, partitions, chunks, blocks, files })
    }
}

/// A length-prefixed string of the directory index: bytes, or UTF-16 where the length is negative.
pub(crate) fn string(r: &mut Reader<String>) -> Result<String, String> {
    let length = r.u32()? as i32;
    let bytes = r.take(length.unsigned_abs() as usize * if length < 0 { 2 } else { 1 })?;
    let text = if length < 0 {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    Ok(text.trim_end_matches('\0').to_owned())
}

/// The files the directory index names, each with its chunk.
fn directory_index(bytes: &[u8]) -> Result<Vec<(String, u32)>, String> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let mut r = Reader::<String>::new(bytes);
    let mount = string(&mut r)?;
    let count = r.u32()? as usize;
    r.require(count, 16)?;
    let folders = (0..count).map(|_| r.words::<4>()).collect::<Result<Vec<_>, _>>()?;
    let count = r.u32()? as usize;
    r.require(count, 12)?;
    let files = (0..count).map(|_| r.words::<3>()).collect::<Result<Vec<_>, _>>()?;
    let count = r.u32()? as usize;
    r.require(count, 4)?;
    let names = (0..count).map(|_| string(&mut r)).collect::<Result<Vec<_>, _>>()?;
    let name = |at: u32| names.get(at as usize).map(String::as_str).ok_or("the directory index names no string");
    let mut out = Vec::new();
    let mut open = if folders.is_empty() { Vec::new() } else { vec![(0u32, mount)] };
    // Every folder and file is reached once; a damaged index may loop.
    let mut visits = folders.len() + files.len();
    let mut visit = || {
        visits = visits.checked_sub(1).ok_or("the directory index loops")?;
        Ok::<_, String>(())
    };
    while let Some((at, parent)) = open.pop() {
        visit()?;
        let [own, mut child, _, mut file] = *folders.get(at as usize).ok_or("the directory index names no folder")?;
        let path = if own == NONE { parent } else { format!("{parent}{}/", name(own)?) };
        while file != NONE {
            visit()?;
            let [own, next, chunk] = *files.get(file as usize).ok_or("the directory index names no file")?;
            out.push((format!("{path}{}", name(own)?), chunk));
            file = next;
        }
        while child != NONE {
            if open.len() > folders.len() {
                return Err("the directory index loops".into());
            }
            open.push((child, path.clone()));
            child = folders.get(child as usize).ok_or("the directory index names no folder")?[2];
        }
    }
    Ok(out)
}

impl Container {
    /// The container of the table `utoc`, its data files beside it.
    pub fn open(utoc: &Path) -> Result<Container, String> {
        let named = |e: String| format!("{}: {e}", utoc.display());
        let bytes = std::fs::read(utoc).map_err(|e| named(e.to_string()))?;
        let toc = Toc::parse(&bytes).map_err(named)?;
        let data = (0..toc.partitions.max(1))
            .map(|n| {
                let path = match n {
                    0 => utoc.with_extension("ucas"),
                    n => utoc.with_file_name(format!(
                        "{}_s{n}.ucas",
                        utoc.file_stem().unwrap_or_default().to_string_lossy()
                    )),
                };
                File::open(&path).map(Mutex::new).map_err(|e| format!("{}: {e}", path.display()))
            })
            .collect::<Result<_, String>>()?;
        Ok(Container { path: utoc.to_owned(), toc, data })
    }

    /// The files it names, each with its chunk.
    pub fn files(&self) -> &[(String, u32)] {
        &self.toc.files
    }

    /// The bytes of a chunk.
    pub fn size(&self, chunk: u32) -> Result<u64, String> {
        self.toc.chunks.get(chunk as usize).map(|c| c.1).ok_or_else(|| "the container has no such chunk".into())
    }

    /// `range` of the chunk `chunk`, unpacked.
    pub fn read(&self, chunk: u32, range: Range<u64>) -> Result<Vec<u8>, String> {
        let named = |e: String| format!("{}: {e}", self.path.display());
        let (offset, length) = *self.toc.chunks.get(chunk as usize).ok_or_else(|| named("no such chunk".into()))?;
        if range.start > range.end || range.end > length {
            return Err(named(format!("bytes {range:?} of a chunk of {length}")));
        }
        let (from, to) = (offset + range.start, offset + range.end);
        if from == to {
            return Ok(Vec::new());
        }
        let block_size = self.toc.block_size as u64;
        let blocks = self
            .toc
            .blocks
            .get((from / block_size) as usize..to.div_ceil(block_size) as usize)
            .ok_or_else(|| named("a chunk lies past the data".into()))?;
        let mut out = Vec::new();
        let mut packed = Vec::new();
        for block in blocks {
            packed.resize(block.packed.next_multiple_of(16), 0);
            self.raw(block.offset, &mut packed).map_err(named)?;
            if block.oodle {
                let at = out.len();
                out.resize(at + block.size, 0);
                let done = Extractor::new()
                    .read_from_slice(&packed[..block.packed], &mut out[at..])
                    .map_err(|e| named(format!("a damaged Oodle block: {e:?}")))?;
                if done != block.size {
                    return Err(named(format!("an Oodle block gave {done} of {} bytes", block.size)));
                }
            } else {
                out.extend_from_slice(packed.get(..block.size).ok_or_else(|| named("a short block".into()))?);
            }
        }
        let skip = (from % block_size) as usize;
        out.drain(..skip.min(out.len()));
        out.truncate((to - from) as usize);
        if out.len() as u64 != to - from {
            return Err(named("a chunk's blocks end early".into()));
        }
        Ok(out)
    }

    /// Fills `out` from the packed data at `offset`; the padding after the last block may be missing.
    fn raw(&self, offset: u64, out: &mut [u8]) -> Result<(), String> {
        let partition = self.toc.partition.max(1);
        let file = self.data.get((offset / partition) as usize).ok_or("a block lies past the data files")?;
        let mut file = file.lock().map_err(|e| e.to_string())?;
        file.seek(SeekFrom::Start(offset % partition)).map_err(|e| e.to_string())?;
        let mut done = 0;
        while done < out.len() {
            match file.read(&mut out[done..]).map_err(|e| e.to_string())? {
                0 => break,
                n => done += n,
            }
        }
        if done + 16 <= out.len() {
            return Err("the data file ends early".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_table_of_contents_is_an_error() {
        let (table, _) =
            crate::testing::container(&[("acr/Content/A.uasset", b"one"), ("acr/Content/B.ubulk", b"two")]);
        let names: Vec<String> = Toc::parse(&table).unwrap().files.into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["../../../acr/Content/A.uasset", "../../../acr/Content/B.ubulk"]);
        rbr_formats::damage::never_panics(&table, &[0, 0x7f, 0xff], |b| drop(Toc::parse(b)));
    }
}
