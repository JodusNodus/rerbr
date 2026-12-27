// The froxel volume's light and integration passes (renderer addition, `volumetrics`, ours). After Wronski's
// "Volumetric Fog" (AC4, SIGGRAPH 2014): exponential depth slices over `VOLUME_NEAR`..`VOLUME_FAR`, lit per froxel
// and integrated front-to-back. `lamps.wgsl` gives the lamps' beams; the height fog's medium is the same atmosphere
// `height_fog.rs` uses. `VOLUME_*` mirror `volumetrics::grid` (`grid::the_range_matches_the_shader`).

const VOLUME_NEAR: f32 = 0.5;
const VOLUME_FAR: f32 = 800.0;
const VOLUME_SLICES: u32 = 64u;
// The screen tiles the dust is read through (`volumetrics::dust`, `TILES`, `TILE_BLOBS`).
const TILE_X: u32 = 16u;
const TILE_Y: u32 = 9u;
const TILE_BLOBS: u32 = 8u;
const MAX_BLOBS: u32 = 2048u;
// The Henyey-Greenstein asymmetries: the sun's forward lobe (the mist's `MIST_G`), the lamps' (the beams'
// `BEAM_FORWARD`), and the sky's ambient (isotropic).
const SUN_G: f32 = 0.6;
// The sun's share of the mist's light (`MIST_SUN` in `sky_lut.wgsl`, capped at `MIST_CAP` there): the lobe over the
// haze, so the near part meets the stage's analytic far part at the range with no seam.
const SUN_SHARE: f32 = 0.03;
const SUN_CAP: f32 = 4.0;
const LAMP_G: f32 = 0.3;
// The history's share of a settled froxel (the rest the new march): jittered slices average out in it.
const HISTORY_BLEND: f32 = 0.9;
// How far a reprojected froxel may fall outside the volume before its history is dropped.
const HISTORY_MARGIN: f32 = 0.05;

struct VolumeUniform {
    inverse_view_projection: mat4x4<f32>,
    previous_view_projection: mat4x4<f32>,
    eye: vec4<f32>,
    prev_eye: vec4<f32>,
    // The sunlight's travel, `w` how strongly it shows (0 at night, under an overcast sky, the sun still down).
    sun: vec4<f32>,
    // The sky's light, which the air and the dust scatter (`Params::ambient`).
    haze: vec4<f32>,
    // The height fog (`height_fog::uniform`): base density per metre, scale height, base height, relative density at the eye.
    fog: vec4<f32>,
    dust_colour: vec4<f32>,
    // The aerial table's own air (`skylight::air_extinction`): the layers' extinctions per km and their scale heights, km.
    air_extinction: vec4<f32>,
    air_height: vec4<f32>,
    // The eye's altitude in the table, km.
    eye_km: f32,
    dust_extinction: f32,
    shade: f32,
    // The fog's `MIST_SKY` share the ambient carries (the sun's lobe divides it back out).
    mist_sky: f32,
    // Each sun cascade's far distance, then the far layer's reach.
    splits: vec4<f32>,
    matrices: array<mat4x4<f32>, 4>,
    // The volumetric clouds' shadow map's parameters (zero without them).
    clouds: vec4<f32>,
    lamps: array<Lamp, 8>,
    lamp_matrix: mat4x4<f32>,
    street_light: vec4<f32>,
    street: array<vec4<f32>, 32>,
    // The grid's width, height and depth in froxels, and the range.
    grid: vec4<f32>,
    // The slice jitter of this frame (0 to 1), whether the history holds, the frame's index, unused.
    slice: vec4<f32>,
}

// The view distance, metres, of the middle of slice `i` with the frame's jitter (`grid::slice_depth`).
fn slice_depth(i: u32, jitter: f32) -> f32 {
    let t = (f32(i) + jitter) / f32(VOLUME_SLICES);
    return VOLUME_NEAR * pow(VOLUME_FAR / VOLUME_NEAR, t);
}

// The length of slice `i` along the view ray, metres (`grid::slice_span`).
fn slice_span(i: u32) -> f32 {
    let step = VOLUME_FAR / VOLUME_NEAR;
    let lo = VOLUME_NEAR * pow(step, f32(i) / f32(VOLUME_SLICES));
    let hi = VOLUME_NEAR * pow(step, f32(i + 1u) / f32(VOLUME_SLICES));
    return hi - lo;
}

// The lit map's depth coordinate of the slice coordinate `s` (0 to 1 over the slices): the map stacks the air's
// slices (`own` false) under the dust's and the lamps' (`own` true), each held to its own half so the filtering never
// blends the two. Both hold linear light; they stay apart because a sky pixel takes the second alone (`volume_march`
// in `post.wgsl`: the sky carries its own mist).
fn volume_half(s: f32, own: bool) -> f32 {
    let c = clamp(s * f32(VOLUME_SLICES), 0.5, f32(VOLUME_SLICES) - 0.5) / f32(VOLUME_SLICES);
    return 0.5 * (c + select(0.0, 1.0, own));
}

// The view ray through froxel `(x, y)`: from the eye along the unprojected direction.
fn froxel_ray(xy: vec2<f32>, grid_xy: vec2<f32>) -> vec3<f32> {
    let ndc = vec2<f32>(xy.x / grid_xy.x * 2.0 - 1.0, 1.0 - xy.y / grid_xy.y * 2.0);
    let world = v.inverse_view_projection * vec4<f32>(ndc, 0.5, 1.0);
    return normalize(world.xyz / world.w - v.eye.xyz);
}

// The height fog's density at `world`, per metre: the same medium `height_fog_cover_at` integrates.
fn fog_density(world: vec3<f32>) -> f32 {
    let over = max(world.y - v.fog.z, 0.0) / max(v.fog.y, 1e-3);
    return v.fog.x * exp(-over);
}

// The aerial table's own air at `world`, per metre (`medium` in `skylight.wgsl`, the channel mean): the clear air's
// extinction, the same the table's transmittance integrates, at the altitude the table's ray would be at.
fn table_air(world: vec3<f32>) -> f32 {
    let km = max(v.eye_km + (world.y - v.eye.y) * 0.001, 0.0);
    let layers = v.air_extinction.xyz * exp(-km / max(v.air_height.xyz, vec3<f32>(1e-3)));
    return (layers.x + layers.y + layers.z) * 0.001;
}

// A blob's fade at `age` of `life` seconds (`dust::DustTrail::fade`).
fn dust_fade(age: f32, life: f32) -> f32 {
    return clamp(age / 4.0, 0.0, 1.0) * clamp((life - age) / (0.4 * life), 0.0, 1.0);
}

// A fresh blob's radius, metres (`dust::RADIUS`; `the_trail_dilutes_as_it_grows` holds the pairing).
const DUST_R0: f32 = 0.6;
// Where the summed blobs' density soft-caps (`dust::CAPPED`; `capped_like_the_shader` holds the pairing).
const DUST_CAP: f32 = 0.3;

// The dust's density at `world`, per metre: the tile's blobs as smooth ellipsoids times their fade, scaled by the
// dust's extinction.
fn dust_at(world: vec3<f32>, tile: u32) -> f32 {
    var density = 0.0;
    let count = tile_data[tile];
    for (var k = 0u; k < TILE_BLOBS; k++) {
        if (k >= count) {
            break;
        }
        let n = tile_data[TILE_X * TILE_Y + tile * TILE_BLOBS + k];
        if (n >= MAX_BLOBS) {
            continue;
        }
        let centre = blob_attrs[2u * n].xyz;
        let radius = max(blob_attrs[2u * n].w, 1e-3);
        let d2 = dot(world - centre, world - centre) / (radius * radius);
        if (d2 >= 1.0) {
            continue;
        }
        let fall = 1.0 - d2;
        let fade = dust_fade(blob_attrs[2u * n + 1u].x, max(blob_attrs[2u * n + 1u].y, 1e-3));
        // The blob keeps its dust as it grows: the peak thins with the volume (`dust::density_at`).
        let thin = DUST_R0 / radius;
        density += fall * fall * fade * thin * thin * thin;
    }
    // Overlapping blobs shadow each other: the sum soft-caps (`dust::CAPPED`), so the eight the tile keeps do
    // not stack eight deep where the trail is densest.
    return DUST_CAP * (1.0 - exp(-density / DUST_CAP)) * v.dust_extinction;
}

// The sky tables' coordinates of a stage-space view direction: the azimuth from the sun's, and the elevation
// squeezed toward the horizon where the sky changes fastest (`sky_table_uv` in `sky_lut.wgsl`).
fn table_uv(dir: vec3<f32>) -> vec2<f32> {
    let to_sun = -v.sun.xyz;
    let flat_sun = normalize(to_sun.xz + vec2<f32>(1e-6, 0.0));
    let flat = normalize(dir.xz + vec2<f32>(1e-6, 0.0));
    let azimuth = acos(clamp(dot(flat, flat_sun), -1.0, 1.0));
    let elevation = asin(clamp(dir.y, -1.0, 1.0));
    return vec2<f32>(azimuth / 3.14159265, 0.5 + 0.5 * sign(elevation) * sqrt(abs(elevation) / (0.5 * 3.14159265)));
}

// The haze's colour along `dir`, linear (`sky_table_light` in `sky_lut.wgsl`): what the analytic fog scatters at
// the pixel this froxel shades, so the march starts from the same light, at the elevation `haze_colour` takes it
// (`shader.wgsl`: the sky just over the horizon, never below it; the table's lower half is the ground's light, and
// read there the fog turned cold blue under the horizon with a hard seam along it). The analytic haze adds its own
// forward lobe over this; the march's shadowed sun lobe stands in for both.
fn haze_table(dir: vec3<f32>) -> vec3<f32> {
    let level = normalize(vec3<f32>(dir.x, clamp(dir.y, 0.02, 0.3), dir.z));
    return textureSampleLevel(sky_shown_table, linear_sampler, table_uv(level), 0.0).rgb;
}

// The aerial table's reach, km (`SKY_AERIAL_REACH` in `sky_lut.wgsl`), and the nearest distance read from it,
// metres: nearer, its cover is too thin to divide its colour by (the colour is flat in distance: reading it from 3 m,
// 50 m or 500 m on moves the golden windscreen by 0.2 at most).
const AERIAL_REACH: f32 = 12.0;
const AERIAL_MIN: f32 = 50.0;

// The clear air's haze colour (linear) along `dir` at `distance` metres (`sky_aerial` in `sky_lut.wgsl`): the light
// the analytic height fog mixes under a clear sky (`fogged` lights the mist with the aerial haze's colour there, the
// sky's table only under a fog volume).
fn haze_aerial(dir: vec3<f32>, distance: f32, shadow: f32) -> vec3<f32> {
    let w = sqrt(clamp(distance * 0.001 / AERIAL_REACH, 0.0, 1.0));
    let uvw = vec3<f32>(table_uv(dir), w);
    let a = textureSampleLevel(sky_aerial_table, linear_sampler, uvw, 0.0);
    // Both paths have the same extinction. Only the single scattering of direct sunlight
    // disappears behind an occluder. Multiple scattering and moonlight still light the air.
    var light = a.rgb;
    if (shadow > 0.0) {
        let shade = textureSampleLevel(sky_aerial_shade, linear_sampler, uvw, 0.0);
        light = mix(light, shade.rgb, shadow);
    }
    return light / max(1.0 - a.a, 1e-3);
}

// Henyey-Greenstein's phase at `mu` (the cosine of the scattering angle) with asymmetry `g`.
fn phase(mu: f32, g: f32) -> f32 {
    let b = 1.0 + g * g - 2.0 * g * mu;
    return (1.0 - g * g) / (b * sqrt(max(b, 1e-6)));
}

// How much of the sun reaches `world` (1 lit, 0 shaded): the cascades as `air_sun_seen` takes them, past them the far
// layer to its reach (1 past it or without them), times what the volumetric clouds let through.
fn sun_seen(world: vec3<f32>) -> f32 {
    let to_sun = -v.sun.xyz;
    var shade = 1.0;
    if (to_sun.y > 0.05) {
        shade = 1.0 - cloud_shadow(world, to_sun);
    }
    if (v.shade == 0.0) {
        return shade;
    }
    let reach = distance(world, v.eye.xyz);
    var cascade = 0;
    if (reach > v.splits.x) {
        cascade = 1;
    }
    if (reach > v.splits.y) {
        cascade = 2;
    }
    var bias = 0.002;
    if (reach > v.splits.z) {
        cascade = 3;
        bias = 0.0005;
    }
    if (reach > v.splits.w) {
        return shade;
    }
    let clip = v.matrices[cascade] * vec4<f32>(world, 1.0);
    let uv = vec2<f32>(clip.x * 0.5 + 0.5, 0.5 - clip.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
        return shade;
    }
    let lit = textureSampleCompareLevel(sun_map, sun_sampler, uv, cascade, clip.z - bias);
    return lit * shade;
}

// How much of the sun a cloud takes at `world` (`volume_shadow` in `volume_shadow.wgsl`, inlined so this module
// stays free of the frame's bind groups).
fn cloud_shadow(world: vec3<f32>, to_sun: vec3<f32>) -> f32 {
    if (v.clouds.z <= 0.0) {
        return 0.0;
    }
    let xz = world.xz + to_sun.xz / to_sun.y * (v.clouds.w - world.y);
    let uv = (xz - v.clouds.xy) / v.clouds.z;
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
        return 0.0;
    }
    return textureSampleLevel(cloud_map, linear_sampler, uv, 0.0).r;
}

// The headlights' shadow over `world` (`lamp_shaft` in `lamps.wgsl`): 1 unshadowed.
fn lamp_seen(world: vec3<f32>) -> f32 {
    let at = lamp_project(v.lamp_matrix, world);
    if (at.w == 0.0) {
        return 1.0;
    }
    return textureSampleCompareLevel(sun_map, sun_sampler, at.xy, LAMP_LAYER, at.z - LAMP_BIAS);
}

// The rear lamps' light in the air (`lamps_at` in `effects.wgsl`): unshadowed, as if from a metre away at the
// least, at a share of their light, so that the dust right behind the car does not take the tail lamps as a blot.
const AIR_NEAR: f32 = 1.0;
// How far the headlights' beams light the air, metres (their pools and shafts stay near them, out of the sky).
const BEAM_REACH: f32 = 40.0;
// No tail-lamp halo in the air: even a 12 m one blooms red onto the whole sky (the tail lamps' emissive and
// bloom carry their glow, as off does).
const AIR_REAR: f32 = 0.0;
const AIR_REAR_KNEE: f32 = 0.003;
// How far the tail lamps' halo reaches, metres (their unshadowed red stays near them, out of the sky).
const REAR_REACH: f32 = 12.0;
// The share of a stage lamp's track-light that lights the air (floodlights, not beams): bright in their pools,
// thin over the far columns (unshared, the whole night city hazed).
const STREET_GLOW_SHARE: f32 = 0.0005;

// The lamps' scattered light at `world` (linear), per unit of `extinction`: the car's lamps as `lamps_at` lights the
// dust (shadowed headlights, unshadowed tail lamps with the soft knee), and the nearest stage lamps as its street part.
// The headlights' light is dimmed by the medium on its way from the lamp, and over the air (`air` of `extinction`)
// scatters as the beams' pass scatters it (`BEAM_AIR`; at full the night fog was a flat grey wall); the dust keeps its
// whole light. By day both are dark (their uniforms carry the dusk's share), so the lamps cost a loop but change nothing.
fn lamp_light(world: vec3<f32>, ray: vec3<f32>, air: f32, extinction: f32) -> vec3<f32> {
    let beam_share = mix(1.0, BEAM_AIR, air / max(extinction, 1e-6));
    var sum = vec3<f32>(0.0);
    var rear = vec3<f32>(0.0);
    for (var i = 0; i < 8; i++) {
        let lamp = v.lamps[i];
        if (lamp.position.w == 0.0) {
            continue;
        }
        if (lamp.forward.w != 0.0) {
            let travel = normalize(world - lamp.position.xyz);
            let far = distance(world, lamp.position.xyz);
            let reach = 1.0 - smoothstep(BEAM_REACH * 0.5, BEAM_REACH, far);
            sum += lamp_toward(lamp, world) * lamp_seen(world) * phase(dot(ray, travel), LAMP_G) * reach
                * exp(-extinction * far) * beam_share;
        } else {
            let d2 = dot(lamp.position.xyz - world, lamp.position.xyz - world);
            let near = 1.0 - smoothstep(REAR_REACH * REAR_REACH * 0.25, REAR_REACH * REAR_REACH, d2);
            rear += lamp_toward(lamp, world) * (d2 + 0.25) / (d2 + AIR_NEAR) * AIR_REAR * near;
        }
    }
    // The stage's lamps (the nearest `AIR_STREET`, `street_lamp` in `lamps.wgsl`).
    var street = 0.0;
    for (var i = 0; i < 16; i++) {
        let lamp = v.street[2 * i];
        if (lamp.w == 0.0) {
            break;
        }
        let to = lamp.xyz - world;
        let travel = to * inverseSqrt(max(dot(to, to), 1e-6));
        street += street_lamp(lamp, v.street[2 * i + 1].xyz, world, distance(lamp.xyz, v.eye.xyz), v.street_light.w)
            * phase(dot(ray, travel), LAMP_G);
    }
    // The stage's lamps are floodlights, not beams: a fraction of their track-light lights the air (else the
    // whole night city hazes), bright still in their pools, where the knee keeps them.
    sum += v.street_light.rgb * street * STREET_GLOW_SHARE;
    return lamp_glow(sum) + AIR_KNEE * rear / (AIR_KNEE + rear);
}

@group(0) @binding(0) var<uniform> v: VolumeUniform;
@group(0) @binding(1) var<storage, read> tile_data: array<u32>;
@group(0) @binding(2) var<storage, read> blob_attrs: array<vec4<f32>>;
@group(0) @binding(3) var history_map: texture_3d<f32>;
@group(0) @binding(4) var linear_sampler: sampler;
@group(0) @binding(5) var lit_map: texture_storage_3d<rgba16float, write>;
@group(0) @binding(6) var cloud_map: texture_2d<f32>;
@group(0) @binding(7) var sun_map: texture_depth_2d_array;
@group(0) @binding(8) var sun_sampler: sampler_comparison;
// The sky's shown table (`skylight`, `sky_table_light` in `sky_lut.wgsl`): the haze's linear colour along each
// direction, the same texels the analytic fog scatters, so the volume scatters the same light per froxel instead
// of the fitted uniform (`v.haze`, kept where the tables hold no day sky).
@group(0) @binding(9) var sky_shown_table: texture_2d<f32>;
@group(0) @binding(10) var sky_aerial_table: texture_3d<f32>;
@group(0) @binding(11) var sky_aerial_shade: texture_3d<f32>;

// `c` as the lit map keeps it: within a half float, and 0 where it is not a finite number (by its bits: compilers may
// drop `x != x`). The map is the next frame's history, where one froxel's NaN stayed and the filtering spread it over
// the whole view (black, issue 38).
fn kept(c: vec4<f32>) -> vec4<f32> {
    let exponent = vec4<u32>(0x7f800000u);
    return min(select(c, vec4<f32>(0.0), (bitcast<vec4<u32>>(c) & exponent) == exponent), vec4<f32>(65504.0));
}

// Lights one froxel: the height fog's medium and the dust in it, by the sun through its shadows, the sky's ambient
// and the lamps, blended with the reprojected history against the jittered slices' banding.
@compute @workgroup_size(4, 4, 4)
fn cs_light(@builtin(global_invocation_id) id: vec3<u32>) {
    let nx = u32(v.grid.x);
    let ny = u32(v.grid.y);
    if (any(id >= vec3<u32>(nx, ny, VOLUME_SLICES))) {
        return;
    }
    let depth = slice_depth(id.z, v.slice.x);
    let ray = froxel_ray(vec2<f32>(f32(id.x) + 0.5, f32(id.y) + 0.5), vec2<f32>(f32(nx), f32(ny)));
    let world = v.eye.xyz + ray * depth;
    let col = min(id.x / max(nx / TILE_X, 1u), TILE_X - 1u);
    let row = min(id.y / max(ny / TILE_Y, 1u), TILE_Y - 1u);
    // The medium's extinction per metre: the aerial table's own air or the height fog's where it is thicker (the
    // clear air is one medium with the table's haze past the range), and the dust in it.
    let fog_air = fog_density(world);
    let table = table_air(world);
    let air = max(fog_air, table);
    // The share of the air that is the mist: what is thicker than the table's own air.
    let mist = clamp(1.0 - table / max(fog_air, 1e-9), 0.0, 1.0);
    let dust = dust_at(world, row * TILE_X + col);
    let extinction = air + dust;
    // The in-scatter per metre (the lobe over the mist's, as `height_fog_light`): the haze's light over the air,
    // with the shadowed sun's lobe over it, tinted by the road's colour over the dust, and the lamps over the whole.
    let mu = dot(ray, -v.sun.xyz);
    let sun_phase = min(phase(mu, SUN_G), SUN_CAP);
    let seen = select(0.0, sun_seen(world), v.sun.w > 0.0);
    // The sky's light the air scatters, with the shadowed sun's lobe over it. Where the tables hold the day's sky
    // (`v.haze.w`) it is the haze's linear colour along this froxel's ray (under a clear sky the aerial haze's at
    // its depth, under a fog volume the sky's table, as `fogged` lights the mist): all of it and no more where the air
    // is the table's own, whose light holds the sun's already, the mist's share with its sun lobe (`height_fog_light`)
    // where it is the height fog's; else the fitted uniform (`v.haze.rgb`), which already carries the
    // mist's share while the lobe scatters the whole horizon's light. The dust's scatter rides its extinction, as its transmittance does: raw
    // density is not per metre.
    let lobe = v.sun.w * seen * SUN_SHARE * sun_phase;
    // The shares were set on the display colour (`display_gain` in `shader.wgsl`): the mist keeps the colour it showed.
    let mist_gain = pow(v.mist_sky + lobe, 2.2);
    var table_sky: vec3<f32>;
    if (v.mist_sky < 0.99) {
        table_sky = haze_aerial(ray, max(depth, AERIAL_MIN), v.sun.w * (1.0 - seen)) * mix(1.0, mist_gain, mist);
    } else {
        table_sky = haze_table(ray) * mist_gain;
    }
    if (v.mist_sky == 1.0 && v.haze.w > 0.5) {
        table_sky = fog_light(table_sky, v.haze.rgb, v.fog, -v.sun.y);
    }
    let whole = v.haze.rgb / max(v.mist_sky, 1e-3);
    let air_sun = whole * lobe;
    let fitted_sky = air_sun + whole * mix(1.0, v.mist_sky, mist);
    let sky = select(fitted_sky, table_sky, v.haze.w > 0.5);
    // The air's in-scatter, linear (its colour times its density): the composite takes `scene * transmittance + light`
    // (`fs_pre_fog` in `post.wgsl`), as `fogged` takes the height fog. The dust and the lamps are the volume's own.
    var air_lit = vec4<f32>(max(sky, vec3<f32>(0.0)) * air, extinction);
    let own = sky * v.dust_colour.rgb * dust * v.dust_extinction + lamp_light(world, ray, air, extinction) * extinction;
    var own_lit = vec4<f32>(own, 0.0);
    // The history, reprojected: the froxel's world point through last frame's view, at its slices.
    if (v.slice.y > 0.5) {
        let prev = v.previous_view_projection * vec4<f32>(world, 1.0);
        let ndc = prev.xyz / max(prev.w, 1e-6);
        if (prev.w > 0.0 && all(abs(ndc.xy) < vec2<f32>(1.0 + HISTORY_MARGIN)) && abs(ndc.z) < 1.0) {
            let prev_depth = distance(world, v.prev_eye.xyz);
            let span = log(VOLUME_FAR / VOLUME_NEAR);
            let back = v.slice.z - 1.0;
            let prev_jitter = (back - floor(back / 8.0) * 8.0) / 8.0;
            let s = log(max(prev_depth, VOLUME_NEAR) / VOLUME_NEAR) / span * f32(VOLUME_SLICES) - prev_jitter;
            let uvw = vec3<f32>(ndc.x * 0.5 + 0.5, 1.0 - (ndc.y * 0.5 + 0.5), (s + 0.5) / f32(VOLUME_SLICES));
            if (all(uvw > vec3<f32>(0.0)) && all(uvw < vec3<f32>(1.0))) {
                let air_at = vec3<f32>(uvw.xy, volume_half(uvw.z, false));
                let own_at = vec3<f32>(uvw.xy, volume_half(uvw.z, true));
                air_lit = mix(air_lit, textureSampleLevel(history_map, linear_sampler, air_at, 0.0), HISTORY_BLEND);
                own_lit = mix(own_lit, textureSampleLevel(history_map, linear_sampler, own_at, 0.0), HISTORY_BLEND);
            }
        }
    }
    textureStore(lit_map, id, kept(air_lit));
    textureStore(lit_map, vec3<u32>(id.xy, id.z + VOLUME_SLICES), kept(own_lit));
}

// The composite and the soft particles integrate these lit froxels front-to-back themselves, each to its own
// pixel's depth (`volume_march` in `post.wgsl`, `volume_march` in `particles.wgsl`): one map serves every depth,
// so there is no column-integrated map and no integrate pass.
