//! The headless archives of DiRT Rally 2.0 (`game/game.dat`, `game_1.dat`, `game_2.dat`, `game_2_1.dat`): data files
//! with no header of their own. Each NeFS 2.0 header sits plain in `dirtrally2.exe` (4-byte aligned `NeFS`), minus its
//! writable tables (4 bytes an entry: volume and flags, then 8 bytes a shared info: next sibling and patched entry),
//! which live apart in the executable's `.data` section. After ego.nefsedit's `NefsExeHeaderFinder` (MIT): the
//! headers are found by their magic and the data file named by the volume table; each writable table by sliding over
//! `.data` until the entries it describes are consistent with it.

use std::path::Path;

use crate::nefs::{Nefs, FLAG_AES, FLAG_DEFLATE, FLAG_DIRECTORY};

/// Entry flag bits of format 2.0: deflate, AES, directory, duplicated, last sibling.
const FLAGS: u16 = FLAG_DEFLATE | FLAG_AES | FLAG_DIRECTORY | 8 | 16;
const DUPLICATED: u16 = 8;

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The file range of a PE section by name.
fn pe_section(exe: &[u8], name: &str) -> Option<(usize, usize)> {
    let pe = u32_at(exe, 0x3c)? as usize;
    if exe.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let sections = u16_at(exe, pe + 6)? as usize;
    let table = pe + 24 + u16_at(exe, pe + 20)? as usize;
    (0..sections).find_map(|i| {
        let s = table + 40 * i;
        let raw = exe.get(s..s + 8)?;
        let end = raw.iter().position(|&c| c == 0).unwrap_or(8);
        (raw[..end] == *name.as_bytes())
            .then(|| Some((u32_at(exe, s + 20)? as usize, u32_at(exe, s + 16)? as usize)))
            .flatten()
    })
}

/// A header found in the executable: where it starts, its size, the data file it names, and the table sizes.
struct Header {
    at: usize,
    size: usize,
    data_file: String,
    volumes: u16,
    entries: usize,
    shared: usize,
}

fn parse_header(exe: &[u8], at: usize) -> Option<Header> {
    if exe.get(at..at + 4)? != b"NeFS" || u32_at(exe, at + 104)? != 0x20000 {
        return None;
    }
    let size = u32_at(exe, at + 100)? as usize;
    let h = exe.get(at..at.checked_add(size)?)?;
    let table = |i: usize| u32_at(h, 132 + 4 * i).map(|v| v as usize);
    let (entry_at, shared_at, name_at, volume_at) = (table(0)?, table(2)?, table(4)?, table(6)?);
    if !(128..=name_at).contains(&entry_at) || entry_at > shared_at || shared_at > name_at || volume_at > size {
        return None;
    }
    let from = name_at + u32_at(h, volume_at + 8)? as usize;
    let tail = h.get(from..)?;
    let data_file = String::from_utf8(tail[..tail.iter().position(|&c| c == 0)?].to_vec()).ok()?;
    Some(Header {
        at,
        size,
        data_file,
        volumes: u16_at(h, 128)?,
        entries: (shared_at - entry_at) / 20,
        shared: (name_at - shared_at) / 20,
    })
}

/// Whether `w` (entries' writable rows, then the shared infos') agrees with the header at `exe[head.at..]`.
fn valid(exe: &[u8], head: &Header, w: &[u8]) -> bool {
    let h = &exe[head.at..head.at + head.size];
    let (entry_at, shared_at) = (u32_at(h, 132).unwrap_or(0) as usize, u32_at(h, 140).unwrap_or(0) as usize);
    let infos = &w[head.entries * 4..];
    (0..head.entries).all(|i| {
        let (volume, flags) = (u16_at(w, 4 * i).unwrap_or(u16::MAX), u16_at(w, 4 * i + 2).unwrap_or(u16::MAX));
        volume < head.volumes && flags & FLAGS == flags
    }) && (0..head.entries).all(|i| {
        let e = entry_at + 20 * i;
        let (start, shared) =
            (u32_at(h, e).unwrap_or(1) | u32_at(h, e + 4).unwrap_or(1), u32_at(h, e + 8).unwrap_or(0));
        let s = shared_at + 20 * shared as usize;
        let (first_child, first_dup) = (u32_at(h, s + 4).unwrap_or(0), u32_at(h, s + 16).unwrap_or(1));
        let flags = u16_at(w, 4 * i + 2).unwrap_or(0);
        let directory = flags & FLAG_DIRECTORY != 0;
        let patched = u32_at(infos, 8 * shared as usize + 4);
        (if directory { start == 0 } else { first_child == first_dup })
            && patched == Some(first_dup)
            && (flags & DUPLICATED != 0 || first_dup as usize == i)
    })
}

/// Opens the headless archives of the executable `exe`, their data files being in `dir`: `(data file name,
/// archive)` for each header whose writable tables are found and whose data file exists, sorted by name.
pub fn headless_archives(exe: &Path, dir: &Path) -> Vec<(String, Nefs)> {
    let Ok(bytes) = std::fs::read(exe) else { return Vec::new() };
    let Some((data_at, data_len)) = pe_section(&bytes, ".data") else { return Vec::new() };
    let data_end = (data_at + data_len).min(bytes.len());
    let mut heads: Vec<Header> = (0..bytes.len().saturating_sub(4))
        .step_by(4)
        .filter(|&at| bytes[at..at + 4] == *b"NeFS")
        .filter_map(|at| parse_header(&bytes, at))
        .collect();
    // The largest first, so a smaller table is not found inside a larger one.
    heads.sort_by_key(|h| std::cmp::Reverse(h.size));
    let mut taken: Vec<(usize, usize)> = Vec::new();
    let mut found = Vec::new();
    for head in &heads {
        let len = head.entries * 4 + head.shared * 8;
        let mut at = data_at;
        while at + len <= data_end {
            if let Some(&(_, end)) = taken.iter().find(|&&(s, e)| at < s + (e - s) && at + len > s) {
                at = end;
                continue;
            }
            if valid(&bytes, head, &bytes[at..at + len]) {
                taken.push((at, at + len));
                let archive = Nefs::open_headless(
                    &dir.join(&head.data_file),
                    &bytes[head.at..head.at + head.size],
                    &bytes[at..at + head.entries * 4],
                );
                found.extend(archive.ok().map(|a| (head.data_file.clone(), a)));
                break;
            }
            at += 4;
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Over the DiRT Rally 2.0 install (`RBR_DIRT_RALLY_2`; skipped when unset): the four headless archives are found.
    #[test]
    fn the_four_headless_archives_open() {
        let Some(game) = std::env::var_os("RBR_DIRT_RALLY_2").map(std::path::PathBuf::from) else { return };
        let found = headless_archives(&game.join("dirtrally2.exe"), &game.join("game"));
        let names: Vec<&str> = found.iter().map(|(n, _)| n.as_str()).collect();
        eprintln!("{:?}", found.iter().map(|(n, a)| (n.clone(), a.entries().len())).collect::<Vec<_>>());
        assert_eq!(names, ["game.dat", "game_1.dat", "game_2.dat", "game_2_1.dat"]);
    }

    /// Every entry of `game_1.dat` reads to its size (0.9 GB), and the patch layers' files are other copies of the
    /// location archives' (counted).
    #[test]
    fn game_1_reads_and_patch_layers_override_location_files() {
        let Some(game) = std::env::var_os("RBR_DIRT_RALLY_2").map(std::path::PathBuf::from) else { return };
        let found = headless_archives(&game.join("dirtrally2.exe"), &game.join("game"));
        let by_name = |n: &str| found.iter().find(|(name, _)| name == n).map(|(_, a)| a).unwrap();
        let game_1 = by_name("game_1.dat");
        let mut bytes = 0;
        for e in game_1.entries().iter().filter(|e| !e.directory) {
            assert_eq!(game_1.read_entry(e).unwrap().len() as u64, e.size, "{}", e.path);
            bytes += e.size;
        }
        eprintln!("game_1.dat: {bytes} bytes read to size");
        let mut location = std::collections::HashMap::new();
        for p in std::fs::read_dir(game.join("locations")).unwrap().filter_map(|e| e.ok().map(|e| e.path())) {
            if p.extension().is_some_and(|e| e == "nefs") {
                let nefs = std::sync::Arc::new(Nefs::open(&p).unwrap());
                for e in nefs.entries().iter().filter(|e| !e.directory) {
                    location.insert(e.path.clone(), nefs.clone());
                }
            }
        }
        for layer in ["game_2_1.dat", "game_2.dat"] {
            let patch = by_name(layer);
            let (mut same, mut different, mut new, mut routes) = (0, 0, 0, std::collections::BTreeSet::new());
            for e in patch.entries().iter().filter(|e| !e.directory && e.path.starts_with("tracks/locations/")) {
                let Some(base) = location.get(&e.path) else {
                    new += 1;
                    continue;
                };
                // The sound banks (tens of MB) are compared by size.
                let same_bytes = match e.path.ends_with(".bnk") {
                    true => base.entry(&e.path).is_some_and(|b| b.size == e.size),
                    false => patch.read_entry(e).unwrap() == base.read(&e.path).unwrap(),
                };
                if same_bytes {
                    same += 1;
                } else {
                    different += 1;
                    if let Some((route, _)) =
                        e.path.split_once("/route_").map(|(a, b)| (format!("{a}/route_{}", &b[..1]), b))
                    {
                        routes.insert(route);
                    }
                }
            }
            eprintln!("{layer}: {different} files differ from the location archive's, {same} identical, {new} new; {} routes touched", routes.len());
            assert!(different > 0);
        }
    }
}
