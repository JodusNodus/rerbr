// Daytime fog, shared by the sky, distant land and the froxel march. Approximate the directional
// part of the light by what gets through the fog layer toward the sun. Redistribute the rest
// over the sphere. Use the same column at the eye for all three so the horizon meets the land.
// For exponential density the vertical optical depth above the eye is density times scale height.
fn fog_light(directional: vec3<f32>, diffuse: vec3<f32>, fog: vec4<f32>, sun_up: f32) -> vec3<f32> {
    let column = fog.x * fog.w * fog.y;
    let through = exp(-column / max(sun_up, 0.01));
    return mix(diffuse, directional, through);
}
