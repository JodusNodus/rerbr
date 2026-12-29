// Snow clumps thrown from the contact. Size, spin, shape and reflectance are guesses.
struct Hit {
    @location(0) origin: vec4<f32>,
    @location(1) velocity: vec4<f32>,
    @location(2) side: vec4<f32>,
    @location(3) up: vec4<f32>,
}

fn snow_light(world: vec3<f32>, sun: f32, sky: f32) -> vec3<f32> {
    let lamps = lamp_glow(lamps_at(world));
    let direct = sun * sun_reach(world);
    if (effects.day_sky.w > 0.0) {
        return particle_daylight(sky, direct, lamps);
    }
    return to_linear(effects.ambient.rgb * sky + effects.sun_colour.rgb * direct + lamps);
}

struct Chunk {
    @builtin(position) clip: vec4<f32>,
    @location(0) light: vec4<f32>,
}

// Staggered rings about two ends. Perturb each corner by its own hash so the shared edges stay watertight.
fn chunk_corner(i: u32, seed: f32) -> vec3f {
    let shape = array<vec3f, 10>(
        vec3f(0.87,0.35,0.0), vec3f(0.0,0.4,-0.77), vec3f(-0.88,0.37,0.0), vec3f(0.0,0.34,0.83),
        vec3f(0.68,-0.31,-0.51), vec3f(-0.6,-0.42,-0.62), vec3f(-0.73,-0.39,0.54), vec3f(0.69,-0.29,0.6),
        vec3f(0.16,0.76,0.0), vec3f(-0.20,-0.68,0.09)
    );
    return shape[i] + (hash3(i + u32(seed * 65536.0)) - vec3f(0.5)) * 0.34;
}

@vertex
fn vs_chunk(hit: Hit, @builtin(vertex_index) index: u32) -> Chunk {
    let face = index / 3u;
    let i = face % 4u;
    let j = (i + 1u) % 4u;
    let tri = array<vec3u,4>(vec3u(8u,i,j), vec3u(i,j,i+4u), vec3u(j,i+4u,j+4u), vec3u(9u,j+4u,i+4u))[face / 4u];
    let age = hit.origin.w;
    let seed = hit.side.w;
    let a = chunk_corner(tri.x, seed);
    let b = chunk_corner(tri.y, seed);
    let c = chunk_corner(tri.z, seed);
    let flip = dot(cross(b - a, c - a), a) < 0.0;
    let vertex = array<vec3f,3>(a,select(b,c,flip),select(c,b,flip))[index % 3u];
    let life = age / hit.up.w;
    let p = hit.origin.xyz + age * (hit.velocity.xyz - vec3f(0.0, 4.905 * age, 0.0));
    let roll = 6.28 * seed + age * (8.0 + 22.0 * seed);
    let x = normalize(hit.side.xyz + hit.up.xyz * (seed - 0.5));
    let z = normalize(cross(x, hit.up.xyz));
    let y = cross(z, x);
    let turn = mat3x3f(x, y * cos(roll) + z * sin(roll), z * cos(roll) - y * sin(roll));
    let facet = normalize(cross(b - a, c - a)) * select(1.0, -1.0, flip);
    let normal = turn * normalize(facet + 0.6 * vertex);
    let sky = 0.60 + normal.y * 0.30;
    let sun = max(dot(normal, -effects.sun.xyz), 0.0);
    let show = (1.0 - smoothstep(0.72, 1.0, life)) * cabin_shown(p);
    var v: Chunk;
    v.clip = effects.view_projection * vec4f(p + turn * vertex * hit.velocity.w, 1.0);
    v.light = vec4f(snow_light(p, sun, sky) * vec3f(0.91, 0.94, 1.0), show);
    return v;
}

@fragment
fn fs_chunk(v: Chunk, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    // The camera uses clockwise fronts. Cull the far faces before blending against the read-only depth.
    if (front) { discard; }
    return vec4f(v.light.rgb * v.light.a, v.light.a);
}
