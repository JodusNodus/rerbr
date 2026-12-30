//! The stage's soft ground decals and wire fences: a renderer addition, always on.
//!
//! The game's factory gives object items (flags `0x15`) a blend state: alpha blend `SRCALPHA` / `INVSRCALPHA`, alpha
//! test `> 0` (`HH_TM2_12E0_Factory` 0x100512e0). The capture at the default quality shows them only cut at 60/255,
//! opaque, as the stage draws them ([`OBJECT_ALPHA_REF`]); what selects the blend is not traced. A decal whose alpha
//! never nears opaque loses most of itself to that cut and the rest turns solid: the RSF skid marks (black, alpha at
//! most 170) draw as hard black shapes. So the draws of soft textures lying on the ground blend instead, after the
//! rest of the stage. Over the retail stages and the RSF samples these are the skid marks of 129, 369 and 370 and the
//! sand patches (`sablepng`) of 129; no retail draw.
//! A thin wire mesh loses every texel to the cut in the smaller mips. Blend its coverage there ([`wire_alpha`]),
//! keeping the cut up close and in the sun's maps. Other upright cut-outs keep the cut at every distance.

use crate::foliage::{structure, test_texels, texels_at};
use crate::stage::{Draw, Layer, Mesh, Stage, TextureRef, OBJECT_ALPHA_REF};
use glam::Vec3;
use std::collections::HashMap;
use std::num::NonZeroU8;

/// A texture is soft when none of its texels' alpha reaches this.
const SOFT: u8 = 230;
/// A draw lies on the ground when its triangles' area-weighted normal is at least this level (cosine to the vertical,
/// within 32 degrees): the skid marks on 369's climbing start are at 0.89, a pole's arm on it (`PHONE055`) at 0.76,
/// upright cut-outs near 0.
const LEVEL: f32 = 0.85;

/// A guess at the footprint that separates fine wire from planks and posts. Even the densest part
/// of the wire falls below the cut three mip levels down.
const WIRE_FOOTPRINT: usize = 8;

/// Dividing filtered alpha by the alpha per covered texel recovers the share that passes the cut up close.
/// Scaling the mip to pass a fixed cut cannot do this when all its texels have the same alpha.
fn wire_alpha(stage: &Stage, texture: TextureRef, width: usize, rgba: &[u8]) -> Option<NonZeroU8> {
    if width < WIRE_FOOTPRINT
        || rgba.len() / 4 / width < WIRE_FOOTPRINT
        || !structure(&stage.texture_names.get(&texture)?.file_name)
    {
        return None;
    }
    let (_, far) = texels_at(stage, texture, (width / WIRE_FOOTPRINT) as u32)?;
    let peak = far.chunks_exact(4).map(|p| p[3]).max()?;
    if peak == 0 || peak > OBJECT_ALPHA_REF {
        return None;
    }
    let covered = rbr_image::coverage(rgba, OBJECT_ALPHA_REF);
    let mean = rgba.chunks_exact(4).map(|p| u64::from(p[3])).sum::<u64>() as f32 / (rgba.len() / 4) as f32;
    // If even opaque wires could not account for that much alpha, the gaps themselves are translucent.
    if covered == 0.0 || mean > 255.0 * covered {
        return None;
    }
    NonZeroU8::new((mean / covered).round() as u8)
}

/// Moves the draws that blend to the end of the stage, keeping mesh indices stable. Only their draw
/// state changes, so another draw using the same texture keeps its own cut.
pub fn blend_objects(stage: &mut Stage) -> usize {
    let mut tested = HashMap::new();
    let mut blend = |stage: &Stage, mesh: &Mesh, draw: &mut Draw| {
        let state = &draw.state;
        let [Some(texture), None] = state.textures else { return false };
        if state.alpha_ref != Some(OBJECT_ALPHA_REF) || state.blend || !state.depth_write {
            return false;
        }
        let (soft, wire) = *tested.entry(texture).or_insert_with(|| {
            let Some((width, rgba)) = test_texels(stage, texture) else { return (false, None) };
            let soft = rgba.chunks_exact(4).all(|texel| texel[3] < SOFT);
            (soft, wire_alpha(stage, texture, width, &rgba))
        });
        if !soft && wire.is_none() {
            return false;
        }
        match (level(mesh, draw), soft, wire) {
            (true, true, _) => draw.state.alpha_ref = Some(0),
            (false, _, Some(alpha)) => draw.state.wire_alpha = Some(alpha),
            _ => return false,
        }
        draw.state.blend = true;
        draw.state.depth_write = false;
        true
    };
    let mut blended = Vec::new();
    for index in 0..stage.meshes.len() {
        if stage.meshes[index].layer != Layer::Solid {
            continue;
        }
        let mut draws = std::mem::take(&mut stage.meshes[index].draws);
        let moved: Vec<_> = draws.extract_if(.., |draw| blend(stage, &stage.meshes[index], draw)).collect();
        let mesh = &mut stage.meshes[index];
        mesh.draws = draws;
        if moved.is_empty() {
            continue;
        }
        let mut copy = if mesh.draws.is_empty() { std::mem::take(mesh) } else { mesh.clone() };
        copy.layer = Layer::Blended;
        copy.draws = moved;
        blended.push(copy);
    }
    let moved = blended.iter().map(|mesh| mesh.draws.len()).sum();
    stage.meshes.extend(blended);
    moved
}

/// Whether `draw`'s triangles lie level, either side up (object items are double-sided).
fn level(mesh: &Mesh, draw: &Draw) -> bool {
    let position = |i: u32| Vec3::from(mesh.vertices[i as usize].position);
    let (mut up, mut area) = (0.0, 0.0);
    for triangle in mesh.indices[draw.indices.clone()].chunks_exact(3) {
        let [a, b, c] = [triangle[0], triangle[1], triangle[2]].map(position);
        let normal = (b - a).cross(c - a);
        up += normal.y.abs();
        area += normal.length();
    }
    area > 0.0 && up >= LEVEL * area
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::{testing, DrawState, Image, StageTexture, TextureName, TextureSet};
    use rbr_formats::dds;

    const TEXTURE: TextureRef = TextureRef { set: TextureSet::Stage, index: 1 };

    fn scene(name: &str, alpha: impl Fn(usize, usize) -> u8) -> Stage {
        let rgba: Vec<_> = (0..32 * 32).flat_map(|i| [100, 100, 100, alpha(i % 32, i / 32)]).collect();
        let image = Image::Dds(dds::with_mips(&dds::rgba8_file(32, 32, &rgba)).unwrap());
        let mut stage = Stage::default();
        stage
            .texture_names
            .insert(TEXTURE, TextureName { track: String::new(), file_name: name.into(), ground: false });
        stage.textures.insert(TEXTURE, StageTexture { request: name.into(), image: Some(image), glow: None });
        let state =
            DrawState { textures: [Some(TEXTURE), None], alpha_ref: Some(OBJECT_ALPHA_REF), ..Default::default() };
        stage.meshes.push(testing::flat(&[[Vec3::ZERO, Vec3::X, Vec3::Y]], Vec3::Z, state));
        stage
    }

    #[test]
    fn uniform_far_mips_show_the_wire_share_without_changing_a_shared_texture() {
        // One strand per eight rows. Its last mip is uniform and entirely below the object's cut.
        let mut stage = scene("wire_fence.dds", |_, y| if y % 8 == 0 { 160 } else { 0 });
        let original = stage.textures.clone();
        let mut other = stage.meshes[0].draws[0].clone();
        other.state.alpha_ref = Some(127);
        stage.meshes[0].draws.push(other.clone());

        blend_objects(&mut stage);
        assert_eq!(stage.textures, original);
        assert_eq!(stage.meshes[0].draws, [other]);
        let wire = stage.meshes.last().unwrap();
        assert_eq!(wire.layer, Layer::Blended);
        let state = wire.draws[0].state;
        assert!(state.blend && !state.depth_write);
        assert_eq!(state.alpha_ref, Some(OBJECT_ALPHA_REF), "the sun still cuts individual strands");
        let (_, far) = texels_at(&stage, TEXTURE, 1).unwrap();
        let opacity = f32::from(far[3]) / f32::from(state.wire_alpha.unwrap().get());
        assert!((opacity - 0.125).abs() < 0.01, "far opacity {opacity}");
    }

    #[test]
    fn planks_empty_cards_and_sparse_plants_keep_their_cut() {
        let mut planks = scene("fence.dds", |x, _| if x < 8 { 255 } else { 0 });
        let mut empty = scene("fence.dds", |_, _| 0);
        let mut plant = scene("leaves.dds", |x, _| if x % 8 == 0 { 255 } else { 0 });
        for stage in [&mut planks, &mut empty, &mut plant] {
            let original = stage.meshes.clone();
            blend_objects(stage);
            assert_eq!(stage.meshes, original);
        }
    }

    #[test]
    fn a_soft_decal_blends_only_on_the_ground_and_casts_no_wire_shadow() {
        let mut stage = scene("skid.dds", |_, _| 140);
        let state = stage.meshes[0].draws[0].state;
        stage.meshes.push(testing::flat(&[[Vec3::ZERO, Vec3::X, Vec3::Z]], Vec3::Y, state));
        assert_eq!(blend_objects(&mut stage), 1);
        assert_eq!(stage.meshes[0].draws[0].state, state);
        let decal = stage.meshes.last().unwrap().draws[0].state;
        assert!(decal.blend && !decal.depth_write && decal.wire_alpha.is_none());
        assert_eq!(decal.alpha_ref, Some(0));
    }
}
