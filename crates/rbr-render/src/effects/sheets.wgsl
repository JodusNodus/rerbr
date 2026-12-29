// The front tyre cuts a sheet out of the water. Each section starts at its own patch, curls outward, then
// tears into drops at the lip. The speeds, curl, breakup and reflectance are guesses.
struct Sheet {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) uv: vec2f,
    @location(2) light: vec4f,
    @location(3) @interpolate(flat) shape: vec3f,
}

@vertex
fn vs_sheet(hit: Hit, @builtin(vertex_index) index: u32) -> Sheet {
    let age = hit.origin.w;
    let life = age / hit.up.w;
    let power = hit.velocity.w;
    let seed = hit.side.w;
    let v = hit.velocity.xyz;
    let speed = max(length(v), 0.1);
    let up = vec3f(0.0, 1.0, 0.0);
    let flat = vec3f(v.x, 0.0, v.z);
    let forward = flat / max(length(flat), 0.01);
    let across = vec3f(hit.side.x, 0.0, hit.side.z);
    let right = across / max(length(across), 0.01);
    let quad = index / 6u;
    let corner = CORNERS[index % 6u];
    let drop = quad >= 16u;
    let rand = hash3(u32(seed * 65536.0) + quad);
    let x = select((f32(quad % 4u) + 0.5 * (corner.x + 1.0)) * 0.5 - 1.0, rand.x * 2.0 - 1.0, drop);
    let t = select((f32(quad / 4u) + corner.y) * 0.25, 0.8 + rand.y * 0.58, drop);
    let curl = sin(x * 4.1 + 6.28 * seed) * 0.12 + 0.83;
    let kick = power * (0.69 + 0.39 * seed);
    let flight = age * (1.0 - 0.38 * life);
    let spread = 0.12 + flight * kick * (4.8 + 4.1 * curl);
    let ahead = 0.15 + 0.54 * power + (0.72 + 0.16 * t) * min(speed, 29.0) * flight;
    let width = 0.31 + 0.12 * power + 1.25 * flight;
    let crest = max(0.0, (6.2 * kick * curl - 4.905 * age) * age + 0.19 * power);
    var p = hit.origin.xyz + forward * (ahead + x * width)
          + right * (0.11 + spread * (0.12 + 0.88 * t * t))
          + up * (0.01 + crest * t * (2.05 - 1.05 * t));
    var uv = vec2f(x, t);
    if drop {
        let launch = right * kick * (3.2 + 8.6 * rand.z) + forward * speed * (0.32 + rand.x * 0.56);
        let vertical = 2.6 + rand.y * 4.8;
        p = hit.origin.xyz + forward * (0.18 + x * 0.22) + right * 0.13
          + launch * flight
          + up * (0.04 + age * (vertical * kick - 4.905 * age));
        let axis = normalize(launch + up * (vertical - 9.81 * age));
        let thin = cross(axis, normalize(effects.eye.xyz - p));
        uv = vec2f(corner.x, corner.y * 2.0 - 1.0);
        let radius = (0.0025 + 0.0075 * rand.x * rand.z) * (0.45 + power);
        p += radius * (thin * uv.x + axis * uv.y * 2.2);
    }
    let light = spray_light(p, 0.24 + 0.21 * curl, 0.78);
    let show = (1.0 - smoothstep(0.15, 0.94, life)) * (0.36 + 0.64 * power);
    var out: Sheet;
    out.clip = effects.view_projection * vec4f(p, 1.0);
    out.world = p;
    out.uv = uv;
    out.light = vec4f(light, show);
    out.shape = vec3f(life, seed, f32(drop));
    return out;
}

@fragment
fn fs_sheet(v: Sheet) -> @location(0) vec4f {
    let gap = scene_distance(v.clip) - distance(v.world, effects.eye.xyz);
    let show = v.light.a * cabin_shown(v.world) * smoothstep(0.0, 0.08, gap);
    if show <= 0.0 { return vec4f(0.0); }
    let uv = v.uv;
    if v.shape.z > 0.5 {
        let opacity = show * (1.0 - smoothstep(0.1, 1.0, dot(uv, uv)));
        return vec4f(v.light.rgb * opacity, opacity);
    }
    let age = v.shape.x;
    // Tear out holes as the sheet thins. Foam catches the light on the high, wind-broken edges.
    let p = vec3f(uv * vec2f(3.1, 4.8), 91.0 * v.shape.y + age * 1.4);
    let roll = soft_noise(p);
    let detail = soft_noise(p * vec3f(4.5, 4.0, 1.0) + roll);
    let fleck = soft_noise(p * vec3f(14.0, 17.0, 1.0) + detail * 1.7);
    let foam = 0.46 * roll + 0.36 * detail + 0.18 * fleck;
    let edge = 1.0 - smoothstep(0.20, 1.0, abs(uv.x));
    let lip = smoothstep(0.0, 0.23, 0.23 + 1.16 * foam - uv.y);
    let holes = smoothstep(0.22, 0.59, foam - age * 0.40);
    let alpha = show * edge * lip * holes * smoothstep(0.0, 0.32, uv.y) * 0.66;
    let colour = mix(vec3f(0.08, 0.13, 0.16), vec3f(0.88, 0.93, 1.0), smoothstep(0.48, 0.96, foam + 0.26 * uv.y));
    return vec4f(v.light.rgb * colour * alpha, alpha);
}
