// The car's lamps at night (renderer addition, `Atmosphere::night` and dusk, `lights::Lamp`), appended to `shader.wgsl` (with
// `night.wgsl`), to the effects (`effects.wgsl`), the volume (`volumetrics/volume.wgsl`) and the skid marks: a lamp, the shape of a
// headlight's beam, and the light it gives a surface.

// One lamp (`LampUniform` in `renderer/uniforms.rs`): xyz its position, w 1 when lit; the way it points, w 1 for a headlight's
// dipped beam, 2 its main beam; the car's up; its colour times its intensity, and in w its spread (`lights::Lamp::spread`, metres).
struct Lamp {
    position: vec4<f32>,
    forward: vec4<f32>,
    up: vec4<f32>,
    colour: vec4<f32>,
}

// The headlights' beam, main beam on top of the dipped beam as on a rally car at stage speed (tangents of angles from
// the lamp's axis, ours after the ECE patterns). The dipped beam: a sharp horizontal cut-off `BEAM_AIM` below the axis
// (0.7 degrees: lamps are aimed about 1% down), softened over `BEAM_CUT_SOFT`, with only `BEAM_GLARE` of the light
// above it; under it the hot spot, `BEAM_SPOT` high, then weakening with the square of the angle, so that the road it
// meets at a grazing angle is lit about evenly from the bumper to the cut-off's reach (about 60 m from lamps 0.7 m up).
// Across, the hot spot's half width and the spill's, a faint fringe (near the car, at the lamps' height, it lights a
// bank as brightly as the hot spot lights the road far ahead). The main beam falls to 1/e at BEAM_MAIN across and up.
// Move 15% into a lobe aimed a degree lower. At three times the width and two thirds the height, it takes half
// the peak for the same integral in slope space. Keep the CPU copy in lamp_bounce.rs in step.
const BEAM_AIM: f32 = 0.012;
const BEAM_CUT_SOFT: f32 = 0.008;
const BEAM_GLARE: f32 = 0.01;
const BEAM_SPOT: vec2<f32> = vec2<f32>(0.02, 0.35);
const BEAM_SPILL: f32 = 1.0;
const BEAM_SPILL_SHARE: f32 = 0.015;
const BEAM_MAIN: vec2<f32> = vec2<f32>(0.07, 0.035);
const BEAM_MAIN_PEAK: f32 = 5.0;
const BEAM_LOWER_AIM: f32 = 0.018;
const BEAM_LOWER_SHARE: f32 = 0.15;
// The share of a headlight's axis intensity along `from_lamp` (unit, from the lamp).
fn beam(lamp: Lamp, from_lamp: vec3<f32>) -> f32 {
    let f = dot(from_lamp, lamp.forward.xyz);
    if (f <= 0.05) {
        return 0.0;
    }
    let u = dot(from_lamp, lamp.up.xyz) / f;
    let side = length(from_lamp - lamp.forward.xyz * dot(from_lamp, lamp.forward.xyz) - lamp.up.xyz * dot(from_lamp, lamp.up.xyz)) / f;
    let across = exp(-side * side / (BEAM_SPOT.y * BEAM_SPOT.y));
    let spill = exp(-side * side / (BEAM_SPILL * BEAM_SPILL));
    // The elevation over the cut-off.
    let over = u + BEAM_AIM;
    var vertical = 0.0;
    if (over > 0.0) {
        let cut = over / BEAM_CUT_SOFT;
        vertical = mix(BEAM_GLARE * (1.0 - smoothstep(0.1, 0.4, u)), 1.0, exp(-cut * cut));
    } else {
        // Held over 0: on the cut-off itself `over` is 0, and the light came out infinite.
        let below = BEAM_SPOT.x / max(-over, BEAM_SPOT.x);
        vertical = below * below;
    }
    let lobe = side * side / (BEAM_MAIN.x * BEAM_MAIN.x) + u * u / (BEAM_MAIN.y * BEAM_MAIN.y);
    var main = 0.0;
    if (lamp.forward.w > 1.5) {
        let slope = vec2<f32>(side, u + BEAM_LOWER_AIM) / (BEAM_MAIN * vec2<f32>(3.0, 2.0 / 3.0));
        main = BEAM_MAIN_PEAK * mix(exp(-lobe), 0.5 * exp(-dot(slope, slope)), BEAM_LOWER_SHARE);
    }
    return vertical * (across + BEAM_SPILL_SHARE * spill) + main;
}

// The most the lamps light a drop or a particle in the air, a soft knee (`lamps_at` in `effects.wgsl`).
const AIR_KNEE: f32 = 1.5;
// The share of a lamp's light the air scatters toward the eye per unit of its scattering: the stage's `NIGHT_ALBEDO`
// times a quarter (the stage's light leaves out Lambert's 1 / pi, the phase's 1 / (4 pi)). The beams' pass
// (`fs_beams`) and the volume's lamps (`lamp_light` in `volume.wgsl`) both take it, so the air glows alike either way.
const BEAM_AIR: f32 = 0.045 * 0.25;

fn lamp_glow(light: vec3<f32>) -> vec3<f32> {
    return AIR_KNEE * light / (AIR_KNEE + light);
}

// A rear lamp's share of its axis intensity along `from_lamp` (unit, from the lamp; ours after the ECE R7 and R23
// patterns): a Gaussian of the tangents of the angles across and up or down (`SIGNAL_SPREAD`: half at about 40 and 10
// degrees), so that it shines back along the road and lights little of the ground under it.
const SIGNAL_SPREAD: vec2<f32> = vec2<f32>(1.0, 0.21);

fn signal(lamp: Lamp, from_lamp: vec3<f32>) -> f32 {
    let f = dot(from_lamp, lamp.forward.xyz);
    if (f <= 0.05) {
        return 0.0;
    }
    let u = dot(from_lamp, lamp.up.xyz) / f;
    let side = length(from_lamp - lamp.forward.xyz * f - lamp.up.xyz * dot(from_lamp, lamp.up.xyz)) / f;
    return exp(-side * side / (SIGNAL_SPREAD.x * SIGNAL_SPREAD.x) - u * u / (SIGNAL_SPREAD.y * SIGNAL_SPREAD.y));
}

// The light `lamp` gives a point at `world` facing it, before any shadow (0 when it is not lit).
fn lamp_toward(lamp: Lamp, world: vec3<f32>) -> vec3<f32> {
    if (lamp.position.w == 0.0) {
        return vec3<f32>(0.0);
    }
    let to = lamp.position.xyz - world;
    let d2 = dot(to, to);
    let from_lamp = -to * inverseSqrt(max(d2, 1e-6));
    let share = select(signal(lamp, from_lamp), beam(lamp, from_lamp), lamp.forward.w != 0.0);
    return lamp.colour.rgb * share / (d2 + 0.25);
}

// A lamp's light falling on a face turned from it: none for terrain (`LAMP_WRAP` of it for the grazing road), half for
// foliage cards lit through.
const LAMP_WRAP: f32 = 0.4;
// The most light the lamps give a surface, a soft knee (the beam's foot is very bright on a tree in front of the car).
const LAMP_KNEE: f32 = 4.0;

// The share of a lamp's light a face with normal `n` takes from `toward` (unit, toward the lamp); `two_sided` for
// foliage cards.
fn lamp_facing(n: vec3<f32>, toward: vec3<f32>, two_sided: bool) -> f32 {
    let ndl = dot(n, toward);
    return select(max(ndl, 0.0) * (1.0 - LAMP_WRAP) + LAMP_WRAP * smoothstep(-0.2, 0.2, ndl), mix(abs(ndl), 1.0, 0.5), two_sided);
}

// The headlights' shadow map (`sun::LAMP`, drawn by `renderer/shadows.rs` into its layer of the sun's map): of the
// depth `map` with comparison sampler `smp`, `matrix` stage space to its clip space and `LAMP_BIAS` the depth bias. A
// zero matrix holds no map (no headlight lit, or the shadows off) and samples lit. `lamp_shadow` filters 3x3 taps
// `texel` apart about `world`, for surfaces (looked up off them, against acne on the grazed road); `lamp_shaft` takes
// one tap, for the air: the beams' march (`fs_beams`) and the particles.
const LAMP_LAYER: i32 = 4;
const LAMP_BIAS: f32 = 0.00002;

// `world` in the map: uv, depth, and w 0 outside it.
fn lamp_project(matrix: mat4x4<f32>, world: vec3<f32>) -> vec4<f32> {
    let p = matrix * vec4<f32>(world, 1.0);
    if (p.w <= 0.0) {
        return vec4<f32>(0.0);
    }
    let c = p.xyz / p.w;
    let uv = vec2<f32>(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || c.z > 1.0) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(uv, c.z, 1.0);
}

fn lamp_shadow(map: texture_depth_2d_array, smp: sampler_comparison, matrix: mat4x4<f32>, texel: f32, world: vec3<f32>) -> f32 {
    let at = lamp_project(matrix, world);
    if (at.w == 0.0) {
        return 1.0;
    }
    var lit = 0.0;
    for (var y = -1.0; y < 1.5; y += 1.0) {
        for (var x = -1.0; x < 1.5; x += 1.0) {
            lit += textureSampleCompareLevel(map, smp, at.xy + vec2<f32>(x, y) * texel, LAMP_LAYER, at.z - LAMP_BIAS);
        }
    }
    return lit / 9.0;
}

fn lamp_shaft(map: texture_depth_2d_array, smp: sampler_comparison, matrix: mat4x4<f32>, world: vec3<f32>) -> f32 {
    let at = lamp_project(matrix, world);
    if (at.w == 0.0) {
        return 1.0;
    }
    return textureSampleCompareLevel(map, smp, at.xy, LAMP_LAYER, at.z - LAMP_BIAS);
}

// The lamps' summed light `sum` on a surface, under `LAMP_KNEE`.
fn lamp_knee(sum: vec3<f32>) -> vec3<f32> {
    return LAMP_KNEE * sum / (LAMP_KNEE + sum);
}

// A stage lamp's light at `world` (`stage_lamps.rs`, ours), in the lamps' units, before the surface's turn to it:
// `lamp` its position and w its intensity, `axis` the way it points. A lamp with an axis is a street lamp's bowl: its
// intensity down the axis, weakening to the side (as the cosine's square root) and gone above the horizontal of its
// axis; one without (zero) lights every way. The lamps reach `STREET_REACH` metres and fade out by
// their distance from the eye `seen` toward `cut`, past which the frame leaves them out for nearer ones.
const STREET_REACH: f32 = 90.0;

fn street_lamp(lamp: vec4<f32>, axis: vec3<f32>, world: vec3<f32>, seen: f32, cut: f32) -> f32 {
    let to = lamp.xyz - world;
    let d2 = dot(to, to);
    if (d2 > STREET_REACH * STREET_REACH) {
        return 0.0;
    }
    let d = sqrt(d2);
    var share = 1.0;
    if (dot(axis, axis) > 0.0) {
        let c = dot(-to, axis) / max(d, 1e-3);
        share = sqrt(max(c, 0.0)) * smoothstep(0.0, 0.15, c);
    }
    let reach = 1.0 - smoothstep(0.6 * STREET_REACH, STREET_REACH, d);
    let shown = 1.0 - smoothstep(0.75 * cut, cut, seen);
    return lamp.w * share * reach * shown / (d2 + 1.0);
}
