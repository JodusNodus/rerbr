//! Textures of a PSSG (`TEXTURE` nodes: DXT1, DXT5 or BC7 mip chains) and the library that finds the real one of a material's
//! reference among the files of a route.
//!
//! The files hold stubs (4x4 DXT1) for the textures that ship elsewhere: terrain lightmaps (`x_LM.tga` in `tracksplit`,
//! real as `x_LM_r0_day.tga` in `terrain_lm_<time>`) and object textures (`objectstextures`, real in `patchup_ot`).
use crate::install::Route;
use crate::pssg::{Node, Pssg};
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Dxt1,
    Dxt5,
    /// DiRT Rally 2.0's `BC7` and `BC7_srgb`: 16 bytes a block, kept as BC7 in the `.dds` (DX10 header).
    Bc7,
}

impl Format {
    /// Bytes of one mip level.
    fn level_bytes(self, width: u32, height: u32) -> usize {
        let blocks = (width as usize).div_ceil(4).max(1) * (height as usize).div_ceil(4).max(1);
        match self {
            Format::Dxt1 => blocks * 8,
            Format::Dxt5 | Format::Bc7 => blocks * 16,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Texture {
    /// As written in the file, `gre_ghy_ral_set1_06_d.tga`.
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub format: Format,
    /// Mip levels held in `data`, largest first, each `max(1, w >> i)` by `max(1, h >> i)` in 4x4 blocks.
    pub levels: u32,
    pub data: Vec<u8>,
}

impl Texture {
    /// A `TEXTURE` node; `None` for formats other than DXT1, DXT5 and BC7 (the `_srgb` tags included: the same blocks,
    /// DiRT Rally 2.0 writes them for colour textures) or damaged sizes.
    ///
    /// Non-square textures carry some bytes after the standard chain (127 blocks for 1024x512, 255 for 2048x1024: not a
    /// level, the levels before them decode as the downsampled base); they are left out.
    fn from_node(node: Node) -> Option<Texture> {
        Texture::from_slice(node, 0)
    }

    /// Image block `slice` of a texture node (a texture array has `arraySize` of them).
    fn from_slice(node: Node, slice: usize) -> Option<Texture> {
        let format = match node.str("texelFormat")? {
            "dxt1" | "dxt1_srgb" => Format::Dxt1,
            "dxt5" | "dxt5_srgb" => Format::Dxt5,
            "BC7" | "BC7_srgb" => Format::Bc7,
            _ => return None,
        };
        let (width, height) = (node.u32("width")?, node.u32("height")?);
        let stored = node
            .children()
            .filter(|c| c.name() == "TEXTUREIMAGEBLOCK")
            .nth(slice)?
            .child_payload("TEXTUREIMAGEBLOCKDATA");
        let (mut levels, mut size) = (0, 0);
        for i in 0..=node.u32("numberMipMapLevels")? {
            let next = size + format.level_bytes((width >> i).max(1), (height >> i).max(1));
            if next > stored.len() {
                break;
            }
            (levels, size) = (i + 1, next);
        }
        let name = node.id()?.to_owned();
        (levels > 0).then(|| Texture { name, width, height, format, levels, data: stored[..size].to_vec() })
    }

    /// The 4x4 stub that stands in for a texture shipped in another file.
    pub fn is_placeholder(&self) -> bool {
        self.width <= 4 && self.height <= 4
    }

    /// A DDS file of every level held.
    pub fn dds(&self) -> Vec<u8> {
        let mut out = b"DDS ".to_vec();
        let mips = self.levels > 1;
        let fourcc: &[u8; 4] = match self.format {
            Format::Dxt1 => b"DXT1",
            Format::Bc7 => b"DX10",
            _ => b"DXT5",
        };
        let flags = 0x1 | 0x2 | 0x4 | 0x1000 | 0x8_0000 | if mips { 0x2_0000 } else { 0 };
        let caps = 0x1000 | if mips { 0x8 | 0x40_0000 } else { 0 };
        let head: [u32; 31] = {
            let mut h = [0; 31];
            h[0] = 124;
            h[1] = flags;
            h[2] = self.height;
            h[3] = self.width;
            h[4] = self.format.level_bytes(self.width, self.height) as u32;
            h[6] = self.levels;
            h[18] = 32;
            h[19] = 0x4;
            h[20] = u32::from_le_bytes(*fourcc);
            h[26] = caps;
            h
        };
        out.extend(head.iter().flat_map(|v| v.to_le_bytes()));
        if self.format == Format::Bc7 {
            // DXGI_FORMAT_BC7_UNORM, a 2D texture, no flags, one in the array, alpha mode unknown.
            out.extend([98u32, 3, 0, 1, 0].iter().flat_map(|v| v.to_le_bytes()));
        }
        out.extend(&self.data);
        out
    }

    /// The base level as RGBA8.
    pub fn rgba(&self) -> Vec<u8> {
        let format = match self.format {
            Format::Dxt1 => texpresso::Format::Bc1,
            Format::Dxt5 => texpresso::Format::Bc3,
            Format::Bc7 => {
                let blocks = &self.data[..self.format.level_bytes(self.width, self.height)];
                return rbr_image::dds_level_rgba(rbr_formats::dds::Format::Bc7, blocks, self.width, self.height);
            }
        };
        let (w, h) = (self.width as usize, self.height as usize);
        let mut out = vec![0; w * h * 4];
        format.decompress(&self.data[..self.format.level_bytes(self.width, self.height)], w, h, &mut out);
        out
    }

    /// Whether this is the wireframe-car placeholder some DiRT Rally 2.0 `tracksplit.pssg` files carry under a skid
    /// diffuse's name (`skd_02_d.tga` on Spain 02 and USA 02, `skd_01_d.tga` on New Zealand): a green wireframe car
    /// on black, repeated to fill the texture (4 % of texels pure green; a real skid diffuse, grey or brown streaks,
    /// has none). The real skid textures ship in the area's `skids1/2/3.pssg` under the same names.
    pub fn is_wireframe_car(&self) -> bool {
        let rgba = self.rgba();
        let texels = (rgba.len() / 4).max(1) as f64;
        let green = rgba.chunks_exact(4).filter(|p| p[1] > 170 && p[0] < 110 && p[2] < 110).count() as f64;
        green / texels > 0.01
    }

    /// A normal map (`TNormalMap`) as the opaque `.dds` the renderer's bump reads: red x, green y along v (down the
    /// image), z rebuilt.
    ///
    /// DiRT Rally's DXT5nm (alpha is x, green y up the image, red 1, blue 0): the sign by integrating 44 terrain maps to
    /// heights, 35 correlate best with their diffuse (mortar and cracks low) with green up the image. DiRT Rally 2.0's
    /// terrain maps are plain RGB in BC7 (and DXT5 where blue is not 0), x, y, z: 45 of 49 of Greece's correlate best
    /// with green down the image, as they are. A DXT5nm is told by its red channel averaging near 1 and its blue near 0.
    pub fn normal_dds(&self) -> Vec<u8> {
        self.normal_dds_shifted([0., 0.])
    }

    /// [`Texture::normal_dds`] of the image rolled by `shift` texture units (wrapped), for a layer whose
    /// `Map<N>UVScaleAndOffset` offset the meshes' coordinates do not carry (see `shade::plan`).
    pub fn normal_dds_shifted(&self, shift: [f32; 2]) -> Vec<u8> {
        let mut rgba = if shift == [0., 0.] {
            self.rgba()
        } else {
            shift_wrap(&self.rgba(), self.width as usize, self.height as usize, shift)
        };
        let texels = (rgba.len() / 4).max(1) as u64;
        let mean = |k: usize| rgba.chunks_exact(4).map(|p| u64::from(p[k])).sum::<u64>() / texels;
        let nm = mean(0) > 240 && mean(2) < 16;
        if nm {
            rgba.chunks_exact_mut(4).for_each(|p| (p[0], p[1], p[2], p[3]) = (p[3], 255 - p[1], 255, 255));
        } else {
            rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        }
        rbr_image::encode(false, self.width, self.height, rgba)
    }

    /// A specular map (`TSpecularMap`: red the intensity) as a grey `.dds`, which the renderer's highlight takes
    /// per channel.
    pub fn specular_dds(&self) -> Vec<u8> {
        let mut rgba = self.rgba();
        rgba.chunks_exact_mut(4).for_each(|p| (p[1], p[2], p[3]) = (p[0], p[0], 255));
        rbr_image::encode(false, self.width, self.height, rgba)
    }
}

/// RGBA8 `pixels` of `width` by `height` rolled by `shift` texture units (wrapped, bilinear): texel `(x, y)` of the
/// result is the source at `(x + shift.0 * width, y + shift.1 * height)`, so sampling the result at a coordinate
/// reads the source at that coordinate plus the shift.
pub(crate) fn shift_wrap(pixels: &[u8], width: usize, height: usize, shift: [f32; 2]) -> Vec<u8> {
    let at = |x: usize, y: usize, k: usize| f32::from(pixels[((y % height) * width + x % width) * 4 + k]);
    let mut out = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        let sy = (y as f32 + shift[1] * height as f32).rem_euclid(height as f32);
        let (y0, fy) = (sy as usize, sy.fract());
        for x in 0..width {
            let sx = (x as f32 + shift[0] * width as f32).rem_euclid(width as f32);
            let (x0, fx) = (sx as usize, sx.fract());
            for k in 0..4 {
                let top = at(x0, y0, k) * (1. - fx) + at(x0 + 1, y0, k) * fx;
                let bottom = at(x0, y0 + 1, k) * (1. - fx) + at(x0 + 1, y0 + 1, k) * fx;
                out.push((top * (1. - fy) + bottom * fy).round() as u8);
            }
        }
    }
    out
}

/// The slices of the texture array `name` of the file (DiRT Rally 2.0's `terrain_array.fx` ground), each as a texture.
pub fn read_array(pssg: &Pssg, name: &str) -> Vec<Texture> {
    let Some(node) = pssg.find("TEXTURE").find(|n| n.id() == Some(name)) else { return Vec::new() };
    (0..node.u32("arraySize").unwrap_or(1) as usize).map_while(|k| Texture::from_slice(node, k)).collect()
}

/// Every texture of the file (copies its data; a [`Library`] decodes one at a time).
pub fn read(pssg: &Pssg) -> Vec<Texture> {
    pssg.find("TEXTURE").filter_map(Texture::from_node).collect()
}

struct File {
    pssg: Pssg,
    /// Lower-cased texture name -> name as written.
    names: HashMap<String, String>,
}

/// Finds the real texture of a material's reference for a route: loaded lazily, names matched ignoring case.
pub struct Library {
    route: Route,
    index: u32,
    time: String,
    files: HashMap<String, Option<File>>,
    cache: HashMap<String, Option<Rc<Texture>>>,
}

impl Library {
    /// `time` is the lightmap set of the route files: `day`, `day_alt`, `night`, `night_alt` (Finland also `wet`).
    pub fn new(route: &Route, time: &str) -> Library {
        Library {
            route: route.clone(),
            index: route.index,
            time: time.to_owned(),
            files: HashMap::new(),
            cache: HashMap::new(),
        }
    }

    pub fn day(route: &Route) -> Library {
        Library::new(route, "day")
    }

    /// The sponsor file standing for a pack (`sponsor_pack_a.pssg`, filled by the game at run time and not on disk):
    /// the pack's letter picks one of the installed sponsors, a quarter of the list apart and wrapping (Höljes has a
    /// pack `e`), so a stage shows real boards instead of `sponsor_fallback.pssg`'s green "FALLBACK".
    fn sponsor(&self, pack: &str) -> Option<String> {
        let letter = pack.strip_prefix("sponsor_pack_")?.chars().next()?;
        let mut names: Vec<String> = self
            .route
            .list_data("tracks/sponsors")
            .into_iter()
            .filter(|n| n.ends_with(".pssg") && n.starts_with("sponsor_") && !n.starts_with("sponsor_pack_"))
            .filter(|n| n != "sponsor_fallback.pssg")
            .collect();
        names.sort();
        if names.is_empty() {
            return None;
        }
        let pack = (letter as usize).checked_sub('a' as usize)?;
        let at = (pack * (names.len() / 4 + 1)).checked_rem(names.len())?;
        names.get(at).cloned()
    }

    fn file(&mut self, name: &str) -> Option<&File> {
        if !self.files.contains_key(name) {
            let bytes = self
                .route
                .read(name)
                .ok()
                .or_else(|| self.route.read_area(name).ok())
                .or_else(|| self.route.read_data(&format!("tracks/sponsors/{name}")));
            let file = bytes.and_then(|bytes| {
                let pssg = Pssg::parse(bytes).ok()?;
                let names =
                    pssg.find("TEXTURE").filter_map(|t| t.id()).map(|n| (n.to_lowercase(), n.to_owned())).collect();
                Some(File { pssg, names })
            });
            self.files.insert(name.to_owned(), file);
        }
        self.files[name].as_ref()
    }

    /// The texture a reference (`tracksplit.pssg#x.tga`, `#x.tga` or `x.tga`) draws: the real one wherever it is, else
    /// the placeholder, else `None`.
    ///
    /// `name@k` is slice `k` of a texture array (DiRT Rally 2.0's ground).
    pub fn get(&mut self, reference: &str) -> Option<Rc<Texture>> {
        let key = reference.to_lowercase();
        if let Some(hit) = self.cache.get(&key) {
            return hit.clone();
        }
        let found = self.resolve(&key);
        self.cache.insert(key, found.clone());
        found
    }

    fn resolve(&mut self, reference: &str) -> Option<Rc<Texture>> {
        let (listed, name) = reference.split_once('#').unwrap_or(("", reference));
        let (name, slice) = match name.rsplit_once('@') {
            Some((n, k)) if k.parse::<usize>().is_ok() => (n, k.parse().unwrap_or(0)),
            _ => (name, 0),
        };
        let stem = name.strip_suffix(".tga").unwrap_or(name);
        let lightmap = stem.ends_with("_lm");
        let lm = [format!("terrain_lm_{}.pssg", self.time), format!("buildings_lm_{}.pssg", self.time)];
        let mut files: Vec<String> = if lightmap { lm.to_vec() } else { Vec::new() };
        // A sponsor reference lists its pack and the fallback: `sponsor_pack_a.pssg|sponsor_fallback.pssg#board.tga`.
        for file in listed.split('|').filter(|f| !f.is_empty()) {
            files.push(self.sponsor(file).unwrap_or_else(|| file.to_owned()));
        }
        files.extend(
            [
                "route_patchup_ot.pssg",
                "patchup_ot.pssg",
                "tracksplit.pssg",
                // The area's skid textures (`skd_*.tga`): `tracksplit.pssg` embeds its own copies, but in some
                // DiRT Rally 2.0 areas its skid diffuse is a wireframe-car placeholder (see
                // `Texture::is_wireframe_car`); the real textures are in these packages, the three degradation
                // levels of `surface_deg.xml`. They hold nothing else, so their place in the search only ever
                // matters for skid names.
                "skids3.pssg",
                "skids2.pssg",
                "skids1.pssg",
                "treestextures.pssg",
                "route_objectstextures.pssg",
                "objectstextures.pssg",
            ]
            .map(String::from),
        );
        // The route's lightmap files also hold the `low_*` colour textures that are stubs in `tracksplit`.
        files.extend(lm.into_iter().filter(|_| !lightmap));
        // A skid diffuse found as the wireframe-car placeholder is only a last resort: keep looking (the skids
        // packages, below `tracksplit.pssg` in the search) for the real texture.
        let skid = stem.starts_with("skd_") || stem.starts_with("skid_");
        let (mut placeholder, mut car) = (None, None);
        for file in files {
            let wanted = {
                let (time, index) = (self.time.clone(), self.index);
                let Some(f) = self.file(&file) else { continue };
                let written = if lightmap && file.contains("_lm_") {
                    // `x_LM.tga` is `x_LM_r<n>_<time>.tga`, `n` the route's lightmap set (0 in every shipped route).
                    let (prefix, suffix) = (format!("{stem}_r"), format!("_{time}.tga"));
                    let mut named: Vec<&String> =
                        f.names.keys().filter(|k| k.starts_with(&prefix) && k.ends_with(&suffix)).collect();
                    named.sort_by_key(|k| !k.starts_with(&format!("{stem}_r{index}_")));
                    named.first().and_then(|k| f.names.get(*k))
                } else {
                    f.names.get(name)
                };
                written.and_then(|w| f.pssg.by_id(w)).and_then(|n| Texture::from_slice(n, slice))
            };
            match wanted {
                Some(t) if !t.is_placeholder() && skid && t.is_wireframe_car() => {
                    car = car.or(Some(Rc::new(t)));
                }
                Some(t) if !t.is_placeholder() => return Some(Rc::new(t)),
                Some(t) => placeholder = placeholder.or(Some(Rc::new(t))),
                None => {}
            }
        }
        placeholder.or(car)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::Install;
    use crate::material;

    fn texture(width: u32, height: u32, format: Format, levels: u32) -> Texture {
        let size: usize = (0..levels).map(|i| format.level_bytes((width >> i).max(1), (height >> i).max(1))).sum();
        Texture { name: "t.tga".into(), width, height, format, levels, data: vec![7; size] }
    }

    #[test]
    fn dds_header_and_chain() {
        let t = texture(8, 4, Format::Dxt5, 4);
        assert_eq!(t.data.len(), 2 * 16 + 16 + 16 + 16);
        let dds = t.dds();
        assert_eq!(&dds[..4], b"DDS ");
        let word = |i: usize| u32::from_le_bytes(dds[i..i + 4].try_into().unwrap());
        assert_eq!((word(12), word(16), word(20), word(28), word(84)), (4, 8, 32, 4, u32::from_le_bytes(*b"DXT5")));
        assert_eq!(dds.len(), 128 + t.data.len());
        assert!(!t.is_placeholder() && texture(4, 4, Format::Dxt1, 1).is_placeholder());
    }

    #[test]
    fn a_dxt5nm_normal_map_becomes_red_x_green_down() {
        // x in alpha (60), y up the image in green (200): red 60, green 255 - 200, opaque DXT1.
        let mut block = vec![0; 16];
        texpresso::Format::Bc3.compress(&[255, 200, 0, 60].repeat(16), 4, 4, texpresso::Params::default(), &mut block);
        let t = Texture { name: "n".into(), width: 4, height: 4, format: Format::Dxt5, levels: 1, data: block };
        let dds = t.normal_dds();
        assert_eq!(&dds[84..88], b"DXT1");
        let mut px = [0u8; 64];
        texpresso::Format::Bc1.decompress(&dds[128..136], 4, 4, &mut px);
        assert!(px[0].abs_diff(60) < 9 && px[1].abs_diff(55) < 9 && px[2] > 247 && px[3] == 255, "{:?}", &px[..4]);
        let grey = t.specular_dds();
        texpresso::Format::Bc1.decompress(&grey[128..136], 4, 4, &mut px);
        assert!(px[0].abs_diff(255) < 9 && px[0].abs_diff(px[1]) < 9 && px[0].abs_diff(px[2]) < 9);
    }

    #[test]
    fn a_wireframe_car_is_told_from_a_skid_diffuse() {
        // Green lines on black (the placeholder) against the grey streaks of a real skid diffuse.
        let mut wire = vec![0u8; 8 * 8 * 4];
        for p in wire.chunks_exact_mut(4) {
            p[3] = 255;
        }
        for k in (0..32).step_by(4) {
            wire[k * 4 + 1] = 255;
            wire[k * 4 + 3] = 255;
        }
        let mut block = vec![0; 64];
        texpresso::Format::Bc1.compress(&wire, 8, 8, texpresso::Params::default(), &mut block);
        let car = Texture { name: "c".into(), width: 8, height: 8, format: Format::Dxt1, levels: 1, data: block };
        assert!(car.is_wireframe_car(), "{:?}", &car.rgba()[..16]);
        let mut block = vec![0; 64];
        texpresso::Format::Bc1.compress(
            &[120, 115, 110, 255].repeat(64),
            8,
            8,
            texpresso::Params::default(),
            &mut block,
        );
        let skid = Texture { name: "s".into(), width: 8, height: 8, format: Format::Dxt1, levels: 1, data: block };
        assert!(!skid.is_wireframe_car());
    }

    #[test]
    fn a_shift_rolls_the_image_wrapped() {
        // One row of four texels with reds 0, 64, 128, 255: a quarter turn left brings 64 to the front.
        let px: Vec<u8> = [0u8, 64, 128, 255].iter().flat_map(|&r| [r, 0, 0, 255]).collect();
        let out = shift_wrap(&px, 4, 1, [0.25, 0.]);
        assert_eq!(out.iter().step_by(4).copied().collect::<Vec<_>>(), [64, 128, 255, 0]);
        assert_eq!(shift_wrap(&px, 4, 1, [0., 0.]), px);
    }

    #[test]
    fn a_bc7_texture_keeps_its_blocks_in_a_dx10_file_and_its_rgb_normal_reads_as_stored() {
        // 8x8 of one colour as BC7 (the encoder's file: 148-byte header, then the chain; level 0 is 4 blocks).
        let file = rbr_image::encode_bc7(false, 8, 8, [128, 140, 230, 255].repeat(64));
        let t = Texture {
            name: "n".into(),
            width: 8,
            height: 8,
            format: Format::Bc7,
            levels: 1,
            data: file[148..148 + 64].to_vec(),
        };
        let dds = t.dds();
        assert_eq!((&dds[84..88], dds.len()), (&b"DX10"[..], 148 + 64));
        assert_eq!(u32::from_le_bytes(dds[128..132].try_into().unwrap()), 98);
        let px = t.rgba();
        assert!(px[0].abs_diff(128) < 4 && px[1].abs_diff(140) < 4 && px[2].abs_diff(230) < 4 && px[3] == 255);
        // Plain RGB (mean red 128): not a DXT5nm, so green keeps its direction.
        let (_, _, normal) = rbr_image::decode(&t.normal_dds()).unwrap();
        assert!(normal[0].abs_diff(128) < 9 && normal[1].abs_diff(140) < 9, "{:?}", &normal[..4]);
    }

    #[test]
    fn rgba_decodes_a_block() {
        // One DXT1 block: both endpoints pure red (0xf800), all indices 0.
        let t = Texture {
            name: "r".into(),
            width: 4,
            height: 4,
            format: Format::Dxt1,
            levels: 1,
            data: vec![0, 0xf8, 0, 0xf8, 0, 0, 0, 0],
        };
        let px = t.rgba();
        assert_eq!(px.len(), 64);
        assert_eq!(&px[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn every_texture_of_the_sample_routes_resolves() {
        let Some(game) = std::env::var_os("RBR_DIRT_RALLY") else { return };
        let install = Install::at(std::path::Path::new(&game)).unwrap();
        for id in ["greece/ghymno_rally_01/route_0", "finland/ouninpohja_rally_01/route_0"] {
            let started = std::time::Instant::now();
            let route = install.route(id).unwrap();
            let mut library = Library::day(&route);
            let (mut total, mut placeholders, mut missing) = (0, Vec::new(), Vec::new());
            let mut files = vec![
                ("tracksplit.pssg", true),
                ("objects.pssg", true),
                ("trees.pssg", true),
                ("route_objects.pssg", false),
                ("routesplit.pssg", false),
            ];
            files.retain(|(name, area)| if *area { route.has_area(name) } else { route.has(name) });
            for (name, area) in files {
                let bytes = if area { route.read_area(name).unwrap() } else { route.read(name).unwrap() };
                for m in material::read(&Pssg::parse(bytes).unwrap()).values() {
                    for reference in m.textures.values() {
                        total += 1;
                        match library.get(reference) {
                            None => missing.push(reference.clone()),
                            Some(t) if t.is_placeholder() => placeholders.push(reference.clone()),
                            Some(_) => {}
                        }
                    }
                }
            }
            missing.sort();
            missing.dedup();
            placeholders.sort();
            placeholders.dedup();
            eprintln!(
                "{id}: {total} references, {} distinct placeholders {placeholders:?}, {} missing {missing:?}, {} ms",
                placeholders.len(),
                missing.len(),
                started.elapsed().as_millis()
            );
            // Sponsor packs are swapped in by the game at run time; the cubemap is not a `.tga` texture.
            missing.retain(|m| !m.starts_with("sponsor_") && !m.ends_with("default_cubemap.dds"));
            assert!(missing.is_empty() && placeholders.is_empty(), "{missing:?} {placeholders:?}");
        }
    }

    /// DiRT Rally 2.0's Greece route_0: every texture a drawn material names resolves to a real image that decodes.
    #[test]
    fn every_texture_of_the_dirt_rally_2_greece_route_resolves_and_decodes() {
        let Some(game) = std::env::var_os("RBR_DIRT_RALLY_2") else { return };
        let install = Install::at(std::path::Path::new(&game)).unwrap();
        let Some(route) = install.routes().into_iter().find(|r| r.id() == "greece/greece_rally_01/route_0") else {
            return;
        };
        let mut library = Library::day(&route);
        let (mut total, mut missing, mut placeholders) = (0, Vec::new(), Vec::new());
        let mut formats = std::collections::BTreeMap::<String, usize>::new();
        for (name, area) in [("routesplit.pssg", false), ("tracksplit.pssg", true)] {
            let bytes = if area { route.read_area(name).unwrap() } else { route.read(name).unwrap() };
            for m in material::read(&Pssg::parse(bytes).unwrap()).values() {
                for reference in m.textures.values() {
                    total += 1;
                    match library.get(reference) {
                        None => missing.push(reference.clone()),
                        Some(t) if t.is_placeholder() => placeholders.push(reference.clone()),
                        Some(t) => {
                            *formats.entry(format!("{:?}", t.format)).or_default() += 1;
                            if t.width.max(t.height) <= 1024 {
                                assert_eq!(t.rgba().len(), (t.width * t.height * 4) as usize, "{reference}");
                            }
                        }
                    }
                }
            }
        }
        missing.sort();
        missing.dedup();
        placeholders.sort();
        placeholders.dedup();
        eprintln!("DR2 Greece: {total} references {formats:?}, missing {missing:?}, placeholders {placeholders:?}");
        assert!(missing.is_empty() && placeholders.is_empty(), "{missing:?} {placeholders:?}");
    }
}
