//! The layered ground of the game's terrain master: nine materials, the first the base and the others laid over it in
//! order by the channels of two masks. The renderer sums four by one mask (`rbr_btb::scene::Layers`): a tile keeps the
//! four that cover most of it. The parameters and their evidence: `notes/acr.md`, "Materials".
use crate::content::Content;
use crate::layer::{Detail, Details, Height, Layer, Step};
use crate::look::stored;
use crate::material::Material;
use crate::package::Package;
use crate::texture;
use rbr_btb_writer::convert::Layers;
use std::sync::Arc;

/// The materials a terrain has at most: the base and the eight channels of the two masks.
const MOST: usize = 9;
const MASKS: [&str; 2] = ["MasksA (T2d)", "MasksB (T2d)"];
/// The metres of the plan a terrain's masks cover, and how many where the material does not say: the game's own stages'.
const SIZE: (&str, f64) = ("TileSize(meters) (S)", 350.);
/// The ground a mask's texel covers at least, metres: finer ones are not kept.
const TEXEL: f64 = 0.4;
const MASK_SIDE: u32 = 2048;
/// The side of the picture of a tile that stands for its layers where only a mean colour is asked for, texels.
const BAKE_SIDE: u32 = 256;

/// A terrain material's layers, the base first, each other with its mask and channel.
#[derive(Clone, Debug)]
pub struct Ground {
    /// The metres its masks cover.
    pub size: f64,
    base: Layer,
    over: Vec<(usize, usize, Layer)>,
    masks: [Option<Arc<str>>; 2],
}

/// How much of each layer shows where the masks hold `over`, in the layers' order: each covers those before it, and the
/// base shows where they leave some.
fn shares(over: &[f32], out: &mut [f32]) {
    let mut left = 1.;
    for (w, mask) in out[1..].iter_mut().zip(over).rev() {
        *w = mask * left;
        left *= 1. - mask;
    }
    out[0] = left;
}

/// For each layer the one of the `keep` heaviest it is drawn as: itself, or the nearest in colour. Then the kept ones.
fn fold(totals: &[f64], means: &[[f32; 3]], keep: usize) -> (Vec<usize>, Vec<usize>) {
    let mut kept: Vec<usize> = (0..totals.len()).collect();
    kept.sort_by(|a, b| totals[*b].total_cmp(&totals[*a]));
    kept.truncate(keep);
    let apart = |a: usize, b: usize| (0..3).map(|k| (means[a][k] - means[b][k]).powi(2)).sum::<f32>();
    let nearest =
        |i: usize| (0..kept.len()).min_by(|a, b| apart(i, kept[*a]).total_cmp(&apart(i, kept[*b]))).unwrap_or(0);
    let slot = |i: usize| kept.iter().position(|k| *k == i).unwrap_or_else(|| nearest(i));
    ((0..totals.len()).map(slot).collect(), kept)
}

/// The materials of `numbers`, in order. One the game simplifies is the one before it that is not, in a tone of its own:
/// its own texture and size are there but not drawn.
fn numbered(m: &Material, numbers: impl Iterator<Item = usize>) -> Vec<(usize, Layer)> {
    let mut whole: Option<Layer> = None;
    let mut out = Vec::new();
    for n in numbers {
        let Some(own) = Layer::of(m, n) else { continue };
        let layer = match &whole {
            Some(whole) if m.switch(&format!("Material{n}SimplifiedLayer"), false) => {
                Layer { tone: own.tone, ..whole.clone() }
            }
            _ => {
                whole = Some(own.clone());
                own
            }
        };
        out.push((n, layer));
    }
    out
}

/// A terrain's layers whose textures are read, with the masks of those over the base.
struct Laid<'a> {
    layers: Vec<(&'a Layer, &'a Detail)>,
    channels: Vec<(usize, usize)>,
    masks: [Option<(u32, u32, Vec<u8>)>; 2],
    width: u32,
    height: u32,
}

impl Laid<'_> {
    /// How much of each layer shows at a texel of the masks.
    fn at(&self, x: u32, y: u32, over: &mut [f32], shown: &mut [f32]) {
        for (value, (mask, channel)) in over.iter_mut().zip(&self.channels) {
            *value = self.masks[*mask].as_ref().map_or(0., |(w, h, rgba)| {
                f32::from(rgba[((y * h / self.height * w + x * w / self.width) * 4) as usize + channel]) / 255.
            });
        }
        shares(over, shown);
    }

    fn each(&self, step: u32, mut with: impl FnMut(u32, u32, &[f32])) {
        let (mut over, mut shown) = (vec![0.; self.channels.len()], vec![0.; self.layers.len()]);
        for y in (0..self.height).step_by(step as usize) {
            for x in (0..self.width).step_by(step as usize) {
                self.at(x, y, &mut over, &mut shown);
                with(x, y, &shown);
            }
        }
    }

    /// How much of each layer shows in all, by every fourth texel.
    fn totals(&self) -> Vec<f64> {
        let mut totals = vec![0f64; self.layers.len()];
        self.each(4, |_, _, shown| totals.iter_mut().zip(shown).for_each(|(t, w)| *t += f64::from(*w)));
        totals
    }
}

impl Ground {
    pub fn of(m: &Material) -> Option<Ground> {
        let masks = MASKS.map(|name| m.texture(name).cloned());
        let on = |n: &usize| *n == 1 || m.switch(&format!("EnableMaterial{n}"), true) && masks[(n - 2) / 4].is_some();
        let mut layers = numbered(m, (1..=MOST).filter(on)).into_iter();
        let (_, base) = layers.next().filter(|(n, _)| *n == 1)?;
        let over: Vec<_> = layers.map(|(n, layer)| ((n - 2) / 4, (n - 2) % 4, layer)).collect();
        (!over.is_empty()).then_some(())?;
        Some(Ground { size: m.number(SIZE.0, SIZE.1).max(1.), base, over, masks })
    }

    pub fn layers(&self) -> impl Iterator<Item = &Layer> {
        std::iter::once(&self.base).chain(self.over.iter().map(|o| &o.2))
    }

    /// Where the masks are read for a place on the stage's plan, 0 to under 1: at minus the game's, whose y is the other
    /// way.
    fn mask_at(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        [-x, y].map(|v| (v / self.size).rem_euclid(1.).min(1. - f64::EPSILON))
    }

    fn laid<'a>(&'a self, content: &Content, details: &'a Details) -> Result<Laid<'a>, String> {
        let base = details.get(&self.base).ok_or_else(|| format!("{}: not read", self.base.colour))?;
        let (mut layers, mut channels) = (vec![(&self.base, base)], Vec::new());
        for (mask, channel, layer) in &self.over {
            if let Some(detail) = details.get(layer) {
                layers.push((layer, detail));
                channels.push((*mask, *channel));
            }
        }
        let fine = (self.size / TEXEL).clamp(64., f64::from(MASK_SIDE)) as u32;
        let side = fine.next_power_of_two();
        let mut masks = [None, None];
        for (mask, path) in masks.iter_mut().zip(&self.masks) {
            if let Some(path) = path {
                let read = texture::read(&Package::open(content, path)?, side)?;
                *mask = Some((read.width, read.height, read.rgba()));
            }
        }
        let (width, height) = masks.iter().flatten().map(|m| (m.0, m.1)).max().ok_or("a ground without a mask")?;
        Ok(Laid { layers, channels, masks, width, height })
    }

    /// The same with each layer as high as its packed texture's red says, by `step`.
    pub fn raised(mut self, m: &Material, step: Step) -> Ground {
        // A simplified layer has the colour texture, and with it the height, of the one it is made of.
        let packed: Vec<(Arc<str>, Arc<str>)> = (1..=MOST)
            .filter_map(|n| {
                let of = |what: &str| m.texture(&format!("Material{n}{what}")).cloned();
                Some((of("Color")?, of("Packed")?))
            })
            .collect();
        for layer in std::iter::once(&mut self.base).chain(self.over.iter_mut().map(|o| &mut o.2)) {
            let texture = packed.iter().find(|(colour, _)| *colour == layer.colour).map(|(_, packed)| packed.clone());
            layer.height = texture.map(|texture| Height { texture, channel: 0, steps: vec![step] });
        }
        self
    }

    /// The layer that shows most at `places` on the stage's plan, each with its weight.
    pub fn heaviest(&self, content: &Content, details: &Details, places: &[([f64; 2], f64)]) -> Result<Layer, String> {
        let laid = self.laid(content, details)?;
        let (mut over, mut shown) = (vec![0.; laid.channels.len()], vec![0.; laid.layers.len()]);
        let mut totals = vec![0f64; laid.layers.len()];
        for (at, weight) in places {
            let [x, y] = self.mask_at(*at);
            laid.at((x * f64::from(laid.width)) as u32, (y * f64::from(laid.height)) as u32, &mut over, &mut shown);
            totals.iter_mut().zip(&shown).for_each(|(t, w)| *t += f64::from(*w) * weight);
        }
        let most = (0..totals.len()).max_by(|a, b| totals[*a].total_cmp(&totals[*b])).unwrap_or(0);
        Ok(laid.layers[most].0.clone())
    }

    /// The layers, and the picture that stands for them.
    pub fn read(&self, content: &Content, details: &Details) -> Result<(Arc<Vec<u8>>, Layers), String> {
        let laid = self.laid(content, details)?;
        let means: Vec<[f32; 3]> = laid.layers.iter().map(|(_, d)| d.mean).collect();
        let (slot, kept) = fold(&laid.totals(), &means, 4);
        let (width, height) = (laid.width, laid.height);
        let mut mask = Vec::with_capacity((width * height * 4) as usize);
        let mut bake = vec![[0f32; 3]; (BAKE_SIDE * BAKE_SIDE) as usize];
        laid.each(1, |x, y, shown| {
            let mut weights = [0f32; 4];
            slot.iter().zip(shown).for_each(|(slot, w)| weights[*slot] += w);
            mask.extend(weights.map(|w| (w * 255.).round() as u8));
            let texel = &mut bake[(y * BAKE_SIDE / height * BAKE_SIDE + x * BAKE_SIDE / width) as usize];
            for (w, mean) in shown.iter().zip(&means) {
                (0..3).for_each(|k| texel[k] += w * mean[k]);
            }
        });
        let texels = (f64::from(width * height) / f64::from(BAKE_SIDE * BAKE_SIDE)) as f32;
        let bake = bake.iter().flat_map(|c| [stored(c[0] / texels), stored(c[1] / texels), stored(c[2] / texels), 255]);
        let of = |slot: usize| laid.layers[kept.get(slot).copied().unwrap_or(kept[0])];
        let (first, detail) = of(0);
        let layers = Layers {
            diffuse: rbr_btb_writer::textures::flat([1.; 4]).into(),
            mask: Some(rbr_image::encode(true, width, height, mask).into()),
            plan: true,
            details: std::array::from_fn(|slot| of(slot).1.dds.clone()),
            scale: std::array::from_fn(|slot| of(slot).0.repeat),
            period: 0.,
            magic: 1.,
            blend: None,
            rise: None,
            normal: detail.normal.clone().map(|dds| (dds, first.repeat)),
        };
        Ok((rbr_image::encode(false, BAKE_SIDE, BAKE_SIDE, bake.collect()).into(), layers))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_covers_those_before_it() {
        let mut out = [0.; 4];
        shares(&[1., 0., 1.], &mut out);
        assert_eq!(out, [0., 0., 0., 1.], "the last hides the first");
        shares(&[0.5, 0., 0.25], &mut out);
        assert_eq!(out, [0.375, 0.375, 0., 0.25]);
    }

    #[test]
    fn a_simplified_layer_is_the_whole_one_before_it_in_its_own_tone() {
        let mut m = Material::default();
        for n in 1..=3 {
            m.textures.insert(format!("Material{n}Color").into(), format!("/Game/{n}").into());
            m.numbers.insert(format!("Material{n}Size").into(), n as f64);
            m.colours.insert(format!("Material{n}Tint").into(), [n as f64; 4]);
        }
        m.switches.insert("Material3SimplifiedLayer".into(), true);
        let layers = numbered(&m, 1..=3);
        let (whole, simple) = (&layers[1].1, &layers[2].1);
        assert_eq!((&*simple.colour, simple.repeat, simple.tone.gain), ("/Game/2", [0.5; 2], [3.; 3]));
        assert_eq!(whole.tone.gain, [2.; 3]);
    }

    #[test]
    fn a_light_layer_is_drawn_as_the_nearest_in_colour() {
        let means = [[0.3, 0.2, 0.1], [0.1, 0.3, 0.1], [0.5, 0.5, 0.5], [0.12, 0.28, 0.1]];
        assert_eq!(fold(&[5., 4., 3., 1.], &means, 3), (vec![0, 1, 2, 1], vec![0, 1, 2]));
    }

    #[test]
    fn a_strip_takes_the_terrain_under_it() {
        // The masks of a 128 m tile are read at minus the game's place, whose y is the other way.
        let mut m = Material::default();
        for name in ["Material1Color", "Material2Color", "MasksA (T2d)"] {
            m.textures.insert(name.into(), "/Game/T".into());
        }
        m.numbers.insert(SIZE.0.into(), 128.);
        let ground = Ground::of(&m).unwrap();
        assert_eq!(ground.mask_at([32., 32.]), [0.75, 0.25]);
        assert!(ground.mask_at([1e-18, 0.])[0] < 1., "never past the last texel");
    }
}
