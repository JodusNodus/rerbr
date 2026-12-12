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

fn terrain_detail(v: VertexOut, steep: f32) -> f32 {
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
    let strength = TERRAIN_DETAIL * mix(TERRAIN_FLAT, 1.0, steep) * (1.0 - smoothstep(0.5, 1.5, native));
    let window = mode.detail;
    if (strength <= 0.0 || window.z == 0.0) {
        return 1.0;
    }
    // The window's side in metres.
    let tile = window.z * size.x / TERRAIN_DENSITY;
    let coarse = exp2(TERRAIN_BLUR);
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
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
            ratio += w[i] * (dot(fine, luma) / max(dot(mean, luma), 0.02) - 1.0);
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
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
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
            fine += w[i] * dot(textureSampleGrad(texture0, texture_sampler, uv, gx, gy).rgb, luma);
            mean += w[i] * dot(textureSampleGrad(texture0, texture_sampler, uv, gx * coarse, gy * coarse).rgb, luma);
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

// Ground relief (ours, experimental; `RELIEF`, `RERBR_RELIEF`): the near ground is lit as a flat face, so a low sun
// and the car's lamps show none of its ruts, crown and stones. Two heights bend the normal the sun and the lamps light
// (`relief`): the road surface's material tile (`relief_material`, below) and the texture's own slopes
// (`relief_slope`). The texture's brightness is read as a height (brighter
// is higher: the loose crown and berms over the packed wheel tracks, stones over the dirt between them; its
// logarithm, so dark and light ground stand as high) at `RELIEF_WAVES` wavelengths, each as high as it is long
// (`RELIEF_RATIO` of the wavelength for each doubling of the brightness), and the normal the sun and the lamps light
// leans down the summed slope, at most `RELIEF_SLOPE`. Each wave is read at the mip its half wavelength spans, a
// central difference along u and v, and fades out where a pixel spans half of it. The sky's light keeps the face's
// normal: bent, the ground only darkened. By the collision surface under it (`v.wet.x`, `RELIEF_SURFACE`: off the
// road, a loose road, tarmac), and none on vegetation (`vegetation`: its texture's blades are no height, and the grass
// stands on it). Texture 0 alone: a second texture's share is not read.
const RELIEF_WAVES: vec3<f32> = vec3<f32>(0.08, 0.24, 0.72);
const RELIEF_RATIO: f32 = 1.5;
const RELIEF_SLOPE: f32 = 1.0;
const RELIEF_SURFACE: vec3<f32> = vec3<f32>(0.6, 1.0, 0.35);

fn relief_height(uv: vec2<f32>, level: f32) -> f32 {
    let texel = textureSampleLevel(texture0, texture_sampler, uv, level).rgb;
    return log2(max(dot(texel, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.02));
}

// The slope of `v`'s texture's height along the face (metres a metre, uphill); `surface` its colour, `n` its unit
// normal. In uniform control flow.
fn relief_slope(v: VertexOut, surface: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let dx = dpdx(v.world);
    let dy = dpdy(v.world);
    let ux = dpdx(v.uv0);
    let uy = dpdy(v.uv0);
    let road = max(v.wet.x, 0.0);
    let kind = mix(mix(RELIEF_SURFACE.x * (1.0 - vegetation(surface)), RELIEF_SURFACE.y, min(2.0 * road, 1.0)),
        RELIEF_SURFACE.z, clamp(2.0 * road - 1.0, 0.0, 1.0));
    let size = vec2<f32>(textureDimensions(texture0));
    // The texture's texels a metre (the footprints' areas), and a pixel's longer span on the face, metres.
    let texels = sqrt(abs(ux.x * uy.y - ux.y * uy.x) * size.x * size.y / max(length(cross(dx, dy)), 1e-12));
    let pixel = max(length(dx), length(dy));
    if (kind <= 0.0 || texels <= 0.0) {
        return vec3<f32>(0.0);
    }
    let r1 = cross(dy, n);
    let r2 = cross(n, dx);
    let det = dot(dx, r1);
    // u's and v's gradients along the face, in texels a metre.
    let across = sign(det) / max(abs(det), 1e-12);
    let grad_u = (ux.x * r1 + uy.x * r2) * across * size.x;
    let grad_v = (ux.y * r1 + uy.y * r2) * across * size.y;
    var slope = vec3<f32>(0.0);
    for (var k = 0; k < 3; k++) {
        let wave = RELIEF_WAVES[k];
        let seen = 1.0 - smoothstep(0.25, 0.5, pixel / wave);
        if (seen <= 0.0) {
            continue;
        }
        // Half the wavelength in texels: the step, and the mip that spans it.
        let step = max(0.5 * wave * texels, 1.0);
        let level = log2(step);
        let du = vec2<f32>(step / size.x, 0.0);
        let dv = vec2<f32>(0.0, step / size.y);
        let hu = relief_height(v.uv0 + du, level) - relief_height(v.uv0 - du, level);
        let hv = relief_height(v.uv0 + dv, level) - relief_height(v.uv0 - dv, level);
        // The height `RELIEF_RATIO * wave` a doubling, over the two steps between the taps.
        slope += seen * RELIEF_RATIO * wave / (2.0 * step) * (hu * grad_u + hv * grad_v);
    }
    return slope * kind * min(1.0, RELIEF_SLOPE / max(length(slope), 1e-6));
}

// The road surfaces' material tiles (`crate::relief`: gravel, tarmac, snow; red and green the normal across x and z,
// blue the height), `RELIEF_TILE` metres a side, laid flat over the stage and mirrored from tile to tile, on the
// ground whose collision surface is theirs (`v.wet.x`: a loose road's, tarmac's, snow's) within `RELIEF_NEAR` metres.
// Each is `RELIEF_DEPTH` metres deep under the face. Within `RELIEF_SHIFT` metres the view's ray is followed down
// into the height (`RELIEF_STEPS` steps, the crossing between two found by their heights), so the stones hide the
// gaps behind them, and from there `RELIEF_SHADE_STEPS` steps toward the sun find how much of it the stones about
// hide (at most `RELIEF_REACH` metres off). The gaps take `RELIEF_CAVITY` less of the colour than the tops.
const RELIEF_GRAVEL: i32 = 0;
const RELIEF_TARMAC: i32 = 1;
const RELIEF_SNOW: i32 = 2;
const RELIEF_TILE: f32 = 2.0;
const RELIEF_DEPTH: vec3<f32> = vec3<f32>(0.03, 0.006, 0.04);
const RELIEF_NEAR: vec2<f32> = vec2<f32>(30.0, 60.0);
const RELIEF_SHIFT: vec2<f32> = vec2<f32>(10.0, 20.0);
const RELIEF_STEPS: i32 = 8;
const RELIEF_SHADE_STEPS: i32 = 4;
const RELIEF_REACH: f32 = 0.12;
const RELIEF_CAVITY: f32 = 0.3;

// A tile's slope across x and z (metres a metre, uphill) and, in z, its height at `q` tiles, with `q`'s screen
// gradients.
fn relief_tile(q: vec2<f32>, layer: i32, gx: vec2<f32>, gy: vec2<f32>) -> vec3<f32> {
    let m = 2.0 * fract(0.5 * q);
    let flip = select(vec2<f32>(-1.0), vec2<f32>(1.0), m < vec2<f32>(1.0));
    let t = textureSampleGrad(relief_tiles, texture_sampler, 1.0 - abs(1.0 - m), layer, gx, gy).xyz;
    let n = t.xy * 2.0 - 1.0;
    return vec3<f32>(-n * flip / sqrt(max(1.0 - dot(n, n), 0.05)), t.z);
}

struct Relief {
    // The normal the sun and the lamps light.
    normal: vec3<f32>,
    // The share of the sun the stones about let through, and the colour's scale (the gaps darker).
    sun: f32,
    colour: f32,
}

// `v`'s relief (`v.normal` its face's own side, any length); `surface` its colour. In uniform control flow.
fn relief(v: VertexOut, surface: vec3<f32>) -> Relief {
    let q0 = v.world.xz / RELIEF_TILE;
    let gx = dpdx(q0);
    let gy = dpdy(q0);
    var out = Relief(v.normal, 1.0, 1.0);
    let n = select(vec3<f32>(0.0, 1.0, 0.0), normalize(v.normal), dot(v.normal, v.normal) > 1e-8);
    var slope = relief_slope(v, surface, n);
    if (dot(v.normal, v.normal) < 1e-8) {
        return out;
    }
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
    share *= (1.0 - smoothstep(RELIEF_NEAR.x, RELIEF_NEAR.y, far)) * smoothstep(0.7, 0.9, n.y);
    if (share > 0.0) {
        let depth = RELIEF_DEPTH[layer] / RELIEF_TILE;
        let shifting = 1.0 - smoothstep(RELIEF_SHIFT.x, RELIEF_SHIFT.y, far);
        var q = q0;
        if (shifting > 0.0) {
            // Down the view's ray from the face (height 1) to the tile's floor.
            let view = normalize(frame.eye.xyz - v.world);
            let along = -view.xz / max(view.y, 0.2) * depth * shifting;
            var before = vec2<f32>(1.0, relief_tile(q0, layer, gx, gy).z);
            for (var i = 1; i <= RELIEF_STEPS; i++) {
                let ray = 1.0 - f32(i) / f32(RELIEF_STEPS);
                let height = relief_tile(q0 + along * (1.0 - ray), layer, gx, gy).z;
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
        if (shifting > 0.0 && to_sun.y > 0.01) {
            // Up the sun's ray from the point to the face's height: the most a stone stands over it.
            var reach = to_sun.xz / to_sun.y * depth * (1.0 - tile.z);
            reach *= min(1.0, RELIEF_REACH / RELIEF_TILE / max(length(reach), 1e-6));
            var over = 0.0;
            for (var i = 1; i <= RELIEF_SHADE_STEPS; i++) {
                let t = f32(i) / f32(RELIEF_SHADE_STEPS);
                over = max(over, (relief_tile(q + reach * t, layer, gx, gy).z - mix(tile.z, 1.0, t)) / t);
            }
            out.sun = 1.0 - share * shifting * clamp(4.0 * over, 0.0, 1.0);
        }
        slope += share * vec3<f32>(tile.x, 0.0, tile.y);
        out.colour = 1.0 + share * RELIEF_CAVITY * (tile.z - 0.5);
    }
    out.normal = normalize(n - slope);
    return out;
}
