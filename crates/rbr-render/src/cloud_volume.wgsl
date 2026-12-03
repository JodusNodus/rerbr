// The volumetric clouds (renderer addition, `renderer::cloud_volume`, ours), appended to `shader.wgsl`: a layer of
// clouds a few hundred metres to a few kilometres thick above the eye (`cloud_params.layer`, its kind by the sky's
// cover: fair-weather cumulus, cumulus, broken stratocumulus or the overcast's deck), on the earth's curve, and thin
// cirrus high above it (`cirrus`), raymarched at
// half the frame's size before the stage is drawn, and laid over the sky by `fs_sky` (`cloud_volume_over`). Where the
// clouds are comes from the cloud field (`cloud_noise`, below),
// drawn each frame into a map around the eye (`fs_cloud_weather`); their shapes from tiling 3D noise
// (`cloud_noise.wgsl`), after Schneider's Horizon Zero Dawn clouds (2015). Lit by the day's sun through the cloud toward
// it (Beer, with Wrenninge's octaves for the light scattered more than once, as Hillaire's Frostbite clouds, 2016) and a
// two-lobed Henyey-Greenstein phase, and by the day's sky above, in the renderer's linear light (`frame.day_sun`,
// `frame.day_sky`); under an overcast sky a closed deck, lit from above through it
// (`volume_overcast`); then the haze between them and the eye (`sky_aerial`). Each frame marches from a
// jittered start and blends into the last frame's clouds along the same direction (`cloud_params.previous`), so the
// noise of the few steps settles over about ten frames. With the sky's tables, by night lit by the moon and the night
// sky they hold.

const VOLUME_EARTH: f32 = 6360000.0;
// The farthest cloud marched, and where the clouds start fading into the sky's haze, metres.
const VOLUME_REACH: f32 = 60000.0;
const VOLUME_FADE: f32 = 20000.0;
// The detail texture's tile, metres (the shape's is the layer's, `cloud_params.shape.x`).
const VOLUME_DETAIL_TILE: f32 = 300.0;
// Extinction of the densest cloud, per metre (cumulus about 0.05).
const VOLUME_EXTINCTION: f32 = 0.06;
// Half as many on `Detail::Low` (`LOW_DETAIL`, `gtao.wgsl`), as the steps toward the sun below.
override VOLUME_STEPS: i32 = select(32, 16, LOW_DETAIL);
// The most of a sunlit layer's shape kept where its weather is thickest (`volume_density`); the weather's threshold
// is lowered to keep the sky's cover (`fs_cloud_weather`).
const VOLUME_COVER: f32 = 0.65;
// The steps toward the sun, metres: each this far past the last, doubling.
const VOLUME_LIGHT_STEP: f32 = 40.0;
override VOLUME_LIGHT_STEPS: i32 = select(5, 3, LOW_DETAIL);
// The share of the new frame in the blend, once the history holds enough frames: before, the new frame is one of as
// many as marched (`volume_blend`), so the march's dither is gone in a few frames, not a few dozen.
const VOLUME_BLEND: f32 = 0.12;
// The marches of a direction the history does not hold (the first frame, a cut, the sky a turn brings in), their
// starts evenly apart in a step: one march's dither would show until the history took it up.
const VOLUME_FIRST: i32 = 4;

struct CloudParams {
    // The last frame's rotation-only clip matrix (`Renderer::sky_view_projection`).
    previous: mat4x4<f32>,
    // x the frame's number, y the frames the history holds (0: none), z 1 when the depth is this frame's prepass's.
    state: vec4<f32>,
    // The weather map's corner (stage x and z) and its side, metres.
    weather: vec4<f32>,
    // The layer (`cloud_volume::Layer`): x its base over the eye and y its thickness, metres, z the cirrus' cover, w the
    // overcast deck's light.
    layer: vec4<f32>,
    // x the shape texture's tile, metres, y and z the clouds' tops (shares of the thickness) where the weather is
    // thinnest and thickest.
    shape: vec4<f32>,
    // The shadow map's corner (stage x and z), its side in metres, and the height it is worked out at (the eye's).
    shadow: vec4<f32>,
}

@group(2) @binding(5) var cloud_shape_noise: texture_3d<f32>;
@group(2) @binding(6) var cloud_detail_noise: texture_3d<f32>;
@group(2) @binding(7) var cloud_weather: texture_2d<f32>;
@group(2) @binding(8) var cloud_history: texture_2d<f32>;
@group(2) @binding(9) var<uniform> cloud_params: CloudParams;
@group(2) @binding(10) var cloud_sampler: sampler;
// The clouds over the sky (`fs_sky`): their light (display colour, times their cover) and how much of the sky shows,
// in the main view's image and over the upper hemisphere (`cloud_dome_uv`) for the other views.
@group(1) @binding(7) var cloud_image: texture_2d<f32>;
@group(1) @binding(8) var cloud_dome: texture_2d<f32>;

// The weather map: how cloudy the layer's field is about each point, softer than the shadows' edge,
// and the cirrus' veil above it (`cirrus`).
@fragment
fn fs_cloud_weather(v: SkyOut) -> @location(0) vec4<f32> {
    let uv = vec2<f32>(v.ndc.x, -v.ndc.y) * 0.5 + 0.5;
    let xz = cloud_params.weather.xy + uv * cloud_params.weather.z;
    let p = cloud_at(xz);
    let n = cloud_noise(p + cloud_warp(p) * 0.45, 3);
    let veil = cirrus_veil(p);
    // Under an overcast sky a closed deck, thinner and thicker.
    if (frame.sun.w == 0.0) {
        return vec4<f32>(mix(0.5, 1.0, smoothstep(0.25, 0.75, n)), veil, 0.0, 1.0);
    }
    // Lowered for the clouds' cut (`VOLUME_COVER`): the same share of the sky covered; none at no cover.
    let threshold = mix(0.58, 0.12, frame.clouds.x);
    let cloud = smoothstep(threshold - 0.12, threshold + 0.3, n) * smoothstep(0.0, 0.05, frame.clouds.x);
    return vec4<f32>(cloud, veil, 0.0, 1.0);
}

// The distance along `dir` (its `y` the sine of its elevation) from the eye to the shell `height` above it.
fn volume_shell(dir_y: f32, height: f32) -> f32 {
    let k = height * (2.0 * VOLUME_EARTH + height);
    let b = VOLUME_EARTH * dir_y;
    let root = sqrt(max(b * b + k, 0.0));
    return select(k / (b + root), root - b, b < 0.0);
}

// The height over the eye of the point `t` along `dir`, on the earth's curve.
fn volume_height(t: f32, dir_y: f32) -> f32 {
    let q = t * t + 2.0 * VOLUME_EARTH * t * dir_y;
    return q / (sqrt(VOLUME_EARTH * VOLUME_EARTH + q) + VOLUME_EARTH);
}

fn volume_remap(x: f32, low: f32, high: f32) -> f32 {
    return clamp((x - low) / max(high - low, 1e-4), 0.0, 1.0);
}

// The cloud's density (0 to 1) at stage point `p` whose height in the layer is `h` (0 base to 1 top); without
// `detail` the shape alone (the light's steps).
fn volume_density(p: vec3<f32>, h: f32, detail: bool) -> f32 {
    let w = textureSampleLevel(cloud_weather, cloud_sampler, (p.xz - cloud_params.weather.xy) / cloud_params.weather.z, 0.0).r;
    if (w <= 0.01 || h <= 0.0 || h >= 1.0) {
        return 0.0;
    }
    // Flat bases, and tops that rise with the cover and round off over their upper half (domes over the thickest).
    let top = mix(cloud_params.shape.y, cloud_params.shape.z, w);
    let profile = volume_remap(h, 0.0, 0.07) * (1.0 - volume_remap(h, top * 0.45, top));
    let drift = vec3<f32>(frame.clouds.z, 0.0, frame.clouds.w) * frame.wind.x;
    let q = p - drift + vec3<f32>(0.0, frame.wind.x * 0.5, 0.0);
    let s = textureSampleLevel(cloud_shape_noise, cloud_sampler, q / cloud_params.shape.x, 0.0);
    let cells = s.g * 0.625 + s.b * 0.25 + s.a * 0.125;
    let shape = volume_remap(s.r, cells - 1.0, 1.0) * profile;
    // The cover the shape is cut at: in a cumulus field never all of it, so that the noise carves every cloud (at the
    // weather's full cover the cut was none, and the clouds stood as columns with flat tops, their sides the weather
    // map's outline); the overcast's deck stays closed.
    let cover = select(w, w * VOLUME_COVER, frame.sun.w != 0.0);
    var density = volume_remap(shape, 1.0 - cover, 1.0) * cover;
    if (detail && density > 0.0) {
        let d = textureSampleLevel(cloud_detail_noise, cloud_sampler, q / VOLUME_DETAIL_TILE, 0.0);
        let fine = d.r * 0.625 + d.g * 0.25 + d.b * 0.125;
        // Wispy at the base, billowing above.
        let erode = mix(fine, 1.0 - fine, clamp(h * 4.0, 0.0, 1.0)) * 0.55;
        density = volume_remap(density, erode, 1.0);
    }
    // A cloud's edge is sharp: the density rises to its body's within a few tens of metres.
    return smoothstep(0.0, 0.3, density);
}

fn volume_phase(mu: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / (4.0 * SKY_PI * pow(max(1.0 + g2 - 2.0 * g * mu, 1e-4), 1.5));
}

// The sun's light scattered toward the eye at a point whose path to the sun has optical depth `depth`, with angle
// cosine `mu` between the view and the sun: once, by the phase, and many times, which goes deeper and leaves evenly
// (`VOLUME_DIFFUSE` of the sun's light where it enters, falling by `VOLUME_DIFFUSE_FALL` of the depth): a cloud's
// sunlit side about as bright as a white face square on to the sun, its far side a few times darker.
const VOLUME_DIFFUSE: f32 = 0.25;
const VOLUME_DIFFUSE_FALL: f32 = 0.08;

fn volume_sun(depth: f32, mu: f32) -> f32 {
    let phase = mix(volume_phase(mu, 0.8), volume_phase(mu, -0.3), 0.3);
    return phase * exp(-depth) + VOLUME_DIFFUSE * exp(-depth * VOLUME_DIFFUSE_FALL);
}

// Under an overcast deck the light comes down through it, diffused: at optical depth `depth` below its top about
// `1 / (1 + 0.75 (1 - g) depth)` of it (the two-stream diffusion, g 0.85), scaled so that the deck's base reads about
// as bright as the overcast sky it stands for (`frame.day_sky`).
const VOLUME_OVERCAST: f32 = 2.5;
const VOLUME_DIFFUSION: f32 = 0.11;

fn volume_overcast(depth: f32) -> f32 {
    return VOLUME_OVERCAST * cloud_params.layer.w / (1.0 + VOLUME_DIFFUSION * depth);
}

// Interleaved gradient noise (Jimenez 2014), for the march's start.
fn volume_jitter(p: vec2<f32>, frame_number: f32) -> f32 {
    let q = p + 5.588238 * (frame_number % 64.0);
    return fract(52.9829189 * fract(dot(q, vec2<f32>(0.06711056, 0.00583715))));
}

// The clouds along `dir`: their light (display colour, times their cover) and how much shows through. The march
// starts `shift` of a step past the pixel's dither.
fn volume_march(dir: vec3<f32>, pixel: vec2<f32>, shift: f32) -> vec4<f32> {
    if (dir.y < -0.02) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let base = cloud_params.layer.x;
    let thickness = cloud_params.layer.y;
    let start = volume_shell(dir.y, base);
    let end = min(volume_shell(dir.y, base + thickness), VOLUME_REACH);
    if (start >= end) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let to_sun = -frame.sun.xyz;
    let mu = dot(dir, to_sun);
    let sunlit = frame.sun.w != 0.0;
    // The light's steps go toward the sun, or under an overcast sky up through the deck.
    let toward = select(vec3<f32>(0.0, 1.0, 0.0), to_sun, sunlit);
    let sun = SKY_PI * frame.day_sun.rgb;
    let sky_above = frame.day_sky.rgb;
    let step = (end - start) / f32(VOLUME_STEPS);
    var t = start + step * fract(volume_jitter(pixel, cloud_params.state.x) + shift);
    var light = vec3<f32>(0.0);
    var through = 1.0;
    var distance_sum = 0.0;
    var weight_sum = 0.0;
    for (var i = 0; i < VOLUME_STEPS; i++) {
        let h = volume_height(t, dir.y) - base;
        let p = frame.eye.xyz + dir * t;
        let density = volume_density(p, h / thickness, true);
        if (density > 0.0) {
            let sigma = density * VOLUME_EXTINCTION;
            var depth = 0.0;
            var reach = 0.0;
            var length = VOLUME_LIGHT_STEP;
            for (var k = 0; k < VOLUME_LIGHT_STEPS; k++) {
                let q = p + toward * (reach + 0.5 * length);
                let hq = (h + toward.y * (reach + 0.5 * length)) / thickness;
                depth += volume_density(q, hq, false) * VOLUME_EXTINCTION * length;
                reach += length;
                length *= 2.0;
            }
            var source = sky_above * volume_overcast(depth);
            if (sunlit) {
                let height = clamp(h / thickness, 0.0, 1.0);
                // The sky's light from above, diffused down through the cloud over it as the overcast's
                // (`volume_overcast`), over the depth toward the sun brought to the vertical; none from the ground
                // below, which under a cloud lies mostly in its shadow. Lit by the sunlit ground (albedo 0.15), and the
                // sky's light unattenuated, a broken deck's bases came out nearly as bright as the sky between them, a
                // flat pale sheet (Joux Verte's deck 6 to 25 degrees up, luma p10/p50/p90 199/204/213, now 161/188/210;
                // the CSP shot's 149/177/197).
                let buried = 1.0 / (1.0 + VOLUME_DIFFUSION * depth * max(toward.y, 0.2));
                let ambient = sky_above * buried * height * mix(0.5, 1.0, height);
                source = sun * volume_sun(depth, mu) + ambient;
            }
            let lost = exp(-sigma * step);
            light += through * source * (1.0 - lost);
            distance_sum += t * through * (1.0 - lost);
            weight_sum += through * (1.0 - lost);
            through *= lost;
            if (through < 0.01) {
                break;
            }
        }
        t += step;
    }
    let cover = 1.0 - through;
    if (cover <= 0.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    // The haze between the eye and the clouds, and far off their fading into the sky's.
    let d = distance_sum / max(weight_sum, 1e-6);
    let haze = sky_aerial(dir, d);
    let shown = light / cover * select(volume_overcast_angle(dir), 1.0, sunlit);
    let seen = sky_display(shown) * haze.a + haze.rgb;
    let faded = cover * (1.0 - smoothstep(VOLUME_FADE, VOLUME_REACH, d));
    return vec4<f32>(seen * faded, 1.0 - faded);
}

// The overcast deck's light leaves its base as the CIE overcast sky's that lights the ground (`cie_overcast` in
// `skylight.wgsl`, the diffusion through a thick layer): `(1 + 2 sin)` of the elevation over 3, about its mean,
// 9/7 overhead and 3/7 at the horizon.
fn volume_overcast_angle(dir: vec3<f32>) -> f32 {
    return 3.0 / 7.0 * (1.0 + 2.0 * max(dir.y, 0.0));
}

// Thin cirrus `CIRRUS_HEIGHT` above the eye, as much as `cloud_params.layer.z`: the cloud field's noise drawn out into
// streaks along the wind (into the weather map's second channel), lit as a thin veil (the sun's light forward
// scattered by the ice, and the sky's). Its light (display colour, times its cover) and how much shows through; it
// fades out within the weather map's reach.
const CIRRUS_HEIGHT: f32 = 8000.0;
const CIRRUS_REACH: f32 = 58000.0;

// The cirrus' veil (0 to 1) over layer point `p` (`cloud_at`).
fn cirrus_veil(p: vec2<f32>) -> f32 {
    let amount = cloud_params.layer.z;
    if (amount <= 0.0) {
        return 0.0;
    }
    let s = p * 0.3;
    let along = normalize(frame.clouds.zw + vec2<f32>(1e-3, 0.0));
    let q = vec2<f32>(dot(s, along) * 0.35, dot(s, vec2<f32>(-along.y, along.x)) * 3.0);
    let n = cloud_noise(q + cloud_warp(s) * 1.5, 4);
    return smoothstep(0.62 - 0.22 * amount, 0.9, n) * amount;
}

fn cirrus(dir: vec3<f32>) -> vec4<f32> {
    if (cloud_params.layer.z <= 0.0 || dir.y < 0.01) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let t = volume_shell(dir.y, CIRRUS_HEIGHT);
    let xz = frame.eye.xz + dir.xz * t;
    let veil = textureSampleLevel(cloud_weather, cloud_sampler, (xz - cloud_params.weather.xy) / cloud_params.weather.z, 0.0).g;
    let cover = veil * 0.55 * (1.0 - smoothstep(CIRRUS_REACH * 0.4, CIRRUS_REACH, t));
    if (cover <= 0.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let mu = dot(dir, -frame.sun.xyz);
    let light = SKY_PI * frame.day_sun.rgb * (volume_phase(mu, 0.6) + 0.05) + frame.day_sky.rgb * 1.2;
    let haze = sky_aerial(dir, t);
    let seen = sky_display(light) * haze.a + haze.rgb;
    return vec4<f32>(seen * cover, 1.0 - cover);
}

// A thin, mostly transparent layer of small rounded cloudlets `DIMPLE_HEIGHT` above the eye (altocumulus: the
// "mackerel sky"), as much as `cloud_params.shape.w`. Soft mounds about jittered points (each its own size and depth,
// merging where they meet) in a frame turned to the wind: the cloudlets drawn out across it and lined up in rolls that bend
// and break (undulatus: the rolls lie across the shear), more so in some places than others. Patches of the cloud field's
// noise say where the layer is: toward a patch's edge the cloudlets shrink and part as the sheet thins. Lit as
// a thin sheet: the sun forward scattered through it (thin rims glow, thick middles darken toward the sun), each
// cloudlet's side toward a low sun lit and its far side shaded, and the sky's light. Its light (display colour, times
// its cover) and how much shows through; the cloudlets blur into an even veil where a pixel (`pixel`, the angle between
// neighbouring pixels of the drawn view or dome) spans one (toward the horizon), so they do not shimmer, and the layer
// fades into the haze as far out as the march reaches: at 3.6 km a real altocumulus sheet shows down to a few degrees
// over the horizon, drawn into streaks.
const DIMPLE_HEIGHT: f32 = 3600.0;
const DIMPLE_REACH: f32 = VOLUME_REACH;
// A cloudlet's widest along the wind and across it (along a roll), metres: about 4 by 5 degrees overhead, 2 at 30
// degrees up (the atlas' 1 to 5).
const DIMPLE_CELL: vec2<f32> = vec2<f32>(230.0, 290.0);
// The optical depth of the thickest cloudlet's middle and of the thin sheet between the cloudlets.
const DIMPLE_DEPTH: f32 = 0.9;
const DIMPLE_SHEET: f32 = 0.15;

struct Dimple {
    // Thickness, 0 between the cloudlets to 1 at the thickest middle.
    thick: f32,
    // Its slope (per cell unit), for the light on the cloudlets' sides.
    slope: vec2<f32>,
}

// The cloudlets at `q` (cell units in the wind's frame); `rows` (0 to 1) lines them up in rolls, `grow` scales them.
fn dimple_thickness(q: vec2<f32>, rows: f32, grow: f32) -> Dimple {
    let i = floor(q);
    let f = fract(q);
    var sum = 0.0;
    var slope = vec2<f32>(0.0);
    // Along the wind (x) the points keep to their row's line, across it they go anywhere.
    let jitter = vec2<f32>(mix(0.8, 0.2, rows), 0.9);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let g = vec2<f32>(f32(x), f32(y));
            let c = i + g;
            let o = vec2<f32>(cloud_hash(c), cloud_hash(c + vec2<f32>(37.1, 11.7)));
            let size = mix(0.45, 0.95, cloud_hash(c + vec2<f32>(5.3, 91.7))) * grow;
            let depth = mix(0.5, 1.0, cloud_hash(c + vec2<f32>(71.9, 23.3)));
            let at = (f - g - 0.5 - (o - 0.5) * jitter) / size;
            // A soft mound, thin at the rim; neighbours add where they meet, so they merge without a crease.
            let r = max(1.0 - dot(at, at), 0.0);
            sum += r * r * depth;
            slope -= 4.0 * r * depth * at / size;
        }
    }
    // Lines between the rolls (across the wind) where the cloudlets keep to rows.
    let roll = mix(1.0, smoothstep(-1.4, 1.0, cos(6.2832 * (q.x - 0.5))), rows * 0.7);
    return Dimple(min(sum, 1.0) * roll, slope * roll);
}

fn dimpled(dir: vec3<f32>, pixel: f32) -> vec4<f32> {
    let amount = cloud_params.shape.w;
    if (amount <= 0.0 || dir.y < 0.02) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let t = volume_shell(dir.y, DIMPLE_HEIGHT);
    let fade = 1.0 - smoothstep(DIMPLE_REACH * 0.4, DIMPLE_REACH, t);
    let xz = frame.eye.xz + dir.xz * t;
    let drift = frame.clouds.zw * frame.wind.x * 1.4;
    let along = normalize(frame.clouds.zw + vec2<f32>(1e-3, 0.0));
    let across = vec2<f32>(-along.y, along.x);
    let p = xz - drift;
    var q = vec2<f32>(dot(p, along), dot(p, across)) / DIMPLE_CELL;
    // A broad warp that bends the rolls, and a finer one that makes each cloudlet irregular.
    q += (vec2<f32>(cloud_value(q * 0.08), cloud_value(q * 0.08 + vec2<f32>(9.1, 4.7))) - 0.5) * 3.0;
    q += (vec2<f32>(cloud_value(q * 0.6 + vec2<f32>(3.3, 1.9)), cloud_value(q * 0.6 + vec2<f32>(7.7, 5.1))) - 0.5) * 0.4;
    let n = cloud_noise(cloud_at(xz) * 1.7 + vec2<f32>(41.0, 7.0), 3);
    let patches = smoothstep(0.25, 0.6, n);
    let rows = smoothstep(0.3, 0.7, cloud_value(q * 0.05 + vec2<f32>(23.0, 61.0)));
    let cell = dimple_thickness(q, rows, mix(0.75, 1.1, smoothstep(0.3, 0.8, n)));
    // Where a pixel spans a cloudlet (its footprint on the shell over the cloudlet's width), its mean.
    let span = t * pixel / max(dir.y, 0.05) / DIMPLE_CELL.x;
    let detail = 1.0 - smoothstep(0.25, 0.8, span);
    // Ragged rims: fine noise eats into the thin edges.
    let rag = (cloud_value(q * 3.1 + vec2<f32>(13.0, 2.0)) - 0.5) * 0.35;
    let thick = mix(0.3, clamp(cell.thick + rag * (1.0 - cell.thick), 0.0, 1.0), detail);
    let tau = (DIMPLE_DEPTH * thick + DIMPLE_SHEET) * patches * amount;
    let cover = (1.0 - exp(-tau)) * fade;
    if (cover <= 0.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let to_sun = -frame.sun.xyz;
    let mu = dot(dir, to_sun);
    // The side of a cloudlet toward the sun (it thins toward the sun) lit, the far side shaded, as much as the sun is
    // low.
    let sun_q = vec2<f32>(dot(to_sun.xz, along), dot(to_sun.xz, across)) / DIMPLE_CELL;
    let slope = dot(cell.slope, normalize(sun_q + vec2<f32>(1e-6, 0.0)));
    let side = clamp(-0.4 * slope, -1.0, 1.0) * length(to_sun.xz) * detail;
    let forward = volume_phase(mu, 0.6) * exp(-1.2 * tau);
    let spread = 0.3 * (1.0 + 0.8 * side) * mix(1.0, 0.75, thick);
    let light = SKY_PI * frame.day_sun.rgb * (forward + spread) + frame.day_sky.rgb * mix(0.9, 0.65, thick);
    let haze = sky_aerial(dir, t);
    let seen = sky_display(light) * haze.a + haze.rgb;
    return vec4<f32>(seen * cover, 1.0 - cover);
}

// Linear light to the display colours `sky_display` gives the sky's tables.
fn sky_display(linear: vec3<f32>) -> vec3<f32> {
    return pow(max(linear, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
}

// The clouds along `dir` under the cirrus: one march into a history that holds the direction (`held`), else
// `VOLUME_FIRST`.
fn volume_now(dir: vec3<f32>, pixel: vec2<f32>, held: bool, angle: f32) -> vec4<f32> {
    var low = volume_march(dir, pixel, 0.0);
    if (!held) {
        for (var k = 1; k < VOLUME_FIRST; k++) {
            low += volume_march(dir, pixel, f32(k) / f32(VOLUME_FIRST));
        }
        low /= f32(VOLUME_FIRST);
    }
    let streaks = cirrus(dir);
    let dimples = dimpled(dir, angle);
    let high = vec4<f32>(dimples.rgb + dimples.a * streaks.rgb, dimples.a * streaks.a);
    return vec4<f32>(low.rgb + low.a * high.rgb, low.a * high.a);
}

// The new frame's share of the blend into a history of `cloud_params.state.y` frames.
fn volume_blend() -> f32 {
    return max(VOLUME_BLEND, 1.0 / (cloud_params.state.y + 1.0));
}

// The march at half the frame's size, blended into the last frame's along the same direction. Where the stage covers
// the texel (the prepass's depth) it keeps the last frame's, so that the clouds are there when it moves off them.
@fragment
fn fs_cloud_march(v: SkyOut) -> @location(0) vec4<f32> {
    let dir = march_dir(v.ndc);
    // The angle to the neighbouring texels (the history is the march's size), for the dimpled layer's detail.
    let step = 2.0 / vec2<f32>(textureDimensions(cloud_history));
    let angle = max(distance(dir, march_dir(v.ndc + vec2<f32>(step.x, 0.0))), distance(dir, march_dir(v.ndc + vec2<f32>(0.0, step.y))));
    var history = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    var known = false;
    if (cloud_params.state.y != 0.0) {
        let last = cloud_params.previous * vec4<f32>(dir, 1.0);
        if (last.w > 0.0) {
            let uv = vec2<f32>(last.x, -last.y) / last.w * 0.5 + 0.5;
            if (all(uv >= vec2<f32>(0.0)) && all(uv <= vec2<f32>(1.0))) {
                history = textureSampleLevel(cloud_history, reflection_sampler, uv, 0.0);
                known = true;
            }
        }
    }
    let full = vec2<i32>(v.clip.xy * 2.0);
    if (known && cloud_params.state.z != 0.0 && textureLoad(scene_depth, min(full, vec2<i32>(textureDimensions(scene_depth)) - 1), 0) > 0.0) {
        return history;
    }
    let now = volume_now(dir, v.clip.xy, known, angle);
    return select(now, mix(history, now, volume_blend()), known);
}

// The view's direction through clip point `ndc`.
fn march_dir(ndc: vec2<f32>) -> vec3<f32> {
    let far = frame.inverse_view_projection * vec4<f32>(ndc, 0.0, 1.0);
    let near = frame.inverse_view_projection * vec4<f32>(ndc, 1.0, 1.0);
    return normalize(far.xyz / far.w - near.xyz / near.w);
}

// The dome's texture coordinates (0 to 1) of an upward direction: the upper hemisphere's octahedral map, turned 45
// degrees to fill the square.
fn cloud_dome_uv(dir: vec3<f32>) -> vec2<f32> {
    let d = vec3<f32>(dir.x, max(dir.y, 0.0), dir.z);
    let p = d.xz / (abs(d.x) + d.y + abs(d.z));
    return vec2<f32>(p.x + p.y, p.x - p.y) * 0.5 + 0.5;
}

// The upward direction of dome point `q` (-1 to 1).
fn cloud_dome_dir(q: vec2<f32>) -> vec3<f32> {
    let p = vec2<f32>(q.x + q.y, q.x - q.y) * 0.5;
    return normalize(vec3<f32>(p.x, max(1.0 - abs(p.x) - abs(p.y), 0.0), p.y));
}

// The march toward the sun through the layer above a shadow map texel, in height samples (`CLOUD_SHADOW_STEPS`),
// with the same density the drawn clouds use (`volume_density`, without the detail noise): the sun's transmittance
// (1) down to none (0), soft at the clouds' edges.
const CLOUD_SHADOW_STEPS: i32 = 5;
// The shadow march's extinction, per metre: well below the drawn clouds' (`VOLUME_EXTINCTION`), whose bodies are
// opaque within tens of metres. With the full extinction every wisp shadows black and the edges stand hard; with
// this, the bodies still shadow fully while thin edges shadow softly.
const CLOUD_SHADOW_EXTINCTION: f32 = 0.006;

// The shadow map (`renderer::cloud_volume::SHADOW_*`): each texel the shadow the volume casts on the ground under the
// layer point at the map's height (`cloud_params.shadow`), marched along the sun through the layer from below.
@fragment
fn fs_cloud_shadow(v: SkyOut) -> @location(0) f32 {
    let uv = vec2<f32>(v.ndc.x, -v.ndc.y) * 0.5 + 0.5;
    let to_sun = -frame.sun.xyz;
    let base = cloud_params.layer.x;
    let thickness = cloud_params.layer.y;
    let xz = cloud_params.shadow.xy + uv * cloud_params.shadow.z;
    var tau = 0.0;
    for (var i = 0; i < CLOUD_SHADOW_STEPS; i++) {
        let layer_height = (f32(i) + 0.5) / f32(CLOUD_SHADOW_STEPS);
        let h = base + layer_height * thickness;
        let p = vec3<f32>(xz + to_sun.xz / to_sun.y * h, frame.eye.y + h);
        tau += volume_density(p, layer_height, false);
    }
    tau *= CLOUD_SHADOW_EXTINCTION * (thickness / f32(CLOUD_SHADOW_STEPS)) / to_sun.y;
    return 1.0 - exp(-tau);
}

// The dome (`DOME_SIZE` square in `renderer::cloud_volume`): each texel marched along its direction from the eye,
// blended into the last frame's.
@fragment
fn fs_cloud_dome(v: SkyOut) -> @location(0) vec4<f32> {
    let q = vec2<f32>(v.ndc.x, -v.ndc.y);
    let dir = cloud_dome_dir(q);
    // The angle to the neighbouring texels (the history is the dome's size), for the dimpled layer's detail.
    let step = 2.0 / vec2<f32>(textureDimensions(cloud_history));
    let angle = max(distance(dir, cloud_dome_dir(q + vec2<f32>(step.x, 0.0))), distance(dir, cloud_dome_dir(q + vec2<f32>(0.0, step.y))));
    let held = cloud_params.state.y != 0.0;
    let now = volume_now(dir, v.clip.xy, held, angle);
    if (!held) {
        return now;
    }
    return mix(textureLoad(cloud_history, vec2<i32>(v.clip.xy), 0), now, volume_blend());
}

// The sky `colour` (display) along `dir` with the dome's clouds over it.
fn cloud_dome_over(colour: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    if (dir.y <= 0.0) {
        return colour;
    }
    let c = textureSampleLevel(cloud_dome, reflection_sampler, cloud_dome_uv(dir), 0.0);
    return colour * c.a + c.rgb;
}

// The sky `colour` (display) along screen point `ndc` with the clouds over it.
fn cloud_volume_over(colour: vec3<f32>, ndc: vec2<f32>) -> vec3<f32> {
    let uv = vec2<f32>(ndc.x, -ndc.y) * 0.5 + 0.5;
    let c = textureSampleLevel(cloud_image, reflection_sampler, uv, 0.0);
    return colour * c.a + c.rgb;
}

// The cloud field the volume's weather map draws and the shadows' map reads: fractal value noise over the stage,
// drifting with the wind (`frame.clouds.zw`, metres a second) and changing shape slowly, as much cover as the sky's
// word says (`frame.clouds.x`, `Atmosphere::cloud_layer`).
// The size of the largest cloud shapes, metres.
const CLOUD_SCALE: f32 = 1700.0;
// How much a cloud's shadow takes from the sunlit stage's light (its baked light holds sun and sky together).
const CLOUD_SHADE: f32 = 0.38;
// How much of the sun on the car a cloud takes.
const CLOUD_CAR_SHADE: f32 = 0.8;
// How fast the game's cloud faces turn about the vertical, radians a second: about the field's angular drift 30
// degrees up, a turn in 25 minutes.
const CLOUD_TURN: f32 = 0.0042;

// A lattice point's value, 0 to 1: Hoskins' hash without sine (all float arithmetic, cheaper than `hash`), good to
// lattice points in the tens of thousands, beyond any the layer reaches.
fn cloud_hash(i: vec2<f32>) -> f32 {
    var p = fract(vec3<f32>(i.x, i.y, i.x) * 0.1031);
    p += dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

// Two-dimensional value noise at `p`.
fn cloud_value(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let low = mix(cloud_hash(i), cloud_hash(i + vec2<f32>(1.0, 0.0)), u.x);
    let high = mix(cloud_hash(i + vec2<f32>(0.0, 1.0)), cloud_hash(i + vec2<f32>(1.0, 1.0)), u.x);
    return mix(low, high, u.y);
}

// Fractal value noise over the layer at `p` (in units of `CLOUD_SCALE`), `octaves` of them. Each octave drifts a
// little against the others, so the shapes change slowly as they go.
fn cloud_noise(p: vec2<f32>, octaves: i32) -> f32 {
    var sum = 0.0;
    var amplitude = 0.5;
    var q = p;
    let t = frame.wind.x * 0.004;
    for (var k = 0; k < octaves; k++) {
        sum += amplitude * cloud_value(q + vec2<f32>(t, -0.6 * t) * f32(k));
        q = q * 2.03 + vec2<f32>(1.7, 9.2);
        amplitude *= 0.5;
    }
    return sum / (1.0 - pow(0.5, f32(octaves)));
}

// The layer's coordinates (units of `CLOUD_SCALE`, drifting with the wind, from the sky's own origin) of stage
// position `xz`.
fn cloud_at(xz: vec2<f32>) -> vec2<f32> {
    return (xz - frame.clouds.zw * frame.wind.x) / CLOUD_SCALE + frame.wind.yw;
}

// The slow warp that bends the shapes at layer position `p`, so they billow rather than repeat. It changes little
// over a light lookup's reach, so that lookup takes the same.
fn cloud_warp(p: vec2<f32>) -> vec2<f32> {
    let t = frame.wind.x * 0.002;
    return vec2<f32>(cloud_value(p * 0.6 + t), cloud_value(p * 0.6 + vec2<f32>(17.3, -t))) - 0.5;
}

// A game cloud face's vertex `position` (camera-anchored, a direction) turned about the vertical by the time.
fn cloud_turn(position: vec3<f32>) -> vec3<f32> {
    let a = CLOUD_TURN * frame.wind.x;
    let c = cos(a);
    let s = sin(a);
    return vec3<f32>(c * position.x - s * position.z, position.y, s * position.x + c * position.z);
}

// How much of the sun a cloud takes at `world` (0 none, 1 all), under clear sections by day: the shadow map holds the
// sun's transmittance through the volume along the sun from the ground (`volume_shadow`). None at night, where the map
// is not drawn.
fn cloud_shadow(world: vec3<f32>) -> f32 {
    if (frame.enhance.x == 0.0 || frame.sun.w == 0.0 || frame.night.x != 0.0 || camera_anchored()
        || frame.occlusion.y <= 0.0) {
        return 0.0;
    }
    let to_sun = -frame.sun.xyz;
    if (to_sun.y <= 0.05) {
        return 0.0;
    }
    return volume_shadow(cloud_shadow_map, cloud_shadow_sampler, frame.cloud_shadow, world, to_sun);
}
