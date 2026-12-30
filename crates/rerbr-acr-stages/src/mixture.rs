//! The surfaces the game's masters mix out of two to four materials on the spot: a meadow and a rock by the paint of
//! their vertices, a verge and a gravel road by a mask across them. One rule serves them all: each material lies over
//! those before it where its height rises over its paint (`rbr_btb::scene::Layers::rise`). The parameters and their
//! evidence: `notes/acr.md`, "Materials".
use crate::content::Content;
use crate::ground::Ground;
use crate::layer::{Detail, Details, Height, Layer, Step};
use crate::look::{stored, Mapping, Tone};
use crate::material::Material;
use crate::package::Package;
use crate::texture;
use rbr_btb_writer::convert::Layers;
use std::sync::Arc;

/// A texture's file.
type Dds = Arc<Vec<u8>>;

#[derive(Clone, Debug)]
pub struct Mixture {
    /// What the others lie on.
    base: Layer,
    /// The second to fourth layers, each with its contrast.
    over: [Option<(Over, f32)>; 3],
    paint: Paint,
    /// The layers lie on the ground's plan, else at the mesh's first coordinates.
    plan: bool,
}

#[derive(Clone, Debug)]
enum Over {
    Layer(Layer),
    /// The terrain a rock or a verge meets: its layer that shows most where they lie.
    Terrain(Box<Ground>),
}

/// What the triangles of a mixed surface lie over.
#[derive(Clone, Debug, Default)]
pub struct Spread {
    /// The area of the ground and of the mesh's first coordinates.
    pub covered: [f64; 2],
    /// The middle of each triangle on the plan with its area, for a surface that meets the terrain.
    pub places: Vec<([f64; 2], f64)>,
}

impl Spread {
    /// The metres of a unit of the mesh's coordinates.
    fn unit(&self) -> f32 {
        let [ground, coordinates] = self.covered;
        if coordinates > 0. {
            (ground / coordinates).sqrt() as f32
        } else {
            1.
        }
    }
}

/// Where a layer is painted.
#[derive(Clone, Debug)]
enum Paint {
    /// By the vertices' green, blue and alpha.
    Meadow,
    /// By the vertices' red and, for the terrain at a rock's foot, by their green.
    Rock(Step),
    /// By a texture's red at the mesh's first coordinates times and plus these, a step for each of the two over the first.
    Verge { mask: Arc<str>, scale: [f32; 2], offset: [f32; 2], steps: [Step; 2] },
    /// By a road's own numbers at the mesh's second coordinates ([`gravel`]).
    Gravel(Box<Material>),
}

/// The sides of a mask across a road, its width by its length, and of the picture that stands for the surface.
const ACROSS: [u32; 2] = [512, 1024];
const BAKE: [u32; 2] = [64, 128];
/// What the noise of a meadow adds to its paint in the mean: its shader adds half of one of 0 to 1. A guess.
const MEADOW: f32 = 0.25;
/// The masters of the roads repeat a texture every this many metres, over their tiling, where they lay it on the plan: a
/// verge that tiles the same grass as its terrain, once every 3 m, does so at 1.3333.
pub const PLANAR: f64 = 4.;

/// How much a layer covers where it is painted `paint` and stands `height` high, as the renderer works it out.
fn cover(paint: f32, height: f32, contrast: f32) -> f32 {
    let v = (2. * paint - 1. + height).clamp(0., 1.);
    ((1. + 2. * contrast) * v - contrast).clamp(0., 1.)
}

/// The paint of the layers that are there: one that is not is drawn as the first, over those before it.
fn painted(paint: [f32; 3], there: impl Fn(usize) -> bool) -> [f32; 3] {
    std::array::from_fn(|n| if there(n) { paint[n] } else { 0. })
}

/// A pair of repeats, given as a colour or as one number.
pub fn pair(m: &Material, name: &str) -> [f32; 2] {
    let pair = m.colours.get(name).map(|c| [c[0] as f32, c[1] as f32]);
    pair.unwrap_or_else(|| [m.number(name, 1.) as f32; 2])
}

fn number(m: &Material, name: &str, or: f64) -> f32 {
    m.number(name, or) as f32
}

/// The step whose factor and power are these numbers.
fn step(m: &Material, times: &str, power: &str) -> Step {
    Step { times: number(m, times, 1.), power: number(m, power, 1.), ..Step::PLAIN }
}

impl Mixture {
    pub fn of(m: &Material) -> Option<Mixture> {
        let mixture = match m.root.rsplit('/').next()? {
            "M_ServiceParkTerrain" => Mixture::meadow(m),
            "M_TwoTileableMaterialsBlend2" => Mixture::rock(m),
            "M_AsphaltMaster_Adv" => Mixture::verge(m),
            "M_RoadSurface_Layered" => Mixture::gravel(m),
            _ => None,
        }?;
        mixture.over.iter().any(Option::is_some).then_some(mixture)
    }

    fn meadow(m: &Material) -> Option<Mixture> {
        let over = [2, 3, 4].map(|n| {
            let height = m.texture(&format!("Material{n}Packed")).map(|texture| Height {
                texture: texture.clone(),
                channel: 2,
                steps: vec![Step::PLAIN],
            });
            let contrast = number(m, &format!("Material{n}BlendContrast"), 0.);
            Some((Over::Layer(Layer { height, ..Layer::of(m, n)? }), contrast))
        });
        Some(Mixture { base: Layer::of(m, 1)?, over, paint: Paint::Meadow, plan: true })
    }

    fn rock(m: &Material) -> Option<Mixture> {
        let layer = |n: usize| {
            let [colour, normal, tint, controls, tile] =
                ["BaseColor(B)", "Normal(N)", "TintMult", "AlbedoControls", "UVTiling"].map(|w| format!("Mat{n}_{w}"));
            Some(Layer { repeat: pair(m, &tile), ..Layer::named(m, &colour, &normal, &tint, &controls)? })
        };
        let second = layer(2).filter(|_| m.switch("VertexPaintBlend_Enable", false));
        // It lies where the first is low, or high.
        let height = m.texture("Mat1_Packed(L)").filter(|_| second.is_some()).map(|texture| Height {
            texture: texture.clone(),
            channel: 2,
            steps: vec![Step {
                inverted: m.number("BlendInvert", 0.) < 0.5,
                spread: 2. * number(m, "HeightTextureContrast", 0.) + 1.,
                ..Step::PLAIN
            }],
        });
        let terrain = Ground::of(m).filter(|_| m.switch("EnableTerrainMaterialBlend", false));
        Some(Mixture {
            base: Layer { height, ..layer(1)? },
            over: [
                second.map(|l| (Over::Layer(l), number(m, "BlendContrast", 0.))),
                terrain.map(|t| (Over::Terrain(t.into()), 0.)),
                None,
            ],
            paint: Paint::Rock(step(m, "TerrainBlendVCMultiply", "TerrainBlendVCPower")),
            plan: false,
        })
    }

    /// What lies beside a road: the road's edge over it and, on the outer strips, the terrain, where the terrain itself
    /// stands high or what lies under it is low.
    fn verge(m: &Material) -> Option<Mixture> {
        let on = |name: &str| m.switch(name, false);
        (on("IsTrim") && on("UseTrimMasks") && on("UseWSPlanarUV")).then_some(())?;
        let on_plan = |tiling: &str, layer: Layer| Layer {
            repeat: [(m.number(tiling, 1.).max(0.01) / PLANAR) as f32; 2],
            ..layer
        };
        let trim = Layer::named(m, "Trim_TexColor", "Trim_TexNormal", "Base_Tint_Exterior", "Trim_AlbedoControls")?;
        let own = step(m, "TrimHeightMul", "TrimHeightPower");
        let flipped = on("InvertTrimHeigth");
        let place = m.colours.get("TrimMaskUV").copied().unwrap_or([1., 1., 0., 0.]).map(|v| v as f32);
        let onto = step(m, "TrimTransitionMultiply", "TrimTransitionPower");
        let road = || {
            let road = Layer::named(m, "Base_TexColor", "Base_TexNormal", "Base_Tint", "")?;
            let tone = Tone { spread: number(m, "BaseContrast", 0.), ..road.tone };
            Some((Over::Layer(on_plan("BaseTiling", Layer { tone, ..road })), 0.))
        };
        let low = vec![Step { inverted: !flipped, ..own }];
        let (over, steps, paints) = if on("TrimExternalBlend") {
            let ground = step(m, "TrimExtHeightBlendMul", "TrimExtHeightBlendPow");
            let around = Step { inverted: true, ..step(m, "TrimExtVCBlendMul", "TrimExtVCBlendPow") };
            let terrain = |t: Ground| Some((Over::Terrain(t.into()), number(m, "TrimExtBlendContrast", 0.)));
            let own_height = || Some(Ground::of(m)?.raised(m, ground));
            if on("TrimExternalHeightBlendFromTrim") {
                let under = vec![Step { inverted: flipped, ..own }, Step { inverted: true, ..ground }];
                ([terrain(Ground::of(m)?), None, None], under, [around, Step::PLAIN])
            } else if on("TrimCompletelBlend") && onto.times > 0. {
                ([road(), terrain(own_height()?), None], low, [onto, around])
            } else {
                ([terrain(own_height()?), None, None], Vec::new(), [around, Step::PLAIN])
            }
        } else {
            ([Some(road()?), None, None], low, [onto, Step::PLAIN])
        };
        let height = m.texture("Trim_TexPacked").filter(|_| !steps.is_empty());
        let height = height.map(|t| Height { texture: t.clone(), channel: 0, steps });
        Some(Mixture {
            base: Layer { height, ..on_plan("TrimExtTiling", trim) },
            over,
            paint: Paint::Verge {
                mask: m.texture("Mask")?.clone(),
                scale: [place[0], place[1]],
                offset: [place[2], place[3]],
                steps: paints,
            },
            plan: true,
        })
    }

    fn gravel(m: &Material) -> Option<Mixture> {
        let layer = |n: usize| {
            let [colour, normal, tint, controls, tile, packed, times, spread, contrast] = [
                "_BaseColor",
                "_Normal",
                "Color",
                "AlbedoControls",
                "Tile",
                "_Packed",
                "HeightMul",
                "HeightContrast",
                "BlendContrast",
            ]
            .map(|what| format!("Layer{n}{what}"));
            let height = m.texture(&packed).filter(|_| n > 1).map(|texture| Height {
                texture: texture.clone(),
                channel: 2,
                steps: vec![Step { times: number(m, &times, 1.), spread: number(m, &spread, 1.), ..Step::PLAIN }],
            });
            let own = Layer::named(m, &colour, &normal, &tint, &controls)?;
            Some((Layer { repeat: pair(m, &tile), height, ..own }, number(m, &contrast, 0.)))
        };
        let over = |n: usize| layer(n).map(|(layer, contrast)| (Over::Layer(layer), contrast));
        m.texture(NOISE)?;
        Some(Mixture {
            base: layer(1)?.0,
            over: [over(2), over(3).filter(|_| m.switch("EnableLayer3", true)), None],
            paint: Paint::Gravel(m.clone().into()),
            plan: false,
        })
    }

    /// What its layers' textures are, the terrain's all of which one may be drawn.
    pub fn layers(&self) -> impl Iterator<Item = &Layer> {
        let over = self.over.iter().flatten().flat_map(|(over, _)| match over {
            Over::Layer(layer) => vec![layer],
            Over::Terrain(ground) => ground.layers().collect(),
        });
        std::iter::once(&self.base).chain(over)
    }

    pub fn meets_terrain(&self) -> bool {
        self.over.iter().flatten().any(|(over, _)| matches!(over, Over::Terrain(_)))
    }

    /// Where its mask, or else its first layer, lies: what the drawn coordinates are.
    pub fn mapping(&self) -> Mapping {
        let first = self.base.repeat;
        match &self.paint {
            Paint::Verge { scale, offset, .. } => Mapping::Mesh { scale: *scale, offset: *offset },
            Paint::Gravel(m) => Mapping::Second { scale: [1., noise_at(m)[1]], offset: [0.; 2] },
            _ if self.plan => Mapping::Plan(1. / first[0]),
            _ => Mapping::Mesh { scale: first, offset: [0.; 2] },
        }
    }

    /// The weights of the second to fourth layers at a vertex painted `c`, for the surfaces its vertices paint.
    pub fn weights(&self, c: [u8; 4]) -> [u8; 3] {
        let c = c.map(|v| f32::from(v) / 255.);
        let paint = match &self.paint {
            Paint::Meadow => [c[1], c[2], c[3]].map(|v| 2. * v - 1. + MEADOW),
            // The terrain has no height of its own there: at 1 the rule gives twice the paint.
            Paint::Rock(step) => [c[0], step.at(c[1]) / 2., 0.],
            _ => [0.; 3],
        };
        painted(paint, |n| self.over[n].is_some()).map(|v| (v.clamp(0., 1.) * 255.).round() as u8)
    }

    /// The layers, and the picture that stands for a surface with a mask.
    pub fn read(&self, content: &Content, details: &Details, spread: &Spread) -> Result<(Option<Dds>, Layers), String> {
        let detail = |layer: &Layer| details.get(layer).ok_or_else(|| format!("{}: not read", layer.colour));
        let base = detail(&self.base)?;
        let mut drawn: [(&Detail, [f32; 2]); 4] = [(base, self.base.repeat); 4];
        let mut rise = [0.; 3];
        let mut shown = [false; 3];
        for (n, (over, contrast)) in self.over.iter().enumerate().filter_map(|(n, o)| Some((n, o.as_ref()?))) {
            let layer = match over {
                Over::Layer(layer) => layer.clone(),
                Over::Terrain(ground) => {
                    let layer = ground.heaviest(content, details, &spread.places)?;
                    let repeat = if self.plan { layer.repeat } else { layer.repeat.map(|r| r * spread.unit()) };
                    Layer { repeat, ..layer.clone() }
                }
            };
            // One whose texture is not there leaves those before it.
            if let Some(detail) = details.get(&layer) {
                (drawn[n + 1], rise[n], shown[n]) = ((detail, layer.repeat), *contrast, true);
            }
        }
        let paint: Option<(u32, u32, Vec<[f32; 3]>)> = match &self.paint {
            Paint::Verge { mask, steps, .. } => {
                let mask = texture::read(&Package::open(content, mask)?, ACROSS[1])?;
                let paint = |p: &[u8]| steps.map(|step| step.at(f32::from(p[0]) / 255.));
                let paint = mask.rgba().chunks_exact(4).map(paint).map(|[a, b]| [a, b, 0.]).collect();
                Some((mask.width, mask.height, paint))
            }
            Paint::Gravel(m) => Some((ACROSS[0], ACROSS[1], gravel(content, m)?)),
            _ => None,
        };
        let paint = paint.map(|(width, height, paint)| {
            (width, height, paint.into_iter().map(|p| painted(p, |n| shown[n])).collect::<Vec<_>>())
        });
        let picture = paint.as_ref().map(|(width, height, paint)| {
            let texels = (0..BAKE[1]).flat_map(|y| (0..BAKE[0]).map(move |x| (x, y))).flat_map(|(x, y)| {
                let at = paint[(y * height / BAKE[1] * width + x * width / BAKE[0]) as usize];
                let heights = [base.height * drawn[1].0.height, drawn[2].0.height, drawn[3].0.height];
                let colour = (0..3).fold(base.mean, |c, n| {
                    let w = cover(at[n], heights[n], rise[n]);
                    std::array::from_fn(|k| c[k] + (drawn[n + 1].0.mean[k] - c[k]) * w)
                });
                [stored(colour[0]), stored(colour[1]), stored(colour[2]), 255]
            });
            rbr_image::encode(false, BAKE[0], BAKE[1], texels.collect()).into()
        });
        let mask = paint.map(|(width, height, paint)| {
            let texels = paint.iter().flat_map(|p| [1., p[0], p[1], p[2]]).map(|v| (v * 255f32).round() as u8);
            rbr_image::encode(true, width, height, texels.collect()).into()
        });
        let layers = Layers {
            diffuse: rbr_btb_writer::textures::flat([1.; 4]).into(),
            mask,
            plan: self.plan,
            details: drawn.map(|(detail, _)| detail.dds.clone()),
            scale: drawn.map(|(_, repeat)| repeat),
            period: 0.,
            magic: 1.,
            blend: None,
            rise: Some(rise),
            normal: base.normal.clone().map(|dds| (dds, self.base.repeat)),
        };
        Ok((picture, layers))
    }
}

/// The texture of a gravel road's bumps (red) and of the noise along its tracks (blue and alpha).
const NOISE: &str = "MacroVariation/PuddleMask";

fn four(m: &Material, name: &str, or: [f64; 4]) -> [f32; 4] {
    m.colours.get(name).copied().unwrap_or(or).map(|v| v as f32)
}

/// The noise's repeats over the second coordinates and its offset.
fn noise_at(m: &Material) -> [f32; 4] {
    let [x, y, u, v] = four(m, "RoadHeightBlend_CenterNoise1UV", [1., 1., 0., 0.]);
    [x, if y == 0. { 1. } else { y }, u, v]
}

/// Where a gravel road's second and third layers, its loose stones, are painted: across the road by its width and along
/// it by one repeat of its noise. They lie high beside the wheels' tracks and least in them. The bumps, which the game
/// lays along the course, and the paint of the vertices count by their mean and not at all.
fn gravel(content: &Content, m: &Material) -> Result<Vec<[f32; 3]>, String> {
    let path = m.texture(NOISE).ok_or("a gravel road without its noise")?;
    let noise = texture::read(&Package::open(content, path)?, ACROSS[1])?;
    let texels = noise.rgba();
    let of = |name: &str, or: f64| number(m, &format!("RoadHeightBlend_{name}"), or);
    let level = |v: f32, bias: f32, spread: f32, times: f32| (((v - 0.5 + bias) * spread + 0.5) * times).clamp(0., 1.);
    let [times, spread, bias, _] = four(m, "MacroFeaturesHeightTuning", [1., 1., 0., 0.]);
    let (own_bias, own_spread, own_times) =
        (of("MacroHeightBias", 0.), of("MacroHeightPower", 1.), of("MacroHeightMul", 1.));
    let bump = |v: f32| level(level(v, bias, spread, times), own_bias, own_spread, own_times);
    let bumps = texels.chunks_exact(4).map(|p| f64::from(bump(f32::from(p[0]) / 255.))).sum::<f64>();
    let bumps = (bumps / (texels.len() / 4).max(1) as f64) as f32;
    let around = |v: f32, times: f32, spread: f32| ((v * times - 0.5) * spread + 0.5).clamp(0., 1.);
    let (distance, centre) = (of("CenterDistance", 0.), (of("CenterMultiply", 1.), of("CenterPower", 1.)));
    let stones = (of("NoiseMultiply", 1.), of("NoisePower", 1.));
    let [low, middle, high] = [1, 2, 3].map(|n| of(&format!("Layer{n}HeightValue"), 0.));
    let third = middle - of("Layer3HeightBias", 0.);
    let up = |v: f32, from: f32, to: f32| ((v - from) / (to - from).max(1e-3)).clamp(0., 1.);
    let at = noise_at(m);
    let [width, length] = ACROSS;
    let wrapped = |v: f32, side: u32| (v.rem_euclid(1.) * side as f32) as u32 % side;
    let texel = |x: u32, y: u32| {
        let u = (x as f32 + 0.5) / width as f32;
        let v = (y as f32 + 0.5) / length as f32;
        let (nx, ny) = (wrapped(u * at[0] + at[2], noise.width), wrapped(v + at[3], noise.height));
        let p = &texels[((ny * noise.width + nx) * 4) as usize..][..4];
        let [a, b] = [p[2], p[3]].map(|v| f32::from(v) / 255.);
        let mixed = if a >= 0.5 { 1. - 2. * (1. - a) * (1. - b) } else { 2. * a * b };
        let off = around(((2. * u - 1.).abs() - distance).abs(), centre.0, centre.1);
        let height = off * (1. + around(mixed, stones.0, stones.1)) * (1. + bumps);
        [up(height, low, middle), up(height, third, high), 0.]
    };
    Ok((0..length).flat_map(|y| (0..width).map(move |x| (x, y))).map(|(x, y)| texel(x, y)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verge(numbers: &[(&str, f64)], switches: &[&str]) -> Material {
        let mut m = Material { root: "/Game/M_AsphaltMaster_Adv".into(), ..Material::default() };
        for name in ["Trim_TexColor", "Trim_TexPacked", "Base_TexColor", "Mask", "Material1Color", "Material2Color"] {
            m.textures.insert(name.into(), format!("/Game/{name}").into());
        }
        m.textures.insert("Material2Packed".into(), "/Game/High".into());
        m.textures.insert("MasksA (T2d)".into(), "/Game/Masks".into());
        m.numbers.extend(numbers.iter().map(|(name, v)| ((*name).into(), *v)));
        let own = ["IsTrim", "UseTrimMasks", "UseWSPlanarUV"];
        m.switches.extend(own.iter().chain(switches).map(|name| ((*name).into(), true)));
        m
    }

    fn over(m: &Material) -> Vec<&'static str> {
        let over = Mixture::of(m).unwrap().over;
        let name = |(over, _): &(Over, f32)| if matches!(over, Over::Terrain(_)) { "terrain" } else { "road" };
        over.iter().flatten().map(name).collect()
    }

    #[test]
    fn a_road_lies_over_its_verge_where_that_is_low() {
        let m = verge(&[("TrimHeightMul", 1.), ("TrimTransitionPower", 2.)], &[]);
        let mixture = Mixture::of(&m).unwrap();
        let height = mixture.base.height.clone().unwrap();
        assert!(height.at(&[40, 0, 0, 0]) > height.at(&[200, 0, 0, 0]), "a hollow of the verge takes the asphalt");
        let Paint::Verge { steps, .. } = &mixture.paint else { panic!("a verge by its mask") };
        assert_eq!((steps[0].at(1.), steps[0].at(0.)), (1., 0.), "the mask's white is the road's side");
        assert_eq!((cover(1., 0., 0.), cover(0., 1., 0.)), (1., 0.), "whole at the road, gone at the far side");
    }

    #[test]
    fn an_outer_verge_has_the_road_on_it_only_where_its_material_lays_it() {
        let outer = ["TrimExternalBlend", "TrimCompletelBlend"];
        assert_eq!(over(&verge(&[], &[])), ["road"]);
        assert_eq!(over(&verge(&[], &outer[..1])), ["terrain"]);
        assert_eq!(over(&verge(&[], &outer)), ["road", "terrain"]);
        assert_eq!(over(&verge(&[("TrimTransitionMultiply", 0.)], &outer)), ["terrain"], "a mod turns it off so");
    }

    #[test]
    fn the_terrain_over_a_verge_stands_by_its_own_height_or_the_verges() {
        let height = |switches: &[&str]| {
            let mixture = Mixture::of(&verge(&[("TrimHeightMul", 1.)], switches)).unwrap();
            let Some((Over::Terrain(ground), _)) = &mixture.over[0] else { panic!("the terrain") };
            let own = ground.layers().find_map(|l| l.height.clone()).map(|h| h.texture.to_string());
            (mixture.base.height.is_some(), own)
        };
        assert_eq!(height(&["TrimExternalBlend"]), (false, Some("/Game/High".into())));
        assert_eq!(height(&["TrimExternalBlend", "TrimExternalHeightBlendFromTrim"]), (true, None));
    }

    #[test]
    fn a_rocks_foot_is_covered_as_far_as_its_green_says() {
        let mut m = Material { root: "/Game/M_TwoTileableMaterialsBlend2".into(), ..Material::default() };
        for name in ["Mat1_BaseColor(B)", "Material1Color", "Material2Color", "MasksA (T2d)"] {
            m.textures.insert(name.into(), "/Game/T".into());
        }
        m.switches.insert("EnableTerrainMaterialBlend".into(), true);
        let mut rock = Mixture::of(&m).unwrap();
        for green in [0u8, 51, 128, 255] {
            let paint = f32::from(rock.weights([0, green, 0, 0])[1]) / 255.;
            let covered = cover(paint, 1., 0.);
            assert!((covered - f32::from(green) / 255.).abs() < 0.01, "{green}: {covered}");
        }
        rock.over[1] = None;
        assert_eq!(rock.weights([0, 255, 0, 0]), [0; 3], "without a terrain its paint would lay the rock over itself");
    }
}
