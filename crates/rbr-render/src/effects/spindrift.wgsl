// Loose snow skims along the surface. The veil, lifted powder and stray grains travel in the same gust.
// Speeds, lift, density and the size of the grains are guesses.
const CROSSWIND = vec2f(-WIND.y, WIND.x);
const DOWNWIND = vec3f(WIND.x, 0.0, WIND.y);

struct Drift {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) uv: vec2f,
    @location(2) light: vec4f,
    @location(3) @interpolate(flat) grain: f32,
}

fn drift_height(centre: f32, heights: vec4f, t: f32) -> f32 {
    let h = array<f32,5>(heights.x, heights.y, centre, heights.z, heights.w);
    let at = clamp(t, 0.0, 1.0) * 4.0;
    let i = min(u32(at), 3u);
    return mix(h[i], h[i + 1u], at - f32(i));
}

// Coordinates moving downwind. The front travels over several paths and breaks into narrower filaments.
fn blown(p: vec2f, time: f32) -> vec2f {
    return vec2f(dot(p, WIND) - time * 5.2, dot(p, CROSSWIND));
}

@vertex
fn vs_drift(@builtin(vertex_index) corner: u32, @location(0) centre: vec4f,
            @location(1) heights: vec4f, @location(2) shape: vec4f) -> Drift {
    var out: Drift;
    out.clip = vec4f(0.0, 0.0, -1.0, 1.0);
    let reach = distance(centre.xyz, effects.eye.xyz);
    // All vertices are within five metres of their centre, including the longest fetch on a bank.
    let depth = (effects.view_projection * vec4f(centre.xyz, 1.0)).w;
    if reach > 29.0 || depth < -5.0 { return out; }
    let time = effects.eye.w;
    let along = DOWNWIND * shape.x;
    let span = vec3f(CROSSWIND.x * shape.y, shape.z, CROSSWIND.y * shape.y);
    let quad = corner / 6u;
    let c = CORNERS[corner % 6u];
    let grain = quad >= 8u;
    var at: f32;
    var across: f32;
    var offset = vec3f(0.0);
    var lift = 0.0;
    var fade = 1.0 - smoothstep(19.0, 29.0, reach);
    if grain {
        if reach > 16.0 { return out; }
        let rand = hash3(u32(centre.w * 65536.0) + quad);
        let speed = mix(3.9, 6.6, rand.x);
        at = fract(time * speed / (2.0 * shape.x) + rand.y);
        across = (rand.z - 0.5) * 1.25;
        let hop = 4.0 * at * (1.0 - at);
        lift = 0.035 + hop * (0.11 + 0.30 * rand.z);
        fade *= hop * (1.0 - smoothstep(10.0, 16.0, reach));
        // A short exposure streak. Keep its narrow edge at least a fraction of a pixel wide.
        let axis = vec3f(WIND.x, (1.0 - 2.0 * at) * 0.26, WIND.y);
        let thin = cross(axis, effects.eye.xyz - centre.xyz);
        offset = c.x * axis * (0.02 + 0.045 * rand.x)
               + (2.0 * c.y - 1.0) * thin / max(length(thin), 0.001) * max(0.004, reach * 0.00085);
        out.uv = vec2f(c.x, 2.0 * c.y - 1.0);
    } else {
        at = (f32(quad / 2u) + c.x * 0.5 + 0.5) * 0.25;
        across = c.y * 2.0 - 1.0;
        out.uv = vec2f(at * 2.0 - 1.0, across);
    }
    let bed = drift_height(centre.y, heights, at);
    var world = vec3f(centre.x, bed, centre.z) + along * (at * 2.0 - 1.0);
    let wind = blown(world.xz, time);
    let front = soft_noise(vec3f(wind * vec2f(0.10, 0.21), time * 0.17));
    let gust = smoothstep(0.28, 0.73, front);
    if !grain {
        let curl = sin(wind.x * 1.37 + shape.w * 15.0 + time * 0.62);
        // A thin veil follows the ground. A deeper wisp lifts from it when the wind blows over a rise.
        // Fade all the way around both surfaces so looking into the wind never reveals a solid ridge.
        let lee = clamp((heights.y - heights.z) / shape.x, 0.0, 0.25);
        let rise = (0.09 + 0.22 * centre.w + lee) * (0.6 + gust) * (1.0 + 0.35 * curl);
        if quad % 2u == 0u {
            lift = 0.052 + 0.08 * rise;
            fade *= 0.70;
        } else {
            // Seen along the wind the upright layer compresses to a line. Leave the low veil in that view.
            let view = normalize(effects.eye.xyz - centre.xyz);
            let broadside = dot(view.xz, CROSSWIND);
            fade *= smoothstep(0.04, 0.36, abs(broadside));
            lift = rise * (0.42 + 0.76 * across);
            across *= 0.14;
        }
        across += curl * 0.34;
    }
    world += span * across + offset + vec3f(0.0, lift, 0.0);
    let light = snow_light(centre.xyz + vec3f(0.0, 0.18, 0.0), 0.82, 0.96);
    out.light = vec4f(light * vec3f(0.93, 0.96, 1.0), fade * gust);
    out.grain = f32(grain);
    out.world = world;
    out.clip = effects.view_projection * vec4f(world, 1.0);
    return out;
}

@fragment
fn fs_drift(v: Drift) -> @location(0) vec4f {
    let reach = distance(v.world, effects.eye.xyz);
    // Close paths can cover much of the screen. Skip both octaves of noise inside the cabin and during lulls.
    if reach <= 1.7 || v.light.a <= 0.0 { return vec4f(0.0); }
    let near = smoothstep(1.7, 3.2, reach) * cabin_shown(v.world);
    let gap = scene_distance(v.clip) - reach;
    if gap <= 0.0 || near <= 0.0 { return vec4f(0.0); }
    let edge = max(vec2f(0.0), vec2f(1.0) - v.uv * v.uv);
    var density = edge.x * edge.y * 0.82;
    if v.grain < 0.5 {
        let time = effects.eye.w;
        let p = blown(v.world.xz, time);
        let roll = soft_noise(vec3f(p * vec2f(0.6, 2.1), time * 0.58));
        let thread = soft_noise(vec3f(p * vec2f(1.3, 12.0) + vec2f(0.0, roll * 2.0), time * 0.85));
        let body = smoothstep(0.32, 0.84, 0.6 * roll + 0.4 * thread);
        density = edge.x * edge.y * edge.y * body * (0.28 + 0.57 * thread);
    }
    let alpha = density * v.light.a * near * smoothstep(0.0, 0.12, gap);
    return vec4f(v.light.rgb * alpha, alpha * 0.83);
}
