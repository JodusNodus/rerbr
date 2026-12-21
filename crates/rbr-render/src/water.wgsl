// Flowing water and puddles (renderer additions, the wet roads `renderer::Enhance::wet`; ours, not the game's look).

// Flowing water: the stage's water items keep their vertex colour (a grey shade, darker under the
// trees, `WATER_SHADE` the grey that leaves the light as it is) and alpha (0 at the banks), their two texture layers'
// coordinates (`uv0`, `uv1`) and the scroll of each layer (`uv2`, `specular.xy`, texture coordinates a second, as the
// game's water shaders move them; `stage::water_mesh`). Each layer's scroll is turned into metres a second through the
// screen derivatives of its coordinates and of the stage position, and moves one octave of ripples (`FLOW_WAVES`,
// metres) along it; where the second layer does not scroll (all but the double-texture items) its octave follows the
// first. The ripples also change shape slowly (`FLOW_CHURN`, the noise's third axis a second). The body is lighter and clearer
// toward the banks (`SHALLOW`), where the alpha fades the whole surface out.
const WATER_SHADE: f32 = 0.5;
const FLOW_WAVES: vec2<f32> = vec2<f32>(2.2, 0.55);
const FLOW_CHURN: f32 = 0.35;
const FLOW_RIPPLE: f32 = 0.16;
const FLOW_FASTEST: f32 = 3.0;
const SHALLOW: vec3<f32> = vec3<f32>(0.20, 0.19, 0.13);

// Metres a second on the stage for `scroll` texture coordinates a second of the layer with coordinates `uv` at `world`.
fn flow_velocity(uv: vec2<f32>, world: vec3<f32>, scroll: vec2<f32>) -> vec2<f32> {
    let du = mat2x2<f32>(dpdx(uv), dpdy(uv));
    let dw = mat2x2<f32>(dpdx(world.xz), dpdy(world.xz));
    let det = du[0].x * du[1].y - du[1].x * du[0].y;
    if (abs(det) < 1e-12) {
        return vec2<f32>(0.0);
    }
    let inverse = mat2x2<f32>(vec2<f32>(du[1].y, -du[0].y), vec2<f32>(-du[1].x, du[0].x)) * (1.0 / det);
    let velocity = dw * inverse * scroll;
    let speed = length(velocity);
    return select(velocity, velocity * (FLOW_FASTEST / speed), speed > FLOW_FASTEST);
}

fn flow_height(p: vec2<f32>, flows: vec4<f32>, t: f32) -> f32 {
    let a = value_noise(vec3<f32>((p - flows.xy * t) / FLOW_WAVES.x, t * FLOW_CHURN / FLOW_WAVES.x).xzy);
    let b = value_noise(vec3<f32>((p - flows.zw * t) / FLOW_WAVES.y + vec2<f32>(31.0), t * FLOW_CHURN / FLOW_WAVES.y).xzy);
    return 0.65 * a + 0.35 * b;
}

// The flowing surface's normal, and w how much of it there is (the banks' fade).
fn flowing_normal(v: VertexOut) -> vec4<f32> {
    let first = flow_velocity(v.uv0, v.world, v.uv2);
    let second = select(first, flow_velocity(v.uv1, v.world, v.specular.xy), any(v.specular.xy != vec2<f32>(0.0)));
    let flows = vec4<f32>(first, second);
    let t = frame.wind.x;
    let p = v.world.xz;
    let step = 0.04;
    let h = flow_height(p, flows, t);
    let strength = FLOW_RIPPLE / (1.0 + distance(v.world, frame.eye.xyz) / 30.0) / step;
    let slope = strength * vec2<f32>(flow_height(p + vec2<f32>(step, 0.0), flows, t) - h, flow_height(p + vec2<f32>(0.0, step), flows, t) - h);
    let n = rain_rings(normalize(vec3<f32>(-slope.x, 1.0, -slope.y)), v.world, 1.0);
    return vec4<f32>(n, clamp(v.color.a * 2.5, 0.0, 1.0));
}

fn water_flowing(v: VertexOut) -> vec4<f32> {
    let flowing = flowing_normal(v);
    let n = flowing.xyz;
    let shore = flowing.w;
    let view = normalize(frame.eye.xyz - v.world);
    let nv = clamp(dot(n, view), 0.0, 1.0);
    let f = water_fresnel(n, view);
    let mirrored = reflect(-view, n);
    let shade = v.color.rgb / WATER_SHADE;
    let daylight = (frame.ambient.rgb + frame.diffuse.rgb * max(-frame.sun.y, 0.0)) * shade;
    // Clearer and lighter toward the banks, where the water is shallow.
    let body = mix(SHALLOW, WATER_BODY, shore) * daylight;
    let body_alpha = mix(0.35, 0.9, pow(1.0 - nv, 2.0)) * mix(0.5, 1.0, shore);
    let alpha = body_alpha * (1.0 - f) + f;
    // The banks and trees that darken the vertex light also hide the sky from the water.
    let open = min(shade, vec3<f32>(1.0));
    let colour = body * body_alpha * (1.0 - f) + mirrored_light(mirrored, daylight) * open * f + glint(mirrored) * open;
    return vec4<f32>(colour / alpha, clamp(alpha * smoothstep(0.0, 1.0, shore), 0.0, 1.0));
}

// The wet road and its puddles (`Enhance::wet`): the film (`FILM`, its patches) and standing water in it, in wet
// weather; a damp road is drying: no standing water, a thinner film (`DAMP_FILM`) gone where the patches are lowest,
// the ground between them soaked as beside the road. Where: the road's share (`VertexOut::wet`), and puddles
// by `puddle_shape` on ground no steeper than `PUDDLE_GRADE`. A puddle follows the road (tilting it level
// swept the reflections along its rim), rippled by the rain's rings, is darker (`PUDDLE_DARK`: the road under it barely
// shows), and reflects sharply, from `PUDDLE_REFLECT` head on to `PUDDLE_MOST` at a grazing view. A road that takes
// half the film (gravel) still takes whole puddles (`PUDDLE_ROAD`); hollows hold water without a shape.
const PUDDLE_CELL: f32 = 4.0;
// The squares with a puddle: `PUDDLE_SHARE` on a loose road (its water lies in its tracks, `rut_shape`), the old
// `PUDDLE_SHARE_ALL` where the film's share is not a loose road's (the tarmac's borders, where the share falls to the verge's).
const PUDDLE_SHARE: f32 = 0.035;
const PUDDLE_SHARE_ALL: f32 = 0.7;
const PUDDLE_SIZE: vec2<f32> = vec2<f32>(0.18, 0.3);
const PUDDLE_GRADE: vec2<f32> = vec2<f32>(0.08, 0.15);
// The film lies only on ground near level (ours): rock cuts and banks the collision calls tarmac (retail Joux Plane's
// and Bisanne's, issue 21) mirrored the sky. From a slope whose cosine is `STEEP_FILM.y` (about 25 degrees) to `x`
// (about 40) the film gives way to the soaked ground about the road (`GROUND_SOAK`); a part kept (0.35 tried) still
// hazed the rock.
const STEEP_FILM: vec2<f32> = vec2<f32>(0.77, 0.9);
const PUDDLE_DARK: f32 = 0.15;
const PUDDLE_REFLECT: f32 = 0.55;
const PUDDLE_CONE: vec3<f32> = vec3<f32>(0.012, 0.006, 2.0);
const PUDDLE_MOST: f32 = 0.9;
const PUDDLE_ROAD: f32 = 2.0;
const PUDDLE_RIM: f32 = 0.7;

// Tarmac (the road's film share 1, `TARMAC_SHARE`) by the water it holds (`Puddled::wet`, 0 dry to 1 standing), damp
// and wet alike. Its pores fill first and darken it (`soak`, all of it): wet asphalt measures about half its dry albedo
// (Lekner and Dorf 1988). Then the water rises between
// the stones and smooths the surface, from the dry road's roughness to standing water's (`TARMAC_ROUGH`), and it
// reflects as a dielectric that rough does, in linear light (`environment_reflectance`, the sun's lobe `ggx_sun`):
// little looked down on, the sky toward the horizon, a streak under a low sun, and no mirror but where water stands.
// A wet road's film lies between `TARMAC_WET` x and y by the film's patches, `TARMAC_RAIN` more while it rains; no
// random puddles, only its hollows hold water, clear and shallow (`TARMAC_POOL` its darkness).
const TARMAC_SHARE: vec2<f32> = vec2<f32>(0.6, 0.9);
const TARMAC_ROUGH: vec2<f32> = vec2<f32>(0.72, 0.1);
const TARMAC_WET: vec2<f32> = vec2<f32>(0.6, 0.8);
const TARMAC_RAIN: f32 = 0.1;
const TARMAC_POOL: f32 = 0.7;
// Drizzle varies the sheen and saturation in `puddled`. Otherwise,
// a damp tarmac road holds `TARMAC_DAMP` all over: even, as its grip is (user decision 2026-12-03; drying patches read
// as changes of grip). Its film is smoother than the wet road's mix gives it (`TARMAC_DAMP_ROUGH`, was 0.38: the
// photographs' damp roads take the sky as a silver sheen toward the distance) by `TARMAC_DAMP_VARY` either way in
// patches of 0.8 and 2.5 m, the gloss alone (worn and fresher asphalt: the wetness and the darkness stay even), and
// the asphalt `TARMAC_DAMP_DARK` darker again, the near road the darkest (user's choice, 2026-12-15).
const TARMAC_DAMP: f32 = 0.55;
const TARMAC_DAMP_ROUGH: f32 = 0.18;
const TARMAC_DAMP_DARK: f32 = 0.8;
const TARMAC_DAMP_VARY: f32 = 0.08;
const DAMP_FILM: f32 = 0.4;
const FILM_MOST: f32 = 0.95;
const FILM_BEND: f32 = 3.0;
const FILM_SHEET: f32 = 0.5;
const FILM_LOOSE: f32 = 2.0;
// Wet asphalt's film is not a mirror (the film only, damp and puddles keep theirs): the water darkens it by a further
// `FILM_DARK`; its grain (3 and 9 cm of noise, `FILM_GRAIN` of the reflection) shows through; its microrelief tilts the
// normal by up to `FILM_TILT.x` along the view (the reflected lights and sky streak down the road) and `.y` across it;
// and rain's impacts (`FILM_POCK_CELL` metres, `FILM_POCK_RATE` a second, as many as the rain) dimple it by
// `FILM_POCK_TILT` and brighten the reflection by `FILM_POCK_FLASH`; all fading to the mean from `FILM_FINE_FADE.x` to `.y` metres, where a pixel
// spans a grain.
const FILM_DARK: f32 = 0.7;
const FILM_SKY: f32 = 0.6;
const FILM_GRAIN: f32 = 0.6;
const FILM_TILT: vec2<f32> = vec2<f32>(0.05, 0.01);
const FILM_POCK_CELL: f32 = 0.12;
const FILM_POCK_RATE: f32 = 2.5;
const FILM_POCK_REACH: f32 = 0.035;
const FILM_POCK_TILT: f32 = 0.15;
const FILM_POCK_FLASH: f32 = 0.2;
// Wet tarmac's film shows rain as fine splash specks, not rings (`TARMAC_POCK_*` in place of `FILM_POCK_*`: shorter
// lived, `TARMAC_POCK_RATE` a second, smaller and brighter) and keeps rings only in its hollows' water.
const TARMAC_POCK_RATE: f32 = 8.0;
const TARMAC_POCK_REACH: f32 = 0.03;
const TARMAC_POCK_FLASH: f32 = 0.8;
// Wet tarmac's normal is roughened at the asphalt's grain, not waved: noise of `TARMAC_TILT_CELL` metres (along the view
// and across it) tilting by `TARMAC_TILT`, its grain the reflection's (stones above the water reflect less), fading
// from `TARMAC_FINE_FADE.x` to `.y` metres. Impacts are dots of `TARMAC_DOT` metres.
const TARMAC_TILT_CELL: vec2<f32> = vec2<f32>(0.012, 0.004);
const TARMAC_TILT: vec2<f32> = vec2<f32>(0.05, 0.025);
const TARMAC_FINE_FADE: vec2<f32> = vec2<f32>(2.5, 12.0);
const TARMAC_DOT: f32 = 0.012;
const FILM_FINE_FADE: vec2<f32> = vec2<f32>(4.0, 25.0);
// In wet weather the film's reflection and glint fade out over the road's last `EDGE_FADE` metres (`Vertex::edge`), from
// `EDGE_BARE` metres in from its edge, the boundary frayed by up to `EDGE_FRAY` metres of noise: a dark, rough shoulder
// blending into the soaked verge, not a straight mirror line. Puddles end nearer it (`PUDDLE_EDGE`); the road's darkness stays.
const EDGE_BARE: f32 = 0.1;
const EDGE_FADE: f32 = 0.7;
const EDGE_FRAY: f32 = 0.6;
// Puddles end `PUDDLE_EDGE.x` metres from the road's edge, over a further `.y`, frayed as the film is: a puddle the
// mesh's border cut showed as a straight pale line along the verge.
const PUDDLE_EDGE: vec2<f32> = vec2<f32>(0.05, 0.15);
// A loose road's water lies in its two wheel tracks (`rut_shape`), each `RUT_AT` metres from the road's edge (`Vertex::edge`;
// a road 4 to 5 m wide, its wheels 1.5 m apart), the centre wandering by `RUT_WANDER` over 9 m and the half-width
// `RUT_WIDTH` x to y growing with the water, broken into stretches by two scales of noise (`RUT_LENGTH` metres, and 1.3 m),
// which a gap in `RUT_GAP` closes. Between them the road keeps the film, and only a few stray puddles (`PUDDLE_SHARE`)
// lie elsewhere. A wet margin `RUT_MARGIN` times wider darkens the road about each puddle (`PUDDLE_MARGIN`), and the water
// reflects `PUDDLE_LOOSE` of a puddle's reflectance: grey, as the fog's pale sky at a grazing view whitened it.
const RUT_AT: f32 = 1.5;
const RUT_WANDER: f32 = 0.65;
const RUT_WIDTH: vec2<f32> = vec2<f32>(0.18, 0.5);
const RUT_STONES: f32 = 0.07;
const RUT_FRAY: f32 = 0.9;
const RUT_LENGTH: f32 = 6.0;
const RUT_GAP: vec2<f32> = vec2<f32>(0.43, 0.56);
const RUT_MARGIN: f32 = 1.6;
const PUDDLE_MARGIN: f32 = 0.7;
const PUDDLE_LOOSE: f32 = 0.65;
const PUDDLE_STONES: f32 = 0.8;
// The road's relief under its water (ours, `RELIEF`; `Relief::water`, its share by the surface's grade). Damp, a loose
// road's film lies in the gaps between its stones and leaves their tops dry (`STONES_DAMP` of the film more or less);
// tarmac's stays even (`TARMAC_DAMP`). The water stands to `STONES_LEVEL` x to y of the relief's height by how wet the
// road is (its waterline `STONES_EDGE` soft): under it the film's own normal and reflection, above it the stones' tops
// tilt the normal by `STONES_BEND` of their slope and reflect `STONES_TOP` of it (x a loose road's, y tarmac's: its
// fine aggregate drew dark specks over the film at a loose road's, and took 5 % off the wet road's brightness). A
// puddle's rim reaches up to `STONES_RIM` further into the gaps and back from the tops; within a puddle the water
// covers them.
const STONES_DAMP: f32 = 1.0;
const STONES_LEVEL: vec2<f32> = vec2<f32>(0.35, 0.65);
const STONES_EDGE: f32 = 0.15;
const STONES_TOP: vec2<f32> = vec2<f32>(0.4, 0.85);
const STONES_BEND: vec2<f32> = vec2<f32>(1.0, 0.4);
const STONES_RIM: f32 = 1.0;

// The film's fine relief at `world` (`FILM_GRAIN`): x the grain's brightness around 1, yz the normal's tilt (stage x, z)
// from the microrelief seen from `toward` (unit, to the eye) and the rain's impacts, w the impacts' flash; 0 tilt, 1
// brightness beyond `FILM_FINE_FADE`.
fn film_relief(world: vec3<f32>, toward: vec3<f32>, tarmac: f32) -> vec4<f32> {
    let fade = mix(FILM_FINE_FADE, TARMAC_FINE_FADE, tarmac);
    let near = 1.0 - smoothstep(fade.x, fade.y, length(frame.eye.xyz - world));
    if (near <= 0.0) {
        return vec4<f32>(1.0, 0.0, 0.0, 0.0);
    }
    let grain_cell = mix(vec2<f32>(0.03, 0.09), vec2<f32>(0.008, 0.03), tarmac);
    let grain = 0.6 * value_noise(world / grain_cell.x + vec3<f32>(41.0)) + 0.4 * value_noise(world / grain_cell.y + vec3<f32>(13.0));
    let along = normalize(toward.xz + vec2<f32>(1e-4));
    let across = vec2<f32>(-along.y, along.x);
    let cell = mix(vec2<f32>(0.05, 0.02), TARMAC_TILT_CELL, tarmac);
    let amount = mix(FILM_TILT, TARMAC_TILT, tarmac);
    let slope = vec2<f32>(value_noise(world / cell.x + vec3<f32>(3.0)) - 0.5, value_noise(world / cell.y + vec3<f32>(77.0)) - 0.5);
    var tilt = (along * slope.x * amount.x + across * slope.y * amount.y) * 2.0;
    var flash = 0.0;
    let rain = frame.wind.z;
    if (rain > 0.0) {
        let p = world.xz / FILM_POCK_CELL;
        let cell = floor(p);
        for (var k = 0; k < 9; k++) {
            let c = cell + vec2<f32>(f32(k % 3 - 1), f32(k / 3 - 1));
            let h = landing_hash(c + vec2<f32>(11.0));
            if (h.z > rain) {
                continue;
            }
            let age = fract(frame.wind.x * mix(FILM_POCK_RATE, TARMAC_POCK_RATE, tarmac) * mix(0.7, 1.3, h.y) + h.x);
            let d = (p - c - h.xy) * FILM_POCK_CELL;
            let r = length(d);
            let reach = mix(FILM_POCK_REACH, TARMAC_POCK_REACH, tarmac);
            let x = (r - age * reach) / (0.35 * reach + 0.004);
            if (tarmac > 0.5) {
                // A dot that shrinks and fades, no ring.
                flash += (1.0 - smoothstep(0.0, TARMAC_DOT * (1.0 - age), r)) * (1.0 - age) * (TARMAC_POCK_FLASH / FILM_POCK_FLASH);
            } else if (abs(x) < 1.0) {
                tilt += d / max(r, 1e-4) * sin(x * 3.14159265) * (1.0 - age) * FILM_POCK_TILT;
                flash += (1.0 - abs(x)) * (1.0 - age) * mix(1.0, TARMAC_POCK_FLASH / FILM_POCK_FLASH, tarmac);
            }
        }
    }
    return vec4<f32>(mix(1.0, 0.4 + 1.2 * grain, near), tilt * near, flash * near);
}

struct Puddled {
    normal: vec3<f32>,
    reflectance: f32,
    // 0 on the film, 1 in standing water.
    puddle: f32,
    // How wet: the film's up to 1 in a puddle.
    wet: f32,
    // The wet margin about the puddles (`RUT_MARGIN`): 1 within a puddle.
    margin: f32,
    // How much of the film's reflection the road keeps by its edge (`road_edge`).
    edge: f32,
    // How much of the wet ground's darkness the road takes (`soak`).
    soaked: f32,
    // Tarmac's roughness under its water (`TARMAC_ROUGH`), which its reflection is blurred by.
    rough: f32,
}

// Three values in [0, 1) for `n` (the rain's `hash3`, which `rain.wgsl` keeps to itself).
fn puddle_hash(n: u32) -> vec3<f32> {
    let x = n * 747796405u + 2891336453u;
    var v = vec3<u32>(x, x * 1664525u + 1013904223u, x * 22695477u + 1u);
    v = (v ^ (v >> vec3<u32>(16u))) * 2246822519u;
    v = (v ^ (v >> vec3<u32>(13u))) * 3266489917u;
    v = v ^ (v >> vec3<u32>(16u));
    return vec3<f32>(v & vec3<u32>(0xffffffu)) / 16777216.0;
}

// How much of a puddle covers `p` (stage metres): one in `share` of the `PUDDLE_CELL` squares, centred anywhere
// in it, an ellipse up to 1.6 times as long as wide with a radius of `PUDDLE_SIZE` of the square, `grow` times that (up to 30% more where
// the ground is low, `puddles.rs`), turned at random and its rim broken by the film's patches and a finer noise (`rim`). A puddle reaches at most
// half a square from its centre, so only the four squares about `p` can hold one over it.
fn puddle_shape(p: vec2<f32>, low: f32, patches: f32, rim: f32, grow: f32, share: f32) -> f32 {
    let q = p / PUDDLE_CELL;
    let first = floor(q - 0.5);
    var cover = 0.0;
    for (var k = 0; k < 4; k++) {
        let cell = first + vec2<f32>(f32(k % 2), f32(k / 2));
        let n = bitcast<u32>(i32(cell.x)) * 73856093u ^ bitcast<u32>(i32(cell.y)) * 19349663u;
        let h = puddle_hash(n);
        if (h.x > share) {
            continue;
        }
        let g = puddle_hash(n ^ 0x9e3779b9u);
        let d = q - cell - g.xy;
        let c = 2.0 * g.z - 1.0;
        let turn = vec2<f32>(c, sqrt(1.0 - c * c));
        let across = vec2<f32>(dot(turn, d), (turn.x * d.y - turn.y * d.x) * mix(1.0, 1.6, h.z));
        let radius = mix(PUDDLE_SIZE.x, PUDDLE_SIZE.y, h.y) * (1.0 + 0.3 * low) * grow;
        cover = max(cover, 1.0 - smoothstep(0.7, 1.0, length(across) / radius + patches - 0.5 + PUDDLE_RIM * (rim - 0.5)));
    }
    return cover;
}

// How much of a wheel track's water covers `v`: a stretch of a puddle along each of the loose road's two tracks, `grow`
// times as wide (`RUT_MARGIN` for the wet margin), its edge broken by `patches` and `rim`.
fn rut_shape(v: VertexOut, patches: f32, rim: f32, low: f32, grow: f32) -> f32 {
    // The path wanders slowly along the road. Shorter changes break the rim, not the path.
    let at = RUT_AT + RUT_WANDER * (value_noise(v.world / 9.0 + vec3<f32>(31.0)) - 0.5);
    let bed = 0.75 * value_noise(v.world / RUT_LENGTH + vec3<f32>(53.0)) + 0.25 * value_noise(v.world / 1.1 + vec3<f32>(7.0));
    // A rut can keep a thin broken sheet of water on the level. It drains on grades.
    let grade = length(normalize(v.normal).xz);
    let drain = smoothstep(0.015, 0.095, grade);
    let gate = bed + 0.28 * low + 0.1 * (grow - 1.0) + 0.065 * frame.wind.z - 0.16 * drain;
    let water = smoothstep(RUT_GAP.x, RUT_GAP.y, gate);
    let width = mix(RUT_WIDTH.x, RUT_WIDTH.y, smoothstep(RUT_GAP.x, RUT_GAP.y + 0.2, gate)) * grow;
    let across = abs(v.wet.y - at) / width;
    // The rim is broken by stones: noise of `RUT_STONES` metres, `RUT_FRAY` of the width.
    let stones = value_noise(v.world / RUT_STONES + vec3<f32>(13.0)) - 0.5;
    return (1.0 - smoothstep(0.3, 1.0, across + patches - 0.5 + PUDDLE_RIM * (rim - 0.5) + RUT_FRAY * stones)) * water;
}

// How much of the film's reflection the road keeps at `v` (`puddled`, so the screen-space rays fade too): all inland and on
// a drying road, less toward its edge (`EDGE_FADE`).
fn road_edge(v: VertexOut, fray: f32) -> f32 {
    return edge_keep(v, EDGE_BARE, EDGE_FADE, fray);
}

// The noise that frays the road's edge (`edge_keep`), worked out once a pixel: the compiler did not merge its three uses
// (wet 127 chase at 4K: scene 0.27 ms, screen reflections 0.17 ms with it gone).
fn edge_fray(v: VertexOut) -> f32 {
    return 0.6 * value_noise(v.world / 0.5 + vec3<f32>(5.0)) + 0.4 * value_noise(v.world / 0.15 + vec3<f32>(29.0));
}

// 0 within `bare` metres of the road's edge (`Vertex::edge`) to 1 a further `fade` in, the boundary frayed by
// `EDGE_FRAY` (`fray`, `edge_fray`); 1 on a drying road.
fn edge_keep(v: VertexOut, bare: f32, fade: f32, fray: f32) -> f32 {
    if (frame.wetness.x < 1.0) {
        return 1.0;
    }
    return smoothstep(bare, bare + fade, v.wet.y + EDGE_FRAY * (fray - 0.5));
}

// `stones`: the relief the water lies over (`Relief::water`; `RELIEF_DRY` none).
fn puddled(v: VertexOut, stones: vec4<f32>) -> Puddled {
    let patches = 0.65 * value_noise(v.world / PUDDLES) + 0.35 * value_noise(v.world / 0.7 + vec3<f32>(17.0));
    // Fine noise (0.4 and 0.13 m) that frays the outlines.
    let rim = 0.6 * value_noise(v.world / 0.4 + vec3<f32>(5.0)) + 0.4 * value_noise(v.world / 0.13 + vec3<f32>(9.0));
    var fray = 0.5;
    if (frame.wetness.x >= 1.0) {
        fray = edge_fray(v);
    }
    let shines = v.wet.x;
    let drying = frame.wetness.x < 1.0;
    let tarmac = smoothstep(TARMAC_SHARE.x, TARMAC_SHARE.y, shines);
    // A loose road: the film's share about 0.5 (gravel and dirt), not the tarmac's 1 nor the verge's border between.
    let loose = smoothstep(0.3, 0.45, shines) * (1.0 - smoothstep(0.55, 0.7, shines));
    let wet_film = mix(mix(FILM, 1.0, smoothstep(0.45, 0.7, patches)), 1.0, tarmac);
    var film = select(wet_film, DAMP_FILM * smoothstep(0.25, 0.6, patches), drying) * shines;
    if (drying && stones.w > 0.0) {
        film *= 1.0 + STONES_DAMP * stones.w * loose * (1.0 - 2.0 * stones.z);
    }
    let low = clamp(length(v.normal) - 1.0, 0.0, 1.0);
    let road = normalize(v.normal);
    let held = smoothstep(STEEP_FILM.x, STEEP_FILM.y, road.y);
    let level = 1.0 - smoothstep(PUDDLE_GRADE.x, PUDDLE_GRADE.y, length(road.xz) / max(road.y, 1e-3));
    let pooled = clamp(shines * PUDDLE_ROAD, 0.0, 1.0);
    var puddle = select(pooled * level, 0.0, drying);
    if (puddle > 0.0) {
        // A share of 0 (on tarmac, the stray puddles; off a loose road, the tracks) is not worked out (exact: both
        // are 0 or more).
        var stray = 0.0;
        if (tarmac < 1.0) {
            stray = puddle_shape(v.world.xz, low, patches, rim, 1.0, mix(PUDDLE_SHARE_ALL, PUDDLE_SHARE, loose)) * (1.0 - tarmac);
        }
        var shape = stray;
        if (loose > 0.0) {
            shape = max(stray, rut_shape(v, patches, rim, low, 1.0) * loose);
        }
        // A hollow sets the extent of standing water. Grain and rim noise roughen the
        // shore but cannot create pools on a flat stretch of asphalt.
        let depth = low - 0.15 * loose + 0.17 * (patches - 0.5) + 0.19 * (rim - 0.5);
        puddle *= max(shape, smoothstep(0.16, 0.48, depth));
        puddle *= edge_keep(v, PUDDLE_EDGE.x, PUDDLE_EDGE.y, fray);
        if (stones.w > 0.0) {
            puddle = clamp(puddle + STONES_RIM * stones.w * (1.0 - 2.0 * stones.z) * puddle * (1.0 - puddle), 0.0, 1.0);
        }
    }
    var margin = puddle;
    if (!drying && loose > 0.0 && pooled * level > 0.0) {
        let around = max(puddle_shape(v.world.xz, low, patches, rim, RUT_MARGIN, PUDDLE_SHARE) * (1.0 - tarmac), rut_shape(v, patches, rim, low, RUT_MARGIN)) * loose;
        margin = max(puddle, pooled * level * around * edge_keep(v, PUDDLE_EDGE.x, PUDDLE_EDGE.y, fray));
    }
    var wet = mix(film, 1.0, puddle);
    if (tarmac > 0.0) {
        let level = mix(TARMAC_WET.x, TARMAC_WET.y, smoothstep(0.35, 0.65, patches)) + TARMAC_RAIN * frame.wind.z;
        // The crown sheds water first. A shallower, rougher film on sloping asphalt
        // leaves the reflections strongest along low edges and in shallow depressions.
        let slope = smoothstep(0.015, 0.10, length(road.xz));
        let shoulder = 1.0 - smoothstep(0.12, 0.95, v.wet.y);
        let retained = clamp(2.0 * low + 0.38 * shoulder, 0.0, 1.0);
        let thickness = clamp(level + 0.18 * retained - 0.22 * slope * (1.0 - retained), 0.40, 0.95);
        var water = mix(thickness, 1.0, puddle);
        if (drying) {
            water = TARMAC_DAMP;
        }
        wet = mix(wet, water, tarmac);
    }
    // The puddle follows the road as the film does (tilting it level swept the reflections along its rim), rippled by
    // the rain's rings.
    var n = rain_rings(road, v.world, mix(max(puddle, standing(film)), puddle, tarmac));
    let view = normalize(frame.eye.xyz - v.world);
    var relief = vec4<f32>(1.0, 0.0, 0.0, 0.0);
    if (!drying) {
        relief = film_relief(v.world, view, tarmac);
        n = normalize(n + vec3<f32>(relief.y, 0.0, relief.z) * (1.0 - puddle));
    }
    // The stones' tops above the water (`STONES_LEVEL`).
    var above = 0.0;
    if (stones.w > 0.0) {
        let line = mix(STONES_LEVEL.x, STONES_LEVEL.y, clamp(wet, 0.0, 1.0));
        above = smoothstep(line - STONES_EDGE, line + STONES_EDGE, stones.z) * (1.0 - puddle);
        n = normalize(n - above * mix(STONES_BEND.x, STONES_BEND.y, tarmac) * vec3<f32>(stones.x, 0.0, stones.y));
        above *= stones.w;
    }
    let base = mix(mix(WET_REFLECT.x, WET_REFLECT.y, wet), PUDDLE_REFLECT, puddle);
    let grazing = 1.0 - clamp(dot(n, view), 0.0, 1.0);
    var f: f32;
    if (drying) {
        f = (base + (mix(WET_MOST, PUDDLE_MOST, puddle) - base) * pow(grazing, 5.0)) * wet;
    } else {
        // Standing water in a wet film reflects as water does toward a grazing view (`FILM_MOST`, `FILM_BEND`) and
        // covers the road more evenly (`FILM_SHEET`); puddles as before.
        let most = mix(FILM_MOST, PUDDLE_MOST, puddle);
        f = (base + (most - base) * pow(grazing, mix(FILM_BEND, 5.0, puddle))) * mix(wet, 1.0, FILM_SHEET * shines);
        // A loose road's film is a sheen over the stones: its reflection falls with the film's share (`FILM_LOOSE`).
        f *= mix(pow(shines, FILM_LOOSE) * FILM_SKY, 1.0, puddle);
        f *= mix(mix(1.0, relief.x, FILM_GRAIN) + FILM_POCK_FLASH * relief.w, 1.0, puddle);
    }
    var soaked = mix(GROUND_SOAK * frame.wetness.x, 1.0, clamp(wet * 2.0, 0.0, 1.0));
    var rough = mix(TARMAC_ROUGH.x, TARMAC_ROUGH.y, wet);
    if (drying && tarmac > 0.0) {
        let wear = 0.6 * value_noise(v.world / 2.5 + vec3<f32>(61.0)) + 0.4 * value_noise(v.world / 0.8 + vec3<f32>(23.0));
        var surface = TARMAC_DAMP_ROUGH + TARMAC_DAMP_VARY * (2.0 * wear - 1.0);
        if (frame.wetness.w > 0.0) {
            // Light rain leaves a broken sheen. Only hollows and scattered patches
            // take a smooth film, with no standing water or change to grip.
            let spots = smoothstep(0.54, 0.72, patches + 0.16 * low + 0.12 * (wear - 0.5));
            surface = mix(0.4, 0.13, spots);
        }
        rough = mix(rough, surface, tarmac);
    }
    if (tarmac > 0.0) {
        let grain = mix(relief.x + FILM_POCK_FLASH * relief.w, 1.0, puddle);
        let gloss = environment_reflectance(1.0 - grazing, rough) * grain;
        f = mix(f, gloss, tarmac);
        let saturation = mix(1.0, 1.0 - 0.5 * smoothstep(0.13, 0.4, rough), frame.wetness.w);
        soaked = mix(soaked, saturation, tarmac);
    }
    f *= mix(1.0, PUDDLE_LOOSE, puddle * loose) * mix(1.0, mix(STONES_TOP.x, STONES_TOP.y, tarmac), above);
    // Shallow water over stones is no mirror: toward a rim the stones break the reflection (`PUDDLE_STONES`).
    let shallow = 1.0 - smoothstep(0.4, 1.0, puddle);
    if (loose * puddle * shallow > 0.0) {
        f *= 1.0 - PUDDLE_STONES * loose * puddle * shallow * smoothstep(0.35, 0.65, value_noise(v.world / RUT_STONES + vec3<f32>(41.0)));
    }
    let edge = road_edge(v, fray);
    soaked = mix(GROUND_SOAK * frame.wetness.x, soaked, held);
    return Puddled(n, f * max(edge, puddle) * held, puddle, wet * held, margin, edge * held, soaked, rough);
}

// Rain splashing on a wet road (ours, with the rain, `frame.wind.z`): each drop that lands throws up a crown of water a
// centimetre or so high that catches the light, a speck that lasts a few hundredths of a second; in heavy rain the road
// looks to boil. In each `SPLASH_CELL` square a drop lands `SPLASH_RATE` times a second (as many squares as the rain),
// each time somewhere else, its crown up to `SPLASH_SIZE` metres across (half that to all of it, by the drop) and seen
// for `SPLASH_LIFE` of the time to the next, a thin sheet and its drops, `SPLASH_OPACITY` opaque. A crown stands up,
// so it is drawn round on screen (the distance along the view times the view's sine), no smaller than a pixel
// (`pixel`, metres) and fainter by the same share. Where the crowns would reach past the two cells about a point
// (their ground footprint grows as the view grazes and the pixels grow), they give way to their mean cover,
// `SPLASH_PROFILE` of a full disc's (the crowns' sizes, fade and soft edge over their life). Returns the share of the
// pixel the crowns cover.
const SPLASH_CELL: f32 = 0.07;
const SPLASH_RATE: f32 = 4.0;
const SPLASH_LIFE: f32 = 0.4;
const SPLASH_SIZE: f32 = 0.012;
const SPLASH_PROFILE: f32 = 0.105;
const SPLASH_OPACITY: f32 = 0.5;
// The crowns' albedo: water drops scatter much of the light that falls on them.
const SPLASH_ALBEDO: f32 = 0.6;

fn splashes(world: vec3<f32>, view: vec3<f32>, pixel: f32) -> f32 {
    let rain = frame.wind.z;
    if (rain <= 0.0) {
        return 0.0;
    }
    let along = normalize(view.xz + vec2<f32>(1e-6, 0.0));
    let across = vec2<f32>(-along.y, along.x);
    let sine = max(view.y, 0.05);
    // The crowns' mean cover: a share `rain` of the cells, each seen `SPLASH_LIFE` of the time, over the view's sine.
    let disc = 0.25 * PI * SPLASH_SIZE * SPLASH_SIZE;
    let mean = rain * SPLASH_LIFE * SPLASH_PROFILE * disc / (sine * SPLASH_CELL * SPLASH_CELL);
    let reach = max(0.5 * SPLASH_SIZE, pixel) / sine / SPLASH_CELL;
    let near = 1.0 - smoothstep(1.0, 2.0, reach);
    var cover = 0.0;
    if (near > 0.0) {
        let p = world.xz / SPLASH_CELL;
        let cell = floor(p);
        for (var k = 0; k < 25; k++) {
            let c = cell + vec2<f32>(f32(k % 5 - 2), f32(k / 5 - 2));
            let h = landing_hash(c + vec2<f32>(71.0));
            if (h.z > rain) {
                continue;
            }
            let time = frame.wind.x * SPLASH_RATE * mix(0.7, 1.3, h.y) + h.x;
            let age = fract(time) / SPLASH_LIFE;
            if (age >= 1.0) {
                continue;
            }
            let drop = landing_hash(c + vec2<f32>(13.0, 29.0) * floor(time));
            let d = (p - c - drop.xy) * SPLASH_CELL;
            let q = vec2<f32>(dot(d, across), dot(d, along) * sine);
            let size = 0.5 * SPLASH_SIZE * mix(0.5, 1.0, drop.z) * sqrt(sin(age * PI));
            let shown = max(size, pixel);
            let faint = (size / shown) * (size / shown);
            cover += (1.0 - smoothstep(0.5 * shown, shown, length(q))) * faint * (1.0 - age);
        }
    }
    return min(mix(mean, cover, near), 1.0) * SPLASH_OPACITY;
}

// The wet road over `colour` and the relief `stones` (`Relief::water`): soaked, reflecting by `puddled`, with the
// sun's or the lamps' glint, and the rain's splashes (`splashes`) white in the road's `light` (a white face's linear
// luminance), `footprint` a pixel's size there. `sun_seen` is the sun's share past the shadows under our light (`own_light`), negative without it.
fn wet_plus(colour: vec3<f32>, v: VertexOut, stones: vec4<f32>, light: f32, footprint: f32, sun_seen: f32) -> vec3<f32> {
    if (dot(v.normal, v.normal) < 1e-8) {
        return colour;
    }
    let film = puddled(v, stones);
    let tarmac = smoothstep(TARMAC_SHARE.x, TARMAC_SHARE.y, v.wet.x);
    // The darkening factors were fitted on display colours (`display_gain`).
    var soaked = soak(colour, film.soaked) * display_gain(mix(1.0, mix(PUDDLE_DARK, TARMAC_POOL, tarmac), film.puddle) * mix(1.0, PUDDLE_MARGIN, film.margin * (1.0 - film.puddle)));
    if (frame.wetness.x < 1.0) {
        soaked *= display_gain(mix(1.0, TARMAC_DAMP_DARK, tarmac));
    } else {
        soaked *= display_gain(mix(1.0, FILM_DARK, clamp(film.wet * 2.0, 0.0, 1.0) * (1.0 - film.puddle) * (1.0 - tarmac)));
    }
    let view = normalize(frame.eye.xyz - v.world);
    let mirrored = reflect(-view, film.normal);
    let daylight = frame.ambient.rgb + frame.diffuse.rgb * max(-frame.sun.y, 0.0);
    var around = graded(mirrored_light(mirrored, daylight));
    // The surroundings as blurred as the surface is rough: the film's and a puddle's levels, tarmac's by its water.
    let level = mix(mix(2.0, 0.5, film.puddle), 7.0 * film.rough, tarmac);
    if (frame.reflection.x != 0.0) {
        around = surrounding(mirrored, level, v.world);
        // The probes hold the stage (its trees and banks already) but no car: the share of the sky the car over the
        // point hides (Lagarde's specular occlusion) takes the reflection of the open sky off under the car.
        var seen = 1.0 - frame.ground.x * car_contact(v.world);
        if (SUN_MASK) {
            seen = combine_ao(seen, contact_at(pixel, v.world));
        }
        around = around * specular_occlusion(seen, max(dot(film.normal, view), 1e-3), level / 7.0);
    }
    var shine = glint(mirrored);
    var mirror = mix(soaked, around, film.reflectance);
    if (tarmac > 0.0) {
        // Tarmac has the sun's lobe at its roughness in place of the mirror's glint.
        if (sun_seen >= 0.0) {
            mirror += ggx_sun(film.normal, view, film.rough, sun_seen) * max(film.edge, film.puddle) * tarmac;
            shine *= 1.0 - tarmac;
        }
    }
    // The lamps' streaks (`lamp_glint`) whenever they light the stage (at night, and at dusk as `shade_stage` lights it
    // with them, `frame.dusk.w`); at night in place of the sun's glint.
    if (frame.night.x != 0.0 || frame.dusk.w > 0.01) {
        mirror = mirror + lamp_glint(v.world, mirrored, film.reflectance, film.normal.y);
    }
    if (frame.night.x != 0.0) {
        shine = vec3<f32>(0.0);
    }
    // The sun's glint is the game's, calibrated on the display colour it adds to.
    var wetted = mirror;
    let glinted = shine * film.wet * max(film.edge, film.puddle);
    if (any(glinted > vec3<f32>(0.0))) {
        wetted = graded(ungraded(mirror) + glinted);
    }
    // Splashes only where water lies (the full film and puddles), not on a drying road.
    if (frame.wetness.x < 1.0) {
        return wetted;
    }
    let splashed = splashes(v.world, view, footprint) * clamp(film.wet * 2.0, 0.0, 1.0) * max(film.edge, film.puddle);
    if (splashed <= 0.0) {
        return wetted;
    }
    return mix(wetted, vec3<f32>(light * SPLASH_ALBEDO), splashed);
}
