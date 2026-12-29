//! NeFS 2.0 archives (DiRT Rally 2.0): the location archives (`locations/<country>__<area>.nefs`, header
//! RSA-scrambled then AES-256-ECB encrypted) and the plain-header `game/game.nefs` of global data. Only the header
//! is read at open; entry bytes are read on demand, in place. Layout after ego.nefsedit (MIT,
//! `VictorBush.Ego.NefsLib`, format 2.0.0): a 128-byte intro (`NeFS`, SHA-256, the AES key as 64 hex characters,
//! header size, version, entry count) followed by the tables (entries and shared entry info of 20 bytes, the name
//! table, the block table of cumulative stored ends, volumes, the writable entry table of volume and flags:
//! 1 deflate, 2 AES, 4 directory). Blocks are 64 KiB of raw deflate; a block whose stored size is its plain size
//! is stored raw. Data blocks of AES entries are AES'd, with zero padding of a final partial block (NefsEdit's
//! `PaddingMode.Zeros`: decrypt, then inflate or truncate to the plain size).

use rbr_formats::le;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;

#[cfg(test)]
use aes::cipher::BlockEncrypt;
use aes::cipher::{BlockDecrypt, KeyInit};
use aes::Aes256;

/// Entry flags of the writable entry table.
pub const FLAG_DEFLATE: u16 = 1;
pub const FLAG_AES: u16 = 2;
pub const FLAG_DIRECTORY: u16 = 4;

/// Plain block size of format 2.0.0.
const BLOCK_SIZE: u64 = 0x1_0000;
/// `first_block` of an entry with no blocks (stored raw at its start offset).
const NO_BLOCKS: u32 = 0xffff_ffff;
/// The 1024-bit RSA modulus of the header scrambling, little endian (NefsEdit's `DefaultPublicKey`, stored in the
/// game executable; the exponent is 65537).
const RSA_MODULUS: [u8; 128] = [
    0xCF, 0x19, 0x63, 0x94, 0x1E, 0x0F, 0x42, 0x16, 0x35, 0xDE, 0x51, 0xD0, 0xB3, 0x3A, 0xB7, 0x67, 0xC7, 0x1C, 0x8D,
    0x3B, 0x27, 0x49, 0x40, 0x9E, 0x58, 0x43, 0xDD, 0x6D, 0xD9, 0xAA, 0xF5, 0x1B, 0x94, 0x94, 0xC4, 0x30, 0x49, 0xBA,
    0xE7, 0x72, 0x3D, 0xFA, 0xDF, 0x80, 0x17, 0x55, 0xF3, 0xAB, 0xF8, 0x97, 0x42, 0xE6, 0xB2, 0xDF, 0x11, 0xE4, 0x93,
    0x0E, 0x92, 0x1D, 0xC5, 0x4E, 0x0F, 0x87, 0xCD, 0x46, 0x83, 0x06, 0x6B, 0x97, 0xA7, 0x00, 0x42, 0x35, 0xB0, 0x33,
    0xEA, 0xEF, 0x68, 0x54, 0xA0, 0xF9, 0x03, 0x41, 0xF7, 0x5C, 0xFF, 0xC3, 0x75, 0xE1, 0x1B, 0x00, 0x73, 0x5A, 0x7A,
    0x81, 0x68, 0xAF, 0xB4, 0x9F, 0x86, 0x3C, 0xD6, 0x09, 0x3A, 0xC0, 0x94, 0x6F, 0x18, 0xE2, 0x03, 0x38, 0x14, 0xF7,
    0xC5, 0x13, 0x91, 0x4E, 0xD0, 0x4F, 0xAC, 0x46, 0x6C, 0x70, 0x27, 0xED, 0x69, 0x99,
];

/// One entry of an archive: its full path (`tracks/locations/greece/...`), size and directory flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    pub directory: bool,
    flags: u16,
    start: u64,
    first_block: u32,
}

/// An opened NeFS 2.0 archive: the header is parsed, entry bytes are read from the file on demand.
#[derive(Debug)]
pub struct Nefs {
    file: Mutex<std::fs::File>,
    key: [u8; 32],
    version: u32,
    entries: Vec<Entry>,
    blocks: Vec<u32>,
    by_path: HashMap<String, usize>,
}

fn u16_at(b: &[u8], at: usize) -> Result<u16, String> {
    Ok(le::u16_at(b, at).ok_or("truncated header")?)
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, String> {
    Ok(le::u32_at(b, at).ok_or("truncated header")?)
}

/// The next `len` bytes of `file`; a length past its size is an error before it is allocated.
fn read_len(file: &mut std::fs::File, len: usize) -> std::io::Result<Vec<u8>> {
    if len as u64 > file.metadata()?.len() {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    let mut out = vec![0; len];
    file.read_exact(&mut out)?;
    Ok(out)
}

/// AES-256-ECB decrypt of `data`, zero-padded to a whole number of blocks first (a stored block whose plain or
/// deflated length is no multiple of 16 was padded with zeros when encrypted; the padding is removed by the
/// caller's truncation to the plain size, or left past the deflate stream's end).
fn aes_ecb_decrypt(key: &[u8; 32], data: &[u8]) -> Vec<u8> {
    let cipher = Aes256::new(key.into());
    let mut out = data.to_vec();
    out.resize(data.len().div_ceil(16) * 16, 0);
    for chunk in out.chunks_exact_mut(16) {
        cipher.decrypt_block(aes::cipher::generic_array::GenericArray::from_mut_slice(chunk));
    }
    out
}

/// AES-256-ECB encrypt, as stored (zero-padded). Used by the tests to synthesise blocks.
#[cfg(test)]
fn aes_ecb_encrypt(key: &[u8; 32], data: &[u8]) -> Vec<u8> {
    let cipher = Aes256::new(key.into());
    let mut out = data.to_vec();
    out.resize(data.len().div_ceil(16) * 16, 0);
    for chunk in out.chunks_exact_mut(16) {
        cipher.encrypt_block(aes::cipher::generic_array::GenericArray::from_mut_slice(chunk));
    }
    out
}

// A minimal big integer (little-endian u32 limbs) for the one RSA step: m^65537 mod n, where the exponent's 17 bits
// mean 16 squarings and one multiply. `mulmod` multiplies into twice the limbs and reduces bit by bit.

type Big = Vec<u32>;

fn big_trim(a: &mut Big) {
    while a.len() > 1 && a[a.len() - 1] == 0 {
        a.pop();
    }
}

fn big_from_le(bytes: &[u8]) -> Big {
    let mut out: Big = bytes
        .chunks(4)
        .map(|c| {
            let mut v = [0u8; 4];
            v[..c.len()].copy_from_slice(c);
            u32::from_le_bytes(v)
        })
        .collect();
    if out.is_empty() {
        out.push(0);
    }
    big_trim(&mut out);
    out
}

fn big_to_le(a: &Big, len: usize) -> Vec<u8> {
    let mut out = vec![0u8; len];
    for (i, limb) in a.iter().take(len / 4).enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&limb.to_le_bytes());
    }
    out
}

fn big_cmp(a: &Big, b: &Big) -> std::cmp::Ordering {
    let len = a.len().max(b.len());
    for i in (0..len).rev() {
        let ord = a.get(i).copied().unwrap_or(0).cmp(&b.get(i).copied().unwrap_or(0));
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    std::cmp::Ordering::Equal
}

fn big_sub(a: &Big, b: &Big) -> Big {
    let mut out = Vec::with_capacity(a.len());
    let mut borrow = 0i64;
    for (i, &limb) in a.iter().enumerate() {
        let v = i64::from(limb) - i64::from(b.get(i).copied().unwrap_or(0)) - borrow;
        if v < 0 {
            out.push((v + (1i64 << 32)) as u32);
            borrow = 1;
        } else {
            out.push(v as u32);
            borrow = 0;
        }
    }
    big_trim(&mut out);
    out
}

fn big_mul(a: &Big, b: &Big) -> Big {
    if a.iter().all(|&v| v == 0) || b.iter().all(|&v| v == 0) {
        return vec![0];
    }
    let mut out = vec![0u32; a.len() + b.len()];
    for (i, &x) in a.iter().enumerate() {
        let mut carry = 0u64;
        for (j, &y) in b.iter().enumerate() {
            let v = u64::from(out[i + j]) + u64::from(x) * u64::from(y) + carry;
            out[i + j] = v as u32;
            carry = v >> 32;
        }
        let mut k = i + b.len();
        while carry > 0 {
            let v = u64::from(out[k]) + carry;
            out[k] = v as u32;
            carry = v >> 32;
            k += 1;
        }
    }
    big_trim(&mut out);
    out
}

/// `a mod m` by long division over the product's bits (the modulus is 1024 bits and there are 17 products).
fn big_reduce(a: &Big, m: &Big) -> Big {
    let bits = (a.len() - 1) * 32 + (32 - a.last().copied().unwrap_or(0).leading_zeros() as usize);
    let mut rem: Big = vec![0];
    for i in (0..bits).rev() {
        // rem = rem * 2 + bit i
        let mut carry = (a.get(i / 32).copied().unwrap_or(0) >> (i % 32)) & 1;
        for limb in rem.iter_mut() {
            let next = *limb >> 31;
            *limb = (*limb << 1) | carry;
            carry = next;
        }
        if carry > 0 {
            rem.push(carry);
        }
        if big_cmp(&rem, m) != std::cmp::Ordering::Less {
            rem = big_sub(&rem, m);
        }
    }
    rem
}

fn big_mulmod(a: &Big, b: &Big, m: &Big) -> Big {
    big_reduce(&big_mul(a, b), m)
}

fn big_modpow(base: &Big, exp: u64, m: &Big) -> Big {
    let mut result: Big = vec![1];
    let mut b = big_reduce(base, m);
    let mut e = exp;
    while e > 0 {
        if e & 1 == 1 {
            result = big_mulmod(&result, &b, m);
        }
        e >>= 1;
        if e > 0 {
            b = big_mulmod(&b, &b, m);
        }
    }
    result
}

/// Unscrambles a 128-byte header intro: `c^65537 mod n`, little endian throughout.
fn rsa_unscramble(intro: &[u8; 128]) -> [u8; 128] {
    let m = big_modpow(&big_from_le(intro), 0x10001, &big_from_le(&RSA_MODULUS));
    let bytes = big_to_le(&m, 128);
    bytes.try_into().expect("128 bytes")
}

impl Nefs {
    /// Opens an archive, reading and decrypting its header only.
    pub fn open(path: &Path) -> Result<Nefs, String> {
        let mut file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut intro_raw = [0u8; 128];
        file.read_exact(&mut intro_raw).map_err(|e| format!("{}: {e}", path.display()))?;
        let plain = intro_raw.starts_with(b"NeFS");
        let intro = if plain { intro_raw } else { rsa_unscramble(&intro_raw) };
        if !intro.starts_with(b"NeFS") {
            return Err(format!("{}: not a NeFS archive", path.display()));
        }
        let toc_size = u32_at(&intro, 100)? as usize;
        let version = u32_at(&intro, 104)?;
        if !(0x20000..0x30000).contains(&version) {
            return Err(format!("{}: NeFS version {version:#x}, only 2.0 is read", path.display()));
        }
        if toc_size < 128 {
            return Err(format!("{}: header size {toc_size}", path.display()));
        }
        let key = parse_key(&intro)?;
        let mut rest = read_len(&mut file, toc_size - 128).map_err(|e| format!("{}: {e}", path.display()))?;
        if !plain {
            rest = aes_ecb_decrypt(&key, &rest);
            rest.truncate(toc_size - 128);
        }
        let mut header = intro.to_vec();
        header.extend(rest);
        let writable = header.get(u32_at(&header, 136)? as usize..).ok_or("writable table past the header")?;
        Nefs::parse_header(path, file, &header, writable, key, version)
    }

    /// Opens a headless archive (`game.dat`...): the plain header at `header` (the executable's bytes from its
    /// `NeFS` magic) and its writable entry table `writable` (4 bytes an entry: volume, flags), which the
    /// executable keeps apart, with `data` the data file.
    pub fn open_headless(data: &Path, header: &[u8], writable: &[u8]) -> Result<Nefs, String> {
        let file = std::fs::File::open(data).map_err(|e| format!("{}: {e}", data.display()))?;
        if !header.starts_with(b"NeFS") {
            return Err("not a NeFS header".to_string());
        }
        let version = u32_at(header, 104)?;
        if !(0x20000..0x30000).contains(&version) {
            return Err(format!("NeFS version {version:#x}, only 2.0 is read"));
        }
        Nefs::parse_header(data, file, header, writable, parse_key(header)?, version)
    }

    fn parse_header(
        path: &Path,
        file: std::fs::File,
        h: &[u8],
        writable: &[u8],
        key: [u8; 32],
        version: u32,
    ) -> Result<Nefs, String> {
        let bad = |e: String| format!("{}: {e}", path.display());
        let entry_at = u32_at(h, 132).map_err(bad)? as usize;
        let shared_at = u32_at(h, 140).map_err(bad)? as usize;
        let name_at = u32_at(h, 148).map_err(bad)? as usize;
        let block_at = u32_at(h, 152).map_err(bad)? as usize;
        let volume_at = u32_at(h, 156).map_err(bad)? as usize;
        let table = |at: usize, stride: usize, from: usize, to: usize| -> Result<Vec<[u32; 5]>, String> {
            let count = to.checked_sub(from).ok_or_else(|| "table offsets disagree".to_string())? / stride;
            (0..count)
                .map(|i| {
                    let base = at + i * stride;
                    let mut row = [0u32; 5];
                    for (k, v) in row.iter_mut().enumerate() {
                        *v = u32_at(h, base + 4 * k)?;
                    }
                    Ok(row)
                })
                .collect()
        };
        let entries_raw = table(entry_at, 20, entry_at, shared_at).map_err(bad)?;
        let shared = table(shared_at, 20, shared_at, name_at).map_err(bad)?;
        let names = h.get(name_at..block_at).ok_or_else(|| "name table past the header".to_string()).map_err(bad)?;
        let name = |offset: usize| -> Result<String, String> {
            let name = le::cstr_at(names, offset).ok_or_else(|| format!("name at {offset} is not NUL terminated"))?;
            Ok(String::from_utf8_lossy(name).into_owned())
        };
        let block_bytes = volume_at.checked_sub(block_at).ok_or_else(|| bad("table offsets disagree".to_string()))?;
        let blocks: Vec<u32> =
            (0..block_bytes / 4).map(|i| u32_at(h, block_at + 4 * i)).collect::<Result<_, _>>().map_err(bad)?;
        let mut entries = Vec::with_capacity(entries_raw.len());
        let mut by_path = HashMap::new();
        for (i, e) in entries_raw.iter().enumerate() {
            let (start_a, start_b, shared_idx, first_block, _) = (e[0], e[1], e[2] as usize, e[3], e[4]);
            let s = shared
                .get(shared_idx)
                .ok_or_else(|| format!("entry {i}: shared info {shared_idx} of {}", shared.len()))
                .map_err(bad)?;
            let (_, _, name_off, size, _) = (s[0] as usize, s[1], s[2] as usize, u64::from(s[3]), s[4]);
            let flags = u16_at(writable, 4 * i + 2).map_err(bad)?;
            // The full path: walk parents to the root, whose parent is itself.
            let mut parts = vec![name(name_off).map_err(bad)?];
            let (mut at, mut hops) = (i, 0);
            loop {
                let parent = shared[entries_raw[at][2] as usize][0] as usize;
                if parent == at {
                    break;
                }
                hops += 1;
                if hops > entries_raw.len() + 1 {
                    return Err(bad(format!("entry {i}: parent chain does not end")));
                }
                let p = shared
                    .get(entries_raw.get(parent).map(|e| e[2] as usize).unwrap_or(usize::MAX))
                    .ok_or_else(|| format!("entry {parent}: shared info out of range"))
                    .map_err(bad)?;
                parts.push(name(p[2] as usize).map_err(bad)?);
                at = parent;
            }
            parts.reverse();
            let path_str = parts.join("/");
            by_path.entry(path_str.clone()).or_insert(entries.len());
            entries.push(Entry {
                path: path_str,
                size,
                directory: flags & FLAG_DIRECTORY != 0,
                flags,
                start: u64::from(start_a) | u64::from(start_b) << 32,
                first_block,
            });
        }
        Ok(Nefs { file: Mutex::new(file), key, version, entries, blocks, by_path })
    }

    /// The archive's format version (`0x20000`).
    pub fn version(&self) -> u32 {
        self.version
    }

    /// Every entry, directories included, in table order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Whether an entry of exactly this full path is in the archive.
    pub fn has(&self, path: &str) -> bool {
        self.by_path.contains_key(path)
    }

    /// The entry at a full path.
    pub fn entry(&self, path: &str) -> Option<&Entry> {
        self.by_path.get(path).map(|&i| &self.entries[i])
    }

    /// The bytes of the entry at `path`, exactly its stated size.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        let entry = self.entry(path).ok_or_else(|| format!("{path}: no such entry in the archive"))?;
        if entry.directory {
            return Err(format!("{path}: a directory"));
        }
        self.read_entry(entry)
    }

    /// The bytes of one entry (see [`Nefs::read`]).
    pub fn read_entry(&self, entry: &Entry) -> Result<Vec<u8>, String> {
        let size = entry.size as usize;
        let mut file = self.file.lock().map_err(|_| "the archive file lock is poisoned".to_string())?;
        file.seek(SeekFrom::Start(entry.start)).map_err(|e| format!("{}: {e}", entry.path))?;
        if entry.first_block == NO_BLOCKS {
            return read_len(&mut file, size).map_err(|e| format!("{}: {e}", entry.path));
        }
        let mut out: Vec<u8> = Vec::with_capacity(size.min(self.blocks.len() * BLOCK_SIZE as usize));
        let nblocks = size.div_ceil(BLOCK_SIZE as usize);
        let mut prev = 0u32;
        for b in entry.first_block as usize..entry.first_block as usize + nblocks {
            let end =
                *self.blocks.get(b).ok_or_else(|| format!("{}: block {b} of {}", entry.path, self.blocks.len()))?;
            let stored_len = end
                .checked_sub(prev)
                .ok_or_else(|| format!("{}: block {b} ends before the one before it", entry.path))?
                as usize;
            prev = end;
            let mut raw = read_len(&mut file, stored_len).map_err(|e| format!("{}: {e}", entry.path))?;
            let want = BLOCK_SIZE.min((size - out.len()) as u64) as usize;
            if entry.flags & FLAG_AES != 0 {
                raw = aes_ecb_decrypt(&self.key, &raw);
            }
            if entry.flags & FLAG_DEFLATE != 0 && raw.len() != want {
                match inflate(&raw, want) {
                    Some(block) => out.extend(block),
                    // Stored raw although flagged: its size is (after AES padding) the plain size rounded up.
                    None => out.extend_from_slice(
                        raw.get(..want).ok_or_else(|| format!("{}: block {b} does not inflate", entry.path))?,
                    ),
                }
            } else {
                out.extend_from_slice(&raw[..want.min(raw.len())]);
            }
        }
        if out.len() != size {
            return Err(format!("{}: read {} of {size} bytes", entry.path, out.len()));
        }
        Ok(out)
    }
}

fn parse_key(intro: &[u8]) -> Result<[u8; 32], String> {
    let hex = intro.get(36..100).ok_or("short header intro")?;
    let hex = std::str::from_utf8(hex).map_err(|_| "the AES key is not hex text")?;
    let mut key = [0u8; 32];
    for (i, byte) in key.iter_mut().enumerate() {
        let digits = hex.get(i * 2..i * 2 + 2).ok_or("the AES key is not hex text")?;
        *byte = u8::from_str_radix(digits, 16).map_err(|_| "the AES key is not hex text")?;
    }
    Ok(key)
}

/// Inflates one raw-deflate block to exactly `want` bytes; `None` when it does not.
fn inflate(raw: &[u8], want: usize) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let mut out = Vec::with_capacity(want);
    flate2::read::DeflateDecoder::new(raw).take(want as u64 + 1).read_to_end(&mut out).ok()?;
    (out.len() == want).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn modpow_matches_small_values() {
        let m = big_from_le(&1000u32.to_le_bytes());
        let p = |base: u64, exp: u64| {
            let r = big_modpow(&big_from_le(&base.to_le_bytes()), exp, &m);
            u32::from_le_bytes(big_to_le(&r, 4).try_into().unwrap())
        };
        assert_eq!((p(2, 10), p(7, 3), p(123, 0), p(1001, 1)), (24, 343, 1, 1));
        // A known RSA-shaped value over the real modulus, checked against Python's pow.
        let base: Vec<u8> = (0..128).map(|i| i as u8).collect();
        let m = big_modpow(&big_from_le(&base), 3, &big_from_le(&RSA_MODULUS));
        let got: Vec<u8> = big_to_le(&m, 128);
        assert_eq!(
            &got[..16],
            &[0xef, 0xcf, 0x1f, 0xd0, 0x7d, 0x07, 0xd3, 0x4a, 0x94, 0x24, 0x61, 0x00, 0x77, 0xff, 0xaa, 0xb5]
        );
    }

    /// A synthetic plain-header archive with one entry `dir/file.bin` (and its directory), holding `plain` stored
    /// as one block transformed by `flags` (1 deflate, 2 AES). Returns the archive bytes.
    fn synthetic(flags: u16, plain: &[u8], key: [u8; 32]) -> Vec<u8> {
        let stored = transform(flags, plain, &key);
        let names = b"dir\0file.bin\0";
        let (entry_at, shared_at, name_at, block_at) = (256usize, 256 + 40, 256 + 80, 256 + 80 + names.len());
        let volume_at = block_at + 4;
        let writable_at = volume_at + 16;
        let toc_size = (writable_at + 8) as u32;
        let mut b = vec![0u8; toc_size as usize];
        b[..4].copy_from_slice(b"NeFS");
        let hex: String = key.iter().map(|v| format!("{v:02x}")).collect();
        b[36..100].copy_from_slice(hex.as_bytes());
        b[100..104].copy_from_slice(&toc_size.to_le_bytes());
        b[104..108].copy_from_slice(&0x20000u32.to_le_bytes());
        b[108..112].copy_from_slice(&2u32.to_le_bytes());
        b[128..130].copy_from_slice(&1u16.to_le_bytes());
        for (at, v) in [
            (132, entry_at),
            (136, writable_at),
            (140, shared_at),
            (144, writable_at + 8),
            (148, name_at),
            (152, block_at),
            (156, volume_at),
            (160, toc_size as usize),
        ] {
            b[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes());
        }
        let put5 = |b: &mut Vec<u8>, at: usize, v: [u32; 5]| {
            for (k, x) in v.iter().enumerate() {
                b[at + 4 * k..at + 4 * k + 4].copy_from_slice(&x.to_le_bytes());
            }
        };
        // Entry 0: the directory (parent itself). Entry 1: the file, first block 0.
        put5(&mut b, entry_at, [0, 0, 0, NO_BLOCKS, 0]);
        put5(&mut b, entry_at + 20, [toc_size, 0, 1, 0, 0]);
        put5(&mut b, shared_at, [0, 0, 0, 0, 0]);
        put5(&mut b, shared_at + 20, [0, 1, 4, plain.len() as u32, 0]);
        b[name_at..name_at + names.len()].copy_from_slice(names);
        b[block_at..block_at + 4].copy_from_slice(&(stored.len() as u32).to_le_bytes());
        // Volume: size, name offset (into the names: reuse the file's), data offset.
        b[volume_at..volume_at + 8].copy_from_slice(&((toc_size as u64) + stored.len() as u64).to_le_bytes());
        b[volume_at + 8..volume_at + 12].copy_from_slice(&4u32.to_le_bytes());
        b[volume_at + 12..volume_at + 16].copy_from_slice(&toc_size.to_le_bytes());
        b[writable_at + 2..writable_at + 4].copy_from_slice(&FLAG_DIRECTORY.to_le_bytes());
        b[writable_at + 4..writable_at + 6].copy_from_slice(&0u16.to_le_bytes());
        b[writable_at + 6..writable_at + 8].copy_from_slice(&flags.to_le_bytes());
        b.extend(&stored);
        b
    }

    fn transform(flags: u16, plain: &[u8], key: &[u8; 32]) -> Vec<u8> {
        let mut data = plain.to_vec();
        if flags & FLAG_DEFLATE != 0 && data.len() >= 100 {
            // Compressible content only: the caller decides by length (raw-stored blocks stay raw).
            let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
            enc.write_all(plain).unwrap();
            data = enc.finish().unwrap();
        }
        if flags & FLAG_AES != 0 {
            data = aes_ecb_encrypt(key, &data);
        }
        data
    }

    fn open_bytes(bytes: &[u8]) -> (std::path::PathBuf, Nefs) {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("rbr-dirt-rally-nefs-synth-{}-{n}.nefs", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        (path.clone(), Nefs::open(&path).unwrap())
    }

    #[test]
    fn a_plain_archive_lists_and_reads_in_every_transform() {
        let key = [7u8; 32];
        let pattern: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
        for (flags, plain) in [
            (0u16, pattern.clone()),
            (FLAG_DEFLATE, pattern.clone()),
            (FLAG_AES, pattern.clone()),
            (FLAG_DEFLATE | FLAG_AES, pattern.clone()),
            // Raw-stored (incompressible by construction here: deflate would not shrink it, and stays raw):
            (FLAG_DEFLATE, (0..300u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect()),
            (FLAG_DEFLATE | FLAG_AES, (0..301u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect()),
            (0, Vec::new()),
        ] {
            let bytes = synthetic(flags, &plain, key);
            let (path, nefs) = open_bytes(&bytes);
            let listed: Vec<_> = nefs.entries().iter().map(|e| (e.path.clone(), e.size, e.directory)).collect();
            assert_eq!(
                listed,
                [("dir".to_string(), 0, true), ("dir/file.bin".to_string(), plain.len() as u64, false)],
                "flags {flags:#x}"
            );
            assert_eq!(nefs.read("dir/file.bin").unwrap(), plain, "flags {flags:#x}");
            assert!(nefs.read("dir").is_err() && nefs.read("nope").is_err());
            let _ = std::fs::remove_file(&path);
        }
    }

    #[test]
    fn an_aes_block_of_odd_length_reads_to_the_plain_size() {
        // 37 bytes: AES zero-padding rounds the stored block to 48, the read truncates back to 37.
        let plain: Vec<u8> = (0..37u8).collect();
        let bytes = synthetic(FLAG_AES, &plain, [3u8; 32]);
        let (path, nefs) = open_bytes(&bytes);
        assert_eq!(nefs.read("dir/file.bin").unwrap(), plain);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn damaged_archives_never_panic() {
        let path = std::env::temp_dir().join(format!("rbr-dirt-rally-nefs-damaged-{}.nefs", std::process::id()));
        for flags in [0, FLAG_DEFLATE, FLAG_DEFLATE | FLAG_AES] {
            let bytes = synthetic(flags, &[5; 120], [7; 32]);
            rbr_formats::damage::never_panics(&bytes, &[0, 0x7f, 0xff], |b| {
                std::fs::write(&path, b).unwrap();
                let Ok(nefs) = Nefs::open(&path) else { return };
                nefs.entries().iter().for_each(|e| drop(nefs.read_entry(e)));
            });
        }
        let _ = std::fs::remove_file(&path);
    }

    fn dr2_game(rel: &str) -> Option<std::path::PathBuf> {
        let game = std::env::var_os("RBR_DIRT_RALLY_2")?;
        Some(std::path::Path::new(&game).join(rel))
    }

    #[test]
    fn every_location_archive_and_game_nefs_opens() {
        let Some(game) = std::env::var_os("RBR_DIRT_RALLY_2").map(std::path::PathBuf::from) else { return };
        let locations = game.join("locations");
        let mut archives: Vec<_> = std::fs::read_dir(&locations)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "nefs"))
            .collect();
        archives.push(game.join("game/game.nefs"));
        archives.sort();
        // The brief's 40 location archives plus game.nefs.
        assert_eq!(archives.len(), 41, "{archives:?}");
        for path in &archives {
            let started = std::time::Instant::now();
            let nefs = Nefs::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert_eq!(nefs.version(), 0x20000, "{}", path.display());
            assert!(!nefs.entries().is_empty() && nefs.entries().iter().any(|e| !e.directory));
            eprintln!("{:>6} ms {:>5} entries {}", started.elapsed().as_millis(), nefs.entries().len(), path.display());
        }
    }

    #[test]
    fn every_entry_of_the_smallest_location_archive_reads_to_its_size() {
        let Some(game) = std::env::var_os("RBR_DIRT_RALLY_2").map(std::path::PathBuf::from) else { return };
        let locations = game.join("locations");
        let smallest = std::fs::read_dir(&locations)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "nefs"))
            .min_by_key(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(u64::MAX))
            .unwrap();
        let nefs = Nefs::open(&smallest).unwrap();
        let (mut files, mut bytes) = (0, 0u64);
        for entry in nefs.entries().iter().filter(|e| !e.directory) {
            let data = nefs.read(&entry.path).unwrap_or_else(|e| panic!("{}: {e}", entry.path));
            assert_eq!(data.len() as u64, entry.size, "{}", entry.path);
            files += 1;
            bytes += entry.size;
        }
        eprintln!("{}: {files} entries, {bytes} bytes read to size", smallest.display());
        assert!(files > 50 && bytes > 0);
    }

    /// The largest entry of the Greece archive reads in place, timed.
    #[test]
    fn greece_tracksplit_reads() {
        let Some(path) = dr2_game("locations/greece__greece_rally_01.nefs") else { return };
        let nefs = Nefs::open(&path).unwrap();
        let entry = nefs.entry("tracks/locations/greece/greece_rally_01/tracksplit.pssg").unwrap();
        let started = std::time::Instant::now();
        let data = nefs.read_entry(entry).unwrap();
        eprintln!("tracksplit.pssg: {} bytes in {} ms", data.len(), started.elapsed().as_millis());
        assert_eq!(data.len() as u64, entry.size);
        assert!(data.starts_with(b"PSSG"));
    }

    #[test]
    fn game_nefs_holds_the_data_level_files() {
        let Some(path) = dr2_game("game/game.nefs") else { return };
        let nefs = Nefs::open(&path).unwrap();
        // DR2's game.nefs holds no postprocess/effects.xml or palettes.pssg (checked against its listing):
        // the lighting/grade readers treat those as missing, as they do a file absent from a DR1 install.
        for want in ["audio/materials.xml", "postprocess/dataset.xml"] {
            assert!(nefs.has(want), "{want}");
            assert!(!nefs.read(want).unwrap().is_empty(), "{want}");
        }
        assert!(nefs.entries().iter().any(|e| e.path.starts_with("tracks/sponsors/sponsor_")));
    }
}
