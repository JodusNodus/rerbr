// Terrain detail (ours, renderer choice): the near ground's textures are spread thin (RSF Luceram's 4096 atlases, a
// few texels a centimetre on the flat and stretched down the banks), so close up they read as a smear. The draw's own
// texture's most detailed window (`mode.detail`, `terrain_detail.rs`), tiled mirrored at `TERRAIN_DENSITY` texels a
// metre and projected on the three axis planes by the face's normal (triplanar, so a steep bank does not streak it),
// adds the fine structure: each projection's brightness over its own blur `TERRAIN_BLUR` levels coarser (a high pass,
// so only the structure and not the window's colour comes through) scales the albedo by up to `TERRAIN_DETAIL`, in
// two tilings `TERRAIN_SCALE` apart, on the flat `TERRAIN_FLAT` of it. It fades out where the ground's own texture is
// sharper than a pixel.
const TERRAIN_DETAIL: f32 = 0.6;
const TERRAIN_DENSITY: f32 = 160.0;
const TERRAIN_BLUR: f32 = 3.0;
const TERRAIN_SCALE: f32 = 2.3;
const TERRAIN_FLAT: f32 = 0.25;

fn terrain_detail(v: VertexOut, steep: f32, keep: f32) -> f32 {
    let dx = dpdx(v.world);
    let dy = dpdy(v.world);
    let face = cross(dx, dy);
    let n = abs(face) / max(length(face), 1e-12);
    var w = n * n * n * n;
    w = w / (w.x + w.y + w.z);
    let size = vec2<f32>(textureDimensions(texture0));
    // How many of the ground texture's texels a pixel spans along its finer axis: under 1 it is magnified (a smear).
    let native = min(length(dpdx(v.uv0) * size), length(dpdy(v.uv0) * size));
    // The flat (roads and verges) only a little: the window may be another material than the ground here (580's
    // tarmac took its atlas's gravel).
    let strength = TERRAIN_DETAIL * mix(TERRAIN_FLAT, 1.0, steep) * (1.0 - smoothstep(0.5, 1.5, native)) * keep;
    let window = mode.detail;
    if (strength <= 0.0 || window.z == 0.0) {
        return 1.0;
    }
    // The window's side in metres.
    let tile = window.z * size.x / TERRAIN_DENSITY;
    let coarse = exp2(TERRAIN_BLUR);
    var ratio = 0.0;
    var weight = 0.0;
    for (var k = 0; k < 2; k++) {
        let scale = tile * select(1.0, TERRAIN_SCALE, k == 1);
        let p = v.world / scale;
        let px = dx / scale;
        let py = dy / scale;
        for (var i = 0; i < 3; i++) {
            if (w[i] < 0.02) {
                continue;
            }
            // The plane across axis i, each offset so the projections do not repeat each other's texels.
            var q: vec2<f32>;
            var gx: vec2<f32>;
            var gy: vec2<f32>;
            if (i == 0) {
                q = p.zy; gx = px.zy; gy = py.zy;
            } else if (i == 1) {
                q = p.xz; gx = px.xz; gy = py.xz;
            } else {
                q = p.xy; gx = px.xy; gy = py.xy;
            }
            q += vec2<f32>(0.31, 0.57) * f32(i + 3 * k);
            // Mirrored, so the window tiles without seams.
            let uv = window.xy + (1.0 - abs(1.0 - 2.0 * fract(0.5 * q))) * window.zw;
            gx *= window.zw;
            gy *= window.zw;
            let fine = textureSampleGrad(texture0, texture_sampler, uv, gx, gy).rgb;
            let mean = textureSampleGrad(texture0, texture_sampler, uv, gx * coarse, gy * coarse).rgb;
            ratio += w[i] * (luminance(fine) / max(luminance(mean), 0.02) - 1.0);
            weight += w[i];
        }
    }
    return clamp(1.0 + strength * 2.0 * ratio / max(weight, 1e-3), 0.3, 1.8);
}

// On a steep bank the top-down texture stretches down the fall line, so the bank takes the draw's own window in
// world space instead (`terrain_bank` below): the window tiled mirrored and triplanar as above, over the textures'
// directional mean (`bank_low`): the fall-line bands are wide across and endless along, so only a wide kernel across
// the footprint's major axis (`TERRAIN_BANK_WIDE` texels) averages them out, while the minor axis stays sharp for
// the along-slope patches. The window's brightness over its mean (`TERRAIN_BANK_MEAN` levels coarser) scales that
// mean, within `TERRAIN_BANK_CLAMP`: structure without the window's colour, whose draped blades read as streaks on
// a bank. Weighted by the steepness alone (`shade_stage`): the mapping stretches with the slope whatever the
// distance (measured: the bank's footprint is minified 2 to 4 times, yet streaked), while the flat reads 0
// steepness and the paved road keeps its own treatment.
const TERRAIN_BANK_WIDE: f32 = 256.0;
const TERRAIN_BANK_MEAN: f32 = 3.0;
const TERRAIN_BANK_CLAMP: vec2<f32> = vec2<f32>(0.7, 1.4);

// `t`'s mean at `uv` with `gx` and `gy` (uv per pixel) widened along the footprint's major axis to
// `TERRAIN_BANK_WIDE` texels: the bands across average out, the patches along stay. No derivative calls (the widened
// gradients are explicit), so it may run outside uniform control flow.
fn bank_low(t: texture_2d<f32>, uv: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(t));
    let px = gx * size;
    let py = gy * size;
    let a = dot(px, px);
    let b = dot(px, py);
    let c = dot(py, py);
    let disc = sqrt(max((a - c) * (a - c) + 4.0 * b * b, 0.0));
    let lambda = (a + c - disc) * 0.5;
    let major = sqrt(max((a + c + disc) * 0.5, 1e-6));
    // The minor axis: `(b, lambda - a)`, the axes themselves where the footprint is axis-aligned.
    var e = vec2<f32>(1.0, 0.0);
    if (abs(b) > 1e-6) {
        e = normalize(vec2<f32>(b, lambda - a));
    } else if (c < a) {
        e = vec2<f32>(0.0, 1.0);
    }
    let f = vec2<f32>(-e.y, e.x);
    let k = clamp(TERRAIN_BANK_WIDE / major, 1.0, 8.0);
    let wx = e * dot(px, e) + f * (dot(px, f) * k);
    let wy = e * dot(py, e) + f * (dot(py, f) * k);
    return textureSampleGrad(t, texture_sampler, uv, wx / size, wy / size).rgb;
}

// The bank's colour at `v`: the textures' directional mean (`blend` the second texture's share) structured by the
// window's triplanar brightness. `dx` and `dy` the world's screen gradients, `ax` and `ay` texture 0's uv gradients
// and `bx` and `by` texture 1's (all taken in uniform control flow by the caller). No derivative calls inside, so it
// may run in the steep branch alone.
fn terrain_bank(
    v: VertexOut, blend: f32, dx: vec3<f32>, dy: vec3<f32>, ax: vec2<f32>, ay: vec2<f32>, bx: vec2<f32>, by: vec2<f32>
) -> vec3<f32> {
    let window = mode.detail;
    var low = bank_low(texture0, v.uv0, ax, ay);
    if (second_draw()) {
        low = mix(low, bank_low(texture1, v.uv1, bx, by), blend);
    }
    let face = cross(dx, dy);
    let n = abs(face) / max(length(face), 1e-12);
    var w = n * n * n * n;
    w = w / (w.x + w.y + w.z);
    let size = vec2<f32>(textureDimensions(texture0));
    let tile = window.z * size.x / TERRAIN_DENSITY;
    let coarse = exp2(TERRAIN_BANK_MEAN);
    var fine = 0.0;
    var mean = 0.0;
    var weight = 0.0;
    for (var k = 0; k < 2; k++) {
        let scale = tile * select(1.0, TERRAIN_SCALE, k == 1);
        let p = v.world / scale;
        let px = dx / scale;
        let py = dy / scale;
        for (var i = 0; i < 3; i++) {
            if (w[i] < 0.02) {
                continue;
            }
            var q: vec2<f32>;
            var gx: vec2<f32>;
            var gy: vec2<f32>;
            if (i == 0) {
                q = p.zy; gx = px.zy; gy = py.zy;
            } else if (i == 1) {
                q = p.xz; gx = px.xz; gy = py.xz;
            } else {
                q = p.xy; gx = px.xy; gy = py.xy;
            }
            q += vec2<f32>(0.31, 0.57) * f32(i + 3 * k);
            let uv = window.xy + (1.0 - abs(1.0 - 2.0 * fract(0.5 * q))) * window.zw;
            gx *= window.zw;
            gy *= window.zw;
            fine += w[i] * luminance(textureSampleGrad(texture0, texture_sampler, uv, gx, gy).rgb);
            mean += w[i] * luminance(textureSampleGrad(texture0, texture_sampler, uv, gx * coarse, gy * coarse).rgb);
            weight += w[i];
        }
    }
    fine /= max(weight, 1e-3);
    mean /= max(weight, 1e-3);
    let ratio = clamp(fine / max(mean, 0.02), TERRAIN_BANK_CLAMP.x, TERRAIN_BANK_CLAMP.y);
    return low * ratio;
}

// The ground texture's colour without its streaks: the atlases' banks were painted by a projection from above, so on a
// steep face the texture holds streaks down the slope. There it is read `TERRAIN_EVEN` levels blurrier, an even
// colour that `terrain_detail` fills in.
const TERRAIN_EVEN: f32 = 1.0;

// `blur` levels blurrier than the footprint says.
fn terrain_even(t: texture_2d<f32>, uv: vec2<f32>, level: f32, blur: f32) -> vec4<f32> {
    return textureSampleLevel(t, texture_sampler, uv, level + blur);
}

// `t`'s isotropic mip level at `uv` (by the longer footprint), outside the branches that read it (derivatives).
fn terrain_level(t: texture_2d<f32>, uv: vec2<f32>) -> f32 {
    let size = vec2<f32>(textureDimensions(t));
    return max(log2(max(max(length(dpdx(uv) * size), length(dpdy(uv) * size)), 1e-6)), 0.0);
}

// How steep the face is, 0 flat to 1 past about 50 degrees.
fn terrain_steep(world: vec3<f32>) -> f32 {
    let face = cross(dpdx(world), dpdy(world));
    return 1.0 - smoothstep(0.6, 0.85, abs(face.y) / max(length(face), 1e-12));
}

// The share of the ground's detail (the blur, the window's structure) the face keeps. A facade's, a wall's or a fence's
// texture (`bank_share` 0, `bank_shares`) takes none of it on a face that stands upright (1 within about 6 degrees of
// vertical, 0 past about 17): the window tiled across a wall plaids its own pattern and the blur smears its seams.
// A bank texture (`bank_share` 1) and any face that leans keep all of it.
fn terrain_keep(world: vec3<f32>, bank_share: f32) -> f32 {
    let face = cross(dpdx(world), dpdy(world));
    let upright = 1.0 - smoothstep(0.1, 0.3, abs(face.y) / max(length(face), 1e-12));
    return 1.0 - (1.0 - bank_share) * upright;
}

// Ground relief (ours; `RELIEF`, `Enhance::relief`): the near road is lit as a flat face, so a low sun and
// the car's lamps show none of its stones. The road surface's material tile bends the normal the sun and the lamps
// light (`relief`); the sky's light keeps the face's normal: bent, the ground only darkened.
// The road surfaces' material tiles (`crate::relief`: gravel, tarmac, snow; red and green the normal across x and z,
// blue the height), `RELIEF_TILE` metres a side (the gravel's set at half its size: a road's stones, not a track's), laid flat over the stage and mirrored from tile to tile, on the
// ground whose collision surface is theirs (`v.wet.x`: a loose road's, tarmac's, snow's) within `RELIEF_NEAR` metres.
// Each is `RELIEF_DEPTH` metres deep under the face. Within `RELIEF_SHIFT` metres the view's ray is followed down
// into the height (`RELIEF_STEPS` steps, the crossing between two found by their heights), so the stones hide the
// gaps behind them, and from there `RELIEF_SHADE_STEPS` steps toward the sun find how much of it the stones about
// hide (at most `RELIEF_REACH` metres off, `RELIEF_SHADE` of the sun for a stone as high over the ray as the ray has
// risen). The gaps take `RELIEF_CAVITY` less of the colour than the tops. None on green ground (`relief_green`): a
// stage's collision may hold a verge's grass as road (BTB Spa's as tarmac and gravel). `vegetation`'s wider test
// (straw and yellow too) took the sandy gravel roads with it (BTB Arula, RSF 154).
const RELIEF_GRAVEL: i32 = 0;
const RELIEF_TARMAC: i32 = 1;
const RELIEF_SNOW: i32 = 2;
override SNOW_SCATTER: bool = false;
const RELIEF_TILE: vec3<f32> = vec3<f32>(1.0, 2.0, 2.0);
const RELIEF_DEPTH: vec3<f32> = vec3<f32>(0.0075, 0.006, 0.025);
// Under a sun lower than `RELIEF_LOW.y` its light takes less of the lean and the shade, `RELIEF_LOW.z` of them from
// `RELIEF_LOW.x` down: a low sun on full lean turned a smooth gravel road to cobbles (BTB Karankamäki, golden hour).
const RELIEF_LOW: vec3<f32> = vec3<f32>(0.1, 0.5, 0.4);
const RELIEF_NEAR: vec2<f32> = vec2<f32>(30.0, 60.0);
const RELIEF_SHIFT: vec2<f32> = vec2<f32>(10.0, 20.0);
const RELIEF_STEPS: i32 = 8;
const RELIEF_SHADE_STEPS: i32 = 4;
const RELIEF_REACH: f32 = 0.12;
const RELIEF_SHADE: f32 = 2.0;
const RELIEF_CAVITY: f32 = 0.2;
// A gravel road's deep loose layer (`mode.bank.z` past 1, `puddles::relief_grains`): its share from `RELIEF_DEEP.x` to
// `.y` gives the lean `RELIEF_DEEP.z` more and the gaps `RELIEF_DEEP.w` more of their darkness, the loose stones on
// it showing in the shade and under an overcast sky as well as in the sun. Not on a shallow one: the gaps 0.45 darker
// everywhere drew a pebble mosaic over BTB Karankamäki's and Kuri Bush 2's smooth roads (29 and 37 % deep; stage
// 22's 79 %, Shepherds Shield's 66 %, Greenhills' 75 and 46 %).
const RELIEF_DEEP: vec4<f32> = vec4<f32>(0.4, 0.75, 0.4, 0.3);

// How green `rgb` is: its green over its red and blue, 0 to 1.
fn relief_green(rgb: vec3<f32>) -> f32 {
    return smoothstep(0.03, 0.12, (rgb.g - max(rgb.r, rgb.b)) / max(rgb.g, 1e-3));
}

// A tile's slope across x and z (metres a metre, uphill) and, in z, its height at `q` tiles, with `q`'s screen
// gradients.
fn relief_tile(q: vec2<f32>, layer: i32, gx: vec2<f32>, gy: vec2<f32>) -> vec3<f32> {
    let m = 2.0 * fract(0.5 * q);
    let flip = select(vec2<f32>(-1.0), vec2<f32>(1.0), m < vec2<f32>(1.0));
    let t = textureSampleGrad(relief_tiles, texture_sampler, 1.0 - abs(1.0 - m), layer, gx, gy).xyz;
    let n = t.xy * 2.0 - 1.0;
    return vec3<f32>(-n * flip / sqrt(max(1.0 - dot(n, n), 0.05)), t.z);
}

// The tile's height alone at `q` tiles, for the rays' steps: at one mip `level` (`relief_level`), where the tile's own read
// goes along a grazing road's long footprint, up to 16 reads for each of a dozen steps.
fn relief_height(q: vec2<f32>, layer: i32, level: f32) -> f32 {
    let m = 2.0 * fract(0.5 * q);
    return textureSampleLevel(relief_tiles, texture_sampler, 1.0 - abs(1.0 - m), layer, level).z;
}

// The mip whose texel covers as much ground as the pixel, for `q`'s screen gradients.
fn relief_level(gx: vec2<f32>, gy: vec2<f32>) -> f32 {
    let size = f32(textureDimensions(relief_tiles).x);
    return max(0.5 * log2(max(abs(gx.x * gy.y - gx.y * gy.x) * size * size, 1e-9)), 0.0);
}

struct Relief {
    // The normals the lamps and the sun light.
    normal: vec3<f32>,
    sunward: vec3<f32>,
    // The share of the sun the stones about let through, and the colour's scale (the gaps darker).
    sun: f32,
    colour: f32,
    // The material and its share, for `RELIEF_SHOW`: gravel red, tarmac blue, snow magenta.
    shown: vec4<f32>,
    // What the wet road's water lies over (`puddled`, `RELIEF_DRY`): xy the slope across x and z by the share, z the
    // height (0 the gaps, 1 the tops), w the share up to 1.
    water: vec4<f32>,
}

// No relief under the water.
const RELIEF_DRY: vec4<f32> = vec4<f32>(0.0, 0.0, 0.5, 0.0);

// The relief's material at `v` (`RELIEF_GRAVEL`, `RELIEF_TARMAC`, `RELIEF_SNOW`), its share (`n` the face's normal,
// `green` the colour's `relief_green`) and its deep loose layer's (`RELIEF_DEEP`).
struct ReliefShare {
    layer: i32,
    share: f32,
    deep: f32,
}

fn relief_share(v: VertexOut, n: vec3<f32>, green: f32) -> ReliefShare {
    // The material and its share by the surface's mark: a loose road's 0.5, tarmac's 1, snow's `SNOW_MARK`.
    let road = max(v.wet.x, 0.0);
    let tarmac = clamp(2.0 * road - 1.0, 0.0, 1.0);
    let loose = clamp(1.0 - abs(2.0 * road - 1.0), 0.0, 1.0);
    var layer = select(RELIEF_GRAVEL, RELIEF_TARMAC, tarmac > loose);
    var share = max(tarmac, loose);
    if (v.wet.x < -0.5) {
        layer = RELIEF_SNOW;
        share = 1.0;
    }
    let far = distance(v.world, frame.eye.xyz);
    // By the surface's grade (`mode.bank.w`): hard dirt little, a fine gravel or tarmac less than a coarse one; a deep
    // loose layer more (`RELIEF_DEEP`; past 1 the lean and the shade, not the depth).
    let deep = select(0.0, smoothstep(RELIEF_DEEP.x, RELIEF_DEEP.y, mode.bank.z - 1.0), layer == RELIEF_GRAVEL);
    share *= (1.0 - smoothstep(RELIEF_NEAR.x, RELIEF_NEAR.y, far)) * smoothstep(0.7, 0.9, n.y) * (1.0 - green) * mode.bank.w
        * (1.0 + RELIEF_DEEP.z * deep);
    return ReliefShare(layer, share, deep);
}

// What the wet road's water lies over at `v` (`Relief::water`) for the screen-space reflections (`under_water` in
// `ssr.wgsl`): its height and share as `relief` has them but for the view's ray into the height (a few millimetres)
// and the colour's green test, and no slope: the stones' bent normals scattered the rays (1.2 ms more at 1080p, wet
// stage 22; the reflection over them looked the same without). `across` and `down` `v.world.xz`'s screen gradients.
fn relief_water(v: VertexOut, across: vec2<f32>, down: vec2<f32>) -> vec4<f32> {
    if (dot(v.normal, v.normal) < 1e-8) {
        return RELIEF_DRY;
    }
    let r = relief_share(v, normalize(v.normal), 0.0);
    if (r.share <= 0.0) {
        return RELIEF_DRY;
    }
    let side = RELIEF_TILE[r.layer];
    let tile = relief_tile(v.world.xz / side, r.layer, across / side, down / side);
    return vec4<f32>(0.0, 0.0, tile.z, min(r.share, 1.0));
}

// `v`'s relief (`v.normal` its face's own side, any length); `surface` its colour. In uniform control flow.
fn relief(v: VertexOut, surface: vec3<f32>) -> Relief {
    let across = dpdx(v.world.xz);
    let down = dpdy(v.world.xz);
    var out = Relief(v.normal, v.normal, 1.0, 1.0, vec4<f32>(0.0), RELIEF_DRY);
    let n = select(vec3<f32>(0.0, 1.0, 0.0), normalize(v.normal), dot(v.normal, v.normal) > 1e-8);
    if (dot(v.normal, v.normal) < 1e-8) {
        return out;
    }
    let r = relief_share(v, n, relief_green(surface));
    let layer = r.layer;
    let share = r.share;
    let deep = r.deep;
    let far = distance(v.world, frame.eye.xyz);
    if (share > 0.0) {
        let side = RELIEF_TILE[layer];
        let q0 = v.world.xz / side;
        let gx = across / side;
        let gy = down / side;
        let depth = RELIEF_DEPTH[layer] / side;
        let shifting = 1.0 - smoothstep(RELIEF_SHIFT.x, RELIEF_SHIFT.y, far);
        let level = relief_level(gx, gy);
        var q = q0;
        if (shifting > 0.0) {
            // Down the view's ray from the face (height 1) to the tile's floor.
            let view = normalize(frame.eye.xyz - v.world);
            let along = -view.xz / max(view.y, 0.2) * depth * shifting;
            var before = vec2<f32>(1.0, relief_height(q0, layer, level));
            for (var i = 1; i <= RELIEF_STEPS; i++) {
                let ray = 1.0 - f32(i) / f32(RELIEF_STEPS);
                let height = relief_height(q0 + along * (1.0 - ray), layer, level);
                if (height >= ray) {
                    let over = before.x - before.y;
                    let under = height - ray;
                    q = q0 + along * (1.0 - mix(before.x, ray, over / max(over + under, 1e-4)));
                    break;
                }
                before = vec2<f32>(ray, height);
            }
        }
        let tile = relief_tile(q, layer, gx, gy);
        let to_sun = -frame.sun.xyz;
        let high = mix(RELIEF_LOW.z, 1.0, smoothstep(RELIEF_LOW.x, RELIEF_LOW.y, to_sun.y));
        if (shifting > 0.0 && to_sun.y > 0.01) {
            // Up the sun's ray from the point to the face's height: the most a stone stands over it.
            var reach = to_sun.xz / to_sun.y * depth * (1.0 - tile.z);
            reach *= min(1.0, RELIEF_REACH / side / max(length(reach), 1e-6));
            var over = 0.0;
            for (var i = 1; i <= RELIEF_SHADE_STEPS; i++) {
                let t = f32(i) / f32(RELIEF_SHADE_STEPS);
                over = max(over, (relief_height(q + reach * t, layer, level) - mix(tile.z, 1.0, t)) / t);
            }
            out.sun = 1.0 - share * high * shifting * clamp(RELIEF_SHADE * over, 0.0, 1.0);
        }
        out.normal = normalize(n - share * vec3<f32>(tile.x, 0.0, tile.y));
        out.sunward = normalize(n - share * high * vec3<f32>(tile.x, 0.0, tile.y));
        out.colour = 1.0 + share * (RELIEF_CAVITY + RELIEF_DEEP.w * deep) * (tile.z - 0.5);
        if (SNOW_SCATTER && layer == RELIEF_SNOW) {
            // Guess the light diffusing through a shallow crust from the local height and tilt. Fill the narrow
            // self-shadows, keeping the stage's cast shadows. Only a crest between us and the sun transmits light.
            let crest = smoothstep(0.42, 0.84, tile.z);
            let wrap = 0.44 * share;
            out.sunward = normalize(mix(out.sunward, n, wrap));
            out.sun = mix(out.sun, 1.0, wrap);
            let back = max(dot(normalize(v.world - frame.eye.xyz), to_sun), 0.0);
            let low = 1.0 - smoothstep(0.15, 0.72, to_sun.y);
            let through = crest * back * back * low * frame.sun.w * smoothstep(0.0, 0.08, to_sun.y);
            out.sun += share * 0.65 * through;
            out.colour += share * 0.08 * (tile.z - 0.5);
        }
        // Gravel holds more moisture between stones. Reuse the filtered relief height.
        if (layer == RELIEF_GRAVEL) {
            let pocket = 1.0 - smoothstep(0.18, 0.58, tile.z);
            out.colour *= 1.0 - min(share, 1.0) * 0.27 * (0.5 + 0.5 * frame.wetness.x) * pocket;
        }
        out.water = vec4<f32>(share * tile.xy, tile.z, min(share, 1.0));
        out.shown = vec4<f32>(select(select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), layer == RELIEF_TARMAC), vec3<f32>(1.0, 0.0, 1.0), layer == RELIEF_SNOW), share);
    }
    return out;
}
