// The cabin's light in the in-car view (renderer addition, ours), appended to `shader.wgsl`. The
// game lights the interior set with one ambient and the full sun wherever a face turns to it (`INTERIOR_AMBIENT`).
// Here the interior's ambient follows the share of sky each vertex sees past the car's opaque faces (`car/cabin.rs`,
// `specular.z` = 1 - that share) and takes the colour and brightness of what lies outside the way it sees out
// (`cabin_window`): a face turned to a sunlit or a sunset window is lit by that sky, one that sees out only toward the
// forest is darker. The sun reaches it only through the glass: past the car's own shadow map (the roof, pillars and
// dash shade each other), the stage's shadows (the sun's cascades, else the reflection cube toward the sun) and the
// clouds, and stronger than the game's, so the patches it lights stand out; the sky's and the sun's light bounce off the
// cabin's faces onto each other, baked per vertex (`car::cabin_bounce`, `cabin_bounce`). By night and dusk the
// headlights' light off the road comes in through the glass. The dial faces keep at least the game's light, so they read under the dash's hood. With
// the day's light the interior set takes it instead (`cabin_day_lit`).

// True for the lit draws (a pipeline override).
override CABIN: bool = false;
// `CockpitLighting::Low` (a pipeline override): the car's shadow on the interior set in one tap (`car_shadow_of`), its
// sun patches' edges harder.
override CABIN_LOW: bool = false;
// `car::cabin_bounce::SUN_SLOPE`.
const CABIN_SUN_SLOPE: f32 = 2.0;

// A baked cabin vertex's bounce (`car::cabin_bounce::packed`): rgb the sky's per unit of the sky's light through the
// glass, a the sun's per unit of the sun's through the glass, toward the sun now (its direction term in the car's model
// space for the parts kept there, instance bit 0, turned with them as `placed` turns the rest; already turned for the
// others, `cabin::turned`). `cabin_dials` its share of the lit dials' light, from the same words.
fn cabin_dials(v: VertexIn) -> f32 {
    return pow(f32(v.sky_dir >> 16u) / 65535.0, 2.0);
}

fn cabin_bounce(v: VertexIn) -> vec4<f32> {
    let q = vec3<u32>(v.bounce.y, v.bounce.y >> 10u, v.bounce.y >> 20u) & vec3<u32>(1023u);
    let root = vec3<f32>(q) / 1023.0;
    let c0 = pow(f32(v.sky_dir & 0xffffu) / 65535.0, 2.0);
    let s = vec3<f32>(vec3<u32>(v.bounce.x, v.bounce.x >> 10u, v.bounce.x >> 20u) & vec3<u32>(1023u)) / 1023.0;
    var slope = (2.0 * s - 1.0) * CABIN_SUN_SLOPE;
    if ((v.instance & 1u) != 0u) {
        let m = placement(v.instance);
        slope = mat3x3<f32>(m[0].xyz, m[1].xyz, m[2].xyz) * slope;
    }
    return vec4<f32>(root * root, max(c0 * (1.0 + dot(slope, -frame.sun.xyz)), 0.0));
}
// The whole part of `specular.y` of the interior set's vertices and of its dial faces (`car::cabin::INTERIOR`,
// `GAUGE`). Its fraction holds the z of where the vertex sees the sky (`cabin_seen`).
const CABIN_INTERIOR: f32 = 1.0;
const CABIN_GAUGE: f32 = 2.0;
// Whether the draw's faces are all the interior set's (1) or none are (0), as its pipeline knows them
// (`renderer::pipelines::PipelineKey::cabin_set`); past 1 each fragment's `specular.y` says.
override CABIN_SET: u32 = 2u;
// What `viewer --debug-view` draws on the cabin's interior-set faces (`cabin_debug`, `renderer::DebugView`):
// 0 the shaded colour, 1 the sky share, 2 the near openness, 3 the contact shading, 4 the irradiance as a grey, 5 the
// albedo, 6 the sun.
// A pipeline override, so that the frame without it is built as before.
override DEBUG_VIEW: u32 = 0u;

fn cabin_set(v: VertexOut) -> bool {
    if (CABIN_SET > 1u) {
        return v.specular.y >= CABIN_INTERIOR;
    }
    return CABIN_SET == 1u;
}
// And of a mirror's glass (`car::cabin::MIRROR`), which mirrors the surroundings (`cabin_mirror`).
const CABIN_MIRROR_GLASS: f32 = 3.0;
// `car::cabin::SEEN_Z`.
const CABIN_SEEN_Z: vec2<f32> = vec2<f32>(0.5, 0.45);

// The ambient's share of `INTERIOR_AMBIENT` with no sky seen (light bounced inside the cabin), and the share more with
// all of it.
const CABIN_FLOOR: f32 = 0.6;
const CABIN_SKY: f32 = 1.2;
// The sky share over which paint goes from the interior's light to the outside's.
const CABIN_OUT: vec2<f32> = vec2<f32>(0.6, 0.9);
// The sun through the glass against the game's interior sun.
const CABIN_SUN: f32 = 2.0;
// The share of the sun on the cabin's faces (`frame.wetness.z`, `car::cabin::SunIn`) that they give back to the rest
// of it: about their albedo times `CABIN_SUN`.
const CABIN_SUN_BOUNCE: f32 = 0.6;
// The headlights' light back off the lit road, per unit of their colour times intensity (`lights::CANDELA`); with the
// day's light (`cabin_day_lit`) the lamps' bounce (`lamp_ground`).
const CABIN_BOUNCE: f32 = 0.00004;

// The headlights' bounce in the lit cabin (`cabin_irradiance`) over the physical value (ours, 2026-11-19): the road's
// light through the glass on a dash of albedo 0.05 is about 0.002 cd/m2, black on screen (the dash, wheel and doors
// had no form at night); 40 times that shows them as dark shapes (8 only as outlines). Night and dusk only.
const CABIN_LAMP_LIGHT: f32 = 40.0;

// The interior's ambient scale (rgb, `around` in `shade`) and its sunlit share (a), with the car's shadow `shadowed`,
// the cloud's `under_cloud` and the outside view's light `outside` (`surroundings`) there.
fn cabin_light(v: VertexOut, n: vec3<f32>, shadowed: f32, under_cloud: f32, outside: vec4<f32>) -> vec4<f32> {
    let sky = 1.0 - v.specular.z;
    var stage = outside.a;
    // The cascades only where the sun can reach the face.
    if (frame.sun_shadow.x != 0.0 && frame.sun_shadow.z == 0.0 && dot(n, -frame.sun.xyz) > 0.0 && shadowed < 1.0) {
        stage = cabin_stage_lit(v.world, n);
    }
    let sunlit = CABIN_SUN * (1.0 - shadowed) * stage * (1.0 - CLOUD_CAR_SHADE * under_cloud);
    let cells = car_cells();
    var ambient = INTERIOR_AMBIENT * (CABIN_FLOOR + CABIN_SKY * sky * cabin_window(cabin_seen(v), sky, CABIN_TINT, CABIN_RANGE, cells));
    // Paint (the classes that reflect, `Kf` over 0) open to the sky is the body seen through the glass (the bonnet):
    // lit as the outside view lights it, not by the interior's ambient, which blew it out white.
    if (mode.fresnel.z != 0.0) {
        ambient = mix(ambient, outside.rgb, smoothstep(CABIN_OUT.x, CABIN_OUT.y, sky));
    }
    let held = max(mode.light.x * frame.ambient.rgb, vec3<f32>(1e-3));
    // The sun back off the cabin's sunlit faces, onto all of it and more onto the faces turned down (the roof lining
    // over a sunlit dash or seat), as much as the sun reaches the car past the trees and the clouds.
    if (frame.wetness.z > 0.0) {
        let reach = outside.a * (1.0 - CLOUD_CAR_SHADE * under_cloud);
        let facing = 0.75 - 0.25 * n.y;
        ambient += CABIN_SUN_BOUNCE * frame.wetness.z * reach * facing * mode.light.y * frame.diffuse.rgb / held;
    }
    let level = select(frame.dusk.w, 1.0, frame.night.x != 0.0);
    if (level > 0.0) {
        ambient += level * sky * CABIN_BOUNCE * cabin_headlights(n) / held;
    }
    // A dial face keeps at least the game's light.
    if (v.specular.y >= CABIN_GAUGE) {
        return max(vec4<f32>(ambient, sunlit), vec4<f32>(vec3<f32>(INTERIOR_AMBIENT), 1.0));
    }
    return vec4<f32>(ambient, sunlit);
}

// The headlights' light toward the cabin's face turned `n`, by the road they light ahead and below it, per unit of their
// colour times intensity.
fn cabin_headlights(n: vec3<f32>) -> vec3<f32> {
    var bounce = vec3<f32>(0.0);
    for (var i = 0; i < 8; i++) {
        let lamp = frame.lamps[i];
        if (lamp.position.w != 0.0 && lamp.forward.w != 0.0) {
            let road = normalize(lamp.forward.xyz - 0.4 * lamp.up.xyz);
            bounce += lamp.colour.rgb * (0.5 + 0.5 * dot(n, road));
        }
    }
    return bounce;
}

// With the day's light (`day_on`) the cabin's faces as the lit draws outside (`lit`): the texel's linear albedo under
// the day's sky and sun in pre-exposed linear light. All light comes in through the glass: the sky's `CABIN_SKY_THROUGH`, the sun's as the panes facing it pass it
// (`frame.cabin_seen.w`, `SunIn::through`). The
// sky reaches a face as much as the face sees of it (`specular.z`), coloured and weighed by what lies outside that way
// (`cabin_window`, in full), dimmed in the stage's shade about the car (`cabin_shade`); the sun past the car's, the
// stage's and the clouds' shadows. What its rays meet of the cabin gives it back (`cabin_bounce`). By night the
// headlights off the road (`lamp_ground`). Paint open to the sky (the bonnet seen from inside) takes the outside view's light. The sun's
// highlight is capped (`CABIN_HIGHLIGHT`): in full, on the dash seen at a grazing angle, it lit the plastic white. A dial
// face takes at least `CABIN_GAUGE_LEAST` of the open sky's light, so that it reads in the binnacle's shade.
const CABIN_GAUGE_LEAST: f32 = 0.5;
// A clear pane's two faces' share of the sky's light, `(1 - F)^2` over the cosine-weighed hemisphere (`F` Schlick's,
// `F0` 0.04: `car::cabin::pane_through`).
const CABIN_SKY_THROUGH: f32 = 0.848;
// The contact shading's share on the bounce: the bounce comes off the faces nearby, so they hide less of it.
const CABIN_NEAR_BOUNCE: f32 = 0.5;

// The sun's sheen on the cabin's faces without a finish (ours, 2026-11-11): a rough plastic's highlight (`sun_lobe` at
// `CABIN_HIGHLIGHT.x`), at most `CABIN_HIGHLIGHT.y`. 0.035 of it until 2026-12-25, as much as a black gives back, when
// the cabin's albedos were a fifth of real ones and a sunlit dash moved a few steps of 255 without it.
const CABIN_HIGHLIGHT: vec2<f32> = vec2<f32>(0.5, 0.006);
// What of a face's albedo its surface mirrors (ours, 2026-12-25), about a dielectric's over the hemisphere: the lifted
// albedos (`cabin_albedo`) are all a plastic gives back, of which a black's 0.04 is half this. The sky's light comes
// from all about and gives it back all about; the sun's goes the mirror's way (the sheen, the finish's lobe), and the
// rest of the face shows what the body under the surface scatters (`cabin_matt`). With the whole of it and the sheen on
// top a black dash's end in the sun was lighter than the road, where a real one shows about a third of the road's light
// (albedos 0.04 and 0.15 to 0.2, the dash square to a sun 26 degrees up).
const CABIN_SURFACE: f32 = 0.04;

// The part of `albedo` the sun gets back from under the surface: half of a black's 0.04, a white's 0.95.
fn cabin_matt(albedo: vec3<f32>) -> vec3<f32> {
    return albedo * albedo / (albedo + CABIN_SURFACE);
}

fn cabin_day_lit(colour: vec3<f32>, v: VertexOut, n: vec3<f32>, view: vec3<f32>, shadowed: f32, under_cloud: f32, outside: vec4<f32>, gloss: f32, fibre: vec3<f32>) -> vec3<f32> {
    let ndl = cabin_sun(v, n, shadowed, under_cloud, outside);
    let sun = frame.day_sun.rgb * frame.cabin_seen.w;
    var around = cabin_irradiance(v, n, ndl, shadowed, under_cloud, outside) - sun * ndl;
    // Analogue instruments without RBRHUD face circles share an atlas
    // with unlit parts. Use the same mask as backlit() to return some
    // diffuse skylight from the printing alone, before the glass reflection.
    if (mode.glow.x != 0.0 && mode.glow.z == 0.0 && v.specular.y < CABIN_GAUGE) {
        let mask = textureSampleLevel(glow_texture, texture_sampler, v.uv0, 0.0);
        let ink = clamp(max(mask.r, max(mask.g, mask.b)), 0.0, 1.0);
        around += frame.day_sky.rgb * (0.10 * ink);
    }
    around = mix(around, vec3<f32>(dot(around, vec3<f32>(0.2126, 0.7152, 0.0722))), CABIN_NEUTRAL);
    around += dial_light(v);
    let albedo = cabin_albedo(colour, v);
    var matt = albedo;
    var sheen = vec3<f32>(0.0);
    var inward = vec3<f32>(0.0);
    if (v.specular.y < CABIN_GAUGE) {
        matt = cabin_matt(albedo);
        if (ndl > 0.0 && finished()) {
            // The sun past the shadows alone: the lobes take their own angles.
            let weight = select(CABIN_PHONG, EXTERIOR_PHONG, exterior_finish());
            sheen = finish_sun(v, n, view, gloss, fibre, weight) * ndl / max(dot(n, -frame.sun.xyz), 1e-4);
        } else if (ndl > 0.0) {
            sheen = vec3<f32>(min(sun_lobe(n, view, -frame.sun.xyz, CABIN_HIGHLIGHT.x), CABIN_HIGHLIGHT.y) * ndl);
        }
        let kept = 1.0 - cabin_open(cabin_seen(v), 1.0 - v.specular.z, reflect(-view, n));
        inward = (sqrt(albedo * albedo + CABIN_INWARD * CABIN_INWARD) - albedo) * kept;
    }
    // Directional window light scattered by the nap and satin finishes,
    // including cloth which has no environment map of its own.
    var cover = vec3<f32>(0.0);
    if (cabin_surface()) {
        let roughness = finish_roughness();
        let sky = clamp(1.0 - v.specular.z, 0.0, 1.0);
        let seen = cabin_seen(v);
        let dir = seen / max(length(seen), 1e-4);
        let r = reflect(-view, n);
        let facing = clamp(dot(n, dir), 0.0, 1.0);
        let grazing = 1.0 - clamp(dot(view, n), 0.0, 1.0);
        let lobe = smoothstep(0.68 - roughness, 1.0, dot(r, dir));
        let dark = 1.0 - smoothstep(0.10, 0.40, dot(albedo, vec3<f32>(0.2126, 0.7152, 0.0722)));
        let soft = smoothstep(0.0, 0.18, sky) * dark;
        let shade = 1.0 - clamp(v.bounce_sun.z, 0.0, 1.0);
        if (finish_kind() == 2u) {
            let fibre_edge = grazing * grazing * (0.25 + 0.75 * facing);
            let sheen_term = (0.12 * lobe + fibre_edge) * mix(0.7, 1.25, gloss);
            inward += vec3<f32>(soft * (0.022 + 0.095 * shade) * sheen_term);
        } else {
            let satin = 0.01 + 0.06 * gloss;
            inward += vec3<f32>(soft * satin * (0.24 + 0.76 * shade) * (lobe + grazing * grazing));
            // Approximate a broad, soft reflection of the surrounding binnacle
            // on clear lacquer, keeping white printing legible.
            let clear = (1.0 - smoothstep(0.3, 0.39, roughness)) * smoothstep(0.5, 0.65, mode.finish[0].z);
            // The binnacle tilts with the car on a bank or a climb.
            let height = dot(r, frame.car_body[1].xyz);
            let upper = smoothstep(-0.33, -0.11, height) * (1.0 - smoothstep(-0.09, 0.08, height));
            let sky_lit = min(frame.day_sky.rgb, 6.0 * around);
            cover = sky_lit * dark * clear * upper * (0.007 + 0.014 * shade);
        }
    }
    return pow((albedo + inward) * around + (matt * ndl + sheen) * sun + cover, vec3<f32>(1.0 / 2.2));
}

// The window's and the bounce light's colour, `CABIN_NEUTRAL` of it taken out (ours, 2026-11-12): in shade the sky's
// blue alone lights the cabin, and under the cabin's own exposure a black dash read deep blue (Fiesta Rally2, Luceram
// 08:30: dash top 53 / 67 / 91 of 255, with the albedo below 102 / 108 / 120), where a camera or the eye balances for the light it is in. The sun past the
// glass keeps its colour.
const CABIN_NEUTRAL: f32 = 0.7;
// The cabin textures' albedo (ours, 2026-11-12). They are painted for the game's light, a texel shown about as it is,
// so at the display's 2.2 their darks come to an albedo of 0.003 to 0.02, a fifth of a black plastic's or cloth's
// (0.04 to 0.05): dashes, wheels and door cards lay at black with no form, and the cabin's own exposure, lifting them,
// burnt the labels out. `CABIN_GAMMA` in its place spreads less (a texel at 0.1 gives 0.025 for 0.006, one at 0.9
// 0.84 for 0.79), and no face gives back less than about `CABIN_INWARD`, a soft knee (the least a real surface
// mirrors of the cabin about it), where its reflection stays in the car. Tried: the
// floor alone at 0.02 and as a rough dielectric's share (both painted the i20 WRC's dark flocked dash a flat grey,
// its texture gone), a floor in proportion to the texel (the cabin's exposure takes it back), gamma 1.5 and 1.8.
// Not on the dials' faces, whose light has a floor of its own (`CABIN_GAUGE_LEAST`). Each texture is then lifted to
// real albedos (`cabin_albedo`, 2026-12-22).
const CABIN_GAMMA: f32 = 1.6;
const CABIN_INWARD: f32 = 0.012;

// The cabin's albedos (ours, 2026-12-22; `car::cabin::bake::calibrated`, whose bounce takes the same): a texel decoded
// (`CABIN_GAMMA`) and lifted by its texture's power under `ALBEDO_MOST` (`mode.car.z`, `Shade::albedo_lift`: its
// median face to a dark plastic's 0.04, its light texels kept), at least `CABIN_ALBEDO_LEAST` (black flock). The
// dials' faces at the display's 2.2, as drawn.
const CABIN_ALBEDO_LEAST: f32 = 0.01;

// The lit dials' light on the cabin about them from dusk (ours): the light of the lit printing on a face, baked per
// vertex (`car::cabin::bounce::Dial`), at the brightness the dials show (`backlit`) and in their colour
// (`frame.cabin.y`, 8 bits a channel). The dials are drawn as bright as they read best, more than they give the cabin:
// `DIAL_SPILL` of it lights the binnacle and the wheel's rim faintly and leaves the road's view alone (2026-12-24).
const DIAL_SPILL: f32 = 0.25;

fn dial_light(v: VertexOut) -> vec3<f32> {
    let level = select(frame.dusk.w, 1.0, frame.night.x != 0.0);
    let bits = u32(frame.cabin.y);
    let dash = vec3<f32>(vec3<u32>(bits >> 16u, bits >> 8u, bits) & vec3<u32>(255u)) / 255.0;
    return dash * (DIAL_SPILL * level * v.sky.y * pow(DIAL_LUMINANCE * pre_exposure(), 2.2));
}

// The albedo a cabin face shades with, from its texel `colour`.
fn cabin_albedo(colour: vec3<f32>, v: VertexOut) -> vec3<f32> {
    if (v.specular.y >= CABIN_GAUGE) {
        return min(pow(colour * CAR_ALBEDO, vec3<f32>(2.2)), vec3<f32>(ALBEDO_MOST));
    }
    let lift = select(1.0, mode.car.z, mode.car.z > 0.0);
    let raw = pow(max(colour * CAR_ALBEDO, vec3<f32>(0.0)), vec3<f32>(CABIN_GAMMA));
    return clamp(ALBEDO_MOST * pow(raw / ALBEDO_MOST, vec3<f32>(lift)), vec3<f32>(CABIN_ALBEDO_LEAST), vec3<f32>(ALBEDO_MOST));
}

// One term of the cabin's light (`DEBUG_VIEW`) as a display grey 0..1: the vertex's open sky share (1), its near
// openness (2), the screen-space contact shading it reads (3), its irradiance (4) as a luminance, mapped so a face
// lit like open sky reads mid-grey: half of its share of the open sky's light (`frame.day_sky`), its albedo's
// luminance (5) or the sun past the glass on it (6). `post.wgsl` passes the grey through unexposed and untonemapped, so
// it reads as drawn.
fn cabin_debug(colour: vec3<f32>, v: VertexOut, n: vec3<f32>, shadowed: f32, under_cloud: f32, outside: vec4<f32>) -> f32 {
    if (DEBUG_VIEW == 1u) {
        return clamp(1.0 - v.specular.z, 0.0, 1.0);
    }
    if (DEBUG_VIEW == 2u) {
        return clamp(1.0 - v.sky.z, 0.0, 1.0);
    }
    if (DEBUG_VIEW == 3u) {
        return clamp(cabin_contact(), 0.0, 1.0);
    }
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
    if (DEBUG_VIEW == 5u) {
        return dot(cabin_albedo(colour, v), luma);
    }
    let sun = cabin_sun(v, n, shadowed, under_cloud, outside);
    if (DEBUG_VIEW == 6u) {
        return clamp(sun, 0.0, 1.0);
    }
    let e = cabin_irradiance(v, n, sun, shadowed, under_cloud, outside);
    return clamp(dot(e, luma) / max(dot(frame.day_sky.rgb, luma), 1e-4) * 0.5, 0.0, 1.0);
}

// The sun on a cabin face past the glass: its cosine, less the car's shadow, the stage's (`cabin_stage_lit`) and the
// clouds'.
fn cabin_sun(v: VertexOut, n: vec3<f32>, shadowed: f32, under_cloud: f32, outside: vec4<f32>) -> f32 {
    let to_sun = -frame.sun.xyz;
    var stage = outside.a;
    // The first cascade's filtered compare a texel and a half off the face (`cabin_stage_lit`'s box until 2026-12-17:
    // 0.12 ms on a slow GPU, its softer tree shadows barely seen).
    if (frame.sun_shadow.x != 0.0 && frame.sun_shadow.z == 0.0 && dot(n, to_sun) > 0.0 && shadowed < 1.0) {
        stage = cabin_cascade(v.world + n * frame.sun_texels[0] * 1.5);
    }
    return max(dot(n, to_sun), 0.0) * (1.0 - shadowed) * stage * (1.0 - CLOUD_CAR_SHADE * under_cloud);
}

// The bake already counts the cosine of the mesh normal. Only add the change
// in that cosine from the normal map, about the mean direction out through the
// glass. The sky wraps around the face, so keep half a hemisphere of fill at
// grazing angles. A zero direction or an unperturbed normal leaves the bake alone.
fn cabin_relief(v: VertexOut, n: vec3<f32>, seen: vec3<f32>) -> f32 {
    if (!bump_draw() || finish_carbon()) {
        return 1.0;
    }
    let dir = seen / max(length(seen), 1e-4);
    let face = v.normal / max(length(v.normal), 1e-4);
    let oriented = select(-face, face, dot(face, n) >= 0.0);
    let cosine = dot(oriented, dir);
    let change = dot(n, dir) - cosine;
    return clamp(1.0 + change / (0.5 + max(cosine, 0.0)), 0.5, 1.5);
}

// The cabin's irradiance (pre-albedo light) `cabin_day_lit` shades with: the window light, the bounce baked per vertex
// (`cabin_bounce`: what this vertex's rays meet gives it back, the near faces' shade in it), the contact shading per
// pixel on the window light and half on the bounce, plus the sun past the glass, the headlights' bounce and the paint's
// outside light. The sun's bounce takes the sky bounce's hue (the same faces give both back).
fn cabin_irradiance(v: VertexOut, n: vec3<f32>, ndl: f32, shadowed: f32, under_cloud: f32, outside: vec4<f32>) -> vec3<f32> {
    let sky = 1.0 - v.specular.z;
    let to_sun = -frame.sun.xyz;
    let cloud = 1.0 - CLOUD_CAR_SHADE * under_cloud;
    let shade = v.bounce_sun;
    let cells = car_cells();
    let seen = cabin_seen(v);
    let window = sky * cabin_window(seen, sky, IBL_TINT, CABIN_DAY_RANGE, cells) * shade.x * cabin_relief(v, n, seen);
    let sky_through = frame.day_sky.rgb * CABIN_SKY_THROUGH;
    let sun_through = frame.day_sun.rgb * frame.cabin_seen.w;
    // Near occluders behind the visible surface are missing from the depth
    // buffer. Use the stronger occlusion so visible edges do not get two shadows.
    let contact = min(cabin_contact(), 1.0 - 0.52 * clamp(v.sky.z, 0.0, 1.0));
    let luma = dot(v.bounce_sky, vec3<f32>(0.2126, 0.7152, 0.0722));
    let hue = select(vec3<f32>(1.0), v.bounce_sky / max(luma, 1e-6), luma > 1e-6);
    let seen_out = textureLoad(cabin_lights, vec2<i32>(1, 0), 0);
    let sun = v.sky.x * frame.cabin.x * shade.z * cloud;
    let baked = sky_through * seen_out.rgb * shade.y * v.bounce_sky + sun_through * sun * hue;
    // The window light lost before the cabin adapts to shade (`seen_out.a`). No compression of the cabin's range since
    // 2026-12-22: it lifted the light in deep shade up to 1.9 times and took a quarter off at the windows, for albedos a
    // fifth to a hundredth of real ones (`cabin_albedo`, now lifted); without it the dash tops moved under a tenth, the
    // shade by half a stop to one, measured against real cabins (`notes/renderer.md`, light audit).
    let indirect = (sky_through * window * contact + baked * mix(1.0, contact, CABIN_NEAR_BOUNCE)) * seen_out.a;
    var e = indirect + sun_through * ndl;
    let level = select(frame.dusk.w, 1.0, frame.night.x != 0.0);
    if (level > 0.0) {
        // Only the road ahead gets the cabin's headlight boost. The small red
        // patch behind the car would otherwise flood the cage through the roof.
        let road = lamp_ground(v.world, n, false, 1.0 / CABIN_LAMP_LIGHT);
        // A face turned down has the car's floor and dash under it, not the lit road: only what it sees out that way.
        let open = mix(1.0, cabin_open(seen, sky, normalize(frame.bounce[0].xyz - v.world)), smoothstep(0.0, 0.5, -n.y));
        e += CABIN_LAMP_LIGHT * level * sky * open * lamp_lux(road) * frame.day_sun.w / SKY_PI;
    }
    if (mode.fresnel.z != 0.0) {
        let open = frame.day_sky.rgb * open_sky_light(n, n) * outside.rgb + frame.day_sun.rgb * max(dot(n, to_sun), 0.0) * (1.0 - shadowed) * outside.a * cloud;
        e = mix(e, open, smoothstep(CABIN_OUT.x, CABIN_OUT.y, sky));
    }
    if (v.specular.y >= CABIN_GAUGE) {
        e = max(e, frame.day_sky.rgb * CABIN_GAUGE_LEAST);
    }
    return e;
}

// The contact shading at the pixel (`contact_light`), its half-size texel. Over the 3 x 3 texels about it until
// 2026-12-17 (one texel's 12 taps had left a fixed speckle over the dash; the frame's TAA now gathers it): 0.28 of the
// cockpit's 3.1 ms lit pass on a slow GPU, the frames barely apart.
fn cabin_contact() -> f32 {
    let size = vec2<i32>(textureDimensions(sun_contact)) - 1;
    return textureLoad(sun_contact, clamp(pixel / 2, vec2<i32>(0), size), 0).r;
}

// `sun_lit` for the cabin, all within the first cascade: a box of the map's texels about `CABIN_PENUMBRA` metres to
// each side (1 to 4 texels by the map's detail), so that a tree's shadow falls on the dash and the door as a soft pool
// of light: the penumbra of a crown some 6 m up, taken for every caster (no search for their depth, as `soft_filter`
// makes). `texel_filter`'s taps for any width: the texels from `k` before the point's to `k` after weigh 1 - g, 1, ...,
// 1 and g (g the point's fraction past its texel's corner), in k + 1 bilinear taps a side: the first pair weighted
// 2 - g with its second texel's share 1 / (2 - g), each pair between at its shared corner, the last texel alone. One
// filtered compare (2 x 2 texels) until 2026-11-10 drew stair-stepped blocks; taps 2 texels apart (until 2026-11-11)
// left a dot grid, which the sun's sheen (`CABIN_HIGHLIGHT`) showed.
const CABIN_PENUMBRA: f32 = 0.06;

fn cabin_stage_lit(world: vec3<f32>, n: vec3<f32>) -> f32 {
    let texel = frame.sun_texels[0];
    let p = frame.sun_matrices[0] * vec4<f32>(world + n * texel * 1.5, 1.0);
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || p.z > 1.0) {
        return 1.0;
    }
    let k = clamp(i32(round(CABIN_PENUMBRA / texel)), 1, 4);
    let size = vec2<f32>(textureDimensions(sun_map));
    let corner = floor(uv * size);
    let g = uv * size - corner;
    let w0 = 2.0 - g;
    var lit = 0.0;
    for (var y = 0; y <= k; y++) {
        for (var x = 0; x <= k; x++) {
            let at = vec2<i32>(x, y);
            // The pairs' shared corners, then the first pair's and the last texel's places.
            var offset = vec2<f32>(f32(2 * x - k + 1), f32(2 * y - k + 1));
            var weight = vec2<f32>(2.0);
            offset = select(offset, vec2<f32>(0.5 - f32(k)) + 1.0 / w0, at == vec2<i32>(0));
            weight = select(weight, w0, at == vec2<i32>(0));
            offset = select(offset, vec2<f32>(f32(k) + 0.5), at == vec2<i32>(k));
            weight = select(weight, g, at == vec2<i32>(k));
            lit += weight.x * weight.y * textureSampleCompareLevel(sun_map, shadow_sampler, (corner + offset) / size, 0, p.z);
        }
    }
    return lit / f32(4 * k * k);
}

// The first cascade's filtered compare at `world`; 1 outside it.
fn cabin_cascade(world: vec3<f32>) -> f32 {
    let p = frame.sun_matrices[0] * vec4<f32>(world, 1.0);
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || p.z > 1.0) {
        return 1.0;
    }
    return textureSampleCompareLevel(sun_map, shadow_sampler, uv, 0, p.z);
}

// The stage's shade about the car (ours): the first cascade at 5 x 5 points about the cabin, `CABIN_AROUND` across,
// over the body's origin and along the car (the car is not in the cascades). The probes miss it: they lie tens of
// metres apart, their sun is the open sky's under most trees, and blurred overhead a forest reads as bright as the
// open sky. `x` the light through the windows of a face that sees out by `seen`, the points weighed by how far it
// looks their way: in shade the ground and trees outside lose their sun, to `CABIN_SHADE` of the light for a face
// that sees only shade (under an overcast sky the maps hold what covers the sky, the sky it sees). `y` the same for
// the points' mean, the light bounced about inside; `z` their mean, how much of the car is in the sun. All 1 without
// the sun's maps. Per vertex (`vertex`, in `bounce_sun`).
const CABIN_AROUND: vec3<f32> = vec3<f32>(2.5, 0.6, 3.0);
const CABIN_SHADE: f32 = 0.7;

fn cabin_shade(seen: vec3<f32>) -> vec3<f32> {
    if (frame.sun_shadow.x == 0.0) {
        return vec3<f32>(1.0);
    }
    let across = frame.car_body[0].xyz;
    let along = frame.car_body[2].xyz;
    let centre = frame.car_body[3].xyz + frame.car_body[1].xyz * CABIN_AROUND.y;
    let way = seen / max(length(seen), 1e-4);
    var mean = 0.0;
    var weighed = vec2<f32>(0.0);
    for (var i = -2; i <= 2; i++) {
        for (var j = -2; j <= 2; j++) {
            let offset = across * (f32(i) * 0.5 * CABIN_AROUND.x) + along * (f32(j) * 0.5 * CABIN_AROUND.z);
            let lit = cabin_cascade(centre + offset);
            let w = select(0.5 + 2.0 * max(dot(way, normalize(offset)), 0.0), 1.0, i == 0 && j == 0);
            mean += lit / 25.0;
            weighed += vec2<f32>(lit, 1.0) * w;
        }
    }
    let shade = vec2<f32>(weighed.x / weighed.y, mean);
    return vec3<f32>(mix(vec2<f32>(CABIN_SHADE), vec2<f32>(1.0), shade), mean);
}

// Where a baked vertex sees the sky (`car::cabin::seen`, turned with the car): the mean of its open rays' directions.
// Its length over the open share is 2/3 when the whole hemisphere is open and goes to 1 for a narrow window.
fn cabin_seen(v: VertexOut) -> vec3<f32> {
    return vec3<f32>(v.uv2, (fract(v.specular.y) - CABIN_SEEN_Z.x) / CABIN_SEEN_Z.y);
}

// How much of what lies outside along `dir` a vertex that sees the sky by `seen` with the open share `share` sees: the
// open directions taken as spread over a cone about `seen`, as wide as they lie apart. A cosine-weighted cone whose
// half angle has the cosine c holds 1 - c^2 of the hemisphere, and the mean of its directions is 2/3 (1 + c + c^2) /
// (1 + c) long: from 2/3, the whole hemisphere, to 1, a narrow window. Of a cone that holds more than the share (two
// side windows and the roof between them) only that much is open.
fn cabin_open(seen: vec3<f32>, share: f32, dir: vec3<f32>) -> f32 {
    let length = length(seen);
    if (length < 1e-4) {
        return 0.0;
    }
    let q = clamp(1.5 * length / max(share, 1e-4) - 1.0, 0.0, 0.5);
    let edge = 0.5 * (q + sqrt(q * q + 4.0 * q));
    let open = min(share / max(1.0 - edge * edge, CABIN_OPEN_LEAST), 1.0);
    return open * smoothstep(edge - CABIN_OPEN_EDGE, edge + CABIN_OPEN_EDGE, dot(dir, seen / length));
}

// The soft edge of `cabin_open`'s cone, in the cosine.
const CABIN_OPEN_EDGE: f32 = 0.15;
// What the narrowest cone holds of the hemisphere with that edge.
const CABIN_OPEN_LEAST: f32 = 0.05;

// The light through the windows of a vertex that sees the sky by `seen` with the open share `share` (ours): what lies
// outside that way (`cabin_outside`), blurred over the cone the open rays span (`CABIN_LEVELS`: the cube's level for
// the whole hemisphere and for a narrow window), against what lies overhead as blurred as the widest, in linear light:
// a face that sees the open sky above keeps the light it had. `CABIN_TINT` of its colour, the brightness held to
// `range`, `tint` of its colour: with the game's light `CABIN_TINT` and `CABIN_RANGE`, with the day's (`cabin_day_lit`)
// `IBL_TINT`, as the outside view's ambient keeps of its direction's colour, held only from the cube's extremes
// (`CABIN_DAY_RANGE`). A face turned to a sunset window takes its warm light, one that sees out only toward the trees
// less, and their green.
const CABIN_LEVELS: vec2<f32> = vec2<f32>(5.5, 3.0);
const CABIN_TINT: f32 = 0.3;
const CABIN_RANGE: vec2<f32> = vec2<f32>(0.25, 2.0);
const CABIN_DAY_RANGE: vec2<f32> = vec2<f32>(0.03, 4.0);

fn cabin_window(seen: vec3<f32>, share: f32, tint: f32, range: vec2<f32>, cells: ProbeCells) -> vec3<f32> {
    return cabin_window_under(seen, share, tint, range, cells, textureLoad(cabin_lights, vec2<i32>(0, 0), 0).rgb);
}

// `cabin_window` under the light `overhead` (`cabin_outside` straight up at `CABIN_LEVELS.x`).
fn cabin_window_under(seen: vec3<f32>, share: f32, tint: f32, range: vec2<f32>, cells: ProbeCells, overhead: vec3<f32>) -> vec3<f32> {
    let length = length(seen);
    if (length < 1e-4) {
        return vec3<f32>(1.0);
    }
    let gathered = smoothstep(0.67, 0.95, length / max(share, 1e-3));
    let outside = cabin_outside(seen / length, mix(CABIN_LEVELS.x, CABIN_LEVELS.y, gathered), cells);
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
    let ratio = outside / max(overhead, vec3<f32>(1e-4));
    let grey = dot(ratio, luma);
    let tinted = mix(vec3<f32>(grey), ratio, tint);
    return tinted * clamp(grey, range.x, range.y) / max(grey, 1e-4);
}

// What lies outside the car along `dir`, blurred to the surroundings cube's `level` (the sky before the cube is drawn),
// in linear light.
fn cabin_outside(dir: vec3<f32>, level: f32, cells: ProbeCells) -> vec3<f32> {
    // The cube holds linear light (`graded`).
    if (frame.reflection.x != 0.0) {
        return max(surrounding_in(dir, level, cells), vec3<f32>(0.0));
    }
    return max(sky_reflected(dir, level / 7.0), vec3<f32>(0.0));
}

// A mirror of the cabin (ours): the interior set's opaque faces of the glass class, which the game lights as glass, so
// that they show the texel lit white and only a Fresnel share of the surroundings, and a mirror's glass
// (`car::cabin::MIRROR`). Here they mirror them, behind the car through the rear window or beside it, as a silvered
// glass does (`CABIN_MIRROR` of the light), darkened where the texel is dark so that a frame painted in the texture
// stays. The texel's hue is left out: models paint the glass flat green or blue (the BMW M3 E30's `i_body_tukor`).
const CABIN_MIRROR: f32 = 0.85;

fn cabin_mirror(texel: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    let grey = max(max(texel.r, max(texel.g, texel.b)), 1e-3);
    return reflected(dir, 0.0) * CABIN_MIRROR * smoothstep(0.1, 0.4, grey);
}

// The diffuse texel without DXT1's hue noise (ours): a block's two colours are stored in 5:6:5 bits, so a dark, nearly
// grey gradient (the dashboards) shifts toward magenta in one block and green in the next, and the lighting and the
// tone curve make that a rainbow. A texel that nearly grey (chroma under `CABIN_GREY`, faded out up to twice that) is
// taken as grey at its brightness; coloured texels (trim, decals, dials) stay as they are. The texture's own coarser
// mip levels carry the same noise, so they cannot give the hue back.
const CABIN_GREY: f32 = 0.03;

fn cabin_texel(texel: vec3<f32>) -> vec3<f32> {
    let chroma = max(texel.r, max(texel.g, texel.b)) - min(texel.r, min(texel.g, texel.b));
    let grey = 1.0 - smoothstep(CABIN_GREY, 2.0 * CABIN_GREY, chroma);
    return mix(texel, vec3<f32>(dot(texel, vec3<f32>(0.299, 0.587, 0.114))), grey);
}

// Overcast light enters through the windows below the roof. Compare a ring of
// broad samples above the horizon with unobstructed sky in the same directions.
// Use the car's blended probes, so the cover follows the road even on a bend.
fn window_sky(cells: ProbeCells) -> f32 {
    let daylight = indirect_daylight();
    if (frame.sun_shadow.z == 0.0 || frame.reflection.x == 0.0 || daylight == 0.0) {
        return 1.0;
    }
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
    var visible = 0.0;
    for (var i = 0; i < 8; i++) {
        let angle = f32(i) * SKY_PI * 0.25;
        let dir = vec3<f32>(0.8660254 * cos(angle), 0.5, 0.8660254 * sin(angle));
        let outside = cabin_outside(dir, 4.5, cells);
        let sky = sky_reflected(dir, 4.5 / 7.0);
        visible += clamp(dot(outside, luma) / max(dot(sky, luma), 1e-4), 0.0, 1.0);
    }
    return mix(1.0, 0.45 + 0.55 * visible / 8.0, daylight);
}

// `cabin_lights`' texels (`renderer::cabin_lights`), drawn once a view that draws the cabin: the light overhead and the
// window light the cabin sees out by, the same for every face; each was taken per pixel, with 4 probes a lookup.
@fragment
fn fs_cabin_lights(v: CarGroundOut) -> @location(0) vec4<f32> {
    let cells = car_cells();
    let overhead = cabin_outside(vec3<f32>(0.0, 1.0, 0.0), CABIN_LEVELS.x, cells);
    if (v.position.x < 1.0) {
        return vec4<f32>(overhead, 1.0);
    }
    let seen = cabin_window_under(frame.cabin_seen.xyz, frame.cabin.w, IBL_TINT, CABIN_DAY_RANGE, cells, overhead);
    return vec4<f32>(seen, window_sky(cells));
}
