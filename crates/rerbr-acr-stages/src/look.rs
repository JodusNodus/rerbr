//! How a game material is drawn on a stage: the textures of its base layer, found by the names the game's master
//! materials give them, and where they lie. The names and what they are read as: `notes/acr.md`, "Materials".
use crate::content::Content;
use crate::ground::{Ground, Layer};
use crate::material::{Blend, Material};
use crate::package::Package;
use crate::texture::{self, Format};
use std::sync::Arc;

/// Where a texture lies on a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mapping {
    /// At the mesh's coordinates, times and plus these.
    Mesh { scale: [f32; 2], offset: [f32; 2] },
    /// On the ground's plan, once every so many metres.
    Plan(f32),
}

/// What a material makes of its colour texture: the masters' colour controls. Of the orders and formulas they could stand
/// for, this is the one that leaves every layer of the game's stages a colour ground can have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub gain: [f32; 3],
    pub saturation: f32,
    /// The power the light is raised to, before the gain.
    pub contrast: f32,
}

impl Tone {
    const PLAIN: Tone = Tone { gain: [1.; 3], saturation: 1., contrast: 1. };

    /// By the names of a material's tint and of its controls: brightness, saturation and contrast.
    pub fn of(m: &Material, tint: &str, controls: &str) -> Tone {
        Tone::under(m, tint, controls, INTENSITY)
    }

    fn under(m: &Material, tint: &str, controls: &str, (name, or): (&str, f64)) -> Tone {
        let tint = m.colours.get(tint).copied().unwrap_or([1.; 4]);
        let [bright, saturation, contrast, _] = m.colours.get(controls).copied().unwrap_or([1.; 4]);
        let gain = bright * m.number(name, or);
        let gain = std::array::from_fn(|k| (tint[k] * gain) as f32);
        Tone { gain, saturation: saturation as f32, contrast: contrast as f32 }
    }

    fn plain(&self) -> bool {
        self.gain.iter().chain([&self.saturation, &self.contrast]).all(|v| (v - 1.).abs() < 0.03)
    }

    pub fn apply(&self, rgba: &mut [u8]) {
        if self.gain == [0.; 3] {
            rgba.chunks_exact_mut(4).for_each(|p| p[..3].fill(stored(GLOSS)));
            return;
        }
        let light: [f32; 256] = std::array::from_fn(|v| linear(v as f32));
        for p in rgba.chunks_exact_mut(4) {
            let c = [p[0], p[1], p[2]].map(|v| light[v as usize]);
            let grey = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            for k in 0..3 {
                let v = (grey + (c[k] - grey) * self.saturation).max(0.);
                p[k] = stored(if self.contrast == 1. { v } else { v.powf(self.contrast) } * self.gain[k]);
            }
        }
    }

    pub fn bits(&self) -> [u32; 5] {
        let [r, g, b] = self.gain;
        [r, g, b, self.saturation, self.contrast].map(f32::to_bits)
    }
}

/// The light a surface without a colour throws back by its gloss alone, which the renderer's props have none of: Wales'
/// stones have a brightness of 0 and are dark grey in the game's pictures.
const GLOSS: f32 = 0.04;

#[derive(Clone, Debug)]
pub struct Look {
    pub colour: Option<Arc<str>>,
    /// A texture of its own that holds the colour's alpha.
    pub opacity: Option<Arc<str>>,
    pub normal: Option<Arc<str>>,
    /// The plants' colour, for those whose own texture is grey: it holds only their shading.
    pub hue: Option<Arc<str>>,
    pub tone: Tone,
    /// What is drawn without a colour texture.
    pub flat: [f32; 4],
    pub mapping: Mapping,
    /// The materials a terrain is laid out of, where it has more than its base.
    pub ground: Option<Ground>,
    pub transparent: bool,
    /// Its faces are not seen from behind: a wall to be seen from both sides has them twice.
    pub one_sided: bool,
    /// It needs its own shader to make sense: a card that shows the view of a tree its shader picks.
    pub hidden: bool,
    /// A figure of the game's crowd, whose pose its shader gives it.
    pub person: bool,
    /// The master material, for the report.
    pub root: Arc<str>,
}

/// The parameters that hold the base colour, the first there is taken; past them, any whose name says colour.
const COLOURS: [&str; 8] = [
    "ColorOpacity",
    "Material1Color",
    "Texture Color/Opacity",
    "Color_UDIM_1001",
    "Color",
    "BaseColor",
    "Layer01 - BaseColorMap",
    "Texture",
];
const OPACITIES: [&str; 2] = ["OpacityMask", "Opacity"];
const NORMALS: [&str; 3] = ["Material1Normal", "Texture Normal", "Normal"];

/// The parameters of a road's, a rock's or a prop's own material, by master: the first there is the one drawn.
struct Own {
    colour: &'static str,
    normal: &'static str,
    tint: &'static str,
    controls: &'static str,
    /// What the colour is multiplied by besides, and by how much where the material does not say.
    intensity: (&'static str, f64),
    /// Its repeats over the mesh's coordinates, a number or a pair; none where the road's own tiling says.
    tile: Option<&'static str>,
}

const OWN: [Own; 5] = [
    // A road of three layers: the first is what the others are strewn on.
    Own {
        colour: "Layer1_BaseColor",
        normal: "Layer1_Normal",
        tint: "Layer1Color",
        controls: "Layer1AlbedoControls",
        intensity: INTENSITY,
        tile: Some("Layer1Tile"),
    },
    Own {
        colour: "Mat1_BaseColor(B)",
        normal: "Mat1_Normal(N)",
        tint: "Mat1_TintMult",
        controls: "Mat1_AlbedoControls",
        intensity: INTENSITY,
        tile: Some("Mat1_UVTiling"),
    },
    Own {
        colour: "Base_TexColor",
        normal: "Base_TexNormal",
        tint: "Base_Tint",
        controls: "Base_AlbedoControls",
        intensity: INTENSITY,
        tile: None,
    },
    // The props' common master, and the buildings' and the parked cars'.
    Own {
        colour: "Simple_BaseColor_Texture",
        normal: "Simple_Normal_Texture",
        tint: "Simple_BaseColorTintMultiply",
        controls: "Simple_AlbedoControls",
        intensity: PROPS,
        tile: None,
    },
    Own { colour: "Tex Color", normal: "Tex Normal", tint: "Color Mult", controls: "", intensity: PROPS, tile: None },
];

impl Own {
    fn tile(&self, m: &Material) -> Option<[f32; 2]> {
        let name = self.tile?;
        let pair = m.colours.get(name).map(|c| [c[0] as f32, c[1] as f32]);
        pair.or_else(|| m.numbers.get(name).map(|n| [*n as f32; 2]))
    }
}

/// The masters of the roads repeat a texture every this many metres, over their tiling, where they lay it on the plan: a
/// verge that tiles the same grass as its terrain, once every 3 m, does so at 1.3333.
const PLANAR: f64 = 4.;
/// What the ground's and the roads' colours are multiplied by besides their tints. The 2 where a master does not say is a
/// guess: the masters that say have it.
const INTENSITY: (&str, f64) = ("BaseColorIntensity", 2.);
/// The same for the props.
const PROPS: (&str, f64) = ("Global_ColorIntensity", 1.);
/// A texture whose channels lie no farther apart than this on average is grey.
const GREY: f64 = 6.;

/// The largest sides of the textures kept, texels: a stage's textures all lie in the graphics memory.
const GROUND_SIDE: u32 = 2048;
pub const PROP_SIDE: u32 = 1024;
const NORMAL_SIDE: u32 = 512;

impl Look {
    pub fn of(m: &Material) -> Look {
        let first = |names: &[&str]| names.iter().find_map(|n| m.texture(n)).cloned();
        let any = || m.textures.keys().filter(|n| n.to_lowercase().contains("color")).find_map(|n| m.texture(n));
        let number = |name: &str, or: f64| m.number(name, or) as f32;
        // A road and a rock carry the materials of the terrain they meet besides their own.
        let own = OWN.iter().find(|own| m.texture(own.colour).is_some());
        let base = if own.is_none() { Layer::of(m, 1) } else { None };
        let ground = if own.is_none() { Ground::of(m) } else { None };
        let tiling = number("BaseTiling", 1.) * number("Tiling", 1.);
        let mapping = if let Some(ground) = &ground {
            // Its masks lie on the plan turned half round.
            Mapping::Plan(-ground.size as f32)
        } else if let Some(base) = &base {
            Mapping::Plan(base.size as f32)
        } else if let Some(tile) = own.and_then(|own| own.tile(m)) {
            Mapping::Mesh { scale: tile, offset: [0.; 2] }
        } else if m.switch("UseWSPlanarUV", false) {
            Mapping::Plan(PLANAR as f32 / tiling.max(0.01))
        } else {
            Mapping::Mesh {
                // A far tree's card shows one of the trees its picture has beside each other: here the first.
                scale: [number("Simple_Tile_U", 1.) / number("VerticalTiles", 1.).max(1.), number("Simple_Tile_V", 1.)]
                    .map(|n| n * tiling),
                offset: ["Simple_Offset_U", "Simple_Offset_V"].map(|n| number(n, 0.)),
            }
        };
        let tone = base.map(|b| b.tone).or(own.map(|own| Tone::under(m, own.tint, own.controls, own.intensity)));
        let tint = m.colours.iter().find(|(n, _)| n.contains("Color") || n.contains("Tint"));
        Look {
            colour: own.and_then(|own| m.texture(own.colour)).cloned().or(first(&COLOURS)).or_else(|| any().cloned()),
            opacity: first(&OPACITIES),
            normal: own.map_or_else(|| first(&NORMALS), |own| m.texture(own.normal).cloned()),
            hue: m.texture("ColorVariation").cloned(),
            tone: tone.unwrap_or(Tone::PLAIN),
            flat: tint.map_or([0.5, 0.5, 0.5, 1.], |(_, c)| [c[0] as f32, c[1] as f32, c[2] as f32, 1.]),
            mapping,
            ground,
            transparent: m.blend != Blend::Opaque,
            one_sided: !m.two_sided,
            hidden: m.root.ends_with("/M_Impostor"),
            person: m.root.ends_with("/M_MASTER_Character"),
            root: m.root.clone(),
        }
    }

    /// Whether it is laid over ground and roads, whose textures are seen from nearest.
    fn wide(&self) -> bool {
        matches!(self.mapping, Mapping::Plan(_)) || self.root.contains("Asphalt") || self.root.contains("Road")
    }

    /// The colour's `.dds`, with the opacity in its alpha.
    pub fn dds(&self, content: &Content) -> Result<Option<Vec<u8>>, String> {
        let Some(colour) = &self.colour else { return Ok(None) };
        let side = if self.wide() { GROUND_SIDE } else { PROP_SIDE };
        let texture = texture::read(&Package::open(content, colour)?, side)?;
        let mask = match self.opacity.as_ref().filter(|_| self.transparent) {
            Some(opacity) => Some(texture::read(&Package::open(content, opacity)?, side)?),
            None => None,
        };
        let mut tone = self.tone;
        if let Some(hue) = &self.hue {
            let (rgb, apart) = mean(&texture.rgba());
            if apart < GREY {
                let (hue, _) = mean(&texture::read(&Package::open(content, hue)?, 64)?.rgba());
                tone.gain = std::array::from_fn(|k| linear(hue[k]) / linear(rgb[k]).max(1e-3));
            }
        }
        if let Some(dds) = texture.dds().filter(|_| tone.plain() && mask.is_none()) {
            return Ok(Some(dds));
        }
        let mut rgba = texture.rgba();
        if !tone.plain() {
            tone.apply(&mut rgba);
        }
        if let Some(mask) = mask {
            let alpha = mask.rgba();
            for (i, texel) in rgba.chunks_exact_mut(4).enumerate() {
                let (x, y) = (i as u32 % texture.width, i as u32 / texture.width);
                let at = (y * mask.height / texture.height * mask.width + x * mask.width / texture.width) as usize;
                texel[3] = alpha[at * 4];
            }
        }
        Ok(Some(rbr_image::encode(self.transparent, texture.width, texture.height, rgba)))
    }

    /// The normal map's `.dds`, red and green x and y, green down the image as the game's; `None` for none or a flat one.
    pub fn normal_dds(&self, content: &Content) -> Result<Option<Vec<u8>>, String> {
        match self.normal.as_ref().filter(|_| !self.transparent) {
            Some(normal) => bumps(content, normal),
            None => Ok(None),
        }
    }
}

/// A normal map's `.dds`, red and green x and y; `None` for a flat one.
pub fn bumps(content: &Content, path: &str) -> Result<Option<Vec<u8>>, String> {
    let texture = texture::read(&Package::open(content, path)?, NORMAL_SIDE)?;
    if texture.width < 16 || texture.format == Format::Grey {
        return Ok(None);
    }
    let mut rgba = texture.rgba();
    rgba.chunks_exact_mut(4).for_each(|p| (p[2], p[3]) = (255, 255));
    Ok(Some(rbr_image::encode(false, texture.width, texture.height, rgba)))
}

/// The mean of the texels that are seen, 0 to 255, and how far apart their channels lie.
pub fn mean(rgba: &[u8]) -> ([f32; 3], f64) {
    let (mut sum, mut apart, mut n) = ([0f64; 3], 0., 0.);
    for p in rgba.chunks_exact(4).filter(|p| p[3] > 127) {
        let rgb = [p[0], p[1], p[2]].map(f64::from);
        (0..3).for_each(|k| sum[k] += rgb[k]);
        apart += rgb.iter().copied().fold(0., f64::max) - rgb.iter().copied().fold(255., f64::min);
        n += 1.;
    }
    let n = f64::max(n, 1.);
    (sum.map(|s| (s / n) as f32), apart / n)
}

/// The light a stored value (sRGB, 0 to 255) stands for, and back.
pub fn linear(v: f32) -> f32 {
    (v / 255.).powf(2.2)
}

pub fn stored(v: f32) -> u8 {
    (v.clamp(0., 1.).powf(1. / 2.2) * 255.).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_brightened_layer_of_high_contrast_stays_under_white() {
        // Grass of the snow stage: eight times as bright at a power of two is dark grass, not white.
        let mut texel = [90, 82, 40, 255];
        Tone { gain: [8.; 3], saturation: 0.2, contrast: 2. }.apply(&mut texel);
        assert!(texel[..3].iter().all(|v| (40..120).contains(v)) && texel[3] == 255, "{texel:?}");
    }

    #[test]
    fn a_props_colour_has_its_masters_tint_and_intensity() {
        let mut m = Material::default();
        m.textures.insert("Simple_BaseColor_Texture".into(), "/Game/Leaves".into());
        m.numbers.insert("Global_ColorIntensity".into(), 1.5);
        m.colours.insert("Simple_BaseColorTintMultiply".into(), [1., 0.5, 0., 1.]);
        m.colours.insert("Simple_AlbedoControls".into(), [2., 4., 0.9, 0.]);
        let tone = Look::of(&m).tone;
        assert_eq!((tone.gain, tone.saturation, tone.contrast), ([3., 1.5, 0.], 4., 0.9));
    }

    #[test]
    fn a_rock_is_drawn_with_its_own_material_not_the_soil_at_its_foot() {
        let mut m = Material::default();
        for (name, texture) in [("Material1Color", "/Game/Soil"), ("Mat1_BaseColor(B)", "/Game/Rock")] {
            m.textures.insert(name.into(), texture.into());
        }
        m.numbers.insert("Mat1_UVTiling".into(), 6.);
        let look = Look::of(&m);
        assert_eq!(look.colour.as_deref(), Some("/Game/Rock"));
        assert_eq!(look.mapping, Mapping::Mesh { scale: [6.; 2], offset: [0.; 2] });
    }
}
