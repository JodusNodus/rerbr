// The sun's shadow cascades (renderer addition, `sun.rs`): stage draws drawn from the sun, depth only. The alpha-tested draws
// drop their cut-out texels at the alpha reference, so foliage casts its leaves, not its cards.

struct Cascade {
    matrix: mat4x4<f32>,
    // How far the backdrop's draws (instance 1) are moved, world metres (`sun::backdrop_drop`).
    drop: vec4<f32>,
}

// The head of `Mode` in `shader.wgsl`.
struct Mode {
    second_texture: u32,
    alpha_test: u32,
    alpha_ref: f32,
    mip_bias: f32,
    cutout: u32,
}

@group(0) @binding(0) var<uniform> cascade: Cascade;
@group(1) @binding(0) var texture0: texture_2d<f32>;
@group(1) @binding(2) var texture_sampler: sampler;
@group(1) @binding(3) var<uniform> mode: Mode;
// `texture0`'s alpha for `fs_sun` (`sun_cut.rs`), or `texture0` itself where it has none.
@group(1) @binding(13) var cut_texture: texture_2d<f32>;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(2) uv0: vec2<f32>,
    // y 1 on grass (`foliage.rs`).
    @location(6) specular: vec3<f32>,
}

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv0: vec2<f32>,
}

@vertex
fn vs_sun(v: VertexIn, @builtin(instance_index) instance: u32) -> Out {
    var out: Out;
    // Grass casts no shadow: outside the clip volume.
    if (mode.cutout != 0u && v.specular.y != 0.0) {
        out.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
        return out;
    }
    let backdrop = instance == 1u;
    out.clip = cascade.matrix * vec4<f32>(v.position + select(vec3<f32>(0.0), cascade.drop.xyz, backdrop), 1.0);
    // Casters further toward the sun than the near plane stay on it rather than being clipped (pancaking). Past the far
    // plane they are clipped, the backdrop's too: what lies there shades nothing in the map, and a vertex held on that
    // plane bent its triangle toward the sun, so the backdrop's large triangles shaded the road a low sun lit.
    out.clip.z = max(out.clip.z, 0.0);
    out.uv0 = v.uv0;
    return out;
}

// A placement of an instanced BTB mesh (`stage::placed`, `InstanceIn` in `shader.wgsl`): the matrix's rows.
struct InstanceIn {
    @location(11) row0: vec4<f32>,
    @location(12) row1: vec4<f32>,
    @location(13) row2: vec4<f32>,
}

// `vs_sun` for an instanced mesh: no backdrop among them.
@vertex
fn vs_sun_placed(v: VertexIn, i: InstanceIn) -> Out {
    var out: Out;
    if (mode.cutout != 0u && v.specular.y != 0.0) {
        out.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
        return out;
    }
    let p = vec4<f32>(v.position, 1.0);
    out.clip = cascade.matrix * vec4<f32>(dot(i.row0, p), dot(i.row1, p), dot(i.row2, p), 1.0);
    out.clip.z = max(out.clip.z, 0.0);
    out.uv0 = v.uv0;
    return out;
}

// Levels finer than the footprint the cut-out alpha is read at (`fs_sun`).
const SUN_ALPHA_FINER: f32 = 3.0;

@fragment
fn fs_sun(v: Out) {
    // The cut-out texel at `SUN_ALPHA_FINER` levels finer than the map texel's footprint, one level (no anisotropy).
    // Level 0 read the upscaled foliage (up to 4096 a card) scattered over each map texel: DiRT Ouninpohja's second
    // cascade 3.1 ms, 0.95 so (2026-11-26). At the footprint (0.7 ms) the coarser alpha filled the crowns' gaps,
    // flattening their sun-dapple; the implicit level's anisotropic filtering cost more on RSF and BTB.
    if (mode.alpha_test != 0u || mode.cutout != 0u) {
        let size = textureDimensions(texture0);
        let texels = v.uv0 * vec2<f32>(size);
        let across = max(length(dpdx(texels)), length(dpdy(texels)));
        let footprint = log2(max(across, 1e-6)) + mode.mip_bias;
        // The mask (`sun_cut.rs`) holds those texels side by side, from the texture's level `first`: the finer texel
        // read from the texture is 8 texels from its neighbour's, a cache miss a fragment (Ouninpohja's cascades 8.35
        // ms at 4096, 2026-12-16).
        let mask = textureDimensions(cut_texture);
        let level = footprint - log2(f32(size.x) / f32(mask.x));
        var alpha: f32;
        if (mask.x != size.x && level >= 0.0) {
            let at = min(u32(level + 0.5), textureNumLevels(cut_texture) - 1u);
            let within = vec2<f32>(textureDimensions(cut_texture, at));
            alpha = textureLoad(cut_texture, vec2<i32>(min(fract(v.uv0) * within, within - 1.0)), at).r;
        } else {
            alpha = textureSampleLevel(texture0, texture_sampler, v.uv0, max(footprint - SUN_ALPHA_FINER, 0.0)).a;
        }
        if (alpha <= mode.alpha_ref) {
            discard;
        }
    }
}

// On `Detail::Ultra` the third cascade is drawn at half the layer's texels (`sun::COARSE`) and copied up into its layer,
// each drawn texel to 2x2, so its readers see the layer they always did.
@group(0) @binding(1) var coarse: texture_depth_2d;

// One triangle over the layer.
@vertex
fn vs_coarse(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
}

@fragment
fn fs_coarse(@builtin(position) at: vec4<f32>) -> @builtin(frag_depth) f32 {
    return textureLoad(coarse, vec2<i32>(at.xy) / 2, 0);
}

// The still casters' map laid back texel by texel where the moving ones were drawn (`sun::Still`).
@fragment
fn fs_still(@builtin(position) at: vec4<f32>) -> @builtin(frag_depth) f32 {
    return textureLoad(coarse, vec2<i32>(at.xy), 0);
}
