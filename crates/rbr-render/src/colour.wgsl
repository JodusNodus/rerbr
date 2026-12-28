// Colour, for the shaders that work in it. The scene's targets hold linear light, which the post pass tone-maps; the
// display colours here (textures, vertex colours, the game's own light) are a plain power of 2.2 from it. sRGB's true
// curve is another function (`srgb` in `post.wgsl`, `linear` in `hdr_output.wgsl`).

// The luminance weights of linear light (Rec. 709), and the grey of a display colour (Rec. 601).
const LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);
const LUMA_601: vec3<f32> = vec3<f32>(0.299, 0.587, 0.114);

fn luminance(colour: vec3<f32>) -> f32 {
    return dot(colour, LUMA);
}

// A display colour as linear light, unclipped above 1, and back.
fn to_linear(colour: vec3<f32>) -> vec3<f32> {
    return pow(max(colour, vec3<f32>(0.0)), vec3<f32>(2.2));
}

fn to_display(colour: vec3<f32>) -> vec3<f32> {
    return pow(max(colour, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
}
