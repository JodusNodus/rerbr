// HDR output (renderer addition, `hdr_output.rs`): the frame, drawn in extended-range sRGB with 1 the paper white (as
// on macOS's extended dynamic range, `post.wgsl` `HDR`), encoded for a window in HDR10 (BT.2100 PQ) or scRGB.

struct Encode {
    // The paper white, cd/m2: what the frame's 1 shows at.
    paper_white: f32,
}

@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var<uniform> encode: Encode;

// HDR10: BT.2020 primaries and the PQ curve, absolute; else scRGB: linear BT.709, 1 at 80 cd/m2.
override PQ: bool = true;

@vertex
fn vs_encode(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// The sRGB curve's inverse, continued past 1 and mirrored below 0 (extended-range sRGB).
fn linear(coded: vec3<f32>) -> vec3<f32> {
    let a = abs(coded);
    let light = select(pow((a + 0.055) / 1.055, vec3<f32>(2.4)), a / 12.92, a <= vec3<f32>(0.04045));
    return sign(coded) * light;
}

// BT.709 to BT.2020 primaries (ITU-R BT.2087), by columns.
const BT709_TO_BT2020 = mat3x3<f32>(
    vec3<f32>(0.6274040, 0.0690970, 0.0163916),
    vec3<f32>(0.3292820, 0.9195400, 0.0880132),
    vec3<f32>(0.0433136, 0.0113612, 0.8955950),
);

// SMPTE ST 2084's curve of absolute light, cd/m2, up to its 10000.
fn pq(nits: vec3<f32>) -> vec3<f32> {
    let y = pow(clamp(nits / 10000.0, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(0.1593017578125));
    return pow((0.8359375 + 18.8515625 * y) / (1.0 + 18.6875 * y), vec3<f32>(78.84375));
}

@fragment
fn fs_encode(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let light = linear(textureLoad(frame, vec2<i32>(at.xy), 0).rgb);
    if (PQ) {
        return vec4<f32>(pq(BT709_TO_BT2020 * light * encode.paper_white), 1.0);
    }
    return vec4<f32>(light * (encode.paper_white / 80.0), 1.0);
}
