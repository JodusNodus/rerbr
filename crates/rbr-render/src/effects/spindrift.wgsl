// A gust loosens powder in long, narrow lanes. The paths in spindrift.rs follow the terrain along WIND.
// Speed, lift, density and the shape of the gusts are guesses.
struct Drift {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) colour: vec4<f32>,
    @location(2) @interpolate(flat) seed: f32,
    @location(3) world: vec3<f32>,
}

@vertex
fn vs_drift(@builtin(vertex_index) corner: u32, @location(0) a: vec4<f32>, @location(1) b: vec4<f32>) -> Drift {
    var out: Drift;
    out.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
    let middle = (a.xyz + b.xyz) * 0.5;
    let reach = distance(middle, effects.eye.xyz);
    if reach > 25.0 { return out; }
    let time = effects.eye.w;
    let side = vec2<f32>(-WIND.y, WIND.x);
    let along = dot(middle.xz, WIND) - time * 4.5;
    let across = dot(middle.xz, side);
    let gust = soft_noise(vec3<f32>(along * 0.09, across * 0.34, time * 0.21));
    let age = fract(time * mix(1.7, 1.1, b.w) + a.w);
    let fade = smoothstep(0.0, 0.25, age) * (1.0 - smoothstep(0.62, 1.0, age))
        * smoothstep(0.24, 0.74, gust) * (1.0 - smoothstep(16.0, 25.0, reach));
    if fade < 0.01 { return out; }

    let centre = mix(a.xyz, b.xyz, mix(0.17, 0.83, age));
    let axis = (b.xyz - a.xyz) * 0.43;
    let c = vec2<f32>(CORNERS[corner].x, CORNERS[corner].y * 2.0 - 1.0);
    // Turn the strip about its long axis so it keeps some width even when seen downwind.
    let normal = cross(axis, effects.eye.xyz - centre);
    let span = normal / max(length(normal), 0.001) * vec3<f32>(2.5, 1.0, 2.5);
    let lift = (0.065 + 0.12 * b.w) * (0.55 + gust);
    let world = centre + axis * c.x + lift * (vec3<f32>(0.0, 0.45 + age * 0.5, 0.0) + span * c.y);
    out.clip = effects.view_projection * vec4<f32>(world, 1.0);
    out.at = c;
    out.world = world;
    out.seed = a.w * 91.0;
    // The daylight on open snow, with the sun behind the stage's shadows. At night the lamps pick up the powder.
    let raised = centre + vec3<f32>(0.0, lift, 0.0);
    let sun = sun_reach(raised) * 0.8;
    let lamps = lamp_glow(lamps_at(raised));
    var light = to_linear(effects.ambient.rgb + effects.sun_colour.rgb * sun + lamps);
    if effects.day_sky.w > 0.0 {
        light = particle_daylight(1.0, sun, lamps);
    }
    out.colour = vec4<f32>(light * vec3<f32>(0.93, 0.96, 1.0), fade * 0.42);
    return out;
}

@fragment
fn fs_drift(v: Drift) -> @location(0) vec4<f32> {
    let edge = 1.0 - v.at * v.at;
    let ripple = soft_noise(vec3<f32>(v.at * vec2<f32>(1.8, 5.0), v.seed + effects.eye.w * 1.2));
    // Fade the near end itself, even when the middle of a long strip is well outside the car.
    let reach = distance(v.world, effects.eye.xyz);
    let near = smoothstep(2.0, 3.8, reach) * cabin_shown(v.world);
    let gap = scene_distance(v.clip) - reach;
    let shape = edge.x * edge.x * edge.y * edge.y * smoothstep(0.15, 0.8, ripple);
    let alpha = v.colour.a * shape * near * smoothstep(0.0, 0.25, gap);
    return vec4<f32>(v.colour.rgb * alpha, alpha * 0.7);
}
