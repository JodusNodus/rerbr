//! A colour chart for judging the exposure and the grade (ours, a measuring tool: `viewer --chart`). The 24 patches of
//! the ColorChecker Classic, at their albedos, stand [`DISTANCE`] metres from the eye at the bottom right of the view,
//! lit as our crowd is (the lit draws' day light: sun, sky, ground bounce and shadows), so they go through the
//! frame's metering, glare and tone curve as the scene does. The chart faces the eye, or lies flat as the ground does
//! ([`Facing`]). A screenshot writes where each patch landed in the image (`<png>.chart.json`), which
//! `scripts/grade-chart.py` measures against the chart's own colours.
//!
//! The view-projection's eye is in the outside views; the in-car view lights the lit draws with the cabin's light, not
//! the day's (`in_car` in `shader.wgsl`), so a chart there is not measured.

use crate::renderer::{mesh_bounds, Renderer};
use crate::stage::{
    Address, Bounds, Draw, DrawState, FaceRole, Image, Layer, Lod, Mesh, Shade, Stage, StageTexture, TextureRef,
    TextureSet, Vertex,
};
use glam::{Mat4, Vec3, Vec4};
use std::fmt::Write as _;
use std::path::Path;

/// The ColorChecker Classic's patches, row by row from the top left, as sRGB under D65 (X-Rite's published values).
pub const PATCHES: [(&str, [u8; 3]); 24] = [
    ("dark skin", [115, 82, 68]),
    ("light skin", [194, 150, 130]),
    ("blue sky", [98, 122, 157]),
    ("foliage", [87, 108, 67]),
    ("blue flower", [133, 128, 177]),
    ("bluish green", [103, 189, 170]),
    ("orange", [214, 126, 44]),
    ("purplish blue", [80, 91, 166]),
    ("moderate red", [193, 90, 99]),
    ("purple", [94, 60, 108]),
    ("yellow green", [157, 188, 64]),
    ("orange yellow", [224, 163, 46]),
    ("blue", [56, 61, 150]),
    ("green", [70, 148, 73]),
    ("red", [175, 54, 60]),
    ("yellow", [231, 199, 31]),
    ("magenta", [187, 86, 149]),
    ("cyan", [8, 133, 161]),
    ("white", [243, 243, 242]),
    ("neutral 8", [200, 200, 200]),
    ("neutral 6.5", [160, 160, 160]),
    ("neutral 5", [122, 122, 121]),
    ("neutral 3.5", [85, 85, 85]),
    ("black", [52, 52, 52]),
];
/// The frame around the patches, sRGB: the chart's black body.
const FRAME: [u8; 3] = [24, 24, 24];
const COLUMNS: usize = 6;
const ROWS: usize = 4;
/// The gap between the patches and at the frame's edge, in patch sides.
const GAP: f32 = 0.2;
/// The chart's distance from the eye, metres, its width as a share of the image's, and its centre on the screen
/// (normalized device coordinates, y up).
const DISTANCE: f32 = 3.0;
const WIDTH: f32 = 0.24;
const CENTRE: [f32; 2] = [0.66, -0.6];
/// The shallowest view onto the flat chart its depth is made up for (the sine of the eye's height over it), and its
/// centre on the screen, higher than the upright one's: drawn deeper, its near rows come lower.
const MOST_SLANT: f32 = 0.45;
const CENTRE_FLAT: [f32; 2] = [0.5, -0.45];
/// How far the frame sits behind the patches, metres.
const FRAME_BEHIND: f32 = 0.005;
/// The share of a patch's side, about its centre, that the measurement reads (clear of its edges' blur).
const SAMPLED: f32 = 0.5;

/// Which way the chart faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facing {
    /// Toward the eye, upright on the screen.
    Camera,
    /// Up, as the ground: its top row away from the eye.
    Up,
}

impl Facing {
    pub fn parse(word: &str) -> Option<Facing> {
        match word {
            "camera" => Some(Facing::Camera),
            "up" => Some(Facing::Up),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Facing::Camera => "camera",
            Facing::Up => "up",
        }
    }
}

/// The chart in a stage: its mesh's template and, once drawn, its place.
pub struct Chart {
    facing: Facing,
    template: Mesh,
    /// The chart's mesh in the stage ([`Chart::locate`]).
    slot: Option<usize>,
    /// The view-projection it was last placed for and each patch's corners there, world space.
    placed: Option<(Mat4, Vec<[Vec3; 4]>)>,
}

/// A texel whose albedo the lit draws take as `srgb`'s linear value: they take a texel `c` as albedo `c^2.2`
/// (`lit` in `shader.wgsl`).
fn texel(srgb: [u8; 3]) -> [u8; 4] {
    let albedo = |c: u8| {
        let c = f32::from(c) / 255.0;
        let linear = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        (linear.powf(1.0 / 2.2) * 255.0).round() as u8
    };
    [albedo(srgb[0]), albedo(srgb[1]), albedo(srgb[2]), 255]
}

/// The chart's size in patch sides: across and down.
fn extent() -> (f32, f32) {
    (COLUMNS as f32 + (COLUMNS + 1) as f32 * GAP, ROWS as f32 + (ROWS + 1) as f32 * GAP)
}

/// Patch `k`'s corners in the chart's own coordinates (0 to 1 across, 0 to 1 down): top left, top right, bottom right,
/// bottom left. The frame is `None`.
fn corners(k: Option<usize>) -> [(f32, f32); 4] {
    let (w, h) = extent();
    let (u0, v0, u1, v1) = match k {
        None => (0.0, 0.0, 1.0, 1.0),
        Some(k) => {
            let (col, row) = ((k % COLUMNS) as f32, (k / COLUMNS) as f32);
            let (x, y) = (GAP + col * (1.0 + GAP), GAP + row * (1.0 + GAP));
            (x / w, y / h, (x + 1.0) / w, (y + 1.0) / h)
        }
    };
    [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
}

impl Chart {
    /// Adds the chart's textures and mesh to `stage` (before the car: the playback keeps the car's mesh indices).
    pub fn add(stage: &mut Stage, facing: Facing) -> Chart {
        let first = stage.textures.keys().filter(|key| key.set == TextureSet::Character).map(|key| key.index + 1).max();
        let first = first.unwrap_or(0);
        let colours = std::iter::once(("frame", FRAME)).chain(PATCHES);
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let mut draws = Vec::new();
        for (k, (name, srgb)) in colours.enumerate() {
            let key = TextureRef { set: TextureSet::Character, index: first + k as u32 };
            let image = Some(Image::Solid(texel(srgb)));
            stage.textures.insert(key, StageTexture { request: format!("chart:{name}"), image, glow: None });
            let base = vertices.len() as u32;
            let start = indices.len();
            vertices.extend([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|uv| Vertex {
                position: [0.0; 3],
                color: [255; 4],
                uv0: [uv.0, uv.1],
                uv1: [0.5; 2],
                uv2: [0.0; 2],
                normal: [0.0, 1.0, 0.0],
                specular: [0.0; 3],
                occlusion: 0.0,
                sky_dir: 0,
                bounce: [0; 2],
                wet: 0.0,
                edge: 0.0,
            }));
            // Clockwise as seen from the eye (top left, top right, bottom right; then the bottom left's).
            indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            draws.push(Draw { indices: start..indices.len(), state: draw_state(key), lod: Lod::Always });
        }
        let template = Mesh {
            layer: Layer::Solid,
            bounds: Some(Bounds { center: Vec3::ZERO, half_extent: Vec3::ONE }),
            cell: None,
            vertices,
            indices,
            draws,
            sun_cascades: true,
        };
        stage.meshes.push(template.clone());
        stage.meshes.sort_by_key(|mesh| mesh.layer);
        Chart { facing, template, slot: None, placed: None }
    }

    /// Finds the chart's mesh in `stage` (adding meshes sorts it).
    pub fn locate(&mut self, stage: &Stage) {
        self.slot = stage.meshes.iter().position(|mesh| *mesh == self.template);
    }

    /// Places the chart in the view of `view_projection` ([`DISTANCE`] from its eye, at [`CENTRE`] on the screen).
    pub fn place(&mut self, renderer: &mut Renderer, view_projection: Mat4) {
        let Some(slot) = self.slot else { return };
        let inverse = view_projection.inverse();
        let unproject = |x: f32, y: f32, z: f32| {
            let p = inverse * Vec4::new(x, y, z, 1.0);
            p.truncate() / p.w
        };
        // Reversed depth without a far plane: depth 1 at the near plane, 0.5 at twice its distance.
        let near = unproject(0.0, 0.0, 1.0);
        let eye = 2.0 * near - unproject(0.0, 0.0, 0.5);
        let forward = (near - eye).normalize();
        // The plane across the view at the chart's distance, at screen point (x, y).
        let on_plane = |x: f32, y: f32| {
            let ray = (unproject(x, y, 1.0) - eye).normalize();
            eye + ray * (DISTANCE / ray.dot(forward))
        };
        let (middle, right, up) = (on_plane(0.0, 0.0), on_plane(1.0, 0.0), on_plane(0.0, 1.0));
        let width = 2.0 * WIDTH * (right - middle).length();
        let (w, h) = extent();
        let [x, y] = if self.facing == Facing::Up { CENTRE_FLAT } else { CENTRE };
        let centre = on_plane(x, y);
        let (across, down, normal, height) = match self.facing {
            Facing::Camera => ((right - middle).normalize(), -(up - middle).normalize(), -forward, width * h / w),
            Facing::Up => {
                let across = Vec3::new(right.x - middle.x, 0.0, right.z - middle.z).normalize_or_zero();
                let ahead = Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero();
                // Lying flat it is seen at a slant: drawn deeper by the slant, its patches show about square.
                let slant = (eye - centre).normalize().y.max(MOST_SLANT);
                (across, -ahead, Vec3::Y, width * h / w / slant)
            }
        };
        let at = |(u, v): (f32, f32)| centre + across * ((u - 0.5) * width) + down * ((v - 0.5) * height);
        let mut vertices = self.template.vertices.clone();
        let mut patches = Vec::with_capacity(PATCHES.len());
        for (k, quad) in vertices.chunks_exact_mut(4).enumerate() {
            let patch = k.checked_sub(1);
            let behind = if patch.is_none() { -normal * FRAME_BEHIND } else { Vec3::ZERO };
            let world = corners(patch).map(|c| at(c) + behind);
            for (vertex, p) in quad.iter_mut().zip(world) {
                vertex.position = p.to_array();
                vertex.normal = normal.to_array();
            }
            if patch.is_some() {
                patches.push(world);
            }
        }
        renderer.set_vertices(slot, &vertices, mesh_bounds(&vertices));
        self.placed = Some((view_projection, patches));
    }

    /// Writes where each patch landed in an image `size` pixels (`<png>.chart.json`): its centre and the half side of
    /// the square to read, with the chart's sRGB value. Nothing before the chart is placed.
    pub fn write(&self, png: &Path, size: (u32, u32)) -> std::io::Result<()> {
        let Some((view_projection, patches)) = &self.placed else { return Ok(()) };
        let pixel = |p: Vec3| {
            let clip = *view_projection * p.extend(1.0);
            let (x, y) = (clip.x / clip.w, clip.y / clip.w);
            ((x + 1.0) * 0.5 * size.0 as f32, (1.0 - y) * 0.5 * size.1 as f32)
        };
        let mut json = format!(
            "{{\"facing\": \"{}\", \"distance_m\": {DISTANCE}, \"size\": [{}, {}], \"patches\": [\n",
            self.facing.name(),
            size.0,
            size.1
        );
        for (k, (corners, (name, srgb))) in patches.iter().zip(PATCHES).enumerate() {
            let [a, b, c, d] = corners.map(pixel);
            let centre = ((a.0 + b.0 + c.0 + d.0) / 4.0, (a.1 + b.1 + c.1 + d.1) / 4.0);
            let side = |p: (f32, f32), q: (f32, f32)| (p.0 - q.0).hypot(p.1 - q.1);
            // Its height and width across (area over the side), not its sides: seen at a slant, a patch is a thin
            // parallelogram whose slanted sides are much longer than it is high.
            let area = 0.5 * ((a.0 - c.0) * (b.1 - d.1) - (b.0 - d.0) * (a.1 - c.1)).abs();
            let least = (area / side(a, b).max(1e-3)).min(area / side(b, c).max(1e-3));
            let comma = if k + 1 < patches.len() { "," } else { "" };
            let _ = writeln!(
                json,
                "  {{\"name\": \"{name}\", \"srgb\": [{}, {}, {}], \"centre\": [{:.1}, {:.1}], \"half\": {:.1}}}{comma}",
                srgb[0],
                srgb[1],
                srgb[2],
                centre.0,
                centre.1,
                0.5 * SAMPLED * least
            );
        }
        json.push_str("]}\n");
        std::fs::write(png.with_extension("chart.json"), json)
    }
}

/// A patch's draw: lit as our crowd (`characters::load::SHADE`), matte, both sides drawn.
fn draw_state(texture: TextureRef) -> DrawState {
    DrawState {
        textures: [Some(texture), None],
        address: [Address::Clamp; 2],
        second_texture: false,
        alpha_ref: None,
        mip_bias: false,
        ground: false,
        grass: None,
        cull_back: false,
        blend: false,
        depth_test: true,
        depth_write: true,
        shade: Some(Shade { ka: 1.0, kd: 0.8, m: 0.3, role: FaceRole::Body, ..Shade::default() }),
        specular: None,
        surface: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texels_give_the_patches_albedo() {
        // Neutral 5: sRGB 122 is 0.195 linear; the lit draws take the texel to the power 2.2.
        let t = texel([122, 122, 121]);
        let albedo = (f32::from(t[0]) / 255.0).powf(2.2);
        assert!((albedo - 0.195).abs() < 0.003, "{albedo}");
        assert_eq!(texel([255, 255, 255])[0], 255);
    }

    #[test]
    fn patches_tile_the_chart_row_by_row() {
        let (w, h) = extent();
        let [first, ..] = corners(Some(0));
        assert!((first.0 - GAP / w).abs() < 1e-6 && (first.1 - GAP / h).abs() < 1e-6);
        let [_, _, last, _] = corners(Some(PATCHES.len() - 1));
        assert!((1.0 - last.0 - GAP / w).abs() < 1e-6 && (1.0 - last.1 - GAP / h).abs() < 1e-6);
        assert!(corners(Some(6))[0].1 > corners(Some(5))[2].1, "row 2 starts below row 1");
    }
}
