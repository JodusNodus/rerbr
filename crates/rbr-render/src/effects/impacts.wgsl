// Tyre impacts. Launch positions and velocities come from the contact, in stage space.
// Sizes, the shape and breakup of the splash, and the clumps' spin and reflectance are guesses.
struct Hit {
    @location(0) origin: vec4<f32>,
    @location(1) velocity: vec4<f32>,
    @location(2) side: vec4<f32>,
    @location(3) up: vec4<f32>,
}

fn impact_light(world: vec3<f32>, sun: f32, sky: f32) -> vec3<f32> {
    let lamps = lamp_glow(lamps_at(world));
    let direct = sun * sun_reach(world);
    if (effects.day_sky.w > 0.0) {
        return particle_daylight(sky, direct, lamps);
    }
    return to_linear(effects.ambient.rgb * sky + effects.sun_colour.rgb * direct + lamps);
}

struct Sheet {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) light: vec4<f32>,
    @location(3) @interpolate(flat) phase: vec2<f32>,
}

@vertex
fn vs_sheet(hit: Hit, @builtin(vertex_index) index: u32) -> Sheet {
    let corners = array<vec2<u32>, 6>(vec2u(0,0), vec2u(1,0), vec2u(0,1), vec2u(0,1), vec2u(1,0), vec2u(1,1));
    let cell = index / 6u;
    let ij = vec2u(cell % 32u, cell / 32u) + corners[index % 6u];
    let uv = vec2f(ij) / vec2f(32.0, 4.0);
    let age = hit.origin.w;
    let life = age / hit.up.w;
    let strength = hit.velocity.w;
    let speed = max(length(hit.velocity.xyz), 0.01);
    let forward = hit.velocity.xyz / speed;
    let s = uv.x * 2.0 - 1.0;
    let seed = hit.side.w;
    let crest = sin(17.0 * s + seed * 31.0) * 0.05 + sin(9.0 * s - seed * 12.0) * 0.09;
    // The lip shoots sideways. Newer water near the foot follows the turning wheel for longer.
    let reach = 0.18 + 0.82 * uv.y;
    let width = (0.12 + age * (1.5 + 4.0 * strength) * reach) * (1.0 - 0.37 * s * s);
    let along = speed * age * (0.82 - 0.19 * uv.y) + s * (0.22 + 0.42 * age * speed) * (0.55 + 0.45 * uv.y);
    let rise = (1.0 + 3.5 * strength) * (1.0 + crest - 0.63 * s * s);
    let lift = uv.y * (age * (rise - 4.905 * age) + 0.09) + 0.08 * sin(uv.y * 3.14) * life;
    let p = hit.origin.xyz + hit.side.xyz * width + forward * along + hit.up.xyz * lift;
    let fade = smoothstep(0.0, 0.12, life) * (1.0 - smoothstep(0.42, 1.0, life));
    var v: Sheet;
    v.clip = effects.view_projection * vec4f(p, 1.0);
    v.world = p;
    v.uv = uv;
    v.light = vec4f(impact_light(p, 0.55, 0.78), fade * sqrt(strength));
    v.phase = vec2f(11.0 + seed * 8.0, life);
    return v;
}

@fragment
fn fs_sheet(v: Sheet) -> @location(0) vec4<f32> {
    let uv = v.uv;
    let life = v.phase.y;
    let streak = mist_noise(vec3f(uv * vec2f(28.0, 2.8), v.phase.x + life));
    let tear = mist_noise(vec3f(uv * vec2f(92.0, 24.0), v.phase.x + life * 3.0));
    // The thinner lip breaks first and leaves the existing spray in the air.
    let thickness = 0.55 * streak + 0.45 * tear + 0.53 * (1.0 - uv.y) - life * 0.50;
    let film = smoothstep(0.23, 0.44, thickness) * (1.0 - smoothstep(0.76, 1.0, uv.y));
    let sides = smoothstep(0.0, 0.32, min(uv.x, 1.0 - uv.x));
    let gap = scene_distance(v.clip) - distance(v.world, effects.eye.xyz);
    let cover = sides * smoothstep(0.0, 0.12, gap) * smoothstep(0.0, 0.12, uv.y) * cabin_shown(v.world);
    let alpha = v.light.a * cover * film * (0.10 + 0.25 * streak);
    let foam = smoothstep(0.36, 0.87, uv.y) * (0.09 + 0.52 * tear);
    let colour = v.light.rgb * (vec3f(0.15, 0.18, 0.20) + vec3f(foam));
    return vec4f(colour * alpha, alpha);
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
    v.light = vec4f(impact_light(p, sun, sky) * vec3f(0.91, 0.94, 1.0), show);
    return v;
}

@fragment
fn fs_chunk(v: Chunk, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    if (front) { discard; }
    return vec4f(v.light.rgb * v.light.a, v.light.a);
}
