// The effects' shared light and depth (renderer addition, `effects.rs`; not the game's look),
// appended to `rain.wgsl` and `particles.wgsl`: the camera, the sun, its shadow cascades and the frame's depth, for
// rain and snow drawn about the eye and for particles that are lit and fade into what they meet.

struct Effects {
    view_projection: mat4x4<f32>,
    inverse_view_projection: mat4x4<f32>,
    // xyz the eye, w the time in seconds.
    eye: vec4<f32>,
    // xyz the eye's velocity, metres per second; w how hard it rains or snows (0: not).
    motion: vec4<f32>,
    // xyz the direction the sunlight travels; w how much the cascades shade (0: no cascades).
    sun: vec4<f32>,
    // The stage's sun colour; w 1 when it snows.
    sun_colour: vec4<f32>,
    // The stage's ambient colour; w how far from the eye the cabin reaches in the in-car views, metres (0: outside).
    ambient: vec4<f32>,
    // The sky toward the horizon (what a drop mostly refracts), display colour; w the fog's end, metres.
    sky: vec4<f32>,
    // The fog's colour, w the most it covers.
    fog: vec4<f32>,
    // width, height, 1 / width, 1 / height.
    screen: vec4<f32>,
    sun_matrices: array<mat4x4<f32>, 3>,
    // Each cascade's far distance from the eye, metres.
    sun_splits: vec4<f32>,
    // The car's lamps at night (`lamps.wgsl`).
    lamps: array<Lamp, 8>,
    // The headlights' shadow map (`lamp_shaft` in `lamps.wgsl`): stage space to its clip space, zero with no map.
    lamp_matrix: mat4x4<f32>,
    // The day's light from the sky's tables, as the stage takes it (`frame.day_sun`, `frame.day_sky` in
    // `shader.wgsl`): the sun's square on, w the pre-exposure; the sky's on open ground, w its gain (0 without them).
    day_sun: vec4<f32>,
    day_sky: vec4<f32>,
    // The in-car view's particle mask (`particles::cabin`): stage space to the car's model space, and its boxes'
    // corners, the body's then the room's (`cabin_box[0].w` 1 when set, else the cabin's reach is a sphere).
    cabin_from_stage: mat4x4<f32>,
    cabin_box: array<vec4<f32>, 4>,
    // The stage's lamps (`street` in `shader.wgsl`'s `Frame`, `effects::AIR_STREET` of them): their colour times how
    // lit they are, w the eye's distance past which they are left out; each lamp's position and intensity, then its
    // axis.
    street_light: vec4<f32>,
    street: array<vec4<f32>, 32>,
}

// The light the car's lamps and the stage's give a point in the air at `world` (0 by day). The headlights' beams past their shadow
// map's casters (`lamp_shaft` in `lamps.wgsl`): things in front of the car throw shadows through the dust and the
// snow. The lamps other than the headlights' beams (tail, brake, reverse) light it as a soft tinted glow (ours): as
// if from `AIR_NEAR` metres away at the least, at `AIR_REAR` of their light, so that the dust and the snow right
// behind the car do not burn into blobs.
const AIR_NEAR: f32 = 1.0;
const AIR_REAR: f32 = 0.3;
// The most the rear lamps' glow gives it (a soft knee, before `lamp_glow`'s): a brake lamp's 100 cd at a metre or two
// would otherwise fill a cloud with saturated red that bloom and the night's exposure spread over the frame.
const AIR_REAR_KNEE: f32 = 0.003;
// How far toward the lamp the shadow is looked up, metres: a particle or a drop sits in the air, not on a face, so
// only enough to stay clear of a caster it touches.
const LAMP_OFFSET: f32 = 0.05;

// Whether the lamps' code is in the pipeline (`LAMPS` as in `shader.wgsl`): it costs registers, so a fragment shader
// that holds it runs slower even where no lamp is lit. Only the frames with a lamp lit take the pipelines with it.
override LAMPS: bool = true;

// The froxel volume's lit froxels (rgb in-scattering, a extinction), marched by the soft particles to their depth
// with the volume's sampler.
@group(1) @binding(4) var volume_lit: texture_3d<f32>;
@group(1) @binding(5) var volume_sampler: sampler;

fn lamps_at(world: vec3<f32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    var rear = vec3<f32>(0.0);
    if (!LAMPS) {
        return sum;
    }
    for (var i = 0; i < 8; i++) {
        let lamp = effects.lamps[i];
        if (lamp.forward.w != 0.0) {
            let to = lamp.position.xyz - world;
            let toward = to * inverseSqrt(max(dot(to, to), 1e-6));
            let reach = lamp_shaft(effects_sun_map, effects_sun_sampler, effects.lamp_matrix, world + toward * LAMP_OFFSET);
            sum += lamp_toward(lamp, world) * reach;
        } else {
            let d2 = dot(lamp.position.xyz - world, lamp.position.xyz - world);
            rear += lamp_toward(lamp, world) * (d2 + 0.25) / (d2 + AIR_NEAR) * AIR_REAR;
        }
    }
    // The stage's lamps (`street_lamp`), as the headlights' beams.
    var street = 0.0;
    for (var i = 0; i < 16; i++) {
        let lamp = effects.street[2 * i];
        if (lamp.w == 0.0) {
            break;
        }
        let seen = distance(lamp.xyz, effects.eye.xyz);
        street += street_lamp(lamp, effects.street[2 * i + 1].xyz, world, seen, effects.street_light.w);
    }
    sum += effects.street_light.rgb * street;
    return sum + AIR_REAR_KNEE * rear / (AIR_REAR_KNEE + rear);
}

@group(1) @binding(0) var<uniform> effects: Effects;
@group(1) @binding(1) var effects_depth: texture_depth_2d;
@group(1) @binding(2) var effects_sun_map: texture_depth_2d_array;
@group(1) @binding(3) var effects_sun_sampler: sampler_comparison;

const PARTICLE_PI: f32 = 3.14159265;

// A lattice point's value, 0 to 1, the same on every GPU: "Hash without Sine" (`hash13`), Copyright (c) 2014 David
// Hoskins, MIT (`notes/references/hash-without-sine/LicenseText.txt`; `hash` in `shader.wgsl`).
fn soft_hash(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return fract((p3.x + p3.y) * p3.z);
}

fn soft_noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(soft_hash(i), soft_hash(i + vec3<f32>(1.0, 0.0, 0.0)), u.x),
        mix(soft_hash(i + vec3<f32>(0.0, 1.0, 0.0)), soft_hash(i + vec3<f32>(1.0, 1.0, 0.0)), u.x), u.y);
    let b = mix(mix(soft_hash(i + vec3<f32>(0.0, 0.0, 1.0)), soft_hash(i + vec3<f32>(1.0, 0.0, 1.0)), u.x),
        mix(soft_hash(i + vec3<f32>(0.0, 1.0, 1.0)), soft_hash(i + vec3<f32>(1.0, 1.0, 1.0)), u.x), u.y);
    return mix(a, b, u.z);
}

// The signed distance from `p` to the box `lo`..`hi`.
fn box_distance(p: vec3<f32>, lo: vec3<f32>, hi: vec3<f32>) -> f32 {
    let q = abs(p - (lo + hi) * 0.5) - (hi - lo) * 0.5;
    return length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0);
}

// The in-car views draw nothing inside the car's body or cabin (`particles::cabin::CabinMask::shown`, `CABIN_EDGE` its
// `EDGE`): the wheels' spray would show through the interior's gaps, while outside the doors and over the bonnet it
// is what a driver sees. Without the car's shape, nothing within the cabin's reach of the eye (as the rain in
// `rain.wgsl`).
const CABIN_EDGE: f32 = 0.15;
fn cabin_shown(world: vec3<f32>) -> f32 {
    if (effects.ambient.w <= 0.0) {
        return 1.0;
    }
    if (effects.cabin_box[0].w <= 0.0) {
        return smoothstep(effects.ambient.w, effects.ambient.w + 0.5, distance(world, effects.eye.xyz));
    }
    let p = (effects.cabin_from_stage * vec4<f32>(world, 1.0)).xyz;
    let body = box_distance(p, effects.cabin_box[0].xyz, effects.cabin_box[1].xyz);
    let room = box_distance(p, effects.cabin_box[2].xyz, effects.cabin_box[3].xyz);
    return smoothstep(0.0, CABIN_EDGE, min(body, room));
}

// Linear light on airborne particles, in the same units as the stage.
fn particle_daylight(sky: f32, sun: f32, lamps: vec3<f32>) -> vec3<f32> {
    return effects.day_sky.rgb * sky + effects.day_sun.rgb * sun + lamps * effects.day_sun.w / PARTICLE_PI;
}

// The distance from the eye to what the frame shows at fragment `clip` (the first sample), metres; very far where
// only sky is drawn.
fn scene_distance(clip: vec4<f32>) -> f32 {
    let pixel = vec2<i32>(clip.xy);
    let depth = textureLoad(effects_depth, pixel, 0);
    if (depth <= 0.0) {
        return 1e6;
    }
    let uv = clip.xy * effects.screen.zw;
    let w = effects.inverse_view_projection * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    return distance(w.xyz / w.w, effects.eye.xyz);
}

// How much sunlight reaches stage point `world` past the cascades' casters (1 lit, 0 shaded); 1 beyond the cascades
// or without them.
fn sun_reach(world: vec3<f32>) -> f32 {
    return sun_reach_wide(world, 1.0);
}

// `sun_reach` with its 4 taps `spread` times as far apart.
fn sun_reach_wide(world: vec3<f32>, spread: f32) -> f32 {
    if (effects.sun.w == 0.0) {
        return 1.0;
    }
    let reach = distance(world, effects.eye.xyz);
    var cascade = 0;
    if (reach > effects.sun_splits.x) {
        cascade = 1;
    }
    if (reach > effects.sun_splits.y) {
        cascade = 2;
    }
    if (reach > effects.sun_splits.z) {
        return 1.0;
    }
    let clip = effects.sun_matrices[cascade] * vec4<f32>(world, 1.0);
    let uv = vec2<f32>(clip.x * 0.5 + 0.5, 0.5 - clip.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
        return 1.0;
    }
    let texel = 1.0 / f32(textureDimensions(effects_sun_map).x);
    var lit = 0.0;
    for (var k = 0; k < 4; k++) {
        let offset = (vec2<f32>(f32(k & 1), f32(k >> 1)) - 0.5) * 2.0 * spread * texel;
        lit += textureSampleCompareLevel(effects_sun_map, effects_sun_sampler, uv + offset, cascade, clip.z - 0.002);
    }
    return lit / 4.0;
}

// The sun reaching dust: a scattering volume sees the shadow averaged along the view ray through the puff's depth
// (`DUST_DEPTH` of its radius either side), so a tree's shadow is a soft shaft and not a print of its trunks.
// `DUST_TAPS` taps evenly along that ray, each off it by a point of a spiral's disc `DUST_SPREAD` texels wide, in the
// second cascade at the finest (`DUST_LEAST`; texels of 2.5 to 5 cm, the disc the sun's penumbra under a canopy), so
// the taps leave no gap along the ray or across it. Seven places along the ray with four taps 2.5 texels apart at
// each, in the first cascade's 1 cm texels, printed a canopy's flecks on the dust as a grid of blocks.
const DUST_TAPS: i32 = 28;
const DUST_SPREAD: f32 = 2.5;
const DUST_DEPTH: f32 = 1.0;
const DUST_LEAST: i32 = 1;
fn dust_sun_reach(world: vec3<f32>, radius: f32) -> f32 {
    if (effects.sun.w == 0.0) {
        return 1.0;
    }
    let reach = distance(world, effects.eye.xyz);
    if (reach > effects.sun_splits.z) {
        return 1.0;
    }
    var cascade = DUST_LEAST;
    if (reach > effects.sun_splits.y) {
        cascade = 2;
    }
    // Near the eye the coarser cascade may not hold the point: then its own.
    let held = effects.sun_matrices[cascade] * vec4<f32>(world, 1.0);
    if (any(abs(held.xy) > vec2<f32>(0.98)) || held.z < 0.0 || held.z > 1.0) {
        cascade = 0;
        if (reach > effects.sun_splits.x) {
            cascade = 1;
        }
    }
    let half = normalize(world - effects.eye.xyz) * (DUST_DEPTH * radius);
    let near = effects.sun_matrices[cascade] * vec4<f32>(world - half, 1.0);
    let far = effects.sun_matrices[cascade] * vec4<f32>(world + half, 1.0);
    let texel = 1.0 / f32(textureDimensions(effects_sun_map).x);
    var lit = 0.0;
    for (var k = 0; k < DUST_TAPS; k++) {
        let clip = mix(near, far, (f32(k) + 0.5) / f32(DUST_TAPS));
        // A golden-angle spiral, its rings taken in a scrambled order so that the offset does not grow along the ray.
        let angle = f32(k) * 2.3999632;
        let ring = DUST_SPREAD * sqrt(fract(f32(k) * 0.61803399 + 0.5));
        let uv = vec2<f32>(clip.x * 0.5 + 0.5, 0.5 - clip.y * 0.5) + ring * texel * vec2<f32>(cos(angle), sin(angle));
        lit += textureSampleCompareLevel(effects_sun_map, effects_sun_sampler, uv, cascade, clip.z - 0.002);
    }
    return lit / f32(DUST_TAPS);
}

// Henyey-Greenstein phase for scattering by `g` at cosine `c` between the light's travel and the view (toward the
// eye), normalised so isotropic scattering is 1.
fn phase(c: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / pow(1.0 + g2 - 2.0 * g * c, 1.5);
}
