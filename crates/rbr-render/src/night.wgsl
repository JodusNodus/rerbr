// Night (renderer addition, `Atmosphere::night` from the time of day; the game has no night), appended to `shader.wgsl`: the stage under
// moonlight, lit by the car's lamps (`lights::Lamp`), under a night sky with stars and the moon where the sun would be.
// The stage's baked light is daylight, so the stage's albedo is its textures times the bake's occlusion
// (`night_albedo`): moonlight (`frame.moon`) and the lamps light that.
// A dial's backlight, cd/m2 (`backlit` in `shader.wgsl`, ours): what was 1.6 of the night's pre-exposed light.
const DIAL_LUMINANCE: f32 = 1.6 / NIGHT_PRE_EXPOSURE;

// 1 where the headlights reach `world` past the stage, 0 in a shadow (`Renderer::lamp_shadow_matrix` in `renderer/shadows.rs`,
// layer `LAMP_LAYER` of `sun_map`, `sun::LAMP`): a 3x3 filter (`lamp_shadow` in `lamps.wgsl`), looked up off the surface toward
// the lamp `toward` and along `n`, further with the distance (trunk cards have no normal to step along).
fn lamp_reach(world: vec3<f32>, n: vec3<f32>, toward: vec3<f32>) -> f32 {
    if (frame.night.y == 0.0) {
        return 1.0;
    }
    let off = world + (toward + 0.5 * n) * (0.03 + 0.015 * distance(world, frame.eye.xyz));
    return lamp_shadow(sun_map, shadow_sampler, frame.lamp_matrix, frame.sun_shadow.y, off);
}

// Past this distance from every lit lamp, metres, the lamps give next to nothing (a headlight's hot spot there is a
// ten-thousandth of what it is at 1.5 m) and `lamp_sum` returns at once (ours, for speed).
const LAMP_REACH: f32 = 150.0;

// The light the lit lamps and their bounce off the road (`lamp_ground`) give a surface at `world` with normal `n`
// (`two_sided` for foliage cards), in the lamps' units (`lights::CANDELA`), before the knee (`lamp_knee`). `fs_main`
// works it out once for all its paths. A foliage card in the headlights' shadow keeps `LAMP_THROUGH` of their light, as
// the sun's shadow takes half off one (`sun_light`): the light comes through the leaves in front, and the tufts' opaque
// feet, a card's height of the lamps' view, shadowed the next tuft's whole: a black bar under each along the verge
// (41M at 23:00).
const LAMP_THROUGH: f32 = 0.5;
// The most the rear lamps (tail, brake, reverse) give a surface, a soft knee on their sum in the lamps' units (about
// 1 lux): a brake lamp's 100 cd flooded the bushes, banks and spectators round a close car with saturated red.
const REAR_KNEE: f32 = 0.004;

fn lamp_sum(world: vec3<f32>, n: vec3<f32>, two_sided: bool) -> vec3<f32> {
    var near = false;
    for (var i = 0; i < 8; i++) {
        let lamp = frame.lamps[i];
        if (lamp.position.w != 0.0 && distance(world, lamp.position.xyz) < LAMP_REACH) {
            near = true;
            break;
        }
    }
    if (!near) {
        return vec3<f32>(0.0);
    }
    var sum = lamp_ground(world, n, two_sided, 1.0);
    var rear = vec3<f32>(0.0);
    var shadow = -1.0;
    for (var i = 0; i < 8; i++) {
        let lamp = frame.lamps[i];
        var light = lamp_toward(lamp, world);
        if (all(light == vec3<f32>(0.0))) {
            continue;
        }
        if (lamp.forward.w != 0.0) {
            if (shadow < 0.0) {
                shadow = lamp_reach(world, n, normalize(lamp.position.xyz - world));
                if (two_sided) {
                    shadow = mix(LAMP_THROUGH, 1.0, shadow);
                }
            }
            light *= shadow;
        }
        let lit = light * lamp_facing(n, normalize(lamp.position.xyz - world), two_sided);
        if (lamp.forward.w != 0.0) {
            sum += lit;
        } else {
            rear += lit;
        }
    }
    return sum + REAR_KNEE * rear / (REAR_KNEE + rear);
}

// The lamps' first bounce off the ground (ours; `lamp_bounce.rs` works the patches out once a frame): the lit road as
// five Lambertian patches on the ground (`frame.bounce`: four for the headlights, one for the rear lamps), each with the
// light its part of the ground takes from the lamps times the ground's albedo 0.15 (0.7 of that wet) as its flux. A face
// at `world` with normal `n` takes `flux G / (pi d2 + area)`: far from the patch `G` is the point form's two cosines,
// and `area / (area + pi d2)` of the way to the patch (a disc's form factor) it turns to what a face takes from the lit
// ground about it, `(1 - n.up) / 2` (a vertical face half of the ground's exitance, one facing down all of it), so that
// near the patch the light is its exitance at most. Only the faces above the ground take it (the car's floor and
// whatever is under it get none; its underside from the road below it does), unshadowed, Lambert alone, in the lamps'
// units as `lamp_sum`'s. Against the ground summed cell by cell the patches give 0.3 to 1.3 of its light about the beam
// (`the_patches_give_what_the_lit_ground_would`); a white vertical face 2 m beside the dipped beam's hot spot takes
// 0.05 lux, 0.1 to 0.3 lux being the moon's (`a_white_face_beside_the_hot_spot_takes_what_the_model_says`).
fn lamp_ground(world: vec3<f32>, n: vec3<f32>, two_sided: bool, rear_scale: f32) -> vec3<f32> {
    if (!LAMP_BOUNCE || frame.bounce[10].w == 0.0) {
        return vec3<f32>(0.0);
    }
    let up = frame.bounce[10].xyz;
    var sum = vec3<f32>(0.0);
    for (var k = 0; k < 5; k++) {
        let spot = frame.bounce[2 * k];
        if (spot.w == 0.0) {
            continue;
        }
        let to = world - spot.xyz;
        let d2 = dot(to, to);
        let away = to * inverseSqrt(max(d2, 1e-6));
        let above = dot(away, up);
        if (above <= 0.0) {
            continue;
        }
        let near = spot.w / (spot.w + SKY_PI * d2);
        let toward = dot(n, -away);
        let point = above * select(max(toward, 0.0), mix(abs(toward), 1.0, 0.5), two_sided);
        // A face turned from the patch (a car's rear, the far side of a trunk) cannot see the ground it lights, the body or
        // the trunk is in the way: it takes the lit ground's light only where it stands within the patch's own footprint
        // (its radius from the area, a short soft edge), none outside it.
        let radius = sqrt(spot.w / SKY_PI);
        let across = length(to - up * dot(to, up));
        let footprint = 1.0 - smoothstep(radius, 1.2 * radius + 0.5, across);
        let turned = 1.0 - smoothstep(0.0, 0.1, toward);
        let facing = mix(smoothstep(-0.3, 0.2, toward), 1.0, near);
        let ground = select(0.5 * (1.0 - dot(n, up)) * mix(facing, footprint, turned), 0.5, two_sided);
        // Four headlight bands followed by the single rear patch (lamp_bounce.rs).
        let gain = select(1.0, rear_scale, k == 4);
        sum += frame.bounce[2 * k + 1].rgb * gain * (mix(point, ground, near) / (SKY_PI * d2 + spot.w));
    }
    return sum;
}

// Whether the stage's lamps are lit (none by day, or on a stage without them).
fn street_on() -> bool {
    return frame.street_light.x + frame.street_light.y + frame.street_light.z > 0.0;
}

// The light the stage's own lamps (`stage_lamps.rs`, `frame.street`, ours) give a surface at `world` with normal `n`
// (`two_sided` for foliage cards), in the lamps' units as `lamp_sum`'s, unshadowed (`street_lamp` in `lamps.wgsl`).
fn street_sum(world: vec3<f32>, n: vec3<f32>, two_sided: bool) -> vec3<f32> {
    if (!street_on()) {
        return vec3<f32>(0.0);
    }
    var sum = 0.0;
    for (var i = 0; i < 16; i++) {
        let lamp = frame.street[2 * i];
        if (lamp.w == 0.0) {
            break;
        }
        let seen = distance(lamp.xyz, frame.eye.xyz);
        let light = street_lamp(lamp, frame.street[2 * i + 1].xyz, world, seen, frame.street_light.w);
        sum += light * lamp_facing(n, normalize(lamp.xyz - world), two_sided);
    }
    return frame.street_light.rgb * sum;
}

// `lamp_sum`'s light `sum` in lux (`own_light`'s, physical): the headlights' dipped hot spot `HEADLIGHT_CD` (an ECE
// dipped beam's) for `lights::HEADLIGHT` (`HEADLIGHT_UNIT`).
const HEADLIGHT_CD: f32 = 20000.0;
const HEADLIGHT_UNIT: f32 = 3000.0;

fn lamp_lux(sum: vec3<f32>) -> vec3<f32> {
    return sum * (HEADLIGHT_CD / HEADLIGHT_UNIT);
}

// A stage draw's albedo at night, from its textures `surface` (ours): the textures times how much sky the point sees
// (`sky_share`), at least `NIGHT_SHADE`, so that the bake's occlusion stays and its sun goes.
// The bakes' vertex light differs from stage to stage (open ground 0.14 to 0.39); `NIGHT_ALBEDO` gives every stage
// their typical one.
const NIGHT_SHADE: f32 = 0.3;
const NIGHT_ALBEDO: f32 = 0.25;

fn night_albedo(surface: vec3<f32>, v: VertexOut) -> vec3<f32> {
    if (frame.night.w == 0.0) {
        return surface * dot(v.color.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    }
    return surface * NIGHT_ALBEDO * max(sky_share(v), NIGHT_SHADE);
}

// The albedo the car's lamps light (ours): `night_albedo` without the bake's occlusion, which is how much of the sky a
// point sees and no shade from a lamp (under trees it left the road dark in the beams).
fn lamp_albedo(surface: vec3<f32>, v: VertexOut) -> vec3<f32> {
    if (frame.night.w == 0.0) {
        return night_albedo(surface, v);
    }
    return surface * NIGHT_ALBEDO;
}

// The share of the moonlight in the moon's shadow and on faces turned from it (the moonlit sky's), ours.
const MOON_SHADE: f32 = 0.4;

// The moonlit colours' saturation: by moonlight the eye sees little colour (rod vision, the Purkinje shift), by the
// lamps all of it.
const MOON_SATURATION: f32 = 0.5;

// An unlit stage draw's colour at night from its textures `surface`: lit by the moon, in the moon's own shadows (the
// cascades, cast along `frame.sun`, the moon's), its colour faded (`MOON_SATURATION`); and by the lamps.
fn night_lit(surface: vec3<f32>, v: VertexOut, front: bool, lamps: vec3<f32>) -> vec3<f32> {
    let has_normal = dot(v.normal, v.normal) > 1e-8;
    let n = select(vec3<f32>(0.0, 1.0, 0.0), normalize(v.normal) * select(-1.0, 1.0, front), has_normal);
    let albedo = night_albedo(surface, v);
    let grey = vec3<f32>(dot(albedo, vec3<f32>(0.2126, 0.7152, 0.0722)));
    let moon = mix(grey, albedo, MOON_SATURATION) * frame.moon.rgb * moon_lit(v.world, n, has_normal);
    // The backdrop: moonlit only.
    if (distance(v.world, frame.eye.xyz) > 400.0) {
        return moon;
    }
    return moon + lamp_albedo(surface, v) * lamp_knee(lamps);
}

// The moonlight's share at `world` with normal `n`: 1 in the open, `MOON_SHADE` in the moon's shadow and on faces
// turned from it (foliage cards take light from both sides), fading to 1 where the cascades do not reach.
fn moon_lit(world: vec3<f32>, n: vec3<f32>, has_normal: bool) -> f32 {
    let near = sun_reach(world);
    if (near == 0.0) {
        return 1.0;
    }
    var facing = 1.0;
    if (has_normal && mode.cutout == 0u) {
        facing = smoothstep(-0.05, 0.25, dot(n, -frame.sun.xyz));
    }
    var lit = 0.0;
    if (facing > 0.0) {
        lit = sun_lit(world, n) * facing;
    }
    return mix(1.0, mix(MOON_SHADE, 1.0, lit), near);
}

// The lamps mirrored in a wet road at `world` along `mirrored` (the view reflected about the road's rippled normal), with
// the film's reflectance `f`, renderer units in linear light: each lit lamp as wet roads show lights, a streak under it
// toward the eye. The film's slopes finer than a pixel spread the mirrored direction by `REFLECTION_SPREAD` radians
// (1/e) in elevation and by that times the view's sine across (a tilt moves the reflection `2 sin` as far across as up),
// widened by the lamp's own `REFLECTION_LAMP` metres over its distance. The streak's luminance is `f` times the lamp's
// illuminance toward the point (`beam` or `signal` of its intensity, `lamp_lux`) over the lobe's solid angle
// (pi times its two widths), so that it carries the light the film mirrors.
const REFLECTION_SPREAD: f32 = 0.2;
const REFLECTION_LAMP: f32 = 0.1;
const STREET_BOWL: f32 = 0.1;
const STREET_GLINT: f32 = 0.12;
const STREET_LEVEL: vec2<f32> = vec2<f32>(0.8, 0.95);

fn lamp_glint(world: vec3<f32>, mirrored: vec3<f32>, f: f32, up: f32) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    let across = normalize(vec2<f32>(mirrored.x, mirrored.z) + vec2<f32>(1e-6, 0.0));
    let sine = max(mirrored.y, 0.01);
    for (var i = 0; i < 8; i++) {
        let lamp = frame.lamps[i];
        if (lamp.position.w == 0.0) {
            continue;
        }
        let to = lamp.position.xyz - world;
        let d = length(to);
        let l = to / d;
        let lobe = glint_lobe(mirrored, across, sine, l, REFLECTION_LAMP / d);
        let beam_lamp = lamp.forward.w != 0.0;
        let toward = select(signal(lamp, -l), beam(lamp, -l), beam_lamp);
        // A tree or a bank between the lamp and the road cuts the headlights' streaks too; the rear lamps stay
        // unshadowed.
        let reach = select(1.0, lamp_reach(world, vec3<f32>(0.0, 1.0, 0.0), l), beam_lamp);
        sum += lamp_lux(lamp.colour.rgb * toward / (d * d)) * lobe * reach;
    }
    // The stage's lamps (`street_lamp`), each a bowl `STREET_BOWL` metres across.
    if (street_on() && up > STREET_LEVEL.x) {
        var street = 0.0;
        for (var i = 0; i < 16; i++) {
            let lamp = frame.street[2 * i];
            if (lamp.w == 0.0) {
                break;
            }
            let to = lamp.xyz - world;
            let d = length(to);
            let seen = distance(lamp.xyz, frame.eye.xyz);
            let light = street_lamp(lamp, frame.street[2 * i + 1].xyz, world, seen, frame.street_light.w);
            street += light * glint_lobe(mirrored, across, sine, to / d, STREET_BOWL / d);
        }
        sum += lamp_lux(frame.street_light.rgb * street) * STREET_GLINT * smoothstep(STREET_LEVEL.x, STREET_LEVEL.y, up);
    }
    return capped(sum * f * pre_exposure());
}

// The share of a lamp along `l` (unit, toward it) in the mirrored direction's lobe (`lamp_glint`), per steradian:
// `across` the mirrored direction's heading, `sine` its elevation's sine, `size` the lamp's angular size.
fn glint_lobe(mirrored: vec3<f32>, across: vec2<f32>, sine: f32, l: vec3<f32>, size: f32) -> f32 {
    let flat = normalize(vec2<f32>(l.x, l.z) + vec2<f32>(1e-6, 0.0));
    // The angle between the two directions across, and their difference in elevation.
    let wide = REFLECTION_SPREAD * sine + size;
    let side = abs(across.x * flat.y - across.y * flat.x) / wide;
    let rise = (mirrored.y - l.y) / REFLECTION_SPREAD;
    return exp(-side * side - rise * rise) * f32(dot(across, flat) > 0.0) / (PI * wide * REFLECTION_SPREAD);
}

// The night sky along `dir`: a dark blue gradient, lighter toward the horizon, stars, and the moon (where the sun
// would be) with a halo, as light as the night is (`frame.moon.w`). Under fog (`frame.sun.w` 0): the dark fog only.
const NIGHT_ZENITH: vec3<f32> = vec3<f32>(0.015, 0.025, 0.06);
const NIGHT_HORIZON: vec3<f32> = vec3<f32>(0.0875, 0.105, 0.15);
// Star cells across a unit direction (about a third of a degree each), and the share of cells with a star.
const STAR_CELLS: f32 = 170.0;
const STAR_SHARE: f32 = 0.04;

// With the day's light (`day_on`) the moon's disc is `MOON_LUMINANCE` cd/m2 (a full moon's).
const MOON_LUMINANCE: f32 = 2500.0;

// Whether the day's light is the moon's (`relight::MOON_FROM`, 1 degree down): `frame.sun` is then toward it.
fn moon_up() -> bool {
    return day_on() && frame.skylight.y < -0.0175;
}

fn night_sky_light(dir: vec3<f32>) -> vec3<f32> {
    let up = clamp(dir.y, 0.0, 1.0);
    if (frame.sun.w == 0.0) {
        return graded(frame.fog_color.rgb * (1.0 + 0.1 * sqrt(up)));
    }
    // With the day's light the tables' night sky (`moonlit` in `skylight.wgsl`).
    if (day_on()) {
        return sky_table_light(dir);
    }
    let toward = max(dot(dir, -frame.sun.xyz), 0.0);
    let halo = 0.05 * pow(toward, 8.0) + 0.02 * pow(toward, 2.0);
    return graded((mix(NIGHT_HORIZON, NIGHT_ZENITH, pow(up, 0.5)) + halo * vec3<f32>(0.6, 0.7, 1.0)) * frame.moon.w);
}

fn night_sky(dir: vec3<f32>) -> vec3<f32> {
    var colour = night_sky_light(dir);
    if (frame.sun.w == 0.0) {
        return colour;
    }
    return moon_shown(dir, starry(dir, moon_aureole(dir, colour)));
}

// `colour` with the stars: one at a hashed spot in some cells of a grid over the directions, fading toward the
// horizon, twinkling. Each is a point, blurred to `STAR_PIXELS` (its spread, pixels) whatever the view's size (was a
// disc a third of a cell across, 4 to 6 pixels at 1080p). With the day's light they are `STAR_LUMINANCE` cd/m2 a unit of brightness, added in linear
// light, so that they come out as the twilight sky darkens. None in a cube (`frame.haze.y`): its texels are some 40 times
// a pixel of the view, a star filled one, and the paint and the glass showed it as a white swirl.
const STAR_LUMINANCE: f32 = 4.0;
const STAR_PIXELS: f32 = 0.6;

fn starry(dir: vec3<f32>, colour: vec3<f32>) -> vec3<f32> {
    let p = dir * STAR_CELLS;
    // A pixel's size in cells (before any branch: the derivatives need every pixel of the quad).
    let pixel = max(length(dpdx(p)), length(dpdy(p)));
    let cell = floor(p);
    let h = hash(cell);
    if (h >= STAR_SHARE || frame.haze.y != 0.0) {
        return colour;
    }
    let spot = cell + 0.5 + 0.35 * (vec3<f32>(hash(cell + 17.0), hash(cell + 31.0), hash(cell + 53.0)) - 0.5);
    let d = distance(p, spot);
    let brightness = pow(h / STAR_SHARE, 6.0) * 1.6 + 0.08;
    let twinkle = 0.8 + 0.2 * sin(frame.wind.x * (3.0 + 5.0 * hash(cell + 7.0)) + 40.0 * h);
    let tint = mix(vec3<f32>(1.0, 0.85, 0.7), vec3<f32>(0.75, 0.85, 1.0), hash(cell + 91.0));
    let star = tint * brightness * twinkle * exp(-0.5 * d * d / max(STAR_PIXELS * STAR_PIXELS * pixel * pixel, 1e-6)) * smoothstep(0.0, 0.15, dir.y);
    if (day_on()) {
        return colour + star * STAR_LUMINANCE * frame.day_sun.w;
    }
    return graded(ungraded(colour) + star);
}

// With the day's light, `colour` (the tables' night sky) brighter around the moon while it is up: its aureole, the
// moonlight the air scatters near it.
fn moon_aureole(dir: vec3<f32>, colour: vec3<f32>) -> vec3<f32> {
    if (!day_on()) {
        return colour;
    }
    let toward = max(dot(dir, -frame.sun.xyz), 0.0);
    let aureole = 1.0 + (4.0 * pow(toward, 8.0) + 0.6 * pow(toward, 2.0)) * frame.moon_disc.w;
    return colour * aureole;
}

// The moon's disc's outer radius, radians (its edge in `moon_shown` fades in between cosines 0.99984 and 0.99988), so
// that a full moon's disc is drawn as before its phase was.
const MOON_RADIUS: f32 = 0.0179;

// `colour` with the moon's disc (toward `-frame.sun` once the sun is down), about two degrees across, with darker seas,
// lit on the side toward the sun (`frame.moon_disc`): the phase. Not in the probes (`frame.haze.y` 2), as the sun's.
fn moon_shown(dir: vec3<f32>, colour: vec3<f32>) -> vec3<f32> {
    let m = -frame.sun.xyz;
    let c = dot(dir, m);
    let edge = smoothstep(0.99984, 0.99988, c) * frame.moon_disc.w;
    // The moon's sphere under `dir`: its normal faces the eye, back along `m`.
    let q = (dir - m * c) / MOON_RADIUS;
    let n = q - m * sqrt(max(1.0 - dot(q, q), 0.0));
    let disc = edge * smoothstep(-0.03, 0.03, dot(n, frame.moon_disc.xyz));
    if (disc <= 0.0 || frame.haze.y > 1.0) {
        return colour;
    }
    let seas = 0.8 + 0.2 * value_noise(dir * 3000.0);
    var brightness = pow(0.9 * SUN_HDR, 2.2);
    if (day_on()) {
        brightness = MOON_LUMINANCE * frame.moon.w * frame.day_sun.w;
    }
    return mix(colour, vec3<f32>(0.92, 0.94, 1.0) * seas * brightness, disc);
}
