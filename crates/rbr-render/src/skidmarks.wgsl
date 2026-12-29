// The tyre marks' common part (`skidmarks_pass.rs`; their fragment in `tyre_marks.wgsl`): ground strips.

struct View {
    view_projection: mat4x4<f32>,
    // The light on the marks (`SkidPass::draw`): 1 by day, the moon's at night; and the car's lamps, which add theirs
    // (`lamps.wgsl`, appended; none by day).
    light: vec4<f32>,
    lamps: array<Lamp, 8>,
    // The eye, stage space (the tyre marks', `tyre_marks.wgsl`).
    eye: vec4<f32>,
    // Direction to the sun and its share of daylight. light.w enables the experimental rut profile.
    sun: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;

struct VertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) cell: vec4<f32>,
    @location(3) rgba: vec4<f32>,
}

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) cell: vec4<f32>,
    @location(2) rgba: vec4<f32>,
    @location(3) world: vec3<f32>,
}

@vertex
fn vs_skid(v: VertexIn) -> VertexOut {
    return VertexOut(view.view_projection * vec4<f32>(v.pos, 1.0), v.uv, v.cell, v.rgba, v.pos);
}

// The light on the ground at `world` (facing up; the lamps without their shadow, the marks lying by the car).
fn lit(world: vec3<f32>, across: vec3<f32>) -> vec4<f32> {
    var sum = vec3<f32>(0.0);
    var side = 0.0;
    for (var i = 0; i < 8; i++) {
        let lamp = view.lamps[i];
        let toward = normalize(lamp.position.xyz - world);
        let light = lamp_toward(lamp, world) * lamp_facing(vec3<f32>(0.0, 1.0, 0.0), toward, false);
        sum += light;
        side += dot(across, toward) * light.g;
    }
    let sun = dot(across, view.sun.xyz) * view.sun.w;
    let directional = (sun * view.light.g + side) / max(view.light.g + sum.g, 0.001);
    return vec4<f32>(view.light.rgb + lamp_knee(sum), directional);
}
