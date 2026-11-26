//! Range-readable PMTiles v3 archives.

use flate2::read::GzDecoder;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;

const HEADER_LENGTH: u64 = 127;
const ROOT_LIMIT: u64 = 16_384;
const MAX_ZOOM: u8 = 31;

/// Read a byte range from an archive source.
pub trait Source {
    fn read(&self, offset: u64, length: u64) -> Result<Vec<u8>, String>;
}

/// A local PMTiles archive file.
pub struct FileSource {
    file: Mutex<File>,
}

impl FileSource {
    /// Open a local archive for range reads.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, String> {
        let file = File::open(path).map_err(|error| format!("open PMTiles file: {error}"))?;
        Ok(Self { file: Mutex::new(file) })
    }
}

impl Source for FileSource {
    fn read(&self, offset: u64, length: u64) -> Result<Vec<u8>, String> {
        let size = usize::try_from(length).map_err(|_| "PMTiles range is too large".to_owned())?;
        let mut bytes = vec![0; size];
        let mut file = self.file.lock().map_err(|_| "PMTiles file lock is poisoned".to_owned())?;
        file.seek(SeekFrom::Start(offset)).map_err(|error| format!("seek PMTiles file: {error}"))?;
        file.read_exact(&mut bytes).map_err(|error| format!("read PMTiles range: {error}"))?;
        Ok(bytes)
    }
}

/// An HTTP PMTiles archive read with byte-range requests.
#[cfg(feature = "fetch")]
pub struct HttpSource {
    url: String,
}

#[cfg(feature = "fetch")]
impl HttpSource {
    /// Create a remote archive source.
    pub fn new(url: impl Into<String>) -> Self {
        Self { url: url.into() }
    }
}

#[cfg(feature = "fetch")]
impl Source for HttpSource {
    fn read(&self, offset: u64, length: u64) -> Result<Vec<u8>, String> {
        if length == 0 {
            return Ok(Vec::new());
        }
        let end = offset.checked_add(length - 1).ok_or_else(|| "PMTiles HTTP range overflows".to_owned())?;
        let range = format!("bytes={offset}-{end}");
        let mut response = ureq::get(&self.url)
            .header("Range", range)
            .header("User-Agent", "rerbr-track-maker")
            .call()
            .map_err(|error| format!("PMTiles HTTP request failed: {error}"))?;
        if response.status().as_u16() != 206 {
            return Err(format!("PMTiles HTTP range returned status {}, expected 206", response.status()));
        }
        let bytes = response.body_mut().read_to_vec().map_err(|error| format!("read PMTiles HTTP body: {error}"))?;
        if bytes.len() as u64 != length {
            return Err(format!("PMTiles HTTP range returned {} bytes, expected {length}", bytes.len()));
        }
        Ok(bytes)
    }
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    tile_id: u64,
    run_length: u64,
    length: u64,
    offset: u64,
}

/// A PMTiles v3 archive with cached leaf directories.
pub struct Archive<S: Source> {
    source: S,
    root: Vec<Entry>,
    leaf_directories_offset: u64,
    tile_data_offset: u64,
    leaf_cache: RefCell<HashMap<(u64, u64), Vec<Entry>>>,
}

impl<S: Source> Archive<S> {
    /// Read and validate the archive header and root directory.
    pub fn open(source: S) -> Result<Self, String> {
        let header = source.read(0, HEADER_LENGTH)?;
        if header.len() != HEADER_LENGTH as usize {
            return Err(format!("PMTiles header has {} bytes, expected {HEADER_LENGTH}", header.len()));
        }
        if &header[..7] != b"PMTiles" {
            return Err("invalid PMTiles magic".to_owned());
        }
        if header[7] != 3 {
            return Err(format!("unsupported PMTiles version {}", header[7]));
        }
        if header[97] != 2 {
            return Err(format!("unsupported PMTiles internal compression {}, expected gzip (2)", header[97]));
        }
        let root_offset = read_u64(&header, 8)?;
        let root_length = read_u64(&header, 16)?;
        let leaf_directories_offset = read_u64(&header, 40)?;
        let tile_data_offset = read_u64(&header, 56)?;
        let root_end =
            root_offset.checked_add(root_length).ok_or_else(|| "PMTiles root directory range overflows".to_owned())?;
        if root_offset < HEADER_LENGTH || root_length == 0 || root_end > ROOT_LIMIT {
            return Err("PMTiles root directory is outside the first 16 KiB".to_owned());
        }
        let compressed_root = source.read(root_offset, root_length)?;
        if compressed_root.len() as u64 != root_length {
            return Err("PMTiles source returned a truncated root directory".to_owned());
        }
        let root = decode_directory(&compressed_root)?;
        Ok(Self { source, root, leaf_directories_offset, tile_data_offset, leaf_cache: RefCell::new(HashMap::new()) })
    }

    /// Find and read one tile by XYZ coordinates.
    pub fn tile(&self, zoom: u8, x: u32, y: u32) -> Result<Option<Vec<u8>>, String> {
        if zoom > MAX_ZOOM {
            return Err(format!("PMTiles zoom {zoom} exceeds supported zoom {MAX_ZOOM}"));
        }
        let dimension = 1_u64 << zoom;
        if u64::from(x) >= dimension || u64::from(y) >= dimension {
            return Ok(None);
        }
        let id = tile_id(zoom, x, y);
        self.tile_in_directory(&self.root, id, 0)
    }

    fn tile_in_directory(&self, directory: &[Entry], id: u64, depth: u8) -> Result<Option<Vec<u8>>, String> {
        let index = directory.partition_point(|entry| entry.tile_id <= id);
        if index == 0 {
            return Ok(None);
        }
        let entry = directory[index - 1];
        if entry.run_length == 0 {
            if depth >= 4 {
                return Err("PMTiles leaf directory nesting exceeds four levels".to_owned());
            }
            let key = (entry.offset, entry.length);
            if !self.leaf_cache.borrow().contains_key(&key) {
                let absolute_offset = self
                    .leaf_directories_offset
                    .checked_add(entry.offset)
                    .ok_or_else(|| "PMTiles leaf directory offset overflows".to_owned())?;
                let compressed = self.source.read(absolute_offset, entry.length)?;
                if compressed.len() as u64 != entry.length {
                    return Err("PMTiles source returned a truncated leaf directory".to_owned());
                }
                let decoded = decode_directory(&compressed)?;
                self.leaf_cache.borrow_mut().insert(key, decoded);
            }
            let next = self.leaf_cache.borrow().get(&key).expect("cached leaf directory").clone();
            return self.tile_in_directory(&next, id, depth + 1);
        }
        let entry_end =
            entry.tile_id.checked_add(entry.run_length).ok_or_else(|| "PMTiles tile run overflows".to_owned())?;
        if id >= entry_end {
            return Ok(None);
        }
        let absolute_offset = self
            .tile_data_offset
            .checked_add(entry.offset)
            .ok_or_else(|| "PMTiles tile offset overflows".to_owned())?;
        let bytes = self.source.read(absolute_offset, entry.length)?;
        if bytes.len() as u64 != entry.length {
            return Err("PMTiles source returned a truncated tile".to_owned());
        }
        Ok(Some(bytes))
    }
}

/// Return the PMTiles Hilbert tile ID for XYZ coordinates.
pub fn tile_id(zoom: u8, x: u32, y: u32) -> u64 {
    assert!(zoom <= MAX_ZOOM, "PMTiles tile IDs support zooms through 31");
    let dimension = 1_u64 << zoom;
    assert!(u64::from(x) < dimension && u64::from(y) < dimension);
    let mut x = u64::from(x);
    let mut y = u64::from(y);
    let mut hilbert = 0_u64;
    let mut scale = dimension / 2;
    while scale != 0 {
        let rx = u64::from(x & scale != 0);
        let ry = u64::from(y & scale != 0);
        hilbert += scale * scale * ((3 * rx) ^ ry);
        if ry == 0 {
            if rx == 1 {
                x = (scale - 1).wrapping_sub(x);
                y = (scale - 1).wrapping_sub(y);
            }
            std::mem::swap(&mut x, &mut y);
        }
        scale /= 2;
    }
    ((1_u64 << (2 * zoom)) - 1) / 3 + hilbert
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, String> {
    let field = bytes.get(offset..offset + 8).ok_or_else(|| "truncated PMTiles header".to_owned())?;
    Ok(u64::from_le_bytes(field.try_into().expect("eight-byte field")))
}

fn decode_directory(compressed: &[u8]) -> Result<Vec<Entry>, String> {
    let mut decoded = Vec::new();
    GzDecoder::new(Cursor::new(compressed))
        .read_to_end(&mut decoded)
        .map_err(|error| format!("decompress PMTiles directory: {error}"))?;
    let mut cursor = 0;
    let count = usize::try_from(read_varint(&decoded, &mut cursor)?)
        .map_err(|_| "PMTiles directory has too many entries".to_owned())?;
    if count == 0 {
        return Err("PMTiles directory is empty".to_owned());
    }
    if count > (decoded.len().saturating_sub(cursor)) / 4 {
        return Err("PMTiles directory entry count exceeds its encoded size".to_owned());
    }
    let mut tile_ids = Vec::with_capacity(count);
    let mut previous_id = 0_u64;
    for _ in 0..count {
        previous_id = previous_id
            .checked_add(read_varint(&decoded, &mut cursor)?)
            .ok_or_else(|| "PMTiles tile ID delta overflows".to_owned())?;
        tile_ids.push(previous_id);
    }
    let mut run_lengths = Vec::with_capacity(count);
    for _ in 0..count {
        run_lengths.push(read_varint(&decoded, &mut cursor)?);
    }
    let mut lengths = Vec::with_capacity(count);
    for _ in 0..count {
        let length = read_varint(&decoded, &mut cursor)?;
        if length == 0 {
            return Err("PMTiles directory entry has zero length".to_owned());
        }
        lengths.push(length);
    }
    let mut offsets: Vec<u64> = Vec::with_capacity(count);
    for index in 0..count {
        let encoded_offset = read_varint(&decoded, &mut cursor)?;
        let offset = if index > 0 && encoded_offset == 0 {
            offsets[index - 1]
                .checked_add(lengths[index - 1])
                .ok_or_else(|| "PMTiles directory offset overflows".to_owned())?
        } else {
            encoded_offset.checked_sub(1).ok_or_else(|| "invalid first PMTiles directory offset".to_owned())?
        };
        offset.checked_add(lengths[index]).ok_or_else(|| "PMTiles directory range overflows".to_owned())?;
        offsets.push(offset);
    }
    if cursor != decoded.len() {
        return Err("PMTiles directory has trailing bytes".to_owned());
    }
    Ok((0..count)
        .map(|index| Entry {
            tile_id: tile_ids[index],
            run_length: run_lengths[index],
            length: lengths[index],
            offset: offsets[index],
        })
        .collect())
}

fn read_varint(bytes: &[u8], cursor: &mut usize) -> Result<u64, String> {
    let mut value = 0_u64;
    for shift in (0..=63).step_by(7) {
        let byte = *bytes.get(*cursor).ok_or_else(|| "truncated PMTiles varint".to_owned())?;
        *cursor += 1;
        let part = u64::from(byte & 0x7f);
        if part > (u64::MAX >> shift) {
            return Err("PMTiles varint overflows u64".to_owned());
        }
        value |= part << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err("PMTiles varint exceeds ten bytes".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    struct MemorySource(Vec<u8>);

    impl Source for MemorySource {
        fn read(&self, offset: u64, length: u64) -> Result<Vec<u8>, String> {
            let start = usize::try_from(offset).map_err(|_| "offset too large".to_owned())?;
            let size = usize::try_from(length).map_err(|_| "length too large".to_owned())?;
            let end = start.checked_add(size).ok_or_else(|| "range overflow".to_owned())?;
            self.0.get(start..end).map(<[u8]>::to_vec).ok_or_else(|| "range outside in-memory archive".to_owned())
        }
    }

    #[test]
    fn tile_ids_follow_hilbert_order() {
        assert_eq!(tile_id(0, 0, 0), 0);
        assert_eq!(tile_id(1, 0, 0), 1);
        assert_eq!(tile_id(1, 0, 1), 2);
        assert_eq!(tile_id(1, 1, 1), 3);
        assert_eq!(tile_id(1, 1, 0), 4);
        assert_eq!(tile_id(2, 0, 0), 5);
    }

    #[test]
    fn archive_reads_a_tile_through_a_leaf_directory() {
        let first_tile = b"tile-one";
        let second_tile = b"tile-two";
        let first_id = tile_id(1, 0, 0);
        let second_id = tile_id(1, 0, 1);
        let leaf = gzip(&directory(
            &[first_id, second_id],
            &[1, 1],
            &[first_tile.len() as u64, second_tile.len() as u64],
            &[1, 0],
        ));
        let root = gzip(&directory(&[first_id], &[0], &[leaf.len() as u64], &[1]));
        let root_offset = HEADER_LENGTH;
        let leaf_offset = root_offset + root.len() as u64;
        let tile_data_offset = leaf_offset + leaf.len() as u64;
        let mut bytes = vec![0; HEADER_LENGTH as usize];
        bytes[..7].copy_from_slice(b"PMTiles");
        bytes[7] = 3;
        write_u64(&mut bytes, 8, root_offset);
        write_u64(&mut bytes, 16, root.len() as u64);
        write_u64(&mut bytes, 40, leaf_offset);
        write_u64(&mut bytes, 56, tile_data_offset);
        bytes[97] = 2;
        bytes.extend_from_slice(&root);
        bytes.extend_from_slice(&leaf);
        bytes.extend_from_slice(first_tile);
        bytes.extend_from_slice(second_tile);

        let archive = Archive::open(MemorySource(bytes)).unwrap();
        assert_eq!(archive.tile(1, 0, 0).unwrap().as_deref(), Some(&first_tile[..]));
        assert_eq!(archive.tile(1, 0, 1).unwrap().unwrap(), second_tile);
        assert_eq!(archive.tile(1, 1, 0).unwrap(), None);
    }

    fn directory(tile_ids: &[u64], runs: &[u64], lengths: &[u64], offsets: &[u64]) -> Vec<u8> {
        let mut encoded = Vec::new();
        write_varint(tile_ids.len() as u64, &mut encoded);
        let mut previous = 0;
        for tile_id in tile_ids {
            write_varint(tile_id - previous, &mut encoded);
            previous = *tile_id;
        }
        for value in runs.iter().chain(lengths).chain(offsets) {
            write_varint(*value, &mut encoded);
        }
        encoded
    }

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    fn write_u64(bytes: &mut [u8], offset: usize, value: u64) {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }

    fn write_varint(mut value: u64, bytes: &mut Vec<u8>) {
        while value >= 0x80 {
            bytes.push((value as u8 & 0x7f) | 0x80);
            value >>= 7;
        }
        bytes.push(value as u8);
    }
}
