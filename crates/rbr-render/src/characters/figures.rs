//! The crowd's figures (ours): Microsoft Rocketbox avatars (MIT, `assets/crowd/LICENSE`, `CREDITS.md`) with our
//! vests, cameras and far LODs, built by `scripts/crowd/build.sh` and shipped in the binary, so every stage
//! has them with or without an install. Each figure's `.glb` holds its mesh, skin and textures at rest; the clips are
//! stored once per sex (`clips_m.glb`, `clips_f.glb`): all Rocketbox avatars and clips share one 3ds Max Biped, so a
//! bone's local turn plays on any figure by its name, the hips' height scaled by the figure's.
//!
//! A figure's meshes: `*_lod` (decimated) draw far ([`Lod::Far`]), the others near ([`Lod::Near`]). On snow stages
//! the figures in summer clothes (short sleeves, shorts, bare arms) are left out. A material's base colour
//! (embedded JPEG or PNG) is block-compressed at load; a mask material (hair) is alpha-tested and drawn two-sided.
//!
//! glTF is right-handed, the stage left-handed (`crate::coords`): the root mirrors z and the triangles are wound the
//! other way.

use super::anim::{Clip, Skeleton, Skin, Track};
use super::load::{Assets, Model, ModelMesh};
use crate::stage::{Address, Bounds, Draw, DrawState, Layer, Lod, Mesh, Vertex};
use glam::{Mat4, Quat, Vec3};
use rbr_formats::sgs;
use std::collections::HashMap;

/// What a figure is there for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    Spectator,
    /// A photographer (a camera, a MEDIA or PHOTO vest).
    Media,
    Marshal,
}

/// One shipped figure: its file, what it is, which clip set it takes (`true`: the women's) and its idle and reaction,
/// and whether its clothes do for snow (long sleeves, a jacket). As `scripts/crowd/specs.json`.
pub(super) struct Figure {
    pub name: &'static str,
    pub kind: Kind,
    female: bool,
    idle: &'static str,
    react: &'static str,
    pub snow: bool,
    bytes: &'static [u8],
}

macro_rules! figure {
    ($name:literal, $kind:ident, $female:literal, $idle:literal, $react:literal, $snow:literal) => {
        Figure {
            name: $name,
            kind: Kind::$kind,
            female: $female,
            idle: $idle,
            react: $react,
            snow: $snow,
            bytes: include_bytes!(concat!("../../assets/crowd/", $name, ".glb")),
        }
    };
}

#[rustfmt::skip]
pub(super) static FIGURES: [Figure; 27] = [
    figure!("spec_m_jacket_black", Spectator, false, "idle_look_around_01", "cheer_01", true),
    figure!("spec_m_older_blazer", Spectator, false, "idle_neutral_02", "claphands_01", true),
    figure!("spec_m_older_gilet", Spectator, false, "idle_breathe_01", "wave_01", true),
    figure!("spec_m_jacket_grey", Spectator, false, "idle_neutral_01", "cheer_03", true),
    figure!("spec_m_trackjacket", Spectator, false, "idle_look_around_01", "cheer_01", true),
    figure!("spec_m_denim", Spectator, false, "idle_neutral_02", "wave_01", true),
    figure!("spec_m_argyle", Spectator, false, "idle_breathe_01", "claphands_01", true),
    figure!("spec_m_older_shirt", Spectator, false, "idle_neutral_01", "wave_01", false),
    figure!("spec_m_hoodie_blue", Spectator, false, "idle_neutral_02", "cheer_03", false),
    figure!("spec_m_hoodie_grey", Spectator, false, "idle_look_around_01", "cheer_01", true),
    figure!("spec_m_sweater", Spectator, false, "idle_neutral_01", "claphands_01", true),
    figure!("spec_f_leather", Spectator, true, "idle_neutral_01", "wave_01", true),
    figure!("spec_f_jacket_dark", Spectator, true, "idle_look_around_01", "cheer_01", true),
    figure!("spec_f_hoodie", Spectator, true, "idle_neutral_02", "claphands_01", false),
    figure!("spec_f_jeans_grey", Spectator, true, "idle_breathe_01", "wave_01", false),
    figure!("spec_f_jacket_grey", Spectator, true, "idle_neutral_01", "cheer_01", true),
    figure!("spec_f_tee_green", Spectator, true, "idle_look_around_01", "claphands_01", false),
    figure!("spec_f_shirt_pink", Spectator, true, "idle_neutral_02", "wave_01", false),
    figure!("marshal_construction_orange", Marshal, false, "idle_neutral_01", "wave_01", true),
    figure!("marshal_construction_yellow", Marshal, false, "idle_look_around_01", "wave_01", true),
    figure!("marshal_construction_woman", Marshal, true, "idle_neutral_01", "wave_01", true),
    figure!("marshal_m_sweater_orange", Marshal, false, "idle_breathe_01", "wave_01", true),
    figure!("marshal_m_older_yellow", Marshal, false, "idle_neutral_02", "wave_01", true),
    figure!("marshal_f_orange", Marshal, true, "idle_neutral_01", "wave_01", true),
    figure!("media_m_denim", Media, false, "idle_neutral_01", "take_picture", true),
    figure!("media_m_brown", Media, false, "idle_look_around_01", "take_picture", true),
    figure!("media_f_tee", Media, true, "idle_neutral_02", "take_picture", false),
];

/// The clip sets: the men's and the women's.
static CLIPS: [&[u8]; 2] =
    [include_bytes!("../../assets/crowd/clips_m.glb"), include_bytes!("../../assets/crowd/clips_f.glb")];

/// The hips' bone, the one bone whose clip moves it (the others only turn).
const HIPS: &str = "Bip01 Pelvis";
/// Samples per second of a baked clip (as stored), and of the walk and run.
const RATE: f32 = 15.0;
const WALK_RATE: f32 = 30.0;
/// The walk and the run each figure is given after its idle and its reaction (a cheer, a wave, a photo), in
/// [`super::crowd::Clip`] order; its rest comes last.
const PACES: [&str; 2] = ["walk_neutral_01", "run_neutral_01"];

/// A figure read: its tree, rest and model index.
pub(super) struct Glb {
    pub skeleton: Skeleton,
    rest: Rest,
    pub model: usize,
}

impl Glb {
    /// Every node's matrix at rest, by tree node, under the root's mirror into stage axes (as a baked clip's).
    pub(super) fn rest_world(&self) -> Vec<Mat4> {
        let mut world: Vec<Mat4> = Vec::with_capacity(self.rest.len());
        for (i, node) in self.skeleton.nodes.iter().enumerate() {
            let local = match i {
                0 => Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0)),
                _ => {
                    let (t, r, s) = self.rest[i];
                    Mat4::from_scale_rotation_translation(s, r, t)
                }
            };
            world.push(node.parent.map_or(Mat4::IDENTITY, |p| world[p]) * local);
        }
        world
    }
}

/// A clip set: its tree's names and rest, and its animations' channels by that tree's node.
struct ClipSet {
    names: HashMap<String, usize>,
    rest: Rest,
    animations: Vec<Animation>,
}

/// One animation of a glTF: per tree node its channels.
struct Animation {
    name: String,
    length: f32,
    nodes: Vec<Channels>,
}

#[derive(Default, Clone)]
struct Channels {
    translation: Option<(Vec<f32>, Vec<Vec3>)>,
    rotation: Option<(Vec<f32>, Vec<Quat>)>,
    scale: Option<(Vec<f32>, Vec<Vec3>)>,
}

/// The figures of one stage's load: each read once with its clips baked.
pub(super) struct Cast {
    winter: bool,
    read: HashMap<usize, (usize, Vec<usize>)>,
    sets: [Option<ClipSet>; 2],
}

impl Cast {
    /// `winter`: a snow stage ([`super::load::Options::winter`]).
    pub(super) fn new(winter: bool) -> Cast {
        Cast { winter, read: HashMap::new(), sets: [None, None] }
    }

    /// The figures of `kind` this stage can show.
    fn choices(&self, kind: Kind) -> Vec<usize> {
        (0..FIGURES.len()).filter(|&i| FIGURES[i].kind == kind && (FIGURES[i].snow || !self.winter)).collect()
    }

    /// Figure number `pick` (wrapping) of `kind`: its model and clips ([`super::crowd::Clip`] order), read and baked
    /// once; `None` when it does not load (reported).
    pub(super) fn figure(
        &mut self,
        kind: Kind,
        pick: usize,
        models: &mut Vec<Model>,
        clips: &mut Vec<Clip>,
        assets: &mut Assets<'_>,
    ) -> Option<(usize, Vec<usize>)> {
        let choices = self.choices(kind);
        let index = *choices.get(pick % choices.len().max(1))?;
        if let Some(read) = self.read.get(&index) {
            return Some(read.clone());
        }
        let figure = &FIGURES[index];
        let wanted = |name: &str| Some(if name.ends_with("_lod") { Lod::Far } else { Lod::Near });
        let glb = match read(figure.name, figure.bytes, models, assets, wanted, &|_, _| {}) {
            Ok(glb) => glb,
            Err(e) => {
                eprintln!("crowd: {}: {e}", figure.name);
                return None;
            }
        };
        let set = usize::from(figure.female);
        if self.sets[set].is_none() {
            match clip_set(CLIPS[set]) {
                Ok(read) => self.sets[set] = Some(read),
                Err(e) => {
                    eprintln!("crowd: clips: {e}");
                    return None;
                }
            }
        }
        let set = self.sets[set].as_ref()?;
        let mut baked: Vec<usize> = [figure.idle, figure.react, PACES[0], PACES[1]]
            .iter()
            .map(|name| {
                let animation = set.animations.iter().find(|a| a.name == *name);
                if animation.is_none() {
                    eprintln!("crowd: {}: no clip {name}", figure.name);
                }
                clips.push(bake(&glb, set, animation, if PACES.contains(name) { WALK_RATE } else { RATE }));
                clips.len() - 1
            })
            .collect();
        clips.push(bake(&glb, set, None, RATE));
        baked.push(clips.len() - 1);
        self.read.insert(index, (glb.model, baked.clone()));
        Some((glb.model, baked))
    }
}

/// Reads a clip set's `.glb`.
fn clip_set(bytes: &[u8]) -> Result<ClipSet, String> {
    let gltf = gltf::Gltf::from_slice(bytes).map_err(|e| e.to_string())?;
    let get = bin(gltf.blob.as_deref());
    let (skeleton, rest, of_gltf) = tree(&gltf.document)?;
    let animations = animations(&gltf.document, &get, &of_gltf, skeleton.nodes.len());
    let names = skeleton.nodes.iter().enumerate().map(|(i, n)| (n.name.clone(), i)).collect();
    Ok(ClipSet { names, rest, animations })
}

/// A clip set's animation as a clip on a figure's tree over its length, sampled `rate` times a second: each bone's
/// turn by its name, the hips' travel scaled by the figure's hip height over the set's, every other part at the
/// figure's rest; the root mirrors the figure into stage axes. Without the animation, the rest.
fn bake(glb: &Glb, set: &ClipSet, animation: Option<&Animation>, rate: f32) -> Clip {
    let length = animation.map_or(1.0, |a| a.length.max(0.1));
    let count = ((length * rate).ceil() as usize).max(1) + 1;
    let times: Vec<f32> = (0..count).map(|k| (k as f32 / rate).min(length)).collect();
    // The hips' height at rest, the figure's over the set's.
    let figure_hip = glb.skeleton.find(HIPS).map_or(1.0, |i| glb.rest[i].0.length());
    let scale = figure_hip / set.names.get(HIPS).map_or(1.0, |&i| set.rest[i].0.length()).max(1e-3);
    let root = Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0));
    let tracks = (0..glb.skeleton.nodes.len())
        .map(|i| {
            let name = glb.skeleton.nodes[i].name.as_str();
            let channels = animation.zip(set.names.get(name)).map(|(a, &j)| &a.nodes[j]);
            let samples = times
                .iter()
                .map(|&t| match i {
                    0 => root,
                    _ => {
                        let (rt, rr, rs) = glb.rest[i];
                        let t = t.rem_euclid(length);
                        let rot = channels
                            .and_then(|c| c.rotation.as_ref())
                            .map_or(rr, |(ts, vs)| lerp(ts, vs, t, Quat::slerp));
                        let tr = match channels.and_then(|c| c.translation.as_ref()) {
                            Some((ts, vs)) if name == HIPS => lerp(ts, vs, t, Vec3::lerp) * scale,
                            _ => rt,
                        };
                        Mat4::from_scale_rotation_translation(rs, rot, tr)
                    }
                })
                .collect();
            Some(Track { times: times.clone(), samples })
        })
        .collect();
    Clip { start: 0.0, end: length, tracks, unbound: 0 }
}

fn lerp<T: Copy>(times: &[f32], values: &[T], t: f32, mix: impl Fn(T, T, f32) -> T) -> T {
    let n = times.len().min(values.len());
    if n == 1 || t <= times[0] {
        return values[0];
    }
    let i = times[..n].iter().position(|&x| t < x).unwrap_or(n - 1);
    if i == 0 || t >= times[n - 1] {
        return values[n - 1];
    }
    let f = (t - times[i - 1]) / (times[i] - times[i - 1]).max(1e-6);
    mix(values[i - 1], values[i], f)
}

/// The getter of a `.glb`'s buffer: its binary chunk.
fn bin<'a>(blob: Option<&'a [u8]>) -> impl Clone + Fn(gltf::Buffer<'_>) -> Option<&'a [u8]> {
    move |buffer: gltf::Buffer<'_>| match buffer.source() {
        gltf::buffer::Source::Bin => blob,
        gltf::buffer::Source::Uri(_) => None,
    }
}

/// A glTF scene's tree, parents first, under an added root (index 0): the nodes, their rest transforms and each
/// glTF node's index in it.
fn tree(doc: &gltf::Document) -> Result<(Skeleton, Rest, HashMap<usize, usize>), String> {
    let scene = doc.default_scene().or_else(|| doc.scenes().next()).ok_or("no scene")?;
    let mut nodes = vec![super::anim::Node { name: "FigureRoot".into(), parent: None }];
    let mut rest = vec![(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE)];
    let mut of_gltf: HashMap<usize, usize> = HashMap::new();
    let mut stack: Vec<(gltf::Node<'_>, usize)> = scene.nodes().map(|n| (n, 0)).collect();
    stack.reverse();
    while let Some((node, parent)) = stack.pop() {
        let index = nodes.len();
        of_gltf.insert(node.index(), index);
        nodes.push(super::anim::Node { name: node.name().unwrap_or_default().to_owned(), parent: Some(parent) });
        let (t, r, s) = node.transform().decomposed();
        rest.push((Vec3::from(t), Quat::from_array(r), Vec3::from(s)));
        let children: Vec<_> = node.children().map(|c| (c, index)).collect();
        stack.extend(children.into_iter().rev());
    }
    Ok((Skeleton { nodes }, rest, of_gltf))
}

/// Rest transforms (translation, rotation, scale) by tree node.
type Rest = Vec<(Vec3, Quat, Vec3)>;

/// Reads a figure's `.glb` (`label` names it in messages): its tree under a root, and the meshes of the nodes
/// `wanted` takes (by name, with the [`Lod`] they draw at) as a [`Model`] pushed to `models`, each texture's texels
/// given to `paint` with its material's name first.
pub(super) fn read(
    label: &str,
    bytes: &[u8],
    models: &mut Vec<Model>,
    assets: &mut Assets<'_>,
    wanted: impl Fn(&str) -> Option<Lod>,
    paint: &dyn Fn(&str, &mut [u8]),
) -> Result<Glb, String> {
    let gltf = gltf::Gltf::from_slice(bytes).map_err(|e| e.to_string())?;
    let blob = gltf.blob.as_deref();
    let get = bin(blob);
    let doc = &gltf.document;
    let (skeleton, rest, of_gltf) = tree(doc)?;

    let mut meshes = Vec::new();
    let mut images = HashMap::new();
    for node in doc.nodes() {
        let (Some(mesh), Some(&tree)) = (node.mesh(), of_gltf.get(&node.index())) else { continue };
        let Some(lod) = wanted(node.name().unwrap_or_default()) else { continue };
        let skin = node.skin().map(|skin| {
            let joints: Vec<Option<usize>> = skin.joints().map(|j| of_gltf.get(&j.index()).copied()).collect();
            let inverse: Vec<Mat4> = skin
                .reader(get.clone())
                .read_inverse_bind_matrices()
                .map(|it| it.map(|m| Mat4::from_cols_array_2d(&m)).collect())
                .unwrap_or_else(|| vec![Mat4::IDENTITY; joints.len()]);
            let missing = joints.iter().filter(|j| j.is_none()).count();
            Skin { nodes: joints, inverse_bind: inverse, missing }
        });
        for primitive in mesh.primitives() {
            let reader = primitive.reader(get.clone());
            let Some(positions) = reader.read_positions() else { continue };
            let positions: Vec<Vec3> = positions.map(Vec3::from).collect();
            let normals: Vec<Vec3> =
                reader.read_normals().map(|n| n.map(Vec3::from).collect()).unwrap_or(vec![Vec3::Y; positions.len()]);
            let joints: Option<Vec<[u16; 4]>> = reader.read_joints(0).map(|j| j.into_u16().collect());
            let weights: Option<Vec<[f32; 4]>> = reader.read_weights(0).map(|w| w.into_f32().collect());
            let indices: Vec<u32> = match reader.read_indices() {
                Some(i) => i.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };
            let skin_weights: Vec<sgs::SkinWeight> = (0..positions.len())
                .map(|v| match (&skin, &joints, &weights) {
                    (Some(_), Some(j), Some(w)) => {
                        let mut slots: Vec<(i32, f32)> =
                            (0..4).filter(|&k| w[v][k] > 0.0).map(|k| (i32::from(j[v][k]) * 0x40, w[v][k])).collect();
                        slots.resize(4, (sgs::NO_BONE, 0.0));
                        sgs::SkinWeight {
                            weights: std::array::from_fn(|k| slots[k].1),
                            offsets: std::array::from_fn(|k| slots[k].0),
                        }
                    }
                    // Unskinned: no weight, so the vertex follows its node ([`super::anim::skin_vertex`]).
                    _ => sgs::SkinWeight { weights: [0.0; 4], offsets: [sgs::NO_BONE; 4] },
                })
                .collect();
            let material = primitive.material();
            // A blended material (hair) is alpha-tested too: the people are drawn in the opaque pass.
            let cut = material.alpha_mode() != gltf::material::AlphaMode::Opaque;
            let pbr = material.pbr_metallic_roughness();
            let image = pbr.base_color_texture().map(|info| info.texture().source());
            let texture = match image.and_then(|image| {
                let paint = |rgba: &mut [u8]| paint(material.name().unwrap_or_default(), rgba);
                image_texture(label, &image, cut, blob, &mut images, assets, &paint)
            }) {
                Some(texture) => texture,
                None => {
                    let colour = pbr.base_color_factor();
                    let srgb = |c: f32| (c.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
                    let name = format!("standin:{:02x}{:02x}{:02x}", srgb(colour[0]), srgb(colour[1]), srgb(colour[2]));
                    assets.plain(&name, [srgb(colour[0]), srgb(colour[1]), srgb(colour[2]), 255])
                }
            };
            let uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|t| t.into_f32().collect())
                .unwrap_or_else(|| vec![[0.5; 2]; positions.len()]);
            // Mirrored into stage axes, so the winding turns.
            let mut wound = Vec::with_capacity(indices.len());
            for tri in indices.chunks_exact(3) {
                wound.extend([tri[0], tri[2], tri[1]]);
            }
            let vertices = positions
                .iter()
                .zip(&normals)
                .zip(&uvs)
                .map(|((p, n), uv)| Vertex {
                    position: p.to_array(),
                    color: [255, 255, 255, 255],
                    uv0: *uv,
                    uv1: [0.5; 2],
                    uv2: [0.0; 2],
                    normal: n.to_array(),
                    specular: [0.0; 3],
                    occlusion: 0.0,
                    sky_dir: 0,
                    bounce: [0; 2],
                    wet: 0.0,
                    edge: 0.0,
                })
                .collect();
            let template = Mesh {
                layer: Layer::Solid,
                bounds: Some(Bounds { center: Vec3::ZERO, half_extent: Vec3::ONE }),
                cell: None,
                vertices,
                draws: vec![Draw { indices: 0..wound.len(), state: draw_state(texture, cut), lod: Lod::Always }],
                indices: wound,
                sun_cascades: true,
            };
            meshes.push(ModelMesh {
                positions,
                normals,
                weights: skin_weights,
                skin: skin.clone().unwrap_or(Skin { nodes: Vec::new(), inverse_bind: Vec::new(), missing: 0 }),
                node: Some(tree),
                template,
                lod,
            });
        }
    }
    if meshes.is_empty() {
        return Err("no mesh".into());
    }
    eprintln!("crowd: {label}: {} nodes, {} meshes", skeleton.nodes.len(), meshes.len());
    models.push(Model { skeleton: skeleton.clone(), meshes });
    Ok(Glb { skeleton, rest, model: models.len() - 1 })
}

/// A glTF's animations, their channels by tree node (`of_gltf`, [`tree`]).
fn animations<'a>(
    doc: &gltf::Document,
    get: &(impl Clone + Fn(gltf::Buffer<'_>) -> Option<&'a [u8]>),
    of_gltf: &HashMap<usize, usize>,
    count: usize,
) -> Vec<Animation> {
    let mut animations = Vec::new();
    for animation in doc.animations() {
        let mut channels = vec![Channels::default(); count];
        let mut length: f32 = 0.0;
        for channel in animation.channels() {
            let Some(&node) = of_gltf.get(&channel.target().node().index()) else { continue };
            let reader = channel.reader(get.clone());
            let (Some(inputs), Some(outputs)) = (reader.read_inputs(), reader.read_outputs()) else { continue };
            let times: Vec<f32> = inputs.collect();
            length = length.max(times.last().copied().unwrap_or(0.0));
            let cubic = channel.sampler().interpolation() == gltf::animation::Interpolation::CubicSpline;
            // A cubic spline's outputs are (in tangent, value, out tangent): the value alone, linearly.
            let pick = |k: usize| !cubic || k % 3 == 1;
            match outputs {
                gltf::animation::util::ReadOutputs::Translations(v) => {
                    let v = v.enumerate().filter(|(k, _)| pick(*k)).map(|(_, x)| Vec3::from(x)).collect();
                    channels[node].translation = Some((times, v));
                }
                gltf::animation::util::ReadOutputs::Rotations(v) => {
                    let v =
                        v.into_f32().enumerate().filter(|(k, _)| pick(*k)).map(|(_, x)| Quat::from_array(x)).collect();
                    channels[node].rotation = Some((times, v));
                }
                gltf::animation::util::ReadOutputs::Scales(v) => {
                    let v = v.enumerate().filter(|(k, _)| pick(*k)).map(|(_, x)| Vec3::from(x)).collect();
                    channels[node].scale = Some((times, v));
                }
                gltf::animation::util::ReadOutputs::MorphTargetWeights(_) => {}
            }
        }
        animations.push(Animation { name: animation.name().unwrap_or_default().to_owned(), length, nodes: channels });
    }
    animations
}

/// A glTF image (embedded in the `.glb`) as a texture: decoded, block-compressed with its mips (DXT5 for a cut-out
/// material, else DXT1), once per image, its texels first given to `paint`.
fn image_texture(
    label: &str,
    image: &gltf::Image<'_>,
    cut: bool,
    blob: Option<&[u8]>,
    images: &mut HashMap<usize, crate::stage::TextureRef>,
    assets: &mut Assets<'_>,
    paint: &dyn Fn(&mut [u8]),
) -> Option<crate::stage::TextureRef> {
    if let Some(&texture) = images.get(&image.index()) {
        return Some(texture);
    }
    let gltf::image::Source::View { view, .. } = image.source() else { return None };
    let bytes = blob?.get(view.offset()..view.offset() + view.length())?;
    let (width, height, mut rgba) = rbr_image::decode_image(bytes)?;
    paint(&mut rgba);
    let dds = rbr_image::encode(cut, width, height, rgba);
    let texture = assets.ours(&format!("crowd:{label}#{}", image.index()), crate::stage::Image::Dds(dds));
    images.insert(image.index(), texture);
    Some(texture)
}

fn draw_state(texture: crate::stage::TextureRef, cut: bool) -> DrawState {
    DrawState {
        textures: [Some(texture), None],
        address: [Address::Wrap; 2],
        second_texture: false,
        alpha_ref: cut.then_some(super::load::ALPHA_REF),
        mip_bias: false,
        ground: false,
        grass: None,
        cull_back: !cut,
        blend: false,
        depth_test: true,
        depth_write: true,
        shade: Some(super::load::SHADE),
        specular: None,
        surface: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every shipped figure parses, has near and far meshes, and every bone its clip
    /// set turns; both clip sets hold every clip a figure is given.
    #[test]
    fn every_figure_and_clip_reads() {
        let sets: Vec<ClipSet> = CLIPS.iter().map(|b| clip_set(b).expect("clip set")).collect();
        for figure in &FIGURES {
            let gltf = gltf::Gltf::from_slice(figure.bytes).unwrap_or_else(|e| panic!("{}: {e}", figure.name));
            let (skeleton, _, _) = tree(&gltf.document).unwrap_or_else(|e| panic!("{}: {e}", figure.name));
            let meshes: Vec<String> = gltf
                .document
                .nodes()
                .filter(|n| n.mesh().is_some())
                .filter_map(|n| n.name().map(str::to_owned))
                .collect();
            assert!(meshes.iter().any(|m| m.ends_with("_lod")), "{}: no far LOD {meshes:?}", figure.name);
            assert!(meshes.iter().any(|m| !m.ends_with("_lod")), "{}: no near mesh", figure.name);
            let set = &sets[usize::from(figure.female)];
            for name in [figure.idle, figure.react, PACES[0], PACES[1]] {
                let animation = set.animations.iter().find(|a| a.name == name);
                let animation = animation.unwrap_or_else(|| panic!("{}: no clip {name}", figure.name));
                for (node, channels) in animation.nodes.iter().enumerate() {
                    if channels.rotation.is_some() {
                        let bone = set.names.iter().find(|(_, &i)| i == node).map(|(n, _)| n).unwrap();
                        assert!(skeleton.find(bone).is_some(), "{}: no {bone} for {name}", figure.name);
                    }
                }
            }
        }
    }
}
