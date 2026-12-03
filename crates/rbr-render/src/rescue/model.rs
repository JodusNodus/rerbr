//! The rescue helicopter's model: `assets/helicopter/rescue_ec135.glb`, built into the binary (CC BY-NC-SA 4.0,
//! `assets/helicopter/CREDITS.md`; made by `scripts/helicopter-convert.py`). Metres, +Y up, nose along +Z, the skids'
//! bottom at y = 0 and the main rotor's axis at x = z = 0; three nodes: `body`, and under it `main_rotor` (turning about
//! its y) and `tail_rotor` (about its x), each about its node's origin, its hub.
//!
//! Each node's mesh becomes stage meshes of its own (the glass apart, blended), in the glTF frame: the helicopter's
//! placement goes through the stage's mirror (`crate::coords`), so the triangles are wound the other way here. A
//! material's base colour (JPEG) is block-compressed at load.

use crate::stage::{Address, Draw, DrawState, FaceRole, Image, Layer, Lod, Mesh, Shade, StageTexture};
use crate::stage::{Anchor, TextureRef, TextureSet, Vertex};
use glam::Mat4;
use std::collections::{BTreeMap, HashMap};

/// The model file.
pub const GLB: &[u8] = include_bytes!("../../assets/helicopter/rescue_ec135.glb");

/// Lit like the car's paint: the section's ambient and sun, a soft highlight.
const PAINT: Shade = Shade {
    ka: 1.0,
    kd: 0.8,
    ks: 0.25,
    m: 0.3,
    fresnel_min: 0.0,
    fresnel_max: 0.0,
    kf: 0.0,
    role: FaceRole::Body,
    glow: None,
    glow_kind: 0,
    dirt: None,
    grime: 0,
    finish: None,
};
/// The cabin's glass: the car glass's Fresnel over a light tint (ours: the model's tint, 74 % opaque blue, hid the
/// crew).
const GLASS: Shade = Shade { ks: 0.6, fresnel_min: 0.1, fresnel_max: 1.0, kf: 1.0, role: FaceRole::Glass, ..PAINT };
const GLASS_TINT: [u8; 4] = [70, 96, 110, 90];

/// What a part turns about, in its node's frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spin {
    Fixed,
    /// The main rotor, about y.
    Main,
    /// The tail rotor, about x.
    Tail,
}

/// One stage mesh of the model: its mesh in its node's frame (the template the stage gets), the node's frame in the
/// model's (glTF frame; a rotor's origin is its hub) and what it turns about.
#[derive(Debug, Clone)]
pub struct Part {
    pub mesh: Mesh,
    pub node: Mat4,
    pub spin: Spin,
}

/// The model: its parts and the textures they draw with.
#[derive(Debug, Clone)]
pub struct Model {
    pub parts: Vec<Part>,
    pub textures: BTreeMap<TextureRef, StageTexture>,
}

/// Reads [`GLB`]; its textures take the character set's indices from `first_texture` on.
pub fn load(first_texture: u32) -> Result<Model, String> {
    let gltf = gltf::Gltf::from_slice(GLB).map_err(|e| e.to_string())?;
    let blob = gltf.blob.as_deref().ok_or("no binary chunk")?;
    let get = |buffer: gltf::Buffer<'_>| match buffer.source() {
        gltf::buffer::Source::Bin => Some(blob),
        gltf::buffer::Source::Uri(_) => None,
    };
    let mut textures = BTreeMap::new();
    let mut by_image = HashMap::new();
    let mut parts = Vec::new();
    // Each node with its frame in the model's, parents first.
    let scene = gltf.document.default_scene().or_else(|| gltf.document.scenes().next()).ok_or("no scene")?;
    let mut stack: Vec<(gltf::Node<'_>, Mat4)> = scene.nodes().map(|n| (n, Mat4::IDENTITY)).collect();
    while let Some((node, parent)) = stack.pop() {
        let frame = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        stack.extend(node.children().map(|child| (child, frame)));
        let Some(mesh) = node.mesh() else { continue };
        let spin = match node.name() {
            Some("main_rotor") => Spin::Main,
            Some("tail_rotor") => Spin::Tail,
            _ => Spin::Fixed,
        };
        // Per layer (solid, then the blended glass): vertices, indices, draws.
        let mut layers: [(Vec<Vertex>, Vec<u32>, Vec<Draw>); 2] = Default::default();
        for primitive in mesh.primitives() {
            let reader = primitive.reader(get);
            let positions: Vec<[f32; 3]> = reader.read_positions().ok_or("a primitive without positions")?.collect();
            let normals: Vec<[f32; 3]> =
                reader.read_normals().map_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()], Iterator::collect);
            let uvs: Vec<[f32; 2]> =
                reader.read_tex_coords(0).map_or_else(|| vec![[0.0; 2]; positions.len()], |t| t.into_f32().collect());
            let indices: Vec<u32> = match reader.read_indices() {
                Some(i) => i.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };
            let material = primitive.material();
            let glass = material.alpha_mode() == gltf::material::AlphaMode::Blend;
            let image = material.pbr_metallic_roughness().base_color_texture().map(|t| t.texture().source());
            let key = TextureRef { set: TextureSet::Character, index: first_texture + textures.len() as u32 };
            let texture = match image {
                Some(image) if !glass => *by_image.entry(Some(image.index())).or_insert_with(|| {
                    textures.insert(key, texture(&image, blob));
                    key
                }),
                _ => *by_image.entry(None).or_insert_with(|| {
                    let tint = Some(Image::Solid(GLASS_TINT));
                    textures.insert(key, StageTexture { request: "rescue:glass".into(), image: tint, glow: None });
                    key
                }),
            };
            let (vertices, all, draws) = &mut layers[usize::from(glass)];
            let base = vertices.len() as u32;
            vertices.extend(positions.iter().zip(&normals).zip(&uvs).map(|((&p, &n), &uv)| vertex(p, n, uv)));
            let first = all.len();
            // Wound the other way: the stage's mirror turns them back.
            for tri in indices.chunks_exact(3) {
                all.extend([tri[0], tri[2], tri[1]].map(|i| base + i));
            }
            draws.push(Draw { indices: first..all.len(), state: draw_state(texture, glass), lod: Lod::Always });
        }
        for (k, (vertices, indices, draws)) in layers.into_iter().enumerate() {
            if draws.is_empty() {
                continue;
            }
            let mesh = Mesh {
                layer: if k == 1 { Layer::Blended } else { Layer::Solid },
                anchor: Anchor::World,
                bounds: crate::renderer::mesh_bounds(&vertices),
                cell: None,
                vertices,
                indices,
                draws,
                sun_cascades: true,
            };
            parts.push(Part { mesh, node: frame, spin });
        }
    }
    if parts.iter().filter(|p| p.spin != Spin::Fixed).count() != 2 {
        return Err("the model needs a main_rotor and a tail_rotor node".into());
    }
    Ok(Model { parts, textures })
}

fn vertex(position: [f32; 3], normal: [f32; 3], uv: [f32; 2]) -> Vertex {
    Vertex {
        position,
        color: [255; 4],
        uv0: uv,
        uv1: uv,
        uv2: [0.0; 2],
        normal,
        specular: [0.0; 3],
        occlusion: 0.0,
        sky_dir: 0,
        bounce: [0; 2],
        wet: 0.0,
        edge: 0.0,
    }
}

/// A base colour image of the binary chunk as a DXT1 `.dds` with its mips; a missing or bad one is grey.
fn texture(image: &gltf::Image<'_>, blob: &[u8]) -> StageTexture {
    let gltf::image::Source::View { view, .. } = image.source() else {
        return StageTexture { request: "rescue:grey".into(), image: Some(Image::Solid([128; 4])), glow: None };
    };
    let request = format!("rescue:{}", image.name().unwrap_or("texture"));
    let decoded = blob.get(view.offset()..view.offset() + view.length()).and_then(rbr_btb::scene::decode_image);
    let image = match decoded {
        Some((width, height, rgba)) => Image::Dds(rbr_btb_writer::textures::encode(false, width, height, rgba)),
        None => Image::Solid([128; 4]),
    };
    StageTexture { request, image: Some(image), glow: None }
}

fn draw_state(texture: TextureRef, glass: bool) -> DrawState {
    DrawState {
        textures: [Some(texture), None],
        shadow: None,
        address: [Address::Wrap; 2],
        second_texture: false,
        alpha_ref: None,
        mip_bias: false,
        ground: false,
        grass: None,
        // The glass shows from inside the cabin too; the rotor blades are thin sheets.
        cull_back: !glass,
        blend: glass,
        depth_test: true,
        depth_write: !glass,
        shade: Some(if glass { GLASS } else { PAINT }),
        specular: None,
        surface: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn the_built_in_model_has_its_rotors_at_their_hubs() {
        let model = load(0).expect("the model loads");
        let main = model.parts.iter().find(|p| p.spin == Spin::Main).unwrap();
        let tail = model.parts.iter().find(|p| p.spin == Spin::Tail).unwrap();
        // The main rotor's hub over the origin, 3.35 m up; the tail's 5.9 m behind (nose along +z).
        let (main_hub, tail_hub) = (main.node.w_axis.truncate(), tail.node.w_axis.truncate());
        assert!(main_hub.with_y(0.0).length() < 0.01 && (main_hub.y - 3.35).abs() < 0.05, "{main_hub}");
        assert!(tail_hub.z < -5.5 && tail_hub.y > 1.5, "{tail_hub}");
        // The blades reach 5.1 m from the hub.
        let reach = main.mesh.vertices.iter().map(|v| Vec3::from(v.position).with_y(0.0).length()).fold(0.0, f32::max);
        assert!((reach - 5.1).abs() < 0.05, "{reach}");
        assert!(model.parts.iter().any(|p| p.mesh.layer == Layer::Blended));
        assert!(model.textures.values().filter(|t| matches!(t.image, Some(Image::Dds(_)))).count() >= 10);
        let triangles: usize = model.parts.iter().map(|p| p.mesh.indices.len() / 3).sum();
        assert!(triangles < 60_000, "{triangles}");
    }
}
