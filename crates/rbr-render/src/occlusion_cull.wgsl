// GPU occlusion culling of the main view (`renderer::occlusion_cull`, ours): a farthest-depth (the minimum of the
// reversed depth) pyramid of the depth the prepass laid, and the cull compute over the multi-draw arguments recorded
// after it. A draw whose box's nearest depth is behind the farthest depth laid in every texel its screen rectangle
// covers at the pyramid level it fits is drawn by nothing that can show, so its `instance_count` is set to 0.

struct Params {
    view_projection: mat4x4<f32>,
    // The frame's size in pixels, and level 0's (the padded frame halved).
    size: vec2<u32>,
    level0: vec2<u32>,
    first: u32,
    count: u32,
    levels: u32,
    // Keep a draw with any corner at or behind this view distance (the near plane, `coords::NEAR`).
    near: f32,
    // Cull only behind the farthest depth by more than this share of it, toward keeping.
    eps: f32,
    pad: u32,
    pad2: u32,
    pad3: u32,
}

struct CullBox {
    low: vec4<f32>,
    high: vec4<f32>,
    flag: u32,
    pad: array<u32, 3>,
}

struct DrawArgs {
    index_count: u32,
    instance_count: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> boxes: array<CullBox>;
@group(0) @binding(2) var<storage, read_write> args: array<DrawArgs>;
@group(0) @binding(3) var pyramid: texture_2d<f32>;
// Culled draws, culled triangles (ours, read back only under `RBR_OCCLUSION=stats`).
@group(0) @binding(4) var<storage, read_write> counters: array<atomic<u32>, 2>;

// Level 0 of the pyramid (`cs_down` writes it, `cs_halve` the rest): the farthest of its 2x2 frame texels, a texel
// outside the frame counting as depth 0 (infinitely far), so a cell reaching past the frame never culls.
@group(0) @binding(5) var level0: texture_storage_2d<r32float, write>;
@group(0) @binding(6) var below: texture_2d<f32>;
@group(0) @binding(7) var frame_depth: texture_depth_2d;

fn depth_at(at: vec2<u32>) -> f32 {
    var depth = 0.0;
    if (all(at < textureDimensions(frame_depth))) {
        depth = textureLoad(frame_depth, at, 0);
    }
    return depth;
}

// Level 0 from the frame's depth: `id` a texel of it.
@compute @workgroup_size(8, 8)
fn cs_down(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(level0))) {
        return;
    }
    var farthest = 1.0;
    for (var k = 0u; k < 4u; k++) {
        farthest = min(farthest, depth_at(id.xy * 2u + vec2<u32>(k & 1u, k >> 1u)));
    }
    textureStore(level0, id.xy, vec4<f32>(farthest, 0.0, 0.0, 0.0));
}

// A level from the one below it: the farthest of its 2x2 texels; `id` a texel of this level.
@compute @workgroup_size(8, 8)
fn cs_halve(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(level0))) {
        return;
    }
    let at = id.xy * 2u;
    var farthest = 1.0;
    for (var k = 0u; k < 4u; k++) {
        let p = at + vec2<u32>(k & 1u, k >> 1u);
        var depth = 0.0;
        if (all(p < textureDimensions(below))) {
            depth = textureLoad(below, p, 0).r;
        }
        farthest = min(farthest, depth);
    }
    textureStore(level0, id.xy, vec4<f32>(farthest, 0.0, 0.0, 0.0));
}

// One thread per argument of the culled range, at `params.first` in the buffers: keep it unless its box (flag 0:
// none) projects wholly inside the frame, in front of the near plane, and behind the farthest depth laid over the
// texels of the pyramid level its rectangle spans at most 2x2 of.
@compute @workgroup_size(64)
fn cs_cull(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= params.count) {
        return;
    }
    let at = params.first + id.x;
    let b = boxes[at];
    if (b.flag == 0u) {
        return;
    }
    var lo = vec2<f32>(f32(params.size.x), f32(params.size.y));
    var hi = vec2<f32>(0.0);
    var nearest = 0.0;
    for (var k = 0u; k < 8u; k++) {
        let corner = mix(
            b.low.xyz,
            b.high.xyz,
            vec3<f32>(f32(k & 1u), f32((k >> 1u) & 1u), f32((k >> 2u) & 1u)),
        );
        let clip = params.view_projection * vec4<f32>(corner, 1.0);
        if (clip.w <= params.near) {
            return;
        }
        let ndc = clip.xy / clip.w;
        lo = min(lo, vec2<f32>((ndc.x * 0.5 + 0.5) * f32(params.size.x), (0.5 - ndc.y * 0.5) * f32(params.size.y)));
        hi = max(hi, vec2<f32>((ndc.x * 0.5 + 0.5) * f32(params.size.x), (0.5 - ndc.y * 0.5) * f32(params.size.y)));
        nearest = max(nearest, clip.z / clip.w);
    }
    lo = max(lo, vec2<f32>(0.0));
    hi = min(hi, vec2<f32>(f32(params.size.x), f32(params.size.y)));
    if (any(hi <= lo)) {
        return;
    }
    // The level whose texels the rectangle spans at most 2x2 of (level 0's texel is 2 pixels).
    var mip = 0u;
    loop {
        let scale = 1u << (mip + 1u);
        let span = vec2<u32>(u32(hi.x) / scale, u32(hi.y) / scale) - vec2<u32>(u32(lo.x) / scale, u32(lo.y) / scale);
        if ((span.x < 2u && span.y < 2u) || mip + 1u >= params.levels) {
            break;
        }
        mip++;
    }
    let scale = 1u << (mip + 1u);
    let dims = max(params.level0 >> vec2<u32>(mip), vec2<u32>(1u));
    let first_texel = vec2<u32>(u32(lo.x) / scale, u32(lo.y) / scale);
    let last_texel = min(vec2<u32>(u32(hi.x) / scale, u32(hi.y) / scale), dims - vec2<u32>(1u));
    var farthest = 1.0;
    for (var y = first_texel.y; y <= last_texel.y; y++) {
        for (var x = first_texel.x; x <= last_texel.x; x++) {
            farthest = min(farthest, textureLoad(pyramid, vec2<i32>(i32(x), i32(y)), i32(mip)).r);
        }
    }
    if (nearest < farthest * (1.0 - params.eps)) {
        let triangles = args[at].index_count / 3u * args[at].instance_count;
        args[at].instance_count = 0u;
        _ = atomicAdd(&counters[0], 1u);
        _ = atomicAdd(&counters[1], triangles);
    }
}
