//! Hedge sections (`scripts/track-maker/species-trees.py --hedges`): hawthorn, blackthorn, hazel and beech hedges, trimmed
//! and overgrown, 3 and 5 m long, 1.5-2.8 m high, in November states (full, half, bare). Each is real twig and leaf-card
//! geometry as a near model plus one stretched card (a single view of the section from the side: `card_count` 1) for the
//! distance, so a row of sections reads as varied twigs and gaps instead of domes of one view.
//!
//! This module only loads and places the sections: [`HedgeSet::place_line`] lays them along any polyline, stretched to fit.
//! Where hedges go (detection, OSM ways, heights) is the placement's business; a caller takes the prototypes from
//! `Models::hedges` and draws the `Placed` it returns.
use crate::gltf::Gltf;
use crate::treemodel;
use crate::treeset::{self, hash};
use rbr_btb_writer::trees::{self as shared, Placed, Prototype, Sampler};
use std::collections::HashMap;
use std::path::Path;

/// The gain on the cards and parts: as `species::GRADE_BROADLEAF`.
pub const GRADE: [f32; 3] = crate::species::GRADE_BROADLEAF;
/// Side of the section's card picture, texels.
const CARD: u32 = 512;
const SUPERSAMPLE: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Species {
    Hawthorn,
    Blackthorn,
    Hazel,
    Beech,
}

impl Species {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "hawthorn" => Self::Hawthorn,
            "blackthorn" => Self::Blackthorn,
            "hazel" => Self::Hazel,
            "beech" => Self::Beech,
            _ => return None,
        })
    }

    /// Shares (full, half, bare) of a November hedge's sections: the video's hedgerows are nearly all in leaf, thorn
    /// hedges thinner.
    fn states(self) -> [u32; 3] {
        match self {
            Self::Hawthorn => [6, 3, 1],
            Self::Blackthorn => [2, 5, 3],
            Self::Hazel => [5, 3, 2],
            Self::Beech => [8, 2, 0],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Full,
    Half,
    Bare,
}

#[derive(Clone, Debug)]
pub struct Section {
    key: String,
    cards: String,
    species: Species,
    trimmed: bool,
    state: State,
    /// Metres long, high and deep at a size of 1.
    pub length: f64,
    pub height: f64,
}

/// What to lay: a species (`None`: by hash), trimmed or overgrown (`None`: by hash) and the hedge's height.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub species: Option<Species>,
    pub trimmed: Option<bool>,
    pub height: f64,
}

pub struct HedgeSet {
    sections: Vec<Section>,
    prototypes: HashMap<String, Prototype>,
}

/// One view of `parts` from the side (azimuth 0) over the prototype's box, `CARD` square, the empty texels the mean colour.
fn side_card(parts: &[shared::SourcePart], p: &Prototype) -> (u32, u32, Vec<u8>) {
    let samplers: Vec<_> = parts.iter().map(Sampler::new).collect();
    let pairs: Vec<_> = parts.iter().zip(&samplers).collect();
    let size = CARD * SUPERSAMPLE;
    let (mut big, depth) = shared::render_depth(&pairs, 0., (p.radius, p.low, p.high), 1., size);
    shared::relief(&mut big, &depth, size, p.radius);
    let mut rgba = vec![0u8; (CARD * CARD * 4) as usize];
    let (mut sum, mut covered) = ([0u64; 3], 0u64);
    for y in 0..CARD {
        for x in 0..CARD {
            let (mut rgb, mut count) = ([0u32; 3], 0u32);
            for (dy, dx) in (0..SUPERSAMPLE).flat_map(|dy| (0..SUPERSAMPLE).map(move |dx| (dy, dx))) {
                let t = big[((y * SUPERSAMPLE + dy) * size + x * SUPERSAMPLE + dx) as usize];
                if t[3] != 0 {
                    count += 1;
                    (0..3).for_each(|k| rgb[k] += u32::from(t[k]));
                }
            }
            if count > 0 {
                let at = ((y * CARD + x) * 4) as usize;
                (0..3).for_each(|k| {
                    rgba[at + k] = (rgb[k] / count) as u8;
                    sum[k] += u64::from(rgba[at + k]);
                });
                rgba[at + 3] = (count * 255 / (SUPERSAMPLE * SUPERSAMPLE)) as u8;
                covered += 1;
            }
        }
    }
    let mean = sum.map(|s| (s / covered.max(1)) as u8);
    for t in rgba.chunks_exact_mut(4).filter(|t| t[3] == 0) {
        t[..3].copy_from_slice(&mean);
    }
    (CARD, CARD, rgba)
}

impl HedgeSet {
    /// Loads every section in `dir/hedges.json`.
    pub fn load(dir: &Path, log: &dyn Fn(&str)) -> Result<Self, String> {
        let path = dir.join("hedges.json");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut set = Self { sections: Vec::new(), prototypes: HashMap::new() };
        for m in json.as_array().ok_or("hedges.json: not a list")? {
            let text = |k: &str| m[k].as_str().ok_or_else(|| format!("hedges.json: model without {k}"));
            let num = |k: &str| m[k].as_f64().ok_or_else(|| format!("hedges.json: model without {k}"));
            let name = text("model")?;
            let Some(species) = Species::parse(text("species")?) else { continue };
            let gltf = Gltf::open(&dir.join(name).join(format!("{name}_1k.gltf")))?;
            let (parts, width, height) = treeset::source_parts(&gltf, &format!("{name}_LOD0"), false)?;
            let mut p = shared::prototype_styled(&parts, width, height, 1., false, treeset::CARD_STYLE)
                .ok_or_else(|| format!("{name}: no extent"))?;
            p.atlas = side_card(&parts, &p);
            let cards = treeset::graded(p.clone(), GRADE);
            p.parts = treemodel::reduce(&parts, width, height);
            let p = treeset::graded(p, GRADE);
            let state = match text("state")? {
                "full" => State::Full,
                "half" => State::Half,
                _ => State::Bare,
            };
            let key = format!("{name}/{name}_LOD0");
            let twin = format!("{key}~cards");
            set.prototypes.insert(twin.clone(), cards);
            set.prototypes.insert(key.clone(), p);
            set.sections.push(Section {
                key,
                cards: twin,
                species,
                trimmed: text("maintenance")? == "trimmed",
                state,
                length: num("length_m")?,
                height: num("height_m")?,
            });
        }
        log(&format!("hedges: {} sections from {}", set.sections.len(), dir.display()));
        Ok(set)
    }

    pub fn prototype(&self, key: &str) -> Option<&Prototype> {
        self.prototypes.get(key)
    }

    pub fn len(&self) -> usize {
        self.sections.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }

    /// A section for `spec` at a place whose hash is `bits`: its species and upkeep, a state by the species' shares
    /// (a run shares one state by its `cell_bits`, mostly), then a length.
    fn pick(&self, spec: &Spec, bits: u64, cell_bits: u64, length: f64) -> Option<&Section> {
        let species = spec.species.unwrap_or(match bits % 10 {
            0..=4 => Species::Hawthorn,
            5 | 6 => Species::Blackthorn,
            7 | 8 => Species::Hazel,
            _ => Species::Beech,
        });
        let trimmed = spec.trimmed.unwrap_or(species == Species::Beech || (bits >> 8).is_multiple_of(3));
        let of = |species, trimmed: Option<bool>| -> Vec<&Section> {
            self.sections.iter().filter(|s| s.species == species && trimmed.is_none_or(|t| s.trimmed == t)).collect()
        };
        let mut pool = of(species, Some(trimmed));
        if pool.is_empty() {
            pool = of(species, None);
        }
        if pool.is_empty() {
            return None;
        }
        let shares = species.states();
        let total: u32 = shares.iter().sum();
        let own = if (bits >> 20) & 0xFF < 160 { cell_bits } else { bits };
        let mut pick = ((own >> 28) % u64::from(total)) as u32;
        let state = [State::Full, State::Half, State::Bare]
            .into_iter()
            .zip(shares)
            .find(|(_, w)| {
                let hit = pick < *w;
                pick = pick.saturating_sub(*w);
                hit
            })
            .map_or(State::Full, |x| x.0);
        let states = |s: State| -> Vec<&&Section> { pool.iter().filter(|x| x.state == s).collect() };
        let chosen = [state, State::Full, State::Half, State::Bare].into_iter().map(states).find(|v| !v.is_empty())?;
        // The length nearest the wanted one, ties by hash.
        let best = chosen.iter().map(|s| (s.length - length).abs()).fold(f64::MAX, f64::min);
        let near: Vec<_> = chosen.iter().filter(|s| (s.length - length).abs() <= best + 1e-9).collect();
        Some(near[((bits >> 36) % near.len() as u64) as usize])
    }

    /// Sections laid end to end along `line` (stage-frame `e, n` metres), each stretched to its stretch of the line and
    /// scaled to `spec.height`, on `ground`; `near(position)` says near model or card. A line shorter than a metre gives none.
    pub fn place_line<'a>(
        &'a self,
        line: &[[f64; 2]],
        spec: &Spec,
        ground: &dyn Fn(f64, f64) -> Option<f64>,
        near: &dyn Fn([f64; 3]) -> bool,
    ) -> Vec<Placed<'a>> {
        let mut out = Vec::new();
        let Some(first) = line.first() else { return out };
        let cell_bits = hash((first[0] / 60.).floor() * 60., (first[1] / 60.).floor() * 60.);
        let bits = hash(first[0], first[1]);
        let at = |s: f64| -> ([f64; 2], f64) {
            let mut left = s;
            for w in line.windows(2) {
                let len = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
                if left <= len || std::ptr::eq(w, &line[line.len() - 2..]) {
                    let f = if len > 0. { left / len } else { 0. };
                    return (
                        [w[0][0] + (w[1][0] - w[0][0]) * f, w[0][1] + (w[1][1] - w[0][1]) * f],
                        (w[1][1] - w[0][1]).atan2(w[1][0] - w[0][0]),
                    );
                }
                left -= len;
            }
            (*first, 0.)
        };
        let total: f64 = line.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
        let mut s = 0.;
        let mut index = 0u64;
        while total - s >= 1. {
            let remaining = total - s;
            let wanted = if remaining >= 5. { 5. } else { 3. };
            let Some(section) = self.pick(spec, bits.rotate_left((index % 61) as u32) ^ index, cell_bits, wanted) else {
                break;
            };
            // The last section takes whatever is left once it is under 1.5 times a section; a short tail is stretched.
            let step = if remaining < section.length * 1.5 { remaining } else { section.length };
            let (centre, heading) = at(s + step / 2.);
            if let Some(z) = ground(centre[0], centre[1]) {
                let size = spec.height / section.height;
                let position = [centre[0], centre[1], z];
                let model = if near(position) { &section.key } else { &section.cards };
                out.push(Placed { model, position, size, width: step / (section.length * size), angle: -heading });
            }
            s += step;
            index += 1;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set() -> HedgeSet {
        let mut sections = Vec::new();
        let mut prototypes = HashMap::new();
        for (species, state, length) in [
            (Species::Hawthorn, State::Full, 3.),
            (Species::Hawthorn, State::Full, 5.),
            (Species::Hawthorn, State::Bare, 5.),
        ] {
            let key = format!("{species:?}{state:?}{length}");
            let cards = format!("{key}~cards");
            let q = crate::treeset::synthetic().prototype("synthetic/conifer").cloned().unwrap();
            prototypes.insert(key.clone(), q.clone());
            prototypes.insert(cards.clone(), q);
            sections.push(Section { key, cards, species, trimmed: true, state, length, height: 2. });
        }
        HedgeSet { sections, prototypes }
    }

    #[test]
    fn sections_run_end_to_end_along_a_line_and_fit_its_length() {
        let set = set();
        let spec = Spec { species: Some(Species::Hawthorn), trimmed: Some(true), height: 2. };
        let line = [[0., 0.], [0., 12.3]];
        let placed = set.place_line(&line, &spec, &|_, _| Some(1.), &|_| true);
        assert!(placed.len() >= 2);
        // Each card's length is its step, the steps cover the line, the heading runs north (x east, y north).
        let covered: f64 = placed.iter().map(|p| p.width * set.sections.iter().find(|s| s.key == p.model).unwrap().length).sum();
        assert!((covered - 12.3).abs() < 1e-6, "{covered}");
        assert!(placed.iter().all(|p| (p.angle + std::f64::consts::FRAC_PI_2).abs() < 1e-9 && p.position[0] == 0.));
        assert!(placed.windows(2).all(|w| w[1].position[1] > w[0].position[1]));
        let again = set.place_line(&line, &spec, &|_, _| Some(1.), &|_| false);
        assert_eq!(again.iter().map(|p| p.position).collect::<Vec<_>>(), placed.iter().map(|p| p.position).collect::<Vec<_>>());
        assert!(again.iter().all(|p| p.model.ends_with("~cards")));
    }

    #[test]
    fn a_line_under_a_metre_and_a_missing_species_give_nothing() {
        let set = set();
        let spec = Spec { species: Some(Species::Hawthorn), trimmed: None, height: 2. };
        assert!(set.place_line(&[[0., 0.], [0.5, 0.]], &spec, &|_, _| Some(0.), &|_| true).is_empty());
        let hazel = Spec { species: Some(Species::Hazel), ..spec };
        assert!(set.place_line(&[[0., 0.], [9., 0.]], &hazel, &|_, _| Some(0.), &|_| true).is_empty());
    }
}
