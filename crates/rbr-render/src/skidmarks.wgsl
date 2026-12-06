// The tyre marks' common part (`skidmarks_pass.rs`; their fragment in `tyre_marks.wgsl`): ground strips.

struct View {
    view_projection: mat4x4<f32>,
    // The light on the marks (`SkidPass::draw`): 1 by day, the moon's at night; and the car's lamps, which add theirs
    // (`lamps.wgsl`, appended; none by day).
    light: vec4<f32>,
    lamps: array<Lamp, 8>,
    // The eye, stage space (the tyre marks', `tyre_marks.wgsl`).
    eye: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;

// The target holds linear colour, which the post pass tone-maps, so display colour is linearised as `graded` in
// `shader.wgsl` does.
fn linear(colour: vec3<f32>) -> vec3<f32> {
    return pow(max(colour, vec3<f32>(0.0)), vec3<f32>(2.2));
}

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
fn lit(world: vec3<f32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 8; i++) {
        let lamp = view.lamps[i];
        sum += lamp_toward(lamp, world) * lamp_facing(vec3<f32>(0.0, 1.0, 0.0), normalize(lamp.position.xyz - world), false);
    }
    return view.light.rgb + lamp_knee(sum);
}
