//! A texture (`Texture2D`): its levels, block compressed as the game draws them. The layout and its evidence:
//! `notes/acr.md`, "Textures".
use crate::level::after_props;
use crate::package::Package;
use rbr_formats::dds;
use rbr_formats::le::Reader;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Dxt1,
    Dxt5,
    Bc4,
    Bc5,
    Bc7,
    /// Plain texels: blue, green, red, alpha.
    Bgra,
    /// One byte a texel.
    Grey,
}

impl Format {
    fn of(name: &str) -> Option<Format> {
        Some(match name {
            "PF_DXT1" => Format::Dxt1,
            "PF_DXT5" => Format::Dxt5,
            "PF_BC4" => Format::Bc4,
            "PF_BC5" => Format::Bc5,
            "PF_BC7" => Format::Bc7,
            "PF_B8G8R8A8" => Format::Bgra,
            "PF_G8" => Format::Grey,
            _ => return None,
        })
    }

    fn level_bytes(self, width: u32, height: u32) -> usize {
        let blocks = width.div_ceil(4) as usize * height.div_ceil(4) as usize;
        match self {
            Format::Dxt1 | Format::Bc4 => 8 * blocks,
            Format::Dxt5 | Format::Bc5 | Format::Bc7 => 16 * blocks,
            Format::Bgra => 4 * width as usize * height as usize,
            Format::Grey => width as usize * height as usize,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub format: Format,
    /// The largest first, each half the one before.
    pub levels: Vec<Vec<u8>>,
    /// Its values are the light itself, not stored as a colour's are.
    pub raw: bool,
}

/// The texture of the package, its largest level at most `most` texels wide and high, or the smallest where all are
/// larger.
pub fn read(package: &Package, most: u32) -> Result<Texture, String> {
    let named = |e: String| format!("{}: {e}", package.path);
    let at = package.first("Texture2D").ok_or_else(|| named("no texture in it".into()))?;
    let data = package.data(at)?;
    let (props, end) = package.props(at, &data)?;
    let texture = levels(package, &data, end, most).map_err(named)?;
    Ok(Texture { raw: !props.bool("SRGB", true), ..texture })
}

fn levels(package: &Package, data: &[u8], end: usize, most: u32) -> Result<Texture, String> {
    let mut r = after_props(data, end)?;
    // The marks of data left out, the texture's and the 2D texture's.
    r.take(4)?;
    let [cooked, with_data] = r.words::<2>()?;
    if cooked == 0 || with_data == 0 {
        return Err("a texture without its cooked data".into());
    }
    // The format's name, where its data ends, and a place for data built elsewhere.
    r.take(8 + 8 + 16)?;
    let [_, _, slices] = r.words::<3>()?;
    let name = crate::container::string(&mut r)?;
    let format = Format::of(&name).ok_or_else(|| format!("textures of the format {name} are not read"))?;
    if slices & 0x4000_0000 != 0 {
        r.take(8)?;
    }
    let [_, count] = r.words::<2>()?;
    let mut texture = Texture { width: 0, height: 0, format, levels: Vec::new(), raw: false };
    for _ in 0..count {
        let bytes = package.bulk(&mut r)?;
        let [width, height, _] = r.words::<3>()?;
        let Some(bytes) = bytes else { continue };
        if texture.width.max(texture.height) > most {
            texture.levels.clear();
        }
        if width == 0 || height == 0 || bytes.len() < format.level_bytes(width, height) {
            return Err(format!("a level of {width}x{height} holds {} bytes", bytes.len()));
        }
        if texture.levels.is_empty() {
            (texture.width, texture.height) = (width, height);
        }
        texture.levels.push(bytes);
    }
    if texture.levels.is_empty() && r.u32()? != 0 {
        return tiled(package, &mut r, format, most);
    }
    if texture.levels.is_empty() {
        return Err("no level of it is installed".into());
    }
    Ok(texture)
}

/// The largest side of a level that is put together from tiles.
const LARGEST: u32 = 16384;

/// Where a level's tiles lie among the tiles of its chunk: runs of them by the tiles' addresses.
struct Runs {
    from: Vec<u32>,
    at: Vec<u32>,
}

/// The place of the tile (`x`, `y`) in a level: its column's and row's bits by turns.
fn address(x: u32, y: u32) -> u32 {
    (0..16).fold(0, |a, bit| a | (x >> bit & 1) << (2 * bit) | (y >> bit & 1) << (2 * bit + 1))
}

/// A virtual texture: its levels are cut in tiles, each with a border of its neighbours' texels around it.
fn tiled(package: &Package, r: &mut Reader<String>, format: Format, most: u32) -> Result<Texture, String> {
    let list = |r: &mut Reader<String>| -> Result<Vec<u32>, String> {
        let count = r.u32()? as usize;
        r.require(count, 4)?;
        (0..count).map(|_| r.u32()).collect()
    };
    let [_cooked, layers, _, _, tile, border] = r.words::<6>()?;
    let block = match format {
        Format::Dxt1 | Format::Bc4 => 8,
        Format::Dxt5 | Format::Bc5 | Format::Bc7 => 16,
        Format::Bgra | Format::Grey => return Err("a virtual texture of plain texels".into()),
    };
    if layers != 1 || tile == 0 || tile > 1024 || tile % 4 != 0 || border % 4 != 0 || border > tile {
        return Err(format!("a virtual texture of {layers} layers in tiles of {tile} and {border} texels"));
    }
    let bytes = list(r)?.last().copied().unwrap_or(0) as usize;
    let (inside, edge) = (tile as usize / 4, border as usize / 4);
    let row = inside + 2 * edge;
    if bytes != row * row * block {
        return Err(format!("a virtual texture's tile of {bytes} bytes"));
    }
    let [_, width, height] = r.words::<3>()?;
    let [chunk_of, base] = [list(r)?, list(r)?];
    let mut runs = Vec::new();
    for _ in 0..r.u32()? {
        r.take(12)?;
        runs.push(Runs { from: list(r)?, at: list(r)? });
    }
    // The tiles' places when they are packed, then the layer's format and the colour that stands for it.
    let packed = [list(r)?, list(r)?, list(r)?];
    if packed.iter().any(|l| !l.is_empty()) {
        return Err("a virtual texture with packed tiles".into());
    }
    crate::container::string(r)?;
    r.take(16)?;
    let mut chunks = Vec::new();
    for _ in 0..r.u32()? {
        // Its hash, its size, and how its one layer is packed.
        r.take(20 + 4 + 4 + 1 + 4)?;
        chunks.push(package.bulk(r)?);
    }
    let mut texture = Texture { width: 0, height: 0, format, levels: Vec::new(), raw: false };
    // The smallest level of whole tiles is read even where it is larger than asked for.
    let whole =
        |level: usize| [width, height].iter().all(|side| side >> level > 0 && (side >> level).is_multiple_of(tile));
    let last = (0..chunk_of.len()).take_while(|level| whole(*level)).last().unwrap_or(0);
    for (level, ((chunk, base), runs)) in chunk_of.iter().zip(&base).zip(&runs).enumerate() {
        let [width, height] = [width, height].map(|side| side >> level);
        // The levels smaller than a tile lie in a corner of one: they are not needed.
        if !whole(level) {
            break;
        }
        if width.max(height) > most && level < last {
            continue;
        }
        let Some(Some(chunk)) = chunks.get(*chunk as usize) else { continue };
        if width.max(height) > LARGEST {
            return Err(format!("a virtual texture's level of {width}x{height}"));
        }
        let across = (width / 4) as usize * block;
        let mut out = vec![0; format.level_bytes(width, height)];
        for (x, y) in (0..height / tile).flat_map(|y| (0..width / tile).map(move |x| (x, y))) {
            let address = address(x, y);
            let run =
                runs.from.partition_point(|from| *from <= address).checked_sub(1).ok_or("a tile without a run")?;
            let place = *runs.at.get(run).ok_or("a run without a place")?;
            if place == u32::MAX {
                continue;
            }
            let place = *base as usize + (place as usize + (address - runs.from[run]) as usize) * bytes;
            let data = chunk.get(place..place + bytes).ok_or("a tile outside its chunk")?;
            for line in 0..inside {
                let from = ((line + edge) * row + edge) * block;
                let to = (y as usize * inside + line) * across + x as usize * inside * block;
                out[to..to + inside * block].copy_from_slice(&data[from..from + inside * block]);
            }
        }
        if texture.levels.is_empty() {
            (texture.width, texture.height) = (width, height);
        }
        texture.levels.push(out);
    }
    if texture.levels.is_empty() {
        return Err("no level of it is installed".into());
    }
    Ok(texture)
}

impl Texture {
    /// The `.dds` of its levels as they are; `None` for formats a stage's textures cannot have, and for a texture without
    /// smaller levels, which would shimmer.
    pub fn dds(&self) -> Option<Vec<u8>> {
        if self.levels.len() == 1 && self.width.max(self.height) > 4 {
            return None;
        }
        let fourcc = match self.format {
            Format::Dxt1 => *b"DXT1",
            Format::Dxt5 => *b"DXT5",
            Format::Bc7 => *b"DX10",
            _ => return None,
        };
        let first = self.format.level_bytes(self.width, self.height);
        let count = self.levels.len() as u32;
        let mut out = rbr_image::dds_header(fourcc, self.width, self.height, first, count, count > 1);
        for (i, level) in self.levels.iter().enumerate() {
            let size = self.format.level_bytes((self.width >> i).max(1), (self.height >> i).max(1));
            out.extend(level.get(..size)?);
        }
        Some(out)
    }

    /// The light its values stand for.
    pub fn light(&self) -> [f32; 256] {
        crate::look::light(self.raw)
    }

    /// The largest level as RGBA8; BC4 and BC5 keep their channels in red and green.
    pub fn rgba(&self) -> Vec<u8> {
        let level = &self.levels[0][..self.format.level_bytes(self.width, self.height)];
        let blocks = |format| rbr_image::dds_level_rgba(format, level, self.width, self.height);
        match self.format {
            Format::Dxt1 => blocks(dds::Format::Dxt1),
            Format::Dxt5 => blocks(dds::Format::Dxt5),
            Format::Bc7 => blocks(dds::Format::Bc7),
            Format::Bgra => level.chunks_exact(4).flat_map(|t| [t[2], t[1], t[0], t[3]]).collect(),
            Format::Grey => level.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
            Format::Bc4 | Format::Bc5 => {
                let fourcc = if self.format == Format::Bc4 { *b"ATI1" } else { *b"ATI2" };
                let mut file = rbr_image::dds_header(fourcc, self.width, self.height, level.len(), 1, false);
                file.extend(level);
                rbr_image::decode(&file).map_or_else(Vec::new, |(_, _, rgba)| rgba)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{package, string, words, Install, Object, PLAIN};

    /// The texture `own` stands for behind its size, read whole, and that no damage to it is more than an error.
    fn read_and_damage(name: &str, own: &[u8], bulk: usize) -> Texture {
        let head = [&PLAIN[..], &words(&[0, 1, 1]), &[0; 32], &words(&[8, 8, 1]), &string("PF_DXT1")].concat();
        let data = [&head, own].concat();
        let file = package(&[Object { class: "Texture2D", outer: None, data: data.clone() }], &[bulk]);
        let install = Install::new(name);
        install.add("pakchunk0", &[("acr/Content/T.uasset", &file)]);
        let content = install.open();
        let package = Package::open(&content, "/Game/T").unwrap();
        rbr_formats::damage::never_panics(&data, &[0, 0x7f, 0xff], |b| {
            if let Ok(texture) = levels(&package, b, 2, 4096) {
                texture.rgba();
                texture.dds();
            }
        });
        read(&package, 4096).unwrap()
    }

    #[test]
    fn a_damaged_texture_is_an_error() {
        let texture = read_and_damage("texture", &[words(&[0, 1, 0]), vec![7; 32], words(&[8, 8, 1])].concat(), 32);
        assert_eq!((texture.width, texture.levels), (8, vec![vec![7; 32]]));
    }

    #[test]
    fn a_virtual_textures_tiles_are_put_together_without_their_borders() {
        // Two levels, of 8 and 4 texels, in tiles of one block with a block's border around it: a tile is its number,
        // its border 9.
        let list = |v: &[u32]| [words(&[v.len() as u32]), words(v)].concat();
        let tile = |n: u8| (0..9).flat_map(move |block| [if block == 4 { n } else { 9 }; 8]).collect::<Vec<u8>>();
        let run = || [words(&[0, 0, 0]), list(&[0]), list(&[0])].concat();
        let own = [
            words(&[0, 0, 1, 1, 1, 0, 0, 4, 4]),
            list(&[72]),
            words(&[0, 8, 8]),
            list(&[0, 0]),
            list(&[0, 4 * 72]),
            words(&[2]),
            run(),
            run(),
            words(&[0, 0, 0]),
            string("PF_DXT1"),
            words(&[0; 4]),
            words(&[1]),
            vec![0; 33],
            words(&[0]),
            (0..5).flat_map(tile).collect(),
        ];
        let texture = read_and_damage("virtual", &own.concat(), 5 * 72);
        let blocks = |level: &[u8]| level.chunks(8).map(|b| b[0]).collect::<Vec<_>>();
        assert_eq!(texture.levels.iter().map(|l| blocks(l)).collect::<Vec<_>>(), [vec![0, 1, 2, 3], vec![4]]);
    }
}
