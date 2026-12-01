// The curved panel's warp: each window pixel mapped onto the exact cylinder and sampling the one flat view
// (`curved.rs`). Panel pixel (u, v) in [0, 1]², v down: φ = (2u − 1)α about the curve centre, y = (0.5 − v)H up, on
// the cylinder (R sin φ, y, middle − R(1 − cos φ)), the stable form of (R sin φ, y, c + R cos φ).

struct WarpUniform {
    c: f32,
    radius: f32,
    alpha: f32,
    height: f32,
    tx: f32,
    ty: f32,
    middle: f32,
    _pad: f32,
}

@group(0) @binding(0) var flat: texture_2d<f32>;
@group(0) @binding(1) var flat_sampler: sampler;
@group(0) @binding(2) var<uniform> warp: WarpUniform;

struct WarpOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) panel_uv: vec2<f32>,
}

// One triangle over the target, its uv the panel pixel (v down).
@vertex
fn vs_warp(@builtin(vertex_index) index: u32) -> WarpOut {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return WarpOut(vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

@fragment
fn fs_warp(in: WarpOut) -> @location(0) vec4<f32> {
    let phi = (2.0 * in.panel_uv.x - 1.0) * warp.alpha;
    let y = (0.5 - in.panel_uv.y) * warp.height;
    let pz = warp.middle - warp.radius * (1.0 - cos(phi));
    let px = warp.radius * sin(phi);
    let ndc = vec2<f32>(px / pz / warp.tx, y / pz / warp.ty);
    let suv = vec2<f32>(0.5 + 0.5 * ndc.x, 0.5 - 0.5 * ndc.y);
    return textureSampleLevel(flat, flat_sampler, suv, 0.0);
}
