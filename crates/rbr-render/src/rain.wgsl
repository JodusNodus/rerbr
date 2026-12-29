// Rain and snow about the eye (renderer addition, `effects.rs`; not the game's look). Each
// instance is one drop or flake, placed by a hash of its index in a box that wraps about the eye, so drops keep
// their stage positions as the eye moves and the view is full at any time. A drop is drawn as the streak it leaves
// over `SHUTTER` seconds of its motion against the eye's, as a camera sees rain; drops thinner than a pixel are drawn
// a pixel wide and fainter by the same share, so far rain thins out instead of thickening. Depth-tested against the
// frame. Rain takes the sky's colour (a drop mostly refracts the sky), snow the stage's light.

// The two layers of drops about the eye, metres: a near box and a sparser far one, with how far below the eye each
// starts and the distances its drops fade in and out over.
const NEAR_BOX: vec3<f32> = vec3<f32>(24.0, 16.0, 24.0);
const FAR_BOX: vec3<f32> = vec3<f32>(80.0, 36.0, 80.0);
const NEAR_BELOW: f32 = 6.0;
const FAR_BELOW: f32 = 12.0;
const NEAR_FADE: vec4<f32> = vec4<f32>(0.6, 1.5, 8.0, 11.5);
const FAR_FADE: vec4<f32> = vec4<f32>(8.0, 11.5, 26.0, 38.0);
// In the in-car views (the cabin's reach, `effects.ambient.w`, over 0) no rain within `IN_CAR_CLEAR.x` of the eye,
// fading in by `IN_CAR_CLEAR.y`: from a seat the fall within a few car lengths is a blur too fast to see, and it drew
// long bright streaks across the windscreen (within 3 m only a sixth of them). The far rain stays, and the rain in the
// headlights at night. Snow, slow enough to see, keeps out of the cabin alone; outside, half a metre off the eye.
const IN_CAR_CLEAR: vec2<f32> = vec2<f32>(6.0, 10.0);
// Instances in the near layer at full rain or snow (`effects.rs`' `NEAR_COUNT`, which draws the rest as the far layer).
override NEAR_COUNT: u32;

// Rain: fall speed range (m/s), drop diameter (m), how opaque a drop's streak is where it covers a pixel.
const RAIN_SPEED: vec2<f32> = vec2<f32>(7.5, 9.5);
const RAIN_SIZE: f32 = 0.003;
const RAIN_OPACITY: f32 = 0.6;
// Snow: fall speed range, flake diameter, opacity, and how far flakes flutter about their path (m).
const SNOW_SPEED: vec2<f32> = vec2<f32>(0.8, 1.5);
const SNOW_SIZE: f32 = 0.012;
const SNOW_OPACITY: f32 = 0.85;
const SNOW_FLUTTER: f32 = 0.25;
// The streak's exposure, seconds.
const SHUTTER: f32 = 1.0 / 60.0;
// The narrowest a streak is drawn, pixels.
const LEAST_WIDTH: f32 = 1.2;
// The drift the wind gives falling drops, m/s.
const DRIFT: vec2<f32> = WIND * 1.2;

fn hash3(n: u32) -> vec3<f32> {
    var x = n * 747796405u + 2891336453u;
    var v = vec3<u32>(x, x * 1664525u + 1013904223u, x * 22695477u + 1u);
    v = (v ^ (v >> vec3<u32>(16u))) * 2246822519u;
    v = (v ^ (v >> vec3<u32>(13u))) * 3266489917u;
    v = v ^ (v >> vec3<u32>(16u));
    return vec3<f32>(v & vec3<u32>(0xffffffu)) / 16777216.0;
}

const CORNERS = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 1.0),
    vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
);

struct Out {
    @builtin(position) clip: vec4<f32>,
    // x across the streak (-1 to 1), y along it (0 head to 1 tail).
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) colour: vec4<f32>,
}

fn hidden() -> Out {
    var out: Out;
    out.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
    return out;
}

// The pixel position of clip point `c`.
fn to_pixels(c: vec4<f32>) -> vec2<f32> {
    return vec2<f32>(c.x / c.w * 0.5 + 0.5, 0.5 - c.y / c.w * 0.5) * effects.screen.xy;
}

@vertex
fn vs_rain(@builtin(vertex_index) corner: u32, @builtin(instance_index) index: u32) -> Out {
    let snow = effects.sun_colour.w != 0.0;
    let t = effects.eye.w;
    let near = index < u32(f32(NEAR_COUNT) * effects.motion.w);
    let size = select(FAR_BOX, NEAR_BOX, near);
    let below = select(FAR_BELOW, NEAR_BELOW, near);
    let fade = select(FAR_FADE, NEAR_FADE, near);
    let seed = hash3(index);
    let more = hash3(index ^ 0x9e3779b9u);
    let speed = select(mix(RAIN_SPEED.x, RAIN_SPEED.y, more.x), mix(SNOW_SPEED.x, SNOW_SPEED.y, more.x), snow);
    var velocity = vec3<f32>(DRIFT.x, -speed, DRIFT.y) * select(1.0, 0.5, snow);
    var position = seed * size + velocity * t;
    if (snow) {
        let wobble = vec2<f32>(sin(1.3 * t + 6.3 * more.y), cos(1.1 * t + 6.3 * more.z));
        position += vec3<f32>(wobble.x, 0.0, wobble.y) * SNOW_FLUTTER;
        velocity += vec3<f32>(1.3 * cos(1.3 * t + 6.3 * more.y), 0.0, -1.1 * sin(1.1 * t + 6.3 * more.z)) * SNOW_FLUTTER;
    }
    // Wrapped into the box about the eye.
    let origin = effects.eye.xyz - vec3<f32>(size.x * 0.5, below, size.z * 0.5);
    let local = position - origin - floor((position - origin) / size) * size;
    let world = origin + local;
    let reach = distance(world, effects.eye.xyz);
    // Fading toward the box's top and bottom, where drops wrap.
    let edge = min(local.y, size.y - local.y);
    let cabin = select(vec2<f32>(effects.ambient.w, effects.ambient.w + 0.5), IN_CAR_CLEAR, !snow);
    let clear = select(vec2<f32>(0.0, 0.5), cabin, effects.ambient.w > 0.0);
    let alpha_fade = smoothstep(fade.x, fade.y, reach) * (1.0 - smoothstep(fade.z, fade.w, reach))
        * smoothstep(0.0, 2.0, edge) * smoothstep(clear.x, clear.y, reach);
    if (alpha_fade <= 0.0) {
        return hidden();
    }
    let diameter = select(RAIN_SIZE, SNOW_SIZE * mix(0.6, 1.4, more.z), snow);
    // The streak over the exposure: from where the drop is to where it was, against the eye.
    let head = effects.view_projection * vec4<f32>(world, 1.0);
    let tail = effects.view_projection * vec4<f32>(world - (velocity - effects.motion.xyz) * SHUTTER, 1.0);
    if (head.w <= 0.05 || tail.w <= 0.05) {
        return hidden();
    }
    let a = to_pixels(head);
    let b = to_pixels(tail);
    var direction = b - a;
    let span = max(sqrt(dot(direction, direction)), 1e-3);
    direction = select(vec2<f32>(0.0, 1.0), direction / span, span > 1e-2);
    let side = vec2<f32>(-direction.y, direction.x);
    // The drop's width in pixels and the share of a drawn pixel it covers.
    let focal = 0.5 * effects.screen.y * effects.view_projection[1][1];
    let width = diameter * focal / head.w;
    let amount = clamp(effects.motion.w, 0.0, 1.0);
    let drawn = max(width, select(LEAST_WIDTH, mix(1.0, 1.4, amount), !snow));
    let coverage = width / drawn;
    // A moving drop spends a share of the exposure on each pixel of its streak; a streak shorter than the drop is
    // the drop itself.
    let dwell = min(drawn / max(span, drawn), 1.0);
    // Harder and wider with the rain's amount: light rain stays faint, heavy rain reads in the dark.
    let rain_opacity = RAIN_OPACITY * sqrt(dwell) * mix(0.5, 1.0, more.y) * mix(0.45, 1.3, amount);
    let opacity = select(rain_opacity, SNOW_OPACITY * dwell, snow);
    // Corners: two triangles from the head (y 0) to the tail (y 1), half a width out at each end and side.
    let c = CORNERS[corner];
    let end = select(head, tail, c.y > 0.5);
    let pixel = mix(a, b, c.y) + side * c.x * drawn * 0.5 + direction * (c.y * 2.0 - 1.0) * drawn * 0.5;
    let ndc = vec2<f32>(pixel.x * effects.screen.z * 2.0 - 1.0, 1.0 - pixel.y * effects.screen.w * 2.0);
    var out: Out;
    out.clip = vec4<f32>(ndc * end.w, end.z, end.w);
    out.at = c;
    // Rain shows the sky it refracts, no brighter than the sky behind it (at 1.4 the streaks drew white lines over
    // an overcast sky and the trees), so by day it shows against dark ground and fades against the sky; snow is lit
    // like the stage.
    var colour = mix(effects.sky.rgb, vec3<f32>(dot(effects.sky.rgb, vec3<f32>(0.333))), 0.5) * 1.1;
    if (snow) {
        colour = min(effects.ambient.rgb + effects.sun_colour.rgb * 0.6, vec3<f32>(1.0));
    }
    // Lit by the car's lamps at night.
    colour += 0.6 * lamp_glow(lamps_at(world));
    let haze = clamp(reach / max(effects.sky.w, 1.0), 0.0, 1.0) * effects.fog.w;
    colour = mix(colour, effects.fog.rgb, haze);
    out.colour = vec4<f32>(colour, opacity * coverage * alpha_fade);
    return out;
}

@fragment
fn fs_rain(v: Out) -> @location(0) vec4<f32> {
    let snow = effects.sun_colour.w != 0.0;
    // Soft across, and toward the ends; a flake is a round soft dot.
    let across = 1.0 - v.at.x * v.at.x;
    let along = smoothstep(0.0, 0.15, v.at.y) * (1.0 - smoothstep(0.7, 1.0, v.at.y));
    let shape = select(across * mix(0.4, 1.0, along), across * smoothstep(0.0, 0.5, v.at.y) * (1.0 - smoothstep(0.5, 1.0, v.at.y)), snow);
    let alpha = clamp(v.colour.a * shape, 0.0, 1.0);
    return vec4<f32>(to_linear(v.colour.rgb) * alpha, alpha);
}

// The rain mist (ours): the veil of fine rain between the eye and what it sees, as a fullscreen draw over the frame's
// depth. Each pixel's cover grows with its distance and the rain's amount (the air's extinction, `MIST_DENSITY` per
// metre at full rain), most of it kept off the sky, and its density drifts with the wind in slow patches (`MIST_PATCH`
// metres across) so that the veil is never even. It takes the fog's colour, greyer under the light. The lamps light it
// within `MIST_LAMP_SPAN` metres of the eye (their light where the ray is that far, or at the scene if nearer), over the
// mist's cover of that span alone: their light falls off with the square of the distance, so the air about the car
// holds nearly all of what the mist scatters back. Over the whole ray's cover, a far hill seen through a beam took the
// mist of hundreds of metres lit as at 25 m, a flat grey slab cut out by the hill's outline (night Luceram 131 cockpit).
const MIST_DENSITY: f32 = 0.003;
const MIST_LAMP_SPAN: f32 = 25.0;
const MIST_COVER: f32 = 0.5;
const MIST_SKY: f32 = 0.35;
const MIST_PATCH: f32 = 90.0;
const MIST_VARY: f32 = 0.3;

fn mist_noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    var f = p - i;
    f = f * f * (3.0 - 2.0 * f);
    let n = vec3<u32>(vec3<i32>(i) & vec3<i32>(1023));
    let k = n.x + n.y * 1024u + n.z * 1048576u;
    let low = mix(mix(hash3(k).x, hash3(k + 1u).x, f.x), mix(hash3(k + 1024u).x, hash3(k + 1025u).x, f.x), f.y);
    let up = mix(
        mix(hash3(k + 1048576u).x, hash3(k + 1048577u).x, f.x),
        mix(hash3(k + 1049600u).x, hash3(k + 1049601u).x, f.x),
        f.y,
    );
    return mix(low, up, f.z);
}

@vertex
fn vs_mist(@builtin(vertex_index) corner: u32) -> @builtin(position) vec4<f32> {
    let c = vec2<f32>(f32((corner << 1u) & 2u), f32(corner & 2u));
    return vec4<f32>(c * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_mist(@builtin(position) clip: vec4<f32>) -> @location(0) vec4<f32> {
    let reach = scene_distance(clip);
    let uv = clip.xy * effects.screen.zw;
    // The point seen (the sky's a long way along the ray), for the patches' place.
    let far = effects.inverse_view_projection * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1e-4, 1.0);
    let direction = normalize(far.xyz / far.w - effects.eye.xyz);
    let sky = reach >= 1e5;
    let metres = min(reach, 600.0);
    let world = effects.eye.xyz + direction * metres;
    let drift = vec3<f32>(DRIFT.x, 0.0, DRIFT.y) * effects.eye.w * 2.0;
    let patch_ = (world - drift) / MIST_PATCH;
    let vary = 1.0 + MIST_VARY * (mist_noise(patch_) - 0.5 + 0.5 * mist_noise(patch_ * 2.7 + 7.0) - 0.25) * 2.0;
    let amount = clamp(effects.motion.w, 0.0, 1.0);
    let density = MIST_DENSITY * amount * vary;
    let cover = (1.0 - exp(-density * metres)) * select(MIST_COVER, MIST_SKY, sky);
    let colour = mix(effects.fog.rgb, vec3<f32>(dot(effects.fog.rgb, vec3<f32>(0.333))), 0.6) * 0.9;
    let near = min(metres, MIST_LAMP_SPAN);
    let lit = colour + 0.15 * lamp_glow(lamps_at(effects.eye.xyz + direction * near));
    let near_cover = (1.0 - exp(-density * near)) * MIST_COVER;
    return vec4<f32>(to_linear(colour) * cover + (to_linear(lit) - to_linear(colour)) * near_cover, cover);
}

// Snow clumps and breaking water sheets share the launch record and lighting.
struct Hit {
    @location(0) origin: vec4<f32>,
    @location(1) velocity: vec4<f32>,
    @location(2) side: vec4<f32>,
    @location(3) up: vec4<f32>,
}

fn spray_light(world: vec3<f32>, sun: f32, sky: f32) -> vec3<f32> {
    let lamps = lamp_glow(lamps_at(world));
    let direct = sun * sun_reach(world);
    if (effects.day_sky.w > 0.0) {
        return particle_daylight(sky, direct, lamps);
    }
    return to_linear(effects.ambient.rgb * sky + effects.sun_colour.rgb * direct + lamps);
}
