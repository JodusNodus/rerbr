//! How a game material is drawn on a stage: the textures of its base layer, found by the names the game's master
//! materials give them, and where they lie. The names and what they are read as: `notes/acr.md`, "Materials".
use crate::content::Content;
use crate::ground::Ground;
use crate::layer::Layer;
use crate::material::{Blend, Material};
use crate::mixture::{self, Mixture};
use crate::package::Package;
use crate::texture::{self, Format, Texture};
use std::sync::Arc;

/// Where a texture lies on a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mapping {
    /// At the mesh's coordinates, times and plus these.
    Mesh { scale: [f32; 2], offset: [f32; 2] },
    /// At the mesh's second coordinates.
    Second { scale: [f32; 2], offset: [f32; 2] },
    /// On the ground's plan, once every so many metres.
    Plan(f32),
}

/// What a material makes of the light of its colour texture, as the game's shaders work it out (`notes/acr.md`,
/// "Colours").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    /// First the light is spread from this much under black to as much over white.
    pub spread: f32,
    pub saturation: f32,
    /// Its brightness and tint, before the power `contrast`.
    pub gain: [f32; 3],
    pub contrast: f32,
    /// What it is multiplied by last.
    pub intensity: f32,
}

/// Which of a material's colour controls lies where: the ground's and the roads' are brightness, saturation and
/// contrast, the props' saturation, brightness and contrast.
#[derive(Clone, Copy, PartialEq)]
enum Controls {
    Ground,
    Props,
}

impl Tone {
    const PLAIN: Tone = Tone { spread: 0., saturation: 1., gain: [1.; 3], contrast: 1., intensity: 1. };

    /// By the names of a ground's tint and of its controls.
    pub fn of(m: &Material, tint: &str, controls: &str) -> Tone {
        Tone::under(m, tint, controls, Controls::Ground, INTENSITY)
    }

    fn under(m: &Material, tint: &str, controls: &str, order: Controls, (name, or): (&str, f64)) -> Tone {
        let tint = m.colours.get(tint).copied().unwrap_or([1.; 4]);
        let [x, y, contrast, _] = m.colours.get(controls).copied().unwrap_or([1.; 4]);
        let (bright, saturation) = if order == Controls::Ground { (x, y) } else { (y, x) };
        Tone {
            saturation: saturation as f32,
            gain: std::array::from_fn(|k| (tint[k] * bright) as f32),
            contrast: contrast as f32,
            intensity: m.number(name, or) as f32,
            ..Tone::PLAIN
        }
    }

    /// The grass the game's masters dry: greyer and darker, by numbers those with grass have.
    pub fn dried(mut self, m: &Material) -> Tone {
        self.saturation *= 1. - m.number("GrassLighting_DesaturationDry", 0.) as f32;
        self.intensity *= m.number("GrassLighting_ColorDarkening", 1.) as f32;
        self
    }

    fn plain(&self) -> bool {
        let near = |a: f32, b: f32| (a - b).abs() < 0.03;
        let ones = [self.saturation, self.contrast].into_iter().chain(self.gain.map(|g| g * self.intensity));
        self.spread == 0. && ones.into_iter().all(|v| near(v, 1.))
    }

    fn on(&self, c: [f32; 3]) -> [f32; 3] {
        let c = c.map(|v| (v * (1. + 2. * self.spread) - self.spread).clamp(0., 1.));
        let grey = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        std::array::from_fn(|k| {
            let v = (grey + (c[k] - grey) * self.saturation).max(0.) * self.gain[k];
            self.intensity * if self.contrast == 1. { v } else { v.powf(self.contrast) }
        })
    }

    /// On the texels of a texture whose values stand for the light in `light`.
    pub fn apply(&self, light: &[f32; 256], rgba: &mut [u8]) {
        for p in rgba.chunks_exact_mut(4) {
            let c = self.on([p[0], p[1], p[2]].map(|v| light[v as usize]));
            (0..3).for_each(|k| p[k] = stored(c[k]));
        }
    }
}

/// The colour of plants whose own texture holds only their shading: the mean of `colour`, by the texture's red this much
/// about its middle.
#[derive(Clone, Debug)]
pub struct Hue {
    pub colour: Arc<str>,
    pub details: f32,
}

#[derive(Clone, Debug)]
pub struct Look {
    pub colour: Option<Arc<str>>,
    /// A texture of its own that holds the colour's alpha.
    pub opacity: Option<Arc<str>>,
    pub normal: Option<Arc<str>>,
    pub hue: Option<Hue>,
    pub tone: Tone,
    /// What is drawn without a colour texture.
    pub flat: [f32; 4],
    pub mapping: Mapping,
    /// The materials a terrain is laid out of, where it has more than its base.
    pub ground: Option<Ground>,
    /// The layers its vertices or a mask of its own mix.
    pub mixture: Option<Mixture>,
    pub transparent: bool,
    /// It is cut out where its alpha is under this, and has no half-clear parts.
    pub clip: Option<f32>,
    /// Its faces are not seen from behind: a wall to be seen from both sides has them twice.
    pub one_sided: bool,
    /// It needs its own shader to make sense: a card that shows the view of a tree its shader picks.
    pub hidden: bool,
    /// Water, which the renderer draws its own way.
    pub water: bool,
    /// A figure of the game's crowd, whose pose its shader gives it.
    pub person: bool,
    /// The master material, for the report.
    pub root: Arc<str>,
}

/// The parameters that hold the base colour, the first there is taken; past them, any whose name says colour.
const COLOURS: [&str; 6] =
    ["Material1Color", "Color_UDIM_1001", "Color", "BaseColor", "Layer01 - BaseColorMap", "Texture"];
const OPACITIES: [&str; 2] = ["OpacityMask", "Opacity"];
const NORMALS: [&str; 2] = ["Material1Normal", "Normal"];

/// The parameters of a road's, a rock's, a prop's or a plant's own material, by master: the first there is the one
/// drawn.
struct Own {
    colour: &'static str,
    normal: &'static str,
    tint: &'static str,
    controls: (&'static str, Controls),
    /// What the colour is multiplied by last, and by how much where the material does not say.
    intensity: (&'static str, f64),
    /// Its repeats over the mesh's coordinates, a number or a pair; none where the road's own tiling says.
    tile: Option<&'static str>,
    /// Whether it may be grass the game dries. The roads and rocks have the numbers of it too, for the terrain's grass.
    dries: bool,
}

const OWN: [Own; 7] = [
    // A road of three layers: the first is what the others are strewn on.
    Own {
        colour: "Layer1_BaseColor",
        normal: "Layer1_Normal",
        tint: "Layer1Color",
        controls: ("Layer1AlbedoControls", Controls::Ground),
        intensity: INTENSITY,
        tile: Some("Layer1Tile"),
        dries: false,
    },
    Own {
        colour: "Mat1_BaseColor(B)",
        normal: "Mat1_Normal(N)",
        tint: "Mat1_TintMult",
        controls: ("Mat1_AlbedoControls", Controls::Ground),
        intensity: INTENSITY,
        tile: Some("Mat1_UVTiling"),
        dries: false,
    },
    Own {
        colour: "Base_TexColor",
        normal: "Base_TexNormal",
        tint: "Base_Tint",
        controls: ("", Controls::Ground),
        intensity: INTENSITY,
        tile: None,
        dries: false,
    },
    // The props' common master, the one with holes, and the buildings' and the parked cars'.
    Own {
        colour: "Simple_BaseColor_Texture",
        normal: "Simple_Normal_Texture",
        tint: "Simple_BaseColorTintMultiply",
        controls: ("Simple_AlbedoControls", Controls::Props),
        intensity: PROPS,
        tile: None,
        dries: false,
    },
    Own {
        colour: "Texture Color/Opacity",
        normal: "Texture Normal",
        tint: "Simple_BaseColorTintMultiply",
        controls: ("Simple_AlbedoControls", Controls::Props),
        intensity: PROPS,
        tile: None,
        dries: false,
    },
    Own {
        colour: "Tex Color",
        normal: "Tex Normal",
        tint: "Color Mult",
        controls: ("AlbedoControls", Controls::Props),
        intensity: PROPS,
        tile: None,
        dries: false,
    },
    // The decals, and the trees and the grass, which have no such tint or controls but an intensity.
    Own {
        colour: "ColorOpacity",
        normal: "Normal",
        tint: "BaseColorMultiply",
        controls: ("AlbedoControls", Controls::Props),
        intensity: ("BaseColorIntensity", 1.),
        tile: None,
        dries: true,
    },
];

impl Own {
    fn tile(&self, m: &Material) -> Option<[f32; 2]> {
        let name = self.tile.filter(|n| m.colours.contains_key(*n) || m.numbers.contains_key(*n))?;
        Some(mixture::pair(m, name))
    }
}

/// What the ground's and the roads' colours are multiplied by besides their tints, and the masters' own value of it.
const INTENSITY: (&str, f64) = ("BaseColorIntensity", 2.);
/// The same for the props.
const PROPS: (&str, f64) = ("Global_ColorIntensity", 1.5);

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
        let mixture = Mixture::of(m);
        let tiling = number("BaseTiling", 1.) * number("Tiling", 1.);
        let mapping = if let Some(mixture) = &mixture {
            mixture.mapping()
        } else if let Some(ground) = &ground {
            // Its masks lie on the plan turned half round.
            Mapping::Plan(-ground.size as f32)
        } else if let Some(base) = &base {
            Mapping::Plan(1. / base.repeat[0])
        } else if let Some(tile) = own.and_then(|own| own.tile(m)) {
            Mapping::Mesh { scale: tile, offset: [0.; 2] }
        } else if m.switch("UseWSPlanarUV", false) {
            Mapping::Plan(mixture::PLANAR as f32 / tiling.max(0.01))
        } else {
            Mapping::Mesh {
                // A far tree's card shows one of the trees its picture has beside each other: here the first.
                scale: [number("Simple_Tile_U", 1.) / number("VerticalTiles", 1.).max(1.), number("Simple_Tile_V", 1.)]
                    .map(|n| n * tiling),
                offset: ["Simple_Offset_U", "Simple_Offset_V"].map(|n| number(n, 0.)),
            }
        };
        let tone = base.map(|b| b.tone).or(own.map(|own| {
            let tone = Tone::under(m, own.tint, own.controls.0, own.controls.1, own.intensity);
            let tone = if own.dries { tone.dried(m) } else { tone };
            let [r, g, b, _] = m.colours.get("Color Modulate").copied().unwrap_or([1.; 4]);
            let grass = number("Color Intensity", 1.);
            let gain = [r, g, b].map(|v| v as f32 * grass);
            let spread = number("BaseContrast", 0.);
            Tone { spread, gain: std::array::from_fn(|k| tone.gain[k] * gain[k]), ..tone }
        }));
        let tint = m.colours.iter().find(|(n, _)| n.contains("Color") || n.contains("Tint"));
        Look {
            colour: own.and_then(|own| m.texture(own.colour)).cloned().or(first(&COLOURS)).or_else(|| any().cloned()),
            opacity: first(&OPACITIES),
            normal: own.map_or_else(|| first(&NORMALS), |own| m.texture(own.normal).cloned()),
            hue: m
                .textures
                .get("ColorVariation")
                .filter(|_| m.switch("Use Color Variation", true))
                .map(|colour| Hue { colour: colour.clone(), details: number("Color Details Intensity", 1.) }),
            tone: tone.unwrap_or(Tone::PLAIN),
            flat: tint.map_or([0.5, 0.5, 0.5, 1.], |(_, c)| [c[0] as f32, c[1] as f32, c[2] as f32, 1.]),
            mapping,
            ground,
            mixture,
            transparent: m.blend != Blend::Opaque,
            clip: (m.blend == Blend::Masked).then_some(m.clip as f32),
            one_sided: !m.two_sided,
            hidden: m.root.ends_with("/M_Impostor"),
            // The game's sea is a plain material with a shader of its own.
            water: m.water || m.root.ends_with("/M_Water"),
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
        let hue = match &self.hue {
            Some(hue) => {
                let colour = texture::read(&Package::open(content, &hue.colour)?, 64)?;
                Some((mean(&colour.light(), &colour.rgba()), hue.details))
            }
            None => None,
        };
        let plain = self.tone.plain() && hue.is_none() && !texture.raw;
        if let Some(dds) = texture.dds().filter(|_| plain && mask.is_none() && self.clip.is_none()) {
            return Ok(Some(dds));
        }
        let mut rgba = texture.rgba();
        let light = texture.light();
        if let Some((mean, details)) = hue {
            for p in rgba.chunks_exact_mut(4) {
                let shade = (1. + (light[p[0] as usize] - 0.5) * details).max(0.);
                let c = self.tone.on(mean.map(|v| v * shade));
                (0..3).for_each(|k| p[k] = stored(c[k]));
            }
        } else if !plain {
            self.tone.apply(&light, &mut rgba);
        }
        if let Some(mask) = mask {
            set_alpha(&mut rgba, texture.width, &mask, |texel| texel[0]);
        }
        if let Some(clip) = self.clip {
            rgba.chunks_exact_mut(4).for_each(|p| p[3] = cut(p[3], clip));
            return Ok(Some(rbr_image::encode_cut(texture.width, texture.height, rgba)));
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

/// The alpha of a texel of a material cut out under `clip`, for a renderer that cuts at half: a steep edge there. With the
/// texture's own soft one the renderer takes leaves for glass, which has no depth, and draws the haze of what is behind
/// them over them.
fn cut(alpha: u8, clip: f32) -> u8 {
    const STEEP: f32 = 8.;
    ((f32::from(alpha) / 255. - clip) * STEEP + 0.5).mul_add(255., 0.5).clamp(0., 255.) as u8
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

/// The alpha of a picture `width` wide out of the texels of another that covers the same.
pub fn set_alpha(rgba: &mut [u8], width: u32, from: &Texture, value: impl Fn(&[u8]) -> u8) {
    let height = rgba.len() as u32 / 4 / width.max(1);
    let texels = from.rgba();
    for (i, texel) in rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i as u32 % width, i as u32 / width);
        let at = (y * from.height / height * from.width + x * from.width / width) as usize;
        texel[3] = value(&texels[at * 4..][..4]);
    }
}

/// The mean light of the texels that are seen, whose values stand for the light in `light`.
pub fn mean(light: &[f32; 256], rgba: &[u8]) -> [f32; 3] {
    let (mut sum, mut n) = ([0f64; 3], 0.);
    for p in rgba.chunks_exact(4).filter(|p| p[3] > 127) {
        (0..3).for_each(|k| sum[k] += f64::from(light[p[k] as usize]));
        n += 1.;
    }
    sum.map(|s| (s / f64::max(n, 1.)) as f32)
}

/// The light each value of a texture stands for: as a colour is stored, or itself in a `raw` one.
pub fn light(raw: bool) -> [f32; 256] {
    std::array::from_fn(|v| (v as f32 / 255.).powf(if raw { 1. } else { 2.2 }))
}

/// The value a colour of this light is stored as.
pub fn stored(v: f32) -> u8 {
    (v.clamp(0., 1.).powf(1. / 2.2) * 255.).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_power_of_a_ground_layer_comes_after_its_brightness() {
        // Grass of the snow stage: eight times as bright at a power of two is far lighter than its texture; the power
        // first would leave it darker.
        let tone = Tone { gain: [8.; 3], saturation: 0.2, contrast: 2., ..Tone::PLAIN };
        let [r, g, b] = tone.on([0.06, 0.05, 0.02]);
        assert!((0.13..0.18).contains(&g) && r > g && g > b, "{r} {g} {b}");
    }

    #[test]
    fn a_props_controls_are_saturation_first_and_a_grounds_brightness() {
        let mut m = Material::default();
        m.colours.insert("Simple_BaseColorTintMultiply".into(), [1., 0.5, 0., 1.]);
        for controls in ["Simple_AlbedoControls", "Material1AlbedoControls"] {
            m.colours.insert(controls.into(), [0., 0.75, 0.9, 0.]);
        }
        for colour in ["Simple_BaseColor_Texture", "Material1Color"] {
            let mut m = m.clone();
            m.textures.insert(colour.into(), "/Game/Stone".into());
            let tone = Look::of(&m).tone;
            let props = colour.starts_with("Simple");
            let (gain, saturation) = if props { ([0.75, 0.375, 0.], 0.) } else { ([0.; 3], 0.75) };
            assert_eq!((tone.gain, tone.saturation, tone.contrast), (gain, saturation, 0.9), "{colour}");
        }
    }

    #[test]
    fn leaves_with_a_soft_edge_are_cut_out() {
        use rbr_btb::scene::{alpha, Alpha};
        // A leaf that thins out over most of its card.
        let soft = |x: i32, y: i32| (255. - 4. * f64::from(x * x + y * y).sqrt()).max(0.) as u8;
        let card = |value: &dyn Fn(u8) -> u8| -> Vec<u8> {
            let texels = (-64..64).flat_map(|y| (-64..64).map(move |x| [90, 120, 40, soft(x, y)]));
            let rgba = texels.flat_map(|[r, g, b, a]| [r, g, b, value(a)]).collect();
            rgba
        };
        assert_eq!(alpha(&rbr_image::encode(true, 128, 128, card(&|a| a))), Alpha::Translucent);
        assert_eq!(alpha(&rbr_image::encode_cut(128, 128, card(&|a| cut(a, 0.3333)))), Alpha::Cutout);
        // The bark, in the same master, is solid.
        assert_eq!(alpha(&rbr_image::encode_cut(128, 128, card(&|_| 255))), Alpha::Opaque);
        // Kept where the game keeps it.
        assert!(cut(86, 0.3333) > 127 && cut(84, 0.3333) < 128);
    }

    #[test]
    fn grass_is_dried_and_trees_and_roads_are_not() {
        let mut m = Material::default();
        m.textures.insert("ColorOpacity".into(), "/Game/Leaves".into());
        m.numbers.insert("BaseColorIntensity".into(), 2.);
        let tree = Look::of(&m).tone;
        assert_eq!(tree, Tone { intensity: 2., ..Tone::PLAIN });
        for (name, value) in
            [("GrassLighting_DesaturationDry", 0.25), ("GrassLighting_ColorDarkening", 0.5), ("Color Intensity", 3.)]
        {
            m.numbers.insert(name.into(), value);
        }
        let grass = Look::of(&m).tone;
        assert_eq!(grass, Tone { saturation: 0.75, gain: [3.; 3], intensity: 1., ..Tone::PLAIN });
        m.textures.insert("Base_TexColor".into(), "/Game/Asphalt".into());
        let road = Look::of(&m).tone;
        assert_eq!((road.saturation, road.intensity), (1., 2.));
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
