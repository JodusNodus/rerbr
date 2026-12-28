// `stage::Vertex` read as words from `vertices`, which the shader binds: 22 a vertex, the normal from 10.
const STRIDE: u32 = 22u;
const NORMAL: u32 = 10u;

fn word(at: u32) -> f32 {
    return bitcast<f32>(vertices[at]);
}

fn normal_of(base: u32) -> vec3<f32> {
    let n = vec3<f32>(word(base + NORMAL), word(base + NORMAL + 1u), word(base + NORMAL + 2u));
    return select(vec3<f32>(0.0, 1.0, 0.0), normalize(n), dot(n, n) > 1e-8);
}
