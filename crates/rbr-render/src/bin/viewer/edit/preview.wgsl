// The editor's model preview: textured glTF over the scene (a preview, not the stage pipeline).
// The target holds the tonemapped frame, so the shader lights in sRGB directly.

struct Uniforms {
    view_projection: mat4x4<f32>,
    model: mat4x4<f32>,
    alpha: f32,
    masked: f32,
    _pad0: f32,
    _pad1: f32,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var albedo_map: texture_2d<f32>;
@group(0) @binding(2) var albedo_sampler: sampler;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) colour: vec4<f32>,
}

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) colour: vec4<f32>,
}

@vertex
fn vs(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip = u.view_projection * u.model * vec4<f32>(in.position, 1.0);
    // Uniform scale, rotation and mirror only: the same matrix carries the normals.
    out.normal = (u.model * vec4<f32>(in.normal, 0.0)).xyz;
    out.uv = in.uv;
    out.colour = in.colour;
    return out;
}

@fragment
fn fs(in: VertexOut) -> @location(0) vec4<f32> {
    var texel = textureSample(albedo_map, albedo_sampler, in.uv) * in.colour;
    if (u.masked > 0.5 && texel.a < 0.5) {
        discard;
    }
    let sun = normalize(vec3<f32>(0.4, 0.75, 0.45));
    let light = 0.38 + 0.62 * max(dot(normalize(in.normal), sun), 0.0);
    return vec4<f32>(texel.rgb * light, texel.a * u.alpha);
}
