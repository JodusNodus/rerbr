//! One of the materials a ground, a rock or a road is laid out of, and the textures of all of them.
use crate::content::Content;
use crate::look::{self, Tone};
use crate::material::Material;
use crate::package::Package;
use crate::texture;
use rbr_btb_writer::control::Control;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub colour: Arc<str>,
    pub normal: Option<Arc<str>>,
    /// Its repeats a metre of the plan, or a unit of the mesh's coordinates.
    pub repeat: [f32; 2],
    pub tone: Tone,
    /// Where it stands out of the layer under it, for the layers mixed by it ([`crate::mixture`]).
    pub height: Option<Height>,
}

/// How high a layer's texels stand, 0 to 1: a channel of a texture by these steps in turn.
#[derive(Clone, Debug, PartialEq)]
pub struct Height {
    pub texture: Arc<str>,
    pub channel: usize,
    pub steps: Vec<Step>,
}

/// `(v * times)^power`, spread `spread` times about the middle, of a value or of what it leaves of 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub inverted: bool,
    pub times: f32,
    pub power: f32,
    pub spread: f32,
}

impl Step {
    pub const PLAIN: Step = Step { inverted: false, times: 1., power: 1., spread: 1. };

    pub fn at(&self, v: f32) -> f32 {
        let v = if self.inverted { 1. - v } else { v };
        (((v * self.times).max(0.).powf(self.power) - 0.5) * self.spread + 0.5).clamp(0., 1.)
    }
}

impl Height {
    pub fn at(&self, texel: &[u8]) -> f32 {
        self.steps.iter().fold(f32::from(texel[self.channel]) / 255., |v, step| step.at(v))
    }
}

impl Layer {
    /// By the names of its parameters: the ground's and the roads' masters hold several of the same kind.
    pub fn named(m: &Material, colour: &str, normal: &str, tint: &str, controls: &str) -> Option<Layer> {
        Some(Layer {
            colour: m.texture(colour)?.clone(),
            normal: m.texture(normal).cloned(),
            repeat: [1.; 2],
            tone: Tone::of(m, tint, controls),
            height: None,
        })
    }

    /// The terrain's material number `n`, from 1.
    pub fn of(m: &Material, n: usize) -> Option<Layer> {
        let name = |what: &str| format!("Material{n}{what}");
        let layer = Layer::named(m, &name("Color"), &name("Normal"), &name("Tint"), &name("AlbedoControls"))?;
        let size = m.number(&name("Size"), 1.).max(0.1);
        let tone = if m.switch(&name("IsGrass"), false) { layer.tone.dried(m) } else { layer.tone };
        Some(Layer { repeat: [(1. / size) as f32; 2], tone, ..layer })
    }

    /// What tells its textures from another's.
    pub fn key(&self) -> String {
        format!("{:?}", (&self.colour, self.tone, &self.height))
    }
}

/// A layer's texture as it goes on the stage, its height in the alpha.
pub struct Detail {
    pub dds: Arc<Vec<u8>>,
    pub normal: Option<Arc<Vec<u8>>>,
    /// Its mean colour, 0 to 1 in light, and height, 1 without one.
    pub mean: [f32; 3],
    pub height: f32,
}

/// The textures of every layer in use, each once: the tiles of a terrain share them.
pub struct Details(BTreeMap<String, Detail>);

impl Details {
    pub fn read<'a>(content: &Content, layers: impl Iterator<Item = &'a Layer>, control: &Control) -> Details {
        let layers: BTreeMap<String, &Layer> = layers.map(|l| (l.key(), l)).collect();
        let layers: Vec<_> = layers.into_iter().collect();
        let read = crate::parallel(&layers, |(_, layer)| detail(content, layer));
        let mut out = BTreeMap::new();
        for ((key, _), detail) in layers.into_iter().zip(read) {
            match detail {
                Ok(detail) => drop(out.insert(key, detail)),
                Err(e) => control.say(&format!("a ground texture is not drawn: {e}")),
            }
        }
        Details(out)
    }

    pub fn get(&self, layer: &Layer) -> Option<&Detail> {
        self.0.get(&layer.key())
    }
}

fn detail(content: &Content, layer: &Layer) -> Result<Detail, String> {
    let texture = texture::read(&Package::open(content, &layer.colour)?, look::PROP_SIDE)?;
    let mut rgba = texture.rgba();
    layer.tone.apply(&texture.light(), &mut rgba);
    let mean = look::mean(&look::light(false), &rgba);
    let normal = match &layer.normal {
        Some(normal) => look::bumps(content, normal)?.map(Arc::new),
        None => None,
    };
    let mut height = 1.;
    if let Some(own) = &layer.height {
        let map = texture::read(&Package::open(content, &own.texture)?, look::PROP_SIDE)?;
        look::set_alpha(&mut rgba, texture.width, &map, |texel| (own.at(texel) * 255.).round() as u8);
        let sum: f64 = rgba.chunks_exact(4).map(|p| f64::from(p[3])).sum();
        height = (sum / 255. / (rgba.len() / 4).max(1) as f64) as f32;
    }
    let dds = rbr_image::encode(layer.height.is_some(), texture.width, texture.height, rgba);
    Ok(Detail { dds: dds.into(), normal, mean, height })
}
