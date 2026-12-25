// HDR post pass (renderer addition, `post.rs`; not the game's look). The scene arrives as linear colour in a float
// target (`graded` in `shader.wgsl`). A glare chain halves it (`fs_glare_first`, `fs_glare_down`, the 13-tap filter of
// Jimenez 2014, each level weighted by a camera's diffraction) and adds the levels back up (`fs_glare_up`, a 3x3 tent);
// `cs_histogram` bins the scene's light and `cs_meter` sets the exposure from the histogram, eased over time as an eye
// adapts; `fs_composite` adds the glare, exposes, and applies the tone mapping (`tone_curve`; sharpening first
// under TAA, `sharpened`).

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(1) @binding(0) var bloom: texture_2d<f32>;

struct Exposure {
    // The exposure the composite applies.
    value: f32,
    // The luminance the eye is adapted to, cd/m2, eased as the exposure.
    adapting: f32,
    // The frame's terms of `adapting`, which `cs_meter` works out once for the composite's pixels: the rods' white
    // (`rod_vision`) and the glare's levels' weights summed (`glare_weight`).
    white: f32,
    spread: vec3<f32>,
}

// `cs_meter`'s settings (`post::Meter`).
struct Meter {
    // Seconds since the last frame's metering; 0 to set the exposure outright (the first frame, a jump in time).
    step: f32,
    snap: f32,
    // In the in-car view the depth (reversed) nearer than which the frame is the cabin; 0 outside the car.
    cabin_depth: f32,
    // The renderer's units per cd/m2 (`post::Conditions::pre_exposure`).
    pre_exposure: f32,
    // The weather's grade (`post::Conditions`): `x` the metered exposure's scale, `y` the saturation's; `z` the
    // sharpening (`sharpened`); `w` an HDR display's headroom (`HDR`).
    grade: vec4<f32>,
    // `x`: the EV100 the scene is taken as metered at (`post::Post::fixed_ev`, for comparisons); 0 metered; `y` in the
    // in-car view the depth (reversed) nearer than which a pixel is the car's (`post::CAR_REACH`); `z` the overcast
    // day's exposure offset, stops (`post::cloud_stops`), which holds where the sunny one (`to_sun.w`) is less.
    // `w` is the sine of the solar elevation, -1 at night.
    fixed: vec4<f32>,
    // What tells the share of the view the sun lights (`post::Sunlit`): the view's inverse, the clouds' shadow map's
    // parameters (`volume_shadow`; zero without the map), the way to the sun and, in `w`, the sunny day's exposure
    // offset, stops (`SUN_EXPOSURE` times the day's sun share), which `cs_meter` takes times that share.
    inverse: mat4x4<f32>,
    clouds: vec4<f32>,
    to_sun: vec4<f32>,
    // The view's eye in stage space (only read with the volume, for the march to the frame's depth); `w` how dark the
    // picture is made over a cut, 0 to 1 (`Post::shade`).
    eye: vec4<f32>,
}

@group(1) @binding(1) var<storage, read> exposure: Exposure;
// The frame's depth (reversed).
@group(1) @binding(3) var composite_depth: texture_depth_2d;
// A stage's colour look-up table (`[ReRbrAir]` `grade`, `Atmosphere::grade`), 32 green x 16 red x 16 blue nodes
// (`graded`); one white node, never read, without it.
@group(1) @binding(5) var grade_lut: texture_3d<f32>;
// Whether the stage has a look-up table: a pipeline override, so the composite without one is built as before.
override GRADE: bool = false;
// What `viewer --debug-view` passes through (`renderer::DebugView`, `cabin_debug` in `cabin.wgsl`): 0 the shaded
// scene, else the cabin's debug grey, already in display grey. A pipeline override, so the composite without it is
// built as before.
override DEBUG_VIEW: u32 = 0u;
// An HDR display (`hdr_output::choose`, `viewer --hdr`): the target takes extended-range sRGB, 1 for the display's
// SDR white and above it up to its headroom (`Meter::headroom`, `grade.w`), which the tone curve's peak rises to
// (`display`). A pipeline override, so the composite for an SDR display is built as before.
override HDR: bool = false;

// `cs_histogram`'s and `cs_meter`'s, with the scene in `source`. `cs_meter` empties the histogram for the next frame.
// `meter` is the composite's too.
@group(1) @binding(2) var meter_depth: texture_depth_2d;
@group(1) @binding(3) var<storage, read_write> meter_exposure: Exposure;
@group(1) @binding(4) var<uniform> meter: Meter;
@group(1) @binding(5) var<storage, read_write> meter_histogram: array<atomic<u32>, METER_SLOTS>;
// The volumetric clouds' shadow map (`renderer::cloud_volume`), for the sunlit share of the view (`cs_histogram`).
@group(1) @binding(6) var meter_clouds: texture_2d<f32>;
// The froxel volume's lit froxels (`volumetrics`, ours), which the composite marches front-to-back to the frame's
// depth here (`volume_march`).
@group(1) @binding(7) var volume_lit: texture_3d<f32>;

// The glare chain's levels (`post::LEVELS`); `fs_glare_up` sums them.
const LEVELS: f32 = 6.0;
// The metering (`cs_histogram`, `cs_meter`): the scene's luminance (cd/m2, its light over the pre-exposure) on a grid
// of `METER_GRID` points binned by its log2 in `BINS` bins from `EV_LOW` over `EV_SPAN` stops (starlit ground to the
// sunlit sky); the mean of the bins between the `PERCENTILES` (the darkest shadows and the
// brightest highlights dropped) is the frame's light, each point counting `WEIGHT`, the sky's `SKY_WEIGHT` of it (ours,
// 2026-11-20: as a camera's matrix metering, the ground is exposed, not the sky; counted in full, a third of the frame
// in broken cloud put Joux Verte's ground at 17 of 255 against the CSP shot's 68, and the exposure swung with the view's
// pitch). The ground's points also count how much of them the clouds leave sunlit (`SUNLIT`, `cs_meter`).
// From the cockpit by day, meter the scene beyond the bonnet. The cabin shares that exposure
// without the colour of the dash or the width of the windscreen setting it.
const METER_GRID: vec2<u32> = vec2<u32>(128u, 64u);
const BINS: u32 = 128u;
// The histogram's bins, then the ground's points and their sunlit share, in `SUNLIT`ths.
const METER_SLOTS: u32 = BINS + 2u;
const SUNLIT: f32 = 255.0;
const EV_LOW: f32 = -14.0;
const EV_SPAN: f32 = 32.0;
const PERCENTILES: vec2<f32> = vec2<f32>(0.1, 0.9);
const WEIGHT: u32 = 2u;
// At night the headlight beam fills much of the windscreen. Preserve the 5:1 outside-to-cabin
// weighting so the far road stays visible. Fade the car out of the meter through dawn.
// Scale both weights for a smooth transition with integer histogram counts.
const OUTSIDE_WEIGHT: u32 = 5u * 64u;
// The sky's points' weight against the ground's, in quarters.
const SKY_WEIGHT: u32 = 1u;
// The exposure, as Unreal's and BeamNG's auto exposure: the metered light, back in luminance (over the pre-exposure),
// as EV100 (ISO 100, the calibration constant `CALIBRATION`), held within `EV100_RANGE`, is exposed to `KEY`, middle
// grey before the tone curve's scale (`TONE_SCALE`), shifted by the exposure compensation curve (`compensation`). The curve is
// Krawczyk, Myszkowski and Seidel's (2005) key value against the adapting luminance, relative to a sunny scene's
// (EV100 15): dim scenes are drawn darker, as a dim scene looks darker to the adapted eye (twilight 1 to 3 EV down, a
// moonlit night about 4.5). `KEY` 0.3681 is where GT7's curve shows middle grey at 0.415 of white, as AgX, the curve
// before it, showed a sunny scene's (2026-11-05; GT's own convention, 0.18, draws the mid-tones about 1.3 stops darker).
const KEY: f32 = 0.3681;
const CALIBRATION: f32 = 12.5;
const EV100_RANGE: vec2<f32> = vec2<f32>(-8.0, 18.0);
const SUNNY_LUMINANCE: f32 = 4096.0;
// Rod vision in the mesopic range: Cao, Pokorny, Smith and Zele's (2008) model of the rods' signal added to the cones'
// opponent channels, as Kirk and O'Brien (2011) tone map with it and Filament and Ghost of Tsushima (Patry 2021) apply
// it. `LMSR` takes linear Rec.709 light to the L, M and S cones' and the rods' responses (each receptor's curve over
// D65 and the Rec.709 primaries' reflectance spectra); `CONE_MAX` is the cones' maximal sensitivity (Cao et al.,
// Table 1); `ROD_INPUT` the rods' input strength to each (Kirk and O'Brien's k1, k1, k2); `ROD_SHIFT` the rods' signal
// through the KC pathway's opponent channels (scale 45, static saturation 10, surround 0.6, white ratio 0.139, L
// weight 0.6189) back to RGB. `ROD_RETINA` takes cd/m2 to the model's units: Filament's 380 (Patry's +11.4 EV) over
// exposed light, which at a moonlit night's exposure (EV100 about -3.5) is about 3000 over cd/m2.
const LMSR: mat4x3<f32> = mat4x3<f32>(
    vec3<f32>(7.696847, 18.424824, 2.068096),
    vec3<f32>(2.431137, 18.697937, 3.012463),
    vec3<f32>(0.289117, 1.401833, 13.792292),
    vec3<f32>(0.466386, 15.564362, 10.059963),
);
const CONE_MAX: vec3<f32> = vec3<f32>(0.63721, 0.39242, 1.6064);
const ROD_INPUT: vec3<f32> = vec3<f32>(0.2, 0.2, 0.3);
const ROD_SHIFT: mat3x3<f32> = mat3x3<f32>(
    vec3<f32>(0.319458, 0.058098, 0.659214),
    vec3<f32>(-0.342068, 0.239183, 0.654598),
    vec3<f32>(0.010507, -0.011333, 0.061863),
);
const ROD_RETINA: f32 = 3000.0;
// The share of the rods' shift applied (Filament's `nightAdaptation`, 0 to 1, off by default there). In full the
// shift grows as the light falls: moonlit grey at 0.001 cd/m2 came out saturation 0.79 blue, the night Gabiria chase's
// dark ground violet (dark pixels' saturation 0.75; 0.57 at half, 0.35 without, which leaves the moon's warm colour).
const ROD_STRENGTH: f32 = 0.5;
// Local exposure (`fs_composite`; as Unreal's local exposure lowers the highlights' contrast): the eye adapts to each
// part of what it sees, a single exposure cannot, and the lamps' beam on the road at night is several stops over the
// dark the meter exposes for. Where the frame's broad light, the glare chain's sum of blurs, is exposed more than
// `LOCAL_FROM` stops over `KEY`, `LOCAL_GIVE` of the excess is taken off the exposure there; the detail within it stays.
// A sunny day's sky seldom reaches it, an overcast day's does. 0.8 since 2026-11-16 (0.6 before): the night beam's patch and the low sun's sky
// clipped less (Gabiria night chase 3.5 to 2.3% of the frame, Comb I golden 12 to 3%), the frames' means within 3 levels.
// From 2.5 stops by day since 2026-12-05 (2 before): at 2 it began under a white surface's light (white paint, a road's
// lines and an overcast sky sit 2.5 to 3.5 stops over the metered ground) and greyed it (a white Delta's roof under
// an overcast sky 228 of 255, 239 at 2.5, 243 at 3); at 3 the view out of a cabin clipped (621 overcast cockpit: 0.1,
// 0.7 and 2.9% of the frame at 2, 2.5 and 3) and sunlit snow too (Vargasen: 0.3, 0.6, 1.5%).
// The broad light counts at a pixel no more than `LOCAL_OWN` stops over the pixel's own light (ours, 2026-12-05): a
// blur knows no edges, so the dark beside a bright thing was exposed down with it (the asphalt along a white line, a
// white car's glass and trim, the trees before an overcast sky: a dark halo).
const LOCAL_FROM: f32 = 2.5;
const LOCAL_GIVE: f32 = 0.8;
const LOCAL_OWN: f32 = 1.0;
// Against the night's headlights (ours, 2026-11-19): with the adapting light's EV100 under `LOCAL_NIGHT.x` the local
// exposure starts at 1 stop and takes 0.9 of the excess, fading to the day's values by `LOCAL_NIGHT.y`. At the day's
// values the beam's white wall hid the road (Luceram rain and Sardian cockpits, 3.5 and 6.8 % of the windscreen
// clipped; 0.3 and 2.5 % now), but the same values dimmed the golden hour's sky and glow (RMSE 8-10 % on four shots).
const LOCAL_NIGHT: vec2<f32> = vec2<f32>(6.0, 10.0);
const LOCAL_NIGHT_FROM: f32 = 1.0;
const LOCAL_NIGHT_GIVE: f32 = 0.9;
// The shadows' side (ours, 2026-12-22): where the broad light is more than `SHADOW_FROM` stops under `KEY`,
// `SHADOW_GIVE` of the deficit is given back to the exposure there, at most `SHADOW_MOST` stops, as the eye adapts to
// a dark region it looks into. By day only, fading out with `LOCAL_NIGHT` (the night keeps its dark). Here the broad
// light counts at a pixel within `LOCAL_OWN` stops of the pixel's own light either way, so a bright pixel beside a
// dark region (the view out past a pillar) is not lifted with it. Without it a cockpit by day lay 23 to 55 % at
// luma 4 of 255 or under (the cabin 5 to 7 stops under the road), its light and shade unseen.
const SHADOW_FROM: f32 = 3.0;
const SHADOW_GIVE: f32 = 0.7;
const SHADOW_MOST: f32 = 3.0;
// The glare (after Gran Turismo 7, SIGGRAPH 2025 Physically Based Shading course; until 2026-11-05 an even blur of 6%
// of the frame): the frame's light spread by a camera's diffraction, the Airy pattern of a round aperture, whose light
// beyond a radius r is J0(x)^2 + J1(x)^2 with x = pi r / (lambda N), about 2 / (pi x) past the first ring. The glare
// chain's level j takes the light between `GLARE_EDGE` of its texels and half that (1.5 and 3 pixels for the first,
// doubling each level), so its weight halves from level to level (`glare_weight`; least squares of the edge against the
// pattern's light outside 1 to 120 pixels, through the chain's own blurs: 27% rms in log, the outer levels short of the
// pattern's far tail). The radii are on a full-frame camera's 24 mm high frame (`GLARE_SENSOR`), the wavelengths the
// Rec.709 primaries' dominant ones (`GLARE_WAVELENGTH`: the red glare reaches further, the dispersion), and the
// F-number the aperture a camera at 1/125 s and ISO 100 takes for the adapting luminance's EV100 (`GLARE_SHUTTER`, the
// sunny 16 rule: f/16 in sun), within `GLARE_APERTURE`: the light spread grows with the F-number, so a bright scene
// glares and a dim one hardly does. At 1920x1080 it spreads 5.4% of the light in sun (f/16), 0.5% at f/1.4 (dusk and
// night): the light sources at their real luminances (`lamp_shown`, `sun_disc` in `shader.wgsl`) glare at night, where
// the even blur spread 6% of them into a red fog over the frame. GT7 spreads only the light past the display's white:
// with the game's lamps and low sun a few stops over it (and the chain's clamp at 32), that glare did not show, even 16
// times as strong.
const GLARE_EDGE: f32 = 1.5;
const GLARE_SENSOR: f32 = 24.0;
const GLARE_WAVELENGTH: vec3<f32> = vec3<f32>(611.0e-6, 549.0e-6, 464.0e-6);
const GLARE_SHUTTER: f32 = 1.0 / 125.0;
const GLARE_APERTURE: vec2<f32> = vec2<f32>(1.4, 22.0);
const PI: f32 = 3.14159265;
// The glare chain: the most a tap reads, renderer units (`LIGHT_CAP` in `shader.wgsl`, the most a light source is drawn
// at; only against a stray infinity). The local exposure's broad light takes the frame's light at most
// `BROAD_OVER_WHITE` times the display's white, exposed (`GLARE_WHITE`, where the GT7 curve before reached white, 3.3
// stops over `KEY`; kept): with the light sources' full light the local exposure darkened all about them (the car's rear and the glare
// under its tail lamps), and at white the night beam on the road burnt out (45O chase 23:00: 3.7% of the frame clipped,
// 2.4% at 8).
const CHAIN_CAP: f32 = 30000.0;
const GLARE_WHITE: f32 = 3.65;
const BROAD_OVER_WHITE: f32 = 8.0;
// In the in-car view the car's own pixels are left out of the broad light as the sun's height goes from `CAR_SUN.x` to
// `.y` (by day; at night its lamps' light on the dash and bonnet stays).
const CAR_SUN: vec2<f32> = vec2<f32>(0.1, 0.3);
// How fast the exposure follows the frame, per second: faster down into a bright frame than up into a dark one.
const ADAPT_SPEED: vec2<f32> = vec2<f32>(3.0, 1.2);

// The tone mapping: Natural Mod Filter 42.1's (Assetto Corsa, Pure's custom tone map; user's decision 2026-11-21,
// `notes/renderer.md`), its curve tuned against photographs (user's pick 2026-12-15). Uchimura's curve (2017, "HDR
// theory and practice", GT Sport's) maps each channel: a toe below `TONE_M`, linear to `TONE_L` of the way to the
// peak, then a shoulder converging on the peak. Then a vibrance in display light: below `VIBRANCE_MAX` saturation a
// colour gains `VIBRANCE` of its distance from grey, less as it nears it, and above it loses `DESATURATE` of its excess.
// The exposed light is scaled by `TONE_SCALE` first, so middle grey (`KEY`) shows at 0.50 of white (0.415 with the
// filter's curve, as the GT7 curve before it showed it).
const TONE_M: f32 = 0.1;
const TONE_L: f32 = 0.15;
const TONE_SCALE: f32 = 0.552218;
const VIBRANCE: f32 = 0.25;
const VIBRANCE_MAX: f32 = 0.35;
const DESATURATE: f32 = 0.2;

// Hue held in the shoulder (ours, 2026-12-18, the user's pick 2026-12-19; after Gran Turismo 7's operator, SIGGRAPH 2025, which the
// renderer drew from 2026-11-05 to 2026-11-21, MIT, `notes/references/gt7-tone-mapping`). The curve maps each channel,
// so a colour whose strongest channel is in the shoulder loses that channel's share against the others: red turns
// orange, cyan blue, the pale sky's blue clips. From `HUE_BLEND.x` to `.y` knees of the curve (its shoulder's start) in
// the strongest input channel, the colour moves to the one with the curve's intensity (the mapped colour's ICtCp I,
// raised to the peak's as the chroma fades) and the input's own hue and chroma (ICtCp Ct and Cp, faded out as the
// input's intensity goes from `HUE_FADE.x` to `.y` of the peak's), held within the display's range by taking the
// chroma off, not a channel. Below the shoulder it is the per-channel curve as before. `TONE_HUE` off draws it that way
// everywhere (`viewer --tone channel`).
override TONE_HUE: bool = true;
const HUE_BLEND: vec2<f32> = vec2<f32>(1.0, 2.0);
const HUE_FADE: vec2<f32> = vec2<f32>(4.0, 32.0);
// What is left of the chroma past `HUE_FADE.y` (2026-12-24): a lit lamp's core shows its hue faintly, a halogen's
// cream, a selective yellow's pale yellow, where all of them were one white.
const HUE_LEFT: f32 = 0.35;
// An SDR display's white is GT7's 250 cd/m2 paper white, `GT7_PEAK` of its frame buffer units (1 for `GT7_UNIT`
// cd/m2): the intensities below are in those units.
const GT7_PEAK: f32 = 2.5;
const GT7_UNIT: f32 = 100.0;
// SMPTE ST 2084 (PQ): m1, m2; c1, c2, c3.
const PQ_M: vec2<f32> = vec2<f32>(0.1593017578125, 78.84375);
const PQ_C: vec3<f32> = vec3<f32>(0.8359375, 18.8515625, 18.6875);
// The matrices below are written by rows, as published, and applied as `v * m`. Rec.709 to Rec.2020 and back
// (ITU-R BT.2087, from the primaries); Rec.2020 to LMS, PQ-coded LMS to ICtCp, and back (ITU-T T.302; the sample's).
const REC709_TO_2020: mat3x3<f32> = mat3x3<f32>(
    vec3<f32>(0.6274039, 0.3292830, 0.0433131),
    vec3<f32>(0.0690973, 0.9195404, 0.0113623),
    vec3<f32>(0.0163914, 0.0880133, 0.8955953),
);
const REC2020_TO_709: mat3x3<f32> = mat3x3<f32>(
    vec3<f32>(1.6604910, -0.5876411, -0.0728499),
    vec3<f32>(-0.1245505, 1.1328999, -0.0083494),
    vec3<f32>(-0.0181508, -0.1005789, 1.1187297),
);
const TO_LMS: mat3x3<f32> = mat3x3<f32>(
    vec3<f32>(0.412109375, 0.52392578125, 0.06396484375),
    vec3<f32>(0.166748046875, 0.720458984375, 0.11279296875),
    vec3<f32>(0.024169921875, 0.075439453125, 0.900390625),
);
const TO_ICTCP: mat3x3<f32> = mat3x3<f32>(
    vec3<f32>(0.5, 0.5, 0.0),
    vec3<f32>(1.61376953125, -3.323486328125, 1.709716796875),
    vec3<f32>(4.378173828125, -4.24560546875, -0.132568359375),
);
const FROM_ICTCP: mat3x3<f32> = mat3x3<f32>(
    vec3<f32>(1.0, 0.00860904, 0.11103),
    vec3<f32>(1.0, -0.00860904, -0.11103),
    vec3<f32>(1.0, 0.560031, -0.320627),
);
const FROM_LMS: mat3x3<f32> = mat3x3<f32>(
    vec3<f32>(3.43661, -2.50645, 0.0698454),
    vec3<f32>(-0.79133, 1.9836, -0.192271),
    vec3<f32>(-0.0259499, -0.0989137, 1.12486),
);

// The curve's contrast and black (Uchimura's `a` and `c`): the linear part's slope about `TONE_M`, and the toe's power
// below it. At 1 and 1 (the filter's) the toe and the linear part are both `x`. Against the filter's (2026-12-15:
// 0.3904755, 1, 1 and `TONE_L` 0.3), the light half a stop up, the toe holding the blacks and the shoulder from 0.22
// of white (was 0.37): fitted to the photographs' lower-frame L* quartiles (`notes/renderer.md` "Colour chart").
const TONE_A: f32 = 1.1;
const TONE_C: f32 = 1.2;

// Uchimura's curve peaking at `peak`, without a pedestal (`b`): the toe blended into the linear part below `TONE_M`,
// then from the shoulder an exponential converging on the peak.
fn uchimura(x: vec3<f32>, peak: f32) -> vec3<f32> {
    let reach = (peak - TONE_M) * TONE_L / TONE_A;
    let knee = TONE_M + reach;
    let shoulder = TONE_M + TONE_A * reach;
    let toe = TONE_M * pow(x / TONE_M, vec3<f32>(TONE_C));
    let linear = TONE_M + TONE_A * (x - TONE_M);
    let curve = peak - (peak - shoulder) * exp(-TONE_A * (x - knee) / (peak - shoulder));
    let low = 1.0 - smoothstep(vec3<f32>(0.0), vec3<f32>(TONE_M), x);
    return select(mix(linear, toe, low), curve, x >= vec3<f32>(knee));
}

// What the display shows (`display`): the brightest display value over the SDR white, linear and sRGB-coded.
struct Display {
    headroom: f32,
    top: f32,
}

// An SDR display shows up to the paper white. An HDR display (`HDR`) shows the paper white at its SDR white and its
// highlights up to its headroom: the curve peaks there and its linear part reaches further, so the mid-tones stay as
// on an SDR display.
fn display() -> Display {
    if (!HDR) {
        return Display(1.0, 1.0);
    }
    let headroom = max(meter.grade.w, 1.0);
    return Display(headroom, srgb(vec3<f32>(headroom)).x);
}

// The sRGB transfer function, continued past 1 for an HDR display's extended-range sRGB.
fn srgb(shown: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(shown, vec3<f32>(1.0 / 2.4)) - 0.055, 12.92 * shown, shown <= vec3<f32>(0.0031308));
}

// Light in the exposure's units (1 the SDR white) to PQ code values.
fn pq(v: vec3<f32>) -> vec3<f32> {
    let y = pow(max(v, vec3<f32>(0.0)) * (GT7_UNIT / 10000.0), vec3<f32>(PQ_M.x));
    return pow((PQ_C.x + PQ_C.y * y) / (1.0 + PQ_C.z * y), vec3<f32>(PQ_M.y));
}

// PQ code values to light.
fn pq_light(n: vec3<f32>) -> vec3<f32> {
    let p = pow(clamp(n, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / PQ_M.y));
    let l = pow(max(p - PQ_C.x, vec3<f32>(0.0)) / (PQ_C.y - PQ_C.z * p), vec3<f32>(1.0 / PQ_M.x));
    return l * (10000.0 / GT7_UNIT);
}

// ICtCp of linear Rec.709 light in the exposure's units, and back.
fn ictcp(rgb: vec3<f32>) -> vec3<f32> {
    return pq(rgb * REC709_TO_2020 * TO_LMS * GT7_PEAK) * TO_ICTCP;
}

fn from_ictcp(i: vec3<f32>) -> vec3<f32> {
    return max(pq_light(i * FROM_ICTCP) * FROM_LMS * REC2020_TO_709 / GT7_PEAK, vec3<f32>(0.0));
}

// `c` brought within 0 to `peak` by taking chroma off, not a channel: its distance from black cut by the most that fits,
// so its hue and chromaticity hold and the light is what gives.
fn in_gamut(c: vec3<f32>, peak: f32) -> vec3<f32> {
    return c * min(1.0, peak / max(c.r, max(c.g, c.b)));
}

// The colour of light `x` that keeps its hue, `mapped` the curve's per-channel colour for it.
fn hue_held(x: vec3<f32>, mapped: vec3<f32>, d: Display) -> vec3<f32> {
    let wanted = ictcp(x);
    let chroma = 1.0 - smoothstep(HUE_FADE.x, HUE_FADE.y, max(x.r, max(x.g, x.b)) / d.headroom);
    // As the chroma fades the colour goes to the grey the curve gives its luminance: a lamp's red to white.
    let grey = ictcp(uchimura(vec3<f32>(luminance(x)), d.headroom)).x;
    let own = ictcp(mapped).x;
    let intensity = grey + (own - grey) * chroma;
    let kept = wanted.yz * max(chroma, HUE_LEFT);
    return in_gamut(from_ictcp(vec3<f32>(intensity, kept)), max(mapped.r, max(mapped.g, mapped.b)));
}

// The mapped light `rgb` as shown: the vibrance, the sRGB coding, the saturation about the luma, within the display.
fn finish(rgb: vec3<f32>, saturation: f32, d: Display) -> vec3<f32> {
    let grey = (rgb.r + rgb.g + rgb.b) / 3.0;
    let high = max(rgb.r, max(rgb.g, rgb.b));
    let own = (high - min(rgb.r, min(rgb.g, rgb.b))) / max(high, 1e-4);
    let gain = mix(VIBRANCE * (1.0 - own), DESATURATE * (VIBRANCE_MAX - own), smoothstep(-0.1, 0.1, own - VIBRANCE_MAX));
    let c = srgb(clamp(mix(vec3<f32>(grey), rgb, 1.0 + gain), vec3<f32>(0.0), vec3<f32>(d.headroom)));
    let luma = dot(c, vec3<f32>(0.299, 0.587, 0.114));
    return clamp(mix(vec3<f32>(luma), c, saturation), vec3<f32>(0.0), vec3<f32>(d.top));
}

// Display values for the exposed linear Rec.709 light: the mapped light over the paper white, sRGB-coded, and the
// saturation about its luma (`finish`). The hue-held colour's strongest channel is held to the per-channel curve's as
// shown (the saturation lifts it past it, and a pale sky's blue clipped sooner), by taking its chroma off.
fn tone_curve(linear: vec3<f32>, saturation: f32, d: Display) -> vec3<f32> {
    let x = max(linear * TONE_SCALE, vec3<f32>(0.0));
    let rgb = uchimura(x, d.headroom);
    var shown = finish(rgb, saturation, d);
    if (TONE_HUE) {
        let knee = TONE_M + (d.headroom - TONE_M) * TONE_L / TONE_A;
        let held = smoothstep(HUE_BLEND.x, HUE_BLEND.y, max(x.r, max(x.g, x.b)) / knee);
        if (held > 0.0) {
            let kept = finish(mix(rgb, hue_held(x, rgb, d), held), saturation, d);
            let luma = dot(kept, vec3<f32>(0.299, 0.587, 0.114));
            let over = max(kept.r, max(kept.g, kept.b)) - luma;
            let room = max(shown.r, max(shown.g, shown.b)) - luma;
            shown = luma + (kept - luma) * select(1.0, clamp(room / over, 0.0, 1.0), over > room);
        }
    }
    return shown;
}

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_full(@builtin(vertex_index) index: u32) -> Out {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return Out(vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// The glare's F-number (`GLARE_SHUTTER`).
fn aperture() -> f32 {
    return aperture_at(exposure.adapting);
}

fn aperture_at(adapting: f32) -> f32 {
    let ev100 = log2(max(adapting, 1e-6) * 100.0 / CALIBRATION);
    return clamp(sqrt(exp2(ev100) * GLARE_SHUTTER), GLARE_APERTURE.x, GLARE_APERTURE.y);
}

// Each channel's share of the light the Airy pattern at F-number `n` puts beyond `r` texels of a level `height` texels
// high (`GLARE_SENSOR`).
fn airy_beyond(r: f32, height: f32, n: f32) -> vec3<f32> {
    return min(2.0 * GLARE_WAVELENGTH * n / (PI * PI * r / height * GLARE_SENSOR), vec3<f32>(1.0));
}

// The glare's weight of the level `height` texels high (`GLARE_EDGE`).
fn glare_weight(height: f32, n: f32) -> vec3<f32> {
    return airy_beyond(GLARE_EDGE * 0.5, height, n) - airy_beyond(GLARE_EDGE, height, n);
}

// The 13 taps of Jimenez's filter of `source` about `uv`, each by `glare_tap`.
fn glare_filter(uv: vec2<f32>, first: bool) -> vec4<f32> {
    let a = glare_tap(uv, vec2<f32>(-2.0, -2.0), first);
    let b = glare_tap(uv, vec2<f32>(0.0, -2.0), first);
    let c = glare_tap(uv, vec2<f32>(2.0, -2.0), first);
    let d = glare_tap(uv, vec2<f32>(-2.0, 0.0), first);
    let e = glare_tap(uv, vec2<f32>(0.0, 0.0), first);
    let f = glare_tap(uv, vec2<f32>(2.0, 0.0), first);
    let g = glare_tap(uv, vec2<f32>(-2.0, 2.0), first);
    let h = glare_tap(uv, vec2<f32>(0.0, 2.0), first);
    let i = glare_tap(uv, vec2<f32>(2.0, 2.0), first);
    let j = glare_tap(uv, vec2<f32>(-1.0, -1.0), first);
    let k = glare_tap(uv, vec2<f32>(1.0, -1.0), first);
    let l = glare_tap(uv, vec2<f32>(-1.0, 1.0), first);
    let m = glare_tap(uv, vec2<f32>(1.0, 1.0), first);
    return e * 0.125 + (a + c + g + i) * 0.03125 + (b + d + f + h) * 0.0625 + (j + k + l + m) * 0.125;
}

// A tap of the glare chain: from the frame (`first`), exposed (its strongest channel held under `CHAIN_CAP`), and its
// luminance (held under `BROAD_OVER_WHITE`); from a level, as it is.
fn glare_tap(uv: vec2<f32>, offset: vec2<f32>, first: bool) -> vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(source));
    let s = textureSampleLevel(source, linear_sampler, uv + offset * texel, 0.0);
    if (!first) {
        return s;
    }
    var broad = luminance(min(s.rgb, vec3<f32>(BROAD_OVER_WHITE * GLARE_WHITE / exposure.value)));
    // In the in-car view the car's own paint (nearer than `Meter::fixed.y`, beyond the cabin's `Meter::cabin_depth`) is
    // not the scene's broad light: the white bonnet's glare exposed the road above it down by up to a stop (user: a dark
    // band above the Fiat 131's bonnet; road 104 to 85 of 255 over 100 px, flat now). The cabin keeps it, so its sunlit
    // parts are held back as the outside's are (left out too, a low sun burnt the dash and cage white).
    if (meter.cabin_depth > 0.0) {
        let size = vec2<i32>(textureDimensions(composite_depth));
        let at = clamp(vec2<i32>((uv + offset * texel) * vec2<f32>(size)), vec2<i32>(0), size - 1);
        let depth = textureLoad(composite_depth, at, 0);
        if (depth > meter.fixed.y && depth <= meter.cabin_depth) {
            broad *= 1.0 - smoothstep(CAR_SUN.x, CAR_SUN.y, meter.to_sun.y);
        }
    }
    let light = clamp(s.rgb, vec3<f32>(0.0), vec3<f32>(65504.0));
    let held = min(1.0, CHAIN_CAP / max(max(light.r, max(light.g, light.b)), 1e-6));
    return vec4<f32>(light * held * exposure.value, broad);
}

// The glare chain's first level: in `rgb` the exposed light weighted by the level's glare (`glare_weight`; exposed, so
// the dim nights' weighted light stays in the half floats' range), in `a` the frame's luminance, which the local
// exposure reads. A 4 x 4 box of the frame's texels in 4 bilinear taps, not `glare_filter`'s 13 (2026-12-17: the
// chain 0.27 to 0.17 ms at 1080p, 0.88 to 0.53 on a slow GPU; only a small bright light's glow at night is a little
// tighter, 580 night frames 0.01% of pixels over 5% apart).
@fragment
fn fs_glare_first(v: Out) -> @location(0) vec4<f32> {
    let sum = (glare_tap(v.uv, vec2<f32>(-1.0, -1.0), true) + glare_tap(v.uv, vec2<f32>(1.0, -1.0), true)
        + glare_tap(v.uv, vec2<f32>(-1.0, 1.0), true) + glare_tap(v.uv, vec2<f32>(1.0, 1.0), true)) * 0.25;
    let height = f32(textureDimensions(source).y / 2u);
    return vec4<f32>(sum.rgb * glare_weight(height, aperture()), sum.a);
}

// The glare chain's next levels (`fs_glare_first`): the level above's light, its weight exchanged for this level's.
@fragment
fn fs_glare_down(v: Out) -> @location(0) vec4<f32> {
    let sum = glare_filter(v.uv, false);
    let above = f32(textureDimensions(source).y);
    let n = aperture();
    return vec4<f32>(sum.rgb * glare_weight(floor(above * 0.5), n) / glare_weight(above, n), sum.a);
}

// Adds a level to the one above, a tent filter of 3x3 taps, every channel.
@fragment
fn fs_glare_up(v: Out) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(source));
    var sum = vec4<f32>(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let w = f32((2 - abs(x)) * (2 - abs(y)));
            sum += textureSampleLevel(source, linear_sampler, v.uv + vec2<f32>(f32(x), f32(y)) * texel, 0.0) * w;
        }
    }
    return sum / 16.0;
}

var<workgroup> histogram: array<atomic<u32>, BINS>;
var<workgroup> ground_points: atomic<u32>;
var<workgroup> sunlit_points: atomic<u32>;

// Bins the scene's light (`source`) into `meter_histogram`: a workgroup for each 16x16 of the grid's points, each
// binning its own before adding them in (the first `BINS` of its invocations clearing and adding one bin each).
@compute @workgroup_size(16, 16)
fn cs_histogram(@builtin(global_invocation_id) id: vec3<u32>, @builtin(local_invocation_index) index: u32) {
    if (index < BINS) {
        atomicStore(&histogram[index], 0u);
    }
    if (index == 0u) {
        atomicStore(&ground_points, 0u);
        atomicStore(&sunlit_points, 0u);
    }
    workgroupBarrier();
    if (all(id.xy < METER_GRID)) {
        let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(METER_GRID);
        let l = luminance(textureSampleLevel(source, linear_sampler, uv, 0.0).rgb) / max(meter.pre_exposure, 1e-12);
        let bin = u32(clamp((log2(max(l, 1e-6)) - EV_LOW) / EV_SPAN * f32(BINS), 0.0, f32(BINS - 1u)));
        let depth = textureLoad(meter_depth, vec2<i32>(uv * vec2<f32>(textureDimensions(meter_depth))), 0);
        let in_car = meter.cabin_depth > 0.0;
        let car = in_car && depth > meter.fixed.y;
        let sky = depth <= 0.0;
        var weight = select(WEIGHT, OUTSIDE_WEIGHT, in_car);
        if (car) {
            let night = select(OUTSIDE_WEIGHT, OUTSIDE_WEIGHT / 5u, depth > meter.cabin_depth);
            let daylight = smoothstep(0.0, 0.05, meter.fixed.w);
            weight = u32(round(f32(night) * (1.0 - daylight)));
        }
        if (weight > 0u) {
            atomicAdd(&histogram[bin], weight * select(4u, SKY_WEIGHT, sky));
        }
        if (!sky && !car && meter.to_sun.y > 0.05) {
            let clip = meter.inverse * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
            let shadow = volume_shadow(meter_clouds, linear_sampler, meter.clouds, clip.xyz / clip.w, meter.to_sun.xyz);
            atomicAdd(&ground_points, u32(SUNLIT));
            atomicAdd(&sunlit_points, u32(round((1.0 - shadow) * SUNLIT)));
        }
    }
    workgroupBarrier();
    if (index < BINS) {
        let count = atomicLoad(&histogram[index]);
        if (count != 0u) {
            atomicAdd(&meter_histogram[index], count);
        }
    }
    if (index == 0u) {
        atomicAdd(&meter_histogram[BINS], atomicLoad(&ground_points));
        atomicAdd(&meter_histogram[BINS + 1u], atomicLoad(&sunlit_points));
    }
}

var<workgroup> counts: array<u32, BINS>;

// The light `c` (cd/m2) with the rods' signal added (`LMSR`), its gain falling with the light there or, where more, the
// light `around` it: the rods beside a lamp are bleached with those it falls on. Their gain by the pixel's own light
// alone turned the dim halo and haze about a warm lamp blue.
fn rod_vision(c: vec3<f32>, around: f32) -> vec3<f32> {
    let q = max(c * ROD_RETINA, vec3<f32>(0.0)) * LMSR;
    let field = max(max(c, vec3<f32>(around)) * ROD_RETINA, vec3<f32>(0.0)) * LMSR;
    let gain = inverseSqrt(1.0 + 0.33 / CONE_MAX * (field.xyz + ROD_INPUT * field.w));
    return c + ROD_STRENGTH * ROD_SHIFT * (gain * q.w) / ROD_RETINA;
}

// The exposure compensation curve (`KEY`'s scale) for an adapting luminance `l`, cd/m2.
fn compensation(l: f32) -> f32 {
    return krawczyk_key(l) / krawczyk_key(SUNNY_LUMINANCE);
}

fn krawczyk_key(l: f32) -> f32 {
    return 1.03 - 2.0 / (2.0 + log2(l + 1.0) * 0.30103);
}

// The mean log2 light of the weight between the percentiles of the bins.
fn metered() -> f32 {
    var total = 0.0;
    for (var bin = 0u; bin < BINS; bin++) {
        total += f32(counts[bin]);
    }
    // A close obstruction can fill the whole windscreen. Hold the last adaptation
    // until the road returns. Start at 1 cd/m² if there is no history.
    if (total == 0.0) {
        return log2(select(1.0, meter_exposure.adapting, meter_exposure.adapting > 0.0));
    }
    let range = PERCENTILES * total;
    var below = 0.0;
    var sum = 0.0;
    var counted = 0.0;
    for (var bin = 0u; bin < BINS; bin++) {
        let w = f32(counts[bin]);
        let kept = max(min(below + w, range.y) - max(below, range.x), 0.0);
        sum += kept * (EV_LOW + (f32(bin) + 0.5) / f32(BINS) * EV_SPAN);
        counted += kept;
        below += w;
    }
    return sum / max(counted, 1.0);
}

// The adapting luminance (held within `EV100_RANGE`) and the exposure aimed at for a metered log2 light.
fn aimed(light: f32) -> vec2<f32> {
    let ev100 = clamp(log2(exp2(light) * 100.0 / CALIBRATION), EV100_RANGE.x, EV100_RANGE.y);
    let held = exp2(ev100) * CALIBRATION / 100.0;
    return vec2<f32>(held, KEY * compensation(held) / (held * meter.pre_exposure) * meter.grade.x);
}

// The exposure from `cs_histogram`'s histogram, eased from the last frame's (`meter_exposure`).
@compute @workgroup_size(128)
fn cs_meter(@builtin(local_invocation_index) index: u32) {
    counts[index] = atomicExchange(&meter_histogram[index], 0u);
    workgroupBarrier();
    if (index != 0u) {
        return;
    }
    // The sunny day's offset, times the share of the ground in view the clouds leave sunlit (all of it without the
    // clouds' map or ground in view): a view in a cloud's shadow is exposed as the cloud's light, not the sun's.
    let ground = f32(atomicExchange(&meter_histogram[BINS], 0u));
    let sunlit = f32(atomicExchange(&meter_histogram[BINS + 1u], 0u));
    let sunny = exp2(-max(meter.to_sun.w * select(1.0, sunlit / ground, ground > 0.0), meter.fixed.z));
    let light = select(metered(), log2(exp2(meter.fixed.x) * CALIBRATION / 100.0), meter.fixed.x > 0.0);
    let outside = aimed(light);
    let held = outside.x;
    let aim = outside.y * sunny;
    let last = meter_exposure.value;
    if (meter.snap != 0.0 || !(last > 0.0) || !(meter_exposure.adapting > 0.0)) {
        meter_exposure.value = aim;
        meter_exposure.adapting = held;
    } else {
        let speed = select(ADAPT_SPEED.y, ADAPT_SPEED.x, aim < last);
        // Filter small changes from passing branches. Keep the full rate beyond a fifth of a stop.
        let gap = abs(log2(aim / last));
        let rate = speed * mix(0.30, 1.0, smoothstep(0.025, 0.20, gap));
        let eased = 1.0 - exp(-meter.step * rate);
        meter_exposure.value = exp2(mix(log2(last), log2(aim), eased));
        meter_exposure.adapting = exp2(mix(log2(meter_exposure.adapting), log2(held), eased));
    }
    let adapting = max(meter_exposure.adapting, 1e-6);
    meter_exposure.white = luminance(rod_vision(vec3<f32>(adapting), adapting)) / adapting;
    let n = aperture_at(meter_exposure.adapting);
    var spread = vec3<f32>(0.0);
    for (var level = 1u; level <= u32(LEVELS); level++) {
        spread += glare_weight(f32(textureDimensions(source).y >> level), n);
    }
    meter_exposure.spread = spread;
}

// Whether the pixel at `uv` is the cabin's (the debug view's, `DEBUG_VIEW`): it and its 8 neighbours are. The edge's
// pixels, whose colour the resolve mixed with the outside's, are not.
fn in_cabin(uv: vec2<f32>) -> bool {
    let size = vec2<i32>(textureDimensions(composite_depth));
    let p = vec2<i32>(uv * vec2<f32>(size));
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            if (textureLoad(composite_depth, clamp(p + vec2<i32>(x, y), vec2<i32>(0), size - 1), 0) <= meter.cabin_depth) {
                return false;
            }
        }
    }
    return true;
}

// The view distance of `uv` at reversed depth `depth` from the meter's eye (`Sunlit::eye`): the volume's march
// length.
fn volume_depth(uv: vec2<f32>, depth: f32) -> f32 {
    let clip = meter.inverse * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    return distance(clip.xyz / clip.w, meter.eye.xyz);
}

// The froxel volume's range, slices and slice mapping (`volumetrics::grid`; `the_range_matches_the_shader` holds the
// pairing, with `volume.wgsl`'s and the soft particles' copies).
const VOLUME_NEAR: f32 = 0.5;
const VOLUME_FAR: f32 = 800.0;
const VOLUME_SLICES: u32 = 64u;
// Nothing nearer than this marches, metres: the cabin's liner, frames and glass, with a margin past the
// windscreen (the bonnet's own metre or two of haze is invisible anyway). The analytic fog ramps in over the
// weather's near range for the same reason; a depth threshold flip-flops on the pillars.
const CABIN_MARGIN: f32 = 3.0;

// The volume's slice coordinate (0 to 1 over the slices) of a view distance `d`: the jittered middle the light
// pass sampled, unjittered here (the jitter averages out in the history and is below the fog's frequency). As the
// soft particles' (`volume_slice` in `particles.wgsl`).
fn volume_slice(d: f32) -> f32 {
    let span = log(VOLUME_FAR / VOLUME_NEAR);
    return clamp(log(max(d, VOLUME_NEAR) / VOLUME_NEAR) / span, 0.0, 1.0);
}

// The lit map's depth coordinate of the slice coordinate `s`: the air's half or the volume's own (`volume_half` in
// `volume.wgsl`).
fn volume_half(s: f32, own: bool) -> f32 {
    let c = clamp(s * f32(VOLUME_SLICES), 0.5, f32(VOLUME_SLICES) - 0.5) / f32(VOLUME_SLICES);
    return 0.5 * (c + select(0.0, 1.0, own));
}

// The march's result: the in-scattered light (linear: the air's, the dust's and the lamps') and the transmittance.
struct Fog {
    light: vec3<f32>,
    transmittance: f32,
}

// The volume's in-scattering and transmittance to the frame's depth at `uv`: the lit froxels marched front-to-back
// from the eye in 8 steps, trilinearly sampled (the froxels sit on the frame's own unjittered frustum, so the ray
// through `uv` marches the slice coordinates straight). Sky pixels (reversed depth 0) take none: the stage keeps
// their whole analytic mist (`sky_misted`). The march stops at the range either way.
fn volume_march(uv: vec2<f32>) -> Fog {
    let size = vec2<i32>(textureDimensions(composite_depth));
    let pixel = clamp(vec2<i32>(uv * vec2<f32>(size)), vec2<i32>(0), size - 1);
    var depth = textureLoad(composite_depth, pixel, 0);
    // A sky pixel next to the stage takes the nearest depth about it: the resolved colour holds thin far twigs over
    // the sky that this frame's (jittered) depth missed, and unfogged they showed as black specks along the tree
    // line. The sky there is near the haze's colour already, so fogging it too changes little.
    if (depth <= 0.0) {
        for (var k = 0; k < 9; k++) {
            let at = clamp(pixel + vec2<i32>(k % 3 - 1, k / 3 - 1), vec2<i32>(0), size - 1);
            depth = max(depth, textureLoad(composite_depth, at, 0));
        }
    }
    // The sky carries its own haze, so over it the march adds only the lamps' light in the air before it; without it
    // the lit fog ended at the skyline in a hard edge.
    let sky = depth <= 0.0;
    // The cabin holds no air: nothing nearer than the windscreen, with a margin, marches. A depth threshold
    // alone flip-flops along iso-contours on the pillars (their depth straddles it); the analytic fog instead
    // ramps in world distance, so the march skips the near metres outright, where its haze is invisible anyway.
    let dist = select(min(volume_depth(uv, depth), VOLUME_FAR), VOLUME_FAR, sky);
    if (dist < CABIN_MARGIN) {
        return Fog(vec3<f32>(0.0), 1.0);
    }
    var air = vec3<f32>(0.0);
    var own = vec3<f32>(0.0);
    var transmittance = 1.0;
    for (var k = 0; k < 8; k++) {
        let s = volume_slice(dist * (f32(k) + 0.5) / 8.0);
        let froxel = textureSampleLevel(volume_lit, linear_sampler, vec3<f32>(uv, volume_half(s, false)), 0.0);
        let lamps = textureSampleLevel(volume_lit, linear_sampler, vec3<f32>(uv, volume_half(s, true)), 0.0).rgb;
        let ds = dist / 8.0;
        let segment = exp(-froxel.a * ds);
        let gain = select((1.0 - segment) / max(froxel.a, 1e-6), ds, froxel.a < 1e-4);
        air += transmittance * froxel.rgb * gain;
        own += transmittance * lamps * gain;
        transmittance *= segment;
    }
    // The glass over the stage (the car's panes, and the sun strip and visors printed on them): the march's fog is
    // for the air the stage is seen through, and the glass dims it as it dims the stage (an opaque print keeps it
    // out altogether, as without the volume, where the dark glass lies over the fogged stage). The temporal resolve
    // keeps the glass's opacity in the scene's alpha (`taa.wgsl`; without it the frame holds it alike), the glass
    // mask: 0 over the opaque draws, which write no alpha (`pipelines::alpha_writes`); the soft particles and the
    // rain add their coverage, as they fog themselves. Linear in the opacity: an opaque print
    // keeps the fog out altogether, a clean pane keeps it whole; the opaque glass sits at the eye, not at the depth
    // behind it, so the march neither fogs it nor dims it by the air beyond.
    let glass = clamp(textureSampleLevel(source, linear_sampler, uv, 0.0).a, 0.0, 1.0);
    if (sky) {
        return Fog(own * (1.0 - glass), 1.0);
    }
    return Fog((air + own) * (1.0 - glass), mix(transmittance, 1.0, glass));
}

// The fogged scene (`volumetrics`, ours): the volume marched into the frame before the metering, the glare and the
// composite read it, exactly as the analytic fog's frame without it: the scene's linear light times the volume's
// transmittance, plus its in-scatter (the air's, the dust's and the lamps'), as `fogged` takes the haze and the mist.
// Cabin and sky pixels march to no fog, as there.
@fragment
fn fs_pre_fog(v: Out) -> @location(0) vec4<f32> {
    let scene = max(textureSampleLevel(source, linear_sampler, v.uv, 0.0).rgb, vec3<f32>(0.0));
    let fog = volume_march(v.uv);
    return vec4<f32>(scene * fog.transmittance + fog.light, 1.0);
}

fn tone_map(c: vec3<f32>) -> vec3<f32> {
    return c / (1.0 + luminance(c));
}

// The scene at `uv` sharpened by `meter.grade.z`: the pixel's difference from its four edge neighbours added back, held
// within their range (no ringing past an edge), in Karis's tone-mapped space (c / (1 + luma)) so that a bright highlight
// does not carry the contrast.
fn sharpened(uv: vec2<f32>) -> vec3<f32> {
    let c = max(textureSampleLevel(source, linear_sampler, uv, 0.0).rgb, vec3<f32>(0.0));
    if (meter.grade.z <= 0.0) {
        return c;
    }
    let d = 1.0 / vec2<f32>(textureDimensions(source));
    let n = tone_map(max(textureSampleLevel(source, linear_sampler, uv + vec2<f32>(0.0, -d.y), 0.0).rgb, vec3<f32>(0.0)));
    let s = tone_map(max(textureSampleLevel(source, linear_sampler, uv + vec2<f32>(0.0, d.y), 0.0).rgb, vec3<f32>(0.0)));
    let e = tone_map(max(textureSampleLevel(source, linear_sampler, uv + vec2<f32>(d.x, 0.0), 0.0).rgb, vec3<f32>(0.0)));
    let w = tone_map(max(textureSampleLevel(source, linear_sampler, uv + vec2<f32>(-d.x, 0.0), 0.0).rgb, vec3<f32>(0.0)));
    let t = tone_map(c);
    let low = min(min(min(n, s), min(e, w)), t);
    let high = max(max(max(n, s), max(e, w)), t);
    let sharp = clamp(t + meter.grade.z * (t - (n + s + e + w) * 0.25), low, high);
    return sharp / max(1.0 - luminance(sharp), 1.0e-4);
}

// The display-coded colour `shown` through the stage's look-up table, trilinear between the nodes (DiRT Rally's own
// grade is the last step on the display's colour); what an HDR display shows past white is kept.
fn graded(shown: vec3<f32>) -> vec3<f32> {
    let c = clamp(shown, vec3<f32>(0.0), vec3<f32>(1.0));
    let nodes = vec3<f32>(32.0, 16.0, 16.0);
    let at = vec3<f32>(c.g, c.r, c.b) * (nodes - 1.0) / nodes + 0.5 / nodes;
    return textureSampleLevel(grade_lut, linear_sampler, at, 0.0).rgb + (shown - c);
}

// `shown` ready for an 8-bit target: interleaved gradient noise (Jimenez 2014, `dither` in `shader.wgsl` without its
// frame phase, so a still frame is the same every time) of a step's width about the value, so a dark gradient rounds
// both ways across a step instead of banding. An HDR display's float target takes none.
fn quantised(shown: vec3<f32>, pixel: vec2<f32>) -> vec3<f32> {
    let noise = fract(52.9829189 * fract(dot(floor(pixel), vec2<f32>(0.06711056, 0.00583715))));
    return select(shown + (noise - 0.5) / 255.0, shown, HDR);
}

@fragment
fn fs_composite(v: Out) -> @location(0) vec4<f32> {
    // The cabin debug view (`viewer --debug-view`): the cabin's pixels carry their debug grey (`cabin_debug` in
    // `cabin.wgsl`), already in display grey, so they bypass the sharpening, the glare, the exposure,
    // the rod vision, the local exposure and the tone curve, and read as drawn. Every other pixel draws as normal.
    if (DEBUG_VIEW != 0u && in_cabin(v.uv)) {
        return vec4<f32>(max(textureSampleLevel(source, linear_sampler, v.uv, 0.0).rgb, vec3<f32>(0.0)), 1.0);
    }
    let scene = sharpened(v.uv);
    let bloomed = textureSampleLevel(bloom, linear_sampler, v.uv, 0.0);
    // The chain's levels carry the glare (exposed) and the frame's luminance; the glare takes its light from the scene
    // (the levels' weights, `glare_weight`, summed: `Exposure::spread`).
    var lit = scene * (1.0 - exposure.spread) + bloomed.rgb / exposure.value;
    // Rod vision (`rod_vision`) on the light in cd/m2, over what it adds to white at the adapting luminance: the
    // exposure meters the cones' light, the rods shift the hues and the light between colours.
    let pre = max(meter.pre_exposure, 1e-12);
    lit = rod_vision(lit / pre, bloomed.a / LEVELS / pre) * pre / exposure.white;
    // Local exposure (`LOCAL_FROM`).
    let own = luminance(lit) * exposure.value * exp2(LOCAL_OWN);
    let broad = log2(max(min(bloomed.a / LEVELS * exposure.value, own), 1e-9) / KEY);
    let ev100 = log2(max(exposure.adapting, 1e-6) * 100.0 / CALIBRATION);
    let night = 1.0 - smoothstep(LOCAL_NIGHT.x, LOCAL_NIGHT.y, ev100);
    let begin = mix(LOCAL_FROM, LOCAL_NIGHT_FROM, night);
    let give = mix(LOCAL_GIVE, LOCAL_NIGHT_GIVE, night);
    // The shadows' side (`SHADOW_FROM`).
    let own_stops = log2(max(luminance(lit) * exposure.value, 1e-9) / KEY);
    let dark = clamp(log2(max(bloomed.a / LEVELS * exposure.value, 1e-9) / KEY), own_stops - LOCAL_OWN, own_stops + LOCAL_OWN);
    let lift = min(SHADOW_GIVE * max(-dark - SHADOW_FROM, 0.0), SHADOW_MOST) * (1.0 - night);
    let linear = max(lit * exposure.value * exp2(lift - give * max(broad - begin, 0.0)), vec3<f32>(0.0));
    let d = display();
    let shown = tone_curve(linear, meter.grade.y, d) * (1.0 - meter.eye.w);
    if (GRADE) {
        return vec4<f32>(quantised(graded(shown), v.clip.xy), 1.0);
    }
    return vec4<f32>(quantised(shown, v.clip.xy), 1.0);
}
