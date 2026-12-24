// The in-car crew skinned on the GPU (`renderer/skinning.rs`, ours): each vertex of a skinned mesh from its rest
// position and normal by the weighted sum of its bones' matrices, as `characters::anim::skin_vertex`, written into the
// mesh's own vertices in the shared vertex buffer with where it sees the cabin's sky (`car::cabin::with_seen`). Before
// that, where the frame drawn last had it goes into the motion's previous positions (`renderer/motion.rs`).

struct Params {
    // The vertices, and the first's word in `vertices` and its float in `previous`.
    count: u32,
    vertex_start: u32,
    previous_start: u32,
    // Bit 0: skin; bit 1: keep the positions as last drawn in `previous` first.
    flags: u32,
    // `uv2` and the fraction of `specular.y` that `with_seen` gives the vertices.
    seen: vec4<f32>,
    // The palette's matrix for the vertices whose bones carry no weight (`anim::rigid`).
    rigid: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
}

// `renderer::skinning::SkinVertex`: four bone indices in the bytes of `bones` (255: none), `keep` 1 for a vertex
// left where it is.
struct Rest {
    position: vec3<f32>,
    bones: u32,
    normal: vec3<f32>,
    keep: u32,
    weights: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> rest: array<Rest>;
@group(0) @binding(2) var<storage, read> palette: array<mat4x4<f32>>;
@group(0) @binding(3) var<storage, read_write> vertices: array<u32>;
@group(0) @binding(4) var<storage, read_write> previous: array<f32>;

// `stage::Vertex` in words: its size, and where its position, `uv2`, normal and `specular.y` are.
const STRIDE: u32 = 22u;
const POSITION: u32 = 0u;
const UV2: u32 = 8u;
const NORMAL: u32 = 10u;
const SPECULAR_Y: u32 = 14u;
// The occlusion, the sky direction and the bounce's two words.
const BAKED: vec2<u32> = vec2<u32>(16u, 20u);

fn store(at: u32, v: vec3<f32>) {
    vertices[at] = bitcast<u32>(v.x);
    vertices[at + 1u] = bitcast<u32>(v.y);
    vertices[at + 2u] = bitcast<u32>(v.z);
}

@compute @workgroup_size(64)
fn skin(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= params.count) {
        return;
    }
    let at = params.vertex_start + i * STRIDE;
    if ((params.flags & 2u) != 0u) {
        let p = params.previous_start + i * 3u;
        previous[p] = bitcast<f32>(vertices[at + POSITION]);
        previous[p + 1u] = bitcast<f32>(vertices[at + POSITION + 1u]);
        previous[p + 2u] = bitcast<f32>(vertices[at + POSITION + 2u]);
    }
    if ((params.flags & 1u) == 0u) {
        return;
    }
    let r = rest[i];
    if (r.keep == 0u) {
        var m = mat4x4<f32>(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
        var total = 0.0;
        for (var k = 0u; k < 4u; k++) {
            let bone = (r.bones >> (8u * k)) & 255u;
            if (bone != 255u) {
                m += palette[bone] * r.weights[k];
                total += r.weights[k];
            }
        }
        if (total == 0.0) {
            m = palette[params.rigid];
        }
        store(at + POSITION, (m * vec4<f32>(r.position, 1.0)).xyz);
        let n = (m * vec4<f32>(r.normal, 0.0)).xyz;
        store(at + NORMAL, select(vec3<f32>(0.0), normalize(n), dot(n, n) > 0.0));
    }
    // The stage's bakes take the crew for scenery at its origin; `cabin.wgsl` would read them as the cabin's own.
    for (var k = BAKED.x; k < BAKED.y; k++) {
        vertices[at + k] = 0u;
    }
    vertices[at + UV2] = bitcast<u32>(params.seen.x);
    vertices[at + UV2 + 1u] = bitcast<u32>(params.seen.y);
    let y = bitcast<f32>(vertices[at + SPECULAR_Y]);
    vertices[at + SPECULAR_Y] = bitcast<u32>(floor(y) + params.seen.z);
}
