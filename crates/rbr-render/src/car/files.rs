//! The car's files: diffuse textures by DOS path, shader files and the ini sections, resolved in the install.

use super::{CarReport, Error};
use crate::stage::{Image, StageTexture, TextureRef, TextureSet};
use rbr_formats::data::Data;
use rbr_formats::dds;
use rbr_formats::ini::{self, Section};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

/// The car's diffuse textures by DOS path. Each path is read once; a missing or unreadable one keeps
/// its key with no DDS, so the renderer draws it plain.
pub(super) struct Textures<'a> {
    data: &'a Data,
    keys: HashMap<String, TextureRef>,
    loaded: BTreeMap<TextureRef, StageTexture>,
}

impl<'a> Textures<'a> {
    pub(super) fn new(data: &'a Data) -> Self {
        Textures { data, keys: HashMap::new(), loaded: BTreeMap::new() }
    }

    pub(super) fn key(&mut self, dos_path: &str) -> TextureRef {
        if let Some(&key) = self.keys.get(dos_path) {
            return key;
        }
        let key = TextureRef { set: TextureSet::Car, index: self.keys.len() as u32 };
        self.keys.insert(dos_path.to_owned(), key);
        let image = resolve(self.data, dos_path)
            .ok()
            .and_then(|path| fs::read(path).ok())
            .and_then(|bytes| {
                // RSF cars' plain `A8R8G8B8` textures, with the mip chain they lack.
                let bytes = dds::to_rgba8(&bytes).unwrap_or(bytes);
                let bytes = dds::with_mips(&bytes).unwrap_or(bytes);
                // And the block-compressed ones (the 131 Grp4's 4096x4096 livery).
                let bytes = crate::upscale::with_block_mips(&bytes).unwrap_or(bytes);
                dds::parse(&bytes).is_ok().then_some(bytes)
            })
            .map(Image::Dds);
        let glow = image.as_ref().and_then(|_| glow_mask(self.data, dos_path));
        self.loaded.insert(key, StageTexture { request: dos_path.to_owned(), image, glow });
        key
    }

    /// A texture made by `make` (once per car) rather than read.
    pub(super) fn generated(&mut self, name: &str, make: impl FnOnce() -> Vec<u8>) -> TextureRef {
        if let Some(&key) = self.keys.get(name) {
            return key;
        }
        let key = TextureRef { set: TextureSet::Car, index: self.keys.len() as u32 };
        self.keys.insert(name.to_owned(), key);
        self.loaded.insert(key, StageTexture { request: name.to_owned(), image: Some(Image::Dds(make())), glow: None });
        key
    }

    /// Whether the texture at `key` has a glow mask.
    pub(super) fn glows(&self, key: TextureRef) -> bool {
        self.loaded.get(&key).is_some_and(|texture| texture.glow.is_some())
    }

    /// The texture at `key` lit from behind all over (once per texture): a copy whose glow mask is white.
    pub(super) fn backlit(&mut self, key: TextureRef) -> TextureRef {
        let Some(texture) = self.loaded.get(&key) else { return key };
        let name = format!("{} (lit)", texture.request);
        let mask = dds::rgba8_file(4, 4, &[255, 255, 255, 0].repeat(16));
        let lit = StageTexture { request: name.clone(), glow: Some(mask), ..texture.clone() };
        let next = TextureRef { set: TextureSet::Car, index: self.keys.len() as u32 };
        let key = *self.keys.entry(name).or_insert(next);
        self.loaded.entry(key).or_insert(lit);
        key
    }

    /// The colours of the texture at `key` at a low mip ([`Tones`]); `None` where it was not read.
    pub(super) fn tones(&self, key: TextureRef) -> Option<Tones> {
        let Some(Image::Dds(bytes)) = self.loaded.get(&key)?.image.as_ref() else { return None };
        let file = dds::parse(bytes).ok()?;
        let levels = file.levels();
        let level = levels.iter().find(|level| level.width.max(level.height) <= Tones::WIDEST).or(levels.last())?;
        // The block formats' levels under a block are stored as one block.
        let (width, height) = match file.format {
            dds::Format::Rgba8 => (level.width, level.height),
            _ => (level.width.max(4), level.height.max(4)),
        };
        let rgba = rbr_image::dds_level_rgba(file.format, level.data, width, height);
        Some(Tones { width: width as usize, height: height as usize, rgba })
    }

    pub(super) fn finish(self, report: &mut CarReport) -> BTreeMap<TextureRef, StageTexture> {
        report.missing_textures =
            self.loaded.values().filter(|t| t.image.is_none()).map(|t| t.request.clone()).collect();
        self.loaded
    }
}

/// A texture's colours at a low mip, to tell what a face shows (a wheel's rubber from its rim, `tyre::shell`).
pub(super) struct Tones {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

impl Tones {
    /// The widest level read, texels.
    const WIDEST: u32 = 256;

    /// The colour and alpha at `uv` (wrapped), sRGB, 0 to 1.
    pub(super) fn at(&self, uv: [f32; 2]) -> [f32; 4] {
        let texel = |x: f32, size: usize| ((x - x.floor()) * size as f32) as usize % size;
        let at = 4 * (texel(uv[1], self.height) * self.width + texel(uv[0], self.width));
        std::array::from_fn(|c| self.rgba.get(at + c).map_or(0.0, |byte| f32::from(*byte) / 255.0))
    }
}

/// The night emissive mask beside a texture (ours): `X_glow.dds` for `X.dds`, in the same folder.
fn glow_mask(data: &Data, dos_path: &str) -> Option<Vec<u8>> {
    let (stem, extension) = dos_path.rsplit_once('.')?;
    let bytes = fs::read(resolve(data, &format!("{stem}_glow.{extension}")).ok()?).ok()?;
    dds::parse(&bytes).is_ok().then_some(bytes)
}

/// The folder of a model path such as `Cars\xsara\xsara.sgc` (`xsara`).
pub(super) fn folder(dos_path: &str) -> Option<&str> {
    dos_path.split(['\\', '/']).filter(|c| !c.is_empty()).nth(1)
}

pub(super) fn resolve(data: &Data, dos_path: &str) -> Result<PathBuf, Error> {
    data.resolve(dos_path).ok_or_else(|| Error::Missing(dos_path.to_owned()))
}

pub(super) fn read_bytes(path: &Path) -> Result<Vec<u8>, Error> {
    fs::read(path).map_err(|source| Error::Io { path: path.to_owned(), source })
}

pub(super) fn read_ini(data: &Data, dos_path: &str) -> Result<Vec<Section>, Error> {
    let path = resolve(data, dos_path)?;
    let text = String::from_utf8_lossy(&read_bytes(&path)?).into_owned();
    ini::parse(&text).map_err(|e| Error::Ini { path, line: e.line, message: e.message })
}
