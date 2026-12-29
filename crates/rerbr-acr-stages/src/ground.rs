//! The layered ground of the game's terrain master: nine materials, the first the base and the others laid over it by
//! the channels of two masks. The renderer sums four by one mask (`rbr_btb::scene::Layers`): a tile keeps the
//! four that cover most of it. The parameters and their evidence: `notes/acr.md`, "Materials".
use crate::content::Content;
use crate::look::{self, linear, stored, Tone};
use crate::material::Material;
use crate::package::Package;
use crate::texture;
use rbr_btb_writer::control::Control;
use rbr_btb_writer::convert::Layers;
use std::collections::BTreeMap;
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

/// One material of a terrain.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub colour: Arc<str>,
    pub normal: Option<Arc<str>>,
    /// It repeats every so many metres on the plan.
    pub size: f64,
    pub tone: Tone,
}

impl Layer {
    /// The material number `n`, from 1.
    pub fn of(m: &Material, n: usize) -> Option<Layer> {
        Some(Layer {
            colour: m.texture(&format!("Material{n}Color"))?.clone(),
            normal: m.texture(&format!("Material{n}Normal")).cloned(),
            size: m.number(&format!("Material{n}Size"), 1.).max(0.1),
            tone: Tone::of(m, &format!("Material{n}Tint"), &format!("Material{n}AlbedoControls")),
        })
    }

    fn key(&self) -> Key {
        (self.colour.clone(), self.tone.bits())
    }
}

/// A layer's texture and tone.
type Key = (Arc<str>, [u32; 5]);

/// A terrain material's layers, the base first, each other with its mask and channel.
#[derive(Clone, Debug)]
pub struct Ground {
    /// The metres its masks cover.
    pub size: f64,
    base: Layer,
    over: Vec<(usize, usize, Layer)>,
    masks: [Option<Arc<str>>; 2],
}

/// A layer's texture as it goes on the stage, and its mean colour, 0 to 1 in light.
struct Detail {
    dds: Arc<Vec<u8>>,
    normal: Option<Arc<Vec<u8>>>,
    mean: [f32; 3],
}

/// The textures of every layer in use, each once: the tiles of a terrain share them.
pub struct Details(BTreeMap<Key, Detail>);

impl Details {
    pub fn read(content: &Content, grounds: &[&Ground], control: &Control) -> Details {
        let mut layers = BTreeMap::new();
        for ground in grounds {
            for layer in std::iter::once(&ground.base).chain(ground.over.iter().map(|o| &o.2)) {
                layers.entry(layer.key()).or_insert(layer);
            }
        }
        let layers: Vec<_> = layers.into_iter().collect();
        let read = crate::parallel(&layers, |(_, layer)| -> Result<Detail, String> {
            let texture = texture::read(&Package::open(content, &layer.colour)?, look::PROP_SIDE)?;
            let mut rgba = texture.rgba();
            layer.tone.apply(&mut rgba);
            let mean = look::mean(&rgba).0.map(linear);
            let normal = match &layer.normal {
                Some(normal) => look::bumps(content, normal)?.map(Arc::new),
                None => None,
            };
            Ok(Detail { dds: rbr_image::encode(false, texture.width, texture.height, rgba).into(), normal, mean })
        });
        let mut out = BTreeMap::new();
        for ((key, _), detail) in layers.into_iter().zip(read) {
            match detail {
                Ok(detail) => drop(out.insert(key, detail)),
                Err(e) => control.say(&format!("a ground texture is not drawn: {e}")),
            }
        }
        Details(out)
    }
}

/// How much of each layer shows where the masks hold `over`, in the layers' order: layers painted on the same ground
/// share it, and the base shows where they leave some. The game breaks them up by a noise we do not draw.
fn shares(over: &[f32], out: &mut [f32]) {
    let sum: f32 = over.iter().sum();
    out[0] = (1. - sum).max(0.);
    out[1..].iter_mut().zip(over).for_each(|(w, mask)| *w = mask / sum.max(1.));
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

impl Ground {
    pub fn of(m: &Material) -> Option<Ground> {
        let masks = MASKS.map(|name| m.texture(name).cloned());
        let on = |n: usize| m.switch(&format!("EnableMaterial{n}"), true);
        let over: Vec<_> = (2..=MOST)
            .filter(|n| on(*n) && masks[(n - 2) / 4].is_some())
            .filter_map(|n| Some(((n - 2) / 4, (n - 2) % 4, Layer::of(m, n)?)))
            .collect();
        (!over.is_empty()).then_some(())?;
        Some(Ground { size: m.number(SIZE.0, SIZE.1).max(1.), base: Layer::of(m, 1)?, over, masks })
    }

    /// The layers, and the picture that stands for them.
    pub fn layers(&self, content: &Content, details: &Details) -> Result<(Arc<Vec<u8>>, Layers), String> {
        let mut layers = vec![&self.base];
        let mut channels = Vec::new();
        for (mask, channel, layer) in &self.over {
            if details.0.contains_key(&layer.key()) {
                layers.push(layer);
                channels.push((*mask, *channel));
            }
        }
        let drawn: Vec<&Detail> = layers
            .iter()
            .map(|l| details.0.get(&l.key()).ok_or_else(|| format!("{}: not read", l.colour)))
            .collect::<Result<_, _>>()?;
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
        let mut over = vec![0.; channels.len()];
        let mut shown = vec![0.; layers.len()];
        let mut at = |x: u32, y: u32, shown: &mut [f32]| {
            for (value, (mask, channel)) in over.iter_mut().zip(&channels) {
                *value = masks[*mask].as_ref().map_or(0., |(w, h, rgba)| {
                    f32::from(rgba[((y * h / height * w + x * w / width) * 4) as usize + channel]) / 255.
                });
            }
            shares(&over, shown);
        };
        let mut totals = vec![0f64; layers.len()];
        for (x, y) in (0..height).step_by(4).flat_map(|y| (0..width).step_by(4).map(move |x| (x, y))) {
            at(x, y, &mut shown);
            totals.iter_mut().zip(&shown).for_each(|(t, w)| *t += f64::from(*w));
        }
        let means: Vec<[f32; 3]> = drawn.iter().map(|d| d.mean).collect();
        let (slot, kept) = fold(&totals, &means, 4);
        let mut mask = Vec::with_capacity((width * height * 4) as usize);
        let mut bake = vec![[0f32; 3]; (BAKE_SIDE * BAKE_SIDE) as usize];
        for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
            at(x, y, &mut shown);
            let mut weights = [0f32; 4];
            slot.iter().zip(&shown).for_each(|(slot, w)| weights[*slot] += w);
            mask.extend(weights.map(|w| (w * 255.).round() as u8));
            let texel = &mut bake[(y * BAKE_SIDE / height * BAKE_SIDE + x * BAKE_SIDE / width) as usize];
            for (w, mean) in shown.iter().zip(&means) {
                (0..3).for_each(|k| texel[k] += w * mean[k]);
            }
        }
        let texels = (f64::from(width * height) / f64::from(BAKE_SIDE * BAKE_SIDE)) as f32;
        let bake = bake.iter().flat_map(|c| [stored(c[0] / texels), stored(c[1] / texels), stored(c[2] / texels), 255]);
        let repeat = |i: usize| [(1. / layers[i].size) as f32; 2];
        let of = |slot: usize| kept.get(slot).copied().unwrap_or(kept[0]);
        let layers = Layers {
            diffuse: rbr_btb_writer::textures::flat([1.; 4]).into(),
            mask: Some(rbr_image::encode(true, width, height, mask).into()),
            details: std::array::from_fn(|slot| drawn[of(slot)].dds.clone()),
            scale: std::array::from_fn(|slot| repeat(of(slot))),
            period: 0.,
            magic: 1.,
            blend: None,
            normal: drawn[kept[0]].normal.clone().map(|dds| (dds, repeat(kept[0]))),
        };
        Ok((rbr_image::encode(false, BAKE_SIDE, BAKE_SIDE, bake.collect()).into(), layers))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_painted_on_the_same_ground_share_it() {
        let mut out = [0.; 4];
        shares(&[1., 0., 1.], &mut out);
        assert_eq!(out, [0., 0.5, 0., 0.5], "neither hides the other");
        shares(&[0.5, 0., 0.25], &mut out);
        assert_eq!(out, [0.25, 0.5, 0., 0.25], "the base takes what is left");
    }

    #[test]
    fn a_light_layer_is_drawn_as_the_nearest_in_colour() {
        let means = [[0.3, 0.2, 0.1], [0.1, 0.3, 0.1], [0.5, 0.5, 0.5], [0.12, 0.28, 0.1]];
        assert_eq!(fold(&[5., 4., 3., 1.], &means, 3), (vec![0, 1, 2, 1], vec![0, 1, 2]));
    }
}
