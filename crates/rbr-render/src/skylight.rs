//! The physically based sky (renderer addition, ours):
//! the tables of Hillaire's sky model (`skylight.wgsl`) for the stage's sun and air, read by the stage shader
//! (`sky_lut.wgsl`) for the sky's light, the haze between the eye and the stage, the sunlight's colour, and the sky's
//! irradiance and blurred reflection for the lit draws (image-based light).
//!
//! The air is ours ([`Air`]): the game's own scattering values (`Rayleigh_Multiplier`, `Mie_Multiplier`, `Turbidity`)
//! drive shaders that are not reproduced, and most are 0.001 or 0. The weather row picks the air, and on a clear day the
//! place's [`Climate`]: Rayleigh, ozone, an aerosol and a ground haze that hides [`FOG_COVER`] of the stage at the air's
//! reach, or under the row's fog at its visibility. No stage sets an amount or a colour of its own. Under an overcast sky ([`Atmosphere::overcast`]) the sky is the cloud
//! deck's, the CIE overcast sky letting through a quarter of the clear sky's light. Night keeps the night sky (`night.wgsl`).
//!
//! The tables also give the day's light on the stage, and the gain that brings it and the sky to the renderer's light
//! ([`DayLight`], `day_light` in `skylight.wgsl`): physical light, pre-exposed to the renderer's range, which the
//! exposure (`post.wgsl`) meters in EV100.
//!
//! The tables are drawn again only when their inputs change ([`SkyLight::update`]).

use crate::atmosphere::Atmosphere;
use crate::gpu_util;
use bytemuck::{bytes_of, Pod, Zeroable};
use glam::Vec3;
use std::cell::Cell;

/// The eye's height above the planet's surface, km.
const EYE_HEIGHT: f32 = 0.05;
/// How far the aerial table reaches, km (`SKY_AERIAL_REACH`).
const AERIAL_REACH: f32 = 12.0;
const TRANSMITTANCE_SIZE: (u32, u32) = (256, 64);
const MULTISCATTER_SIZE: u32 = 32;
const SKY_VIEW_SIZE: (u32, u32) = (192, 108);
const AERIAL_SIZE: u32 = 32;
/// The sky cube's size and levels, each blurrier (`SKY_CUBE_TOP` is the last level).
const CUBE_SIZE: u32 = 32;
const CUBE_LEVELS: u32 = 6;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const SHADER: &str = concat!(include_str!("skylight.wgsl"), include_str!("colour.wgsl"));
#[cfg(test)]
crate::shader_check::wgsl_builds!(the_skylight_shader_builds, SHADER);

/// The share of the stage the air hides at its reach (before the section's `haze` cap; `Atmosphere::haze`).
pub(crate) const FOG_COVER: f32 = 0.7;
/// The air a stage is drawn with: the aerosol's optical depth (clean to hazy continental air at 550 nm; Hillaire's
/// Earth, 0.005, left the sky's light under half the measured share of the day's, about 15 to 20 percent at noon, and
/// the low sun half again too bright), the ground haze's hue (display colour), the distance at which the whole air (the
/// haze, the aerosol and the air itself) hides [`FOG_COVER`], km, and the haze's scale height, km.
struct Air {
    aerosol: f32,
    hue: Vec3,
    reach: f32,
    height: f32,
}

/// The aerosol depths sit in the measured ranges at 550 nm (Hess, Koepke and Schult 1998, OPAC: clean continental 0.064,
/// average continental 0.151, polluted 0.327), the humid weathers' grown by the aerosol's swelling with humidity
/// (Hänel 1976, `(1 - RH)^-0.3`: 1.6 times at 80 %, 2 at 90 %). The reaches put the visibility (95 % hidden, 2.5 times
/// the reach) in the International Visibility Code's bands: clear 47 km (very clear, over 20), hazy 10 km (light haze,
/// 4 to 10). The haze is what the aerosol and the air leave of the reach ([`haze_at_eye`]): until 2026-12-23 it took the
/// whole reach and they came on top, so the clear days showed 19 to 25 km and an overcast one 20. The aerosol alone holds
/// the arid and the overcast air to 30 and 36 km.
///
/// Ours on every stage, in place of the sections' fog colours, `FogEnd` and weather words (2026-11-21). The clear day's
/// by [`Climate`] (2026-12-03): the clean air as Joux Verte's mountain against a photograph (`notes/assetto.md`: a
/// warm grey at aerosol 0.2 drew it near white, this blue-grey within 15 levels of the photograph); the others ordered
/// as OPAC's clean maritime, average continental and desert depths but held near the clean air's (0.12 continental
/// flattened Odry's low sun in its forest, 0.08 still dimmed it), the desert's under the `hazy` row's; their
/// visibilities (2.5 times the reach) 33, 37 and 30 km; humid air greyer, dusty air warmer and deeper. Not yet set
/// against photographs as the clean air was.
///
/// The reaches of the clear climates, [`GREY_AIR`] and [`HAZY_AIR`] are the eye-set ones (2026-11 to 12) over the
/// linear mix (2026-12-19, `render/linear-stage`): they were set through a mix on display colours, which veils dark
/// ground much less than `ground * transmittance + in-scatter` does, so at the same density the linear stage drew
/// shaded foliage a blue wall. Each is its old reach over the scale `scripts/air-fit.py` finds (clean 0.41, maritime
/// 0.46, continental 0.44, arid 0.45, grey 0.46, hazy 0.58: the linear mix over grey ground of 0.08 nearest the display
/// mix at the old reach, along a horizontal ray toward and away from the sun, 100 m to 3 km, suns of 60 and 35
/// degrees; the fit's best scale falls toward a low sun, which is the forward scattering). The aerosol is unchanged.
const CLEAR_AIR: Air = Air { aerosol: 0.05, hue: Vec3::new(0.55, 0.64, 0.80), reach: 18.8, height: 0.15 };
const MARITIME_AIR: Air = Air { aerosol: 0.06, hue: Vec3::new(0.60, 0.67, 0.79), reach: 13.0, height: 0.2 };
const CONTINENTAL_AIR: Air = Air { aerosol: 0.06, hue: Vec3::new(0.58, 0.65, 0.78), reach: 14.8, height: 0.2 };
const ARID_AIR: Air = Air { aerosol: 0.1, hue: Vec3::new(0.68, 0.67, 0.64), reach: 12.2, height: 0.4 };

/// The climate a stage's place has (`relight::climate`), which picks its clear day's air; any other weather's air is
/// the row's alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Climate {
    /// Clean air: boreal, alpine and snow stages, and any stage whose place is not known.
    #[default]
    Clean,
    /// Humid sea air: the British Isles, the Atlantic coasts, Japan, New Zealand.
    Maritime,
    /// Inland Europe and North America's average air.
    Continental,
    /// Dry, dusty air: Australia, the Mediterranean's south, Africa, the Americas' dry interiors.
    Arid,
}

impl Climate {
    fn air(self) -> &'static Air {
        match self {
            Climate::Clean => &CLEAR_AIR,
            Climate::Maritime => &MARITIME_AIR,
            Climate::Continental => &CONTINENTAL_AIR,
            Climate::Arid => &ARID_AIR,
        }
    }
}
/// Under an overcast sky: a cloud deck does not thicken the air under it (17.4 km reach, 43 km visibility: 8 km, 20 km, 2026-12-03 through the display mix; 15 km
/// reach, 37 km, was above the measured range then), so the
/// far land keeps its shape and darkness, blue-grey (Chevron's video, 2026-11-27: at 4.6 km the ridges 3 km off read
/// near white once the haze reached the stage).
const GREY_AIR: Air = Air { aerosol: 0.08, hue: Vec3::new(0.64, 0.69, 0.78), reach: 17.4, height: 0.2 };
/// Under rain or snow (2.8 km reach: light rain's 7 km visibility over 2.5; the row's own fog replaces it under a fog row).
const WET_AIR: Air = Air { aerosol: 0.1, hue: Vec3::new(0.68, 0.71, 0.76), reach: 2.8, height: 0.2 };
/// Under the `hazy` sections.
const HAZY_AIR: Air = Air { aerosol: 0.2, hue: Vec3::new(0.74, 0.74, 0.74), reach: 4.0, height: 0.3 };
/// The hue of the weather's fog (its visibility its reach).
const FOG_HUE: Vec3 = Vec3::new(0.72, 0.74, 0.77);
/// The land's albedo under the sky (its light from below the horizon, the multiple scattering's ground): forest,
/// fields and roads 0.15 to 0.25 (grass 0.25, conifers 0.1, broadleaf 0.18, bare soil 0.17: Oke, "Boundary Layer
/// Climates", table 1.1); a snow stage's, its forest over snow, between snow-covered forest's 0.2 to 0.4 (Betts and Ball
/// 1997, BOREAS) and open snow's 0.6 to 0.9 (Warren 1982). Wet ground reflects about two thirds of its dry light (a
/// water film's internal reflection: Lekner and Dorf 1988; Twomey, Bohren and Mergenthaler 1986), while rain falls.
const GROUND_ALBEDO: f32 = 0.2;
const SNOW_ALBEDO: f32 = 0.6;
/// A snow stage's land against the others', which the exposure draws it brighter by (`post::SNOW_EXPOSURE`).
pub(crate) const SNOW_KEY: f32 = SNOW_ALBEDO / GROUND_ALBEDO;
const WET_DARKENING: f32 = 0.65;
/// The share of the sky's light the stage takes. With the sun out, half a stop of the photo fit's one-stop reduction.
/// Under a closed deck by day all of it (user's call, 2026-12-23): the air scatters all of it too, so half on the ground
/// showed the veil twice as strong. At night the fitted level.
const AMBIENT_SHARE: f32 = std::f32::consts::FRAC_1_SQRT_2;
const OVERCAST_AMBIENT_SHARE: f32 = 1.0;
const NIGHT_AMBIENT_SHARE: f32 = 0.5;

fn shade_settings(a: &Atmosphere, elevation: f32) -> [f32; 2] {
    let smooth = |t: f32| {
        let x = t.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let daylight = if a.night { 0.0 } else { smooth(elevation / 8.0) };
    let (sunlit, by_day) = if a.overcast() { (0.0, OVERCAST_AMBIENT_SHARE) } else { (daylight, AMBIENT_SHARE) };
    // Partial adaptation to blue shade under a low sun. Ease out by 30 degrees. This only changes
    // chroma (the shader mixes toward equal-luminance grey), and authored tints take precedence.
    let low = sunlit * (1.0 - smooth((elevation - 10.0) / 20.0));
    let tint = a.sky_tint.unwrap_or(1.0 - 0.3 * low);
    let share = a.ambient_share.unwrap_or(NIGHT_AMBIENT_SHARE + daylight * (by_day - NIGHT_AMBIENT_SHARE));
    [1.0 - tint.clamp(0.0, 1.0), share.clamp(0.0, 2.0)]
}

/// Air (Rayleigh) scattering at sea level per km, and its scale height (Hillaire 2020).
const RAYLEIGH: [f32; 4] = [5.802e-3, 13.558e-3, 33.1e-3, 8.0];
/// The aerosol's (Mie) scale height, km, and its anisotropy.
const AEROSOL_HEIGHT: f32 = 1.2;
const MIE_G: f32 = 0.7;

/// The size of the tables' light (`SkyLight` in `skylight.wgsl`), and of the day's light at its end.
const LIGHT_SIZE: u64 = 24 * 16;
const DAY_SIZE: u64 = 3 * 16;

/// The day's light on the stage (`day_light` in `skylight.wgsl`), renderer units (luminance pre-exposed): the sun's
/// square on, `w` the pre-exposure (renderer units per cd/m2); the sky's above the horizon on up-facing ground, `w` the
/// gain from the tables' units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DayLight {
    pub sun: [f32; 4],
    pub sky: [f32; 4],
    pub mean_radiance: [f32; 4],
}

impl DayLight {
    /// The day's light on open faces against noon's, pre-exposed (`day_level` in `shader.wgsl`), in display level: 1
    /// by day, where the pre-exposure holds it, falling in twilight once the pre-exposure stops at the night's. `up` is
    /// the sine of the sun's or the moon's elevation. The fog's colour and the marks take it.
    pub fn level(&self, up: f32) -> f32 {
        let mean = luma(self.sky) + luma(self.sun) * (1.0 + up.abs()) * 0.25;
        (mean / DAY_MEAN).max(0.0).powf(1.0 / 2.2)
    }

    /// The sun's light on a face square to it and the sky's on open level ground, lux: a white face's luminance times
    /// pi, over the pre-exposure.
    pub fn lux(&self) -> [f32; 2] {
        [self.sun, self.sky].map(|c| luma(c) * std::f32::consts::PI / self.sun[3])
    }

    /// How much of the day's light on open ground is the sun's, 0 to 1 (0.9 under a clear noon sun, near 0 under a
    /// closed cloud), faded out as the sun nears the horizon (`up` its elevation's sine, from 0.1 to 0.35): the
    /// share of the exposure's `post::SUN_EXPOSURE` that applies.
    pub fn sun_share(&self, up: f32) -> f32 {
        let up = up.max(0.0);
        let sun = luma(self.sun) * up;
        let t = ((up - 0.1) / 0.25).clamp(0.0, 1.0);
        sun / (sun + luma(self.sky)).max(1e-6) * t * t * (3.0 - 2.0 * t)
    }

    /// The sky's and the direct light's against a sun 37.5 degrees up (`NOON_SKY`, `NOON_SUN`), in display level: the
    /// game's ambient and diffuse take them (the in-car view's light, the water's), so that its sun and sky keep the
    /// stage's proportions, the moon's at night.
    pub fn parts(&self) -> (f32, f32) {
        let part = |light: [f32; 4], noon: f32| (luma(light) / noon).max(0.0).powf(1.0 / 2.2);
        (part(self.sky, NOON_SKY), part(self.sun, NOON_SUN))
    }
}

fn luma(c: [f32; 4]) -> f32 {
    Vec3::new(c[0], c[1], c[2]).dot(LUMA)
}

/// The pre-exposed mean light of `DayLight::level` by day (`DAY_MEAN` in `shader.wgsl`): the open ground's white,
/// `OPEN_LIGHT` (1.93), times noon's mean over open share (`NOON_MEAN` over `NOON_OPEN`, `skylight.wgsl`).
const DAY_MEAN: f32 = 1.93 * 0.45 / 0.75;
/// The sky's and the sun's light, pre-exposed, for a sun 37.5 degrees up: the open ground's 1.93 with the sky's 20.1
/// percent (measured on 45_O), the sun's square on.
const NOON_SKY: f32 = 1.93 * 0.201;
const NOON_SUN: f32 = 1.93 * 0.799 / 0.609;

/// The sky tables' inputs (`Sky` in `skylight.wgsl`).
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct SkyUniform {
    to_sun: [f32; 4],
    rayleigh: [f32; 4],
    mie: [f32; 4],
    haze: [f32; 4],
    ground: [f32; 4],
    shape: [f32; 4],
    level: [f32; 4],
    moon: [f32; 4],
    night_sky: [f32; 4],
    /// The stage's sun tint (`Atmosphere::sun_tint`), `w` 1 when it has one.
    sun_tint: [f32; 4],
}

impl SkyUniform {
    /// The inputs of the transmittance and multiple scattering tables (the air and the ground, not the sun).
    fn medium(&self) -> [[f32; 4]; 4] {
        [self.rayleigh, self.mie, self.haze, self.ground]
    }

    /// Whether the sun is within a tenth of a degree of `other`'s, the levels within half a percent and the rest the
    /// same.
    fn close_to(&self, other: &SkyUniform) -> bool {
        let near = |a: f32, b: f32, tolerance: f32| (a - b).abs() <= tolerance * a.abs().max(b.abs()).max(1e-6);
        let sun = Vec3::from_slice(&self.to_sun[..3]).dot(Vec3::from_slice(&other.to_sun[..3]));
        sun >= 0.1f32.to_radians().cos()
            && self.medium() == other.medium()
            && near(self.shape[2], other.shape[2], 0.05)
            && [self.shape[0], self.shape[1], self.shape[3], self.level[1]]
                == [other.shape[0], other.shape[1], other.shape[3], other.level[1]]
            && near(self.moon[1], other.moon[1], 0.005)
    }
}

/// The moonlight (ours): from the clock's light from `relight::MOON_FROM` (`relight::Daylight::toward`), a full
/// moon's [`MOON_LUX`] times its phase's share (`Atmosphere::moon`, none below the horizon) above the air in [`MOON_COLOUR`] (sunlight the moon reflects, a little
/// redder), through the air by Kasten and Young's air mass and [`NIGHT_EXTINCTION`]; the sky it lights on up-facing
/// ground, [`MOON_SKY`] of the moon's square-on light (the day's tables give the sky 0.15 to 0.18 of the sun's for a sun
/// 10 to 38 degrees up, measured on 45_O), in the day sky's blue ([`NIGHT_SKY_HUE`]); and the night sky's own light,
/// [`AIRGLOW_LUX`] (airglow and stars). The sky's light goes into the tables (`moonlit` in `skylight.wgsl`); cloud
/// takes the moon's as it takes the sun's (the clouds' shadows, the overcast's share). Lux, square on for the moon and
/// on up-facing ground for the sky; none of the moon while the sun is up.
const MOON_LUX: f32 = 0.27;
const MOON_COLOUR: Vec3 = Vec3::new(1.05, 0.99, 0.9);
/// The visible extinction's optical depth of a clear sky (air 0.1, aerosol 0.1, ozone 0.03 at 550 nm).
const NIGHT_EXTINCTION: f32 = 0.25;
const MOON_SKY: f32 = 0.17;
const NIGHT_SKY_HUE: Vec3 = Vec3::new(0.8, 1.0, 1.4);
const AIRGLOW_LUX: f32 = 0.002;

fn moon_light(atmosphere: &Atmosphere) -> (Vec3, Vec3) {
    let sun_up = atmosphere.sun_elevation.is_none_or(|e| e >= crate::relight::MOON_FROM);
    let up = (-atmosphere.sun_direction.y).max(0.0);
    let moon = if sun_up || up <= 0.0 {
        0.0
    } else {
        let zenith = 90.0 - up.asin().to_degrees();
        let air_mass = 1.0 / (zenith.to_radians().cos() + 0.50572 * (96.07995 - zenith).powf(-1.6364));
        MOON_LUX * atmosphere.moon.map_or(1.0, |m| m.light) * (-NIGHT_EXTINCTION * air_mass).exp()
    };
    let sky = (MOON_SKY * moon + AIRGLOW_LUX) * NIGHT_SKY_HUE / NIGHT_SKY_HUE.dot(LUMA);
    (MOON_COLOUR / MOON_COLOUR.dot(LUMA) * moon, sky)
}

/// The renderer's units per cd/m2 at night, and the most the day's pre-exposure reaches (`NIGHT_PRE_EXPOSURE` in
/// `skylight.wgsl`): the moonlit night's earlier level (the open ground's white, `MOONLIGHT` times `NIGHT_ALBEDO` in
/// `night.wgsl`, 0.004 linear, for a full moon's 0.25 lux).
pub(crate) const NIGHT_PRE_EXPOSURE: f32 = 0.004 * std::f32::consts::PI / 0.25;

pub(crate) const LUMA: Vec3 = Vec3::new(0.2126, 0.7152, 0.0722);

/// Mie absorption over scattering (`MIE_ABSORPTION` in `skylight.wgsl`).
const MIE_ABSORPTION: f32 = 0.1;

/// The aerial table's own air as the froxel volume reads it (ours): `[rayleigh, aerosol with its absorption, haze]`
/// channel-mean extinctions per km and the eye's altitude in `w`, then each layer's scale height, km. The same medium
/// `medium` in `skylight.wgsl` integrates (the ozone aside, which lies 25 km up), so the volume's clear air is the
/// table's, not a floor of its own.
pub(crate) fn air_extinction(atmosphere: &Atmosphere) -> [[f32; 4]; 2] {
    sky_uniform(atmosphere).map_or([[0.0; 4]; 2], |s| {
        let mean = |c: [f32; 4]| (c[0] + c[1] + c[2]) / 3.0;
        [
            [mean(s.rayleigh), s.mie[0] * (1.0 + MIE_ABSORPTION), mean(s.haze), s.ground[3]],
            [s.rayleigh[3], s.mie[3], s.haze[3], 0.0],
        ]
    })
}

/// The sky for `atmosphere`, by day and by night (the tables then hold what is left of the twilight, and the moon's
/// light, [`moon_light`]).
pub(crate) fn sky_uniform(atmosphere: &Atmosphere) -> Option<SkyUniform> {
    let to_sun = -atmosphere.sun_direction;
    let elevation = atmosphere.sun_elevation.unwrap_or_else(|| to_sun.y.clamp(-1.0, 1.0).asin().to_degrees());
    // From `MOON_FROM` the clock's light is the moon's: the sun is where the clock puts it, else opposite the moon.
    let moon = elevation < crate::relight::MOON_FROM && atmosphere.sun_elevation.is_some();
    let flat = Vec3::new(to_sun.x, 0.0, to_sun.z).normalize_or(Vec3::X) * if moon { -1.0 } else { 1.0 };
    let to_sun = atmosphere
        .moon
        .map_or(flat * elevation.to_radians().cos() + Vec3::Y * elevation.to_radians().sin(), |m| m.to_sun);
    let words = atmosphere.section.as_deref().unwrap_or("").to_ascii_lowercase();
    let air = if words.contains("hazy") {
        &HAZY_AIR
    } else if atmosphere.precipitation() > 0.0 {
        &WET_AIR
    } else if atmosphere.overcast() {
        &GREY_AIR
    } else {
        atmosphere.climate.air()
    };
    let aerosol = air.aerosol;
    // The ground haze: what it hides at the air's reach along the ground, or under the row's fog (unless ours is off)
    // at its visibility (`FogEnd`).
    let fogged = atmosphere.use_fog && atmosphere.fog != Some(crate::atmosphere::Fog::Off);
    let (reach, hue) = if fogged { ((atmosphere.fog_end * 0.001).max(0.05), FOG_HUE) } else { (air.reach, air.hue) };
    let haze_height = air.height;
    let along = haze_at_eye(reach, aerosol);
    let hue = hue.max(Vec3::splat(1e-3)).powf(2.2);
    let haze = hue / luminance(hue) * along * (EYE_HEIGHT / haze_height).exp();
    let albedo = if snowy(atmosphere) {
        SNOW_ALBEDO
    } else if atmosphere.precipitation() > 0.0 {
        GROUND_ALBEDO * WET_DARKENING
    } else {
        GROUND_ALBEDO
    };
    let (moon, night_sky) = moon_light(atmosphere);
    let [grey, share] = shade_settings(atmosphere, elevation);
    Some(SkyUniform {
        to_sun: to_sun.extend(0.0).to_array(),
        rayleigh: RAYLEIGH,
        mie: Vec3::splat(aerosol / AEROSOL_HEIGHT).extend(AEROSOL_HEIGHT).to_array(),
        haze: haze.extend(haze_height).to_array(),
        ground: Vec3::splat(albedo).extend(EYE_HEIGHT).to_array(),
        // After sunset the sky's light falls about tenfold per 2.5 degrees: the gain keeps it in half floats.
        shape: [
            MIE_G,
            AERIAL_REACH,
            10f32.powf((-elevation).clamp(0.0, -crate::relight::PHYSICAL_NIGHT) / 2.5),
            f32::from(u8::from(atmosphere.overcast())),
        ],
        level: [0.0, atmosphere.cloud_cover(), grey, share],
        moon: moon
            .extend(if moon.max_element() > 0.0 { (-atmosphere.sun_direction.y).max(0.0) } else { 0.0 })
            .to_array(),
        night_sky: night_sky.extend(0.0).to_array(),
        sun_tint: atmosphere.sun_tint.map_or([0.0; 4], |t| t.extend(1.0).to_array()),
    })
}

/// The ground haze's extinction at the eye, per km, that with the aerosol's and the air's own hides [`FOG_COVER`] at
/// `reach` km (none where they already do).
fn haze_at_eye(reach: f32, aerosol: f32) -> f32 {
    let at_eye = |ground: f32, height: f32| ground * (-EYE_HEIGHT / height).exp();
    let own = at_eye(aerosol / AEROSOL_HEIGHT * (1.0 + MIE_ABSORPTION), AEROSOL_HEIGHT)
        + at_eye(luminance(Vec3::from_slice(&RAYLEIGH[..3])), RAYLEIGH[3]);
    (-(1.0 - FOG_COVER).ln() / reach - own).clamp(0.0, 8.0)
}

fn luminance(c: Vec3) -> f32 {
    c.dot(LUMA).max(1e-6)
}

/// Whether the stage's land is snow: the section's row names snow, its map is one of the arctic's (10 to 19), or the
/// stage's own files say so ([`Atmosphere::snow_stage`]: RallySimFans' snow stages, Pian del Colle and Peklo among
/// them, have rows without the word).
pub(crate) fn snowy(atmosphere: &Atmosphere) -> bool {
    let words = atmosphere.section.as_deref().unwrap_or("").to_ascii_lowercase();
    atmosphere.snow_stage || words.contains("snow") || section_map(&words).is_some_and(|map| (10..20).contains(&map))
}

/// The map number a section's name starts with (`54` in `54e_crisp_clear`).
fn section_map(words: &str) -> Option<u32> {
    let digits: String = words.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The sky tables on the GPU and the passes that fill them.
pub(crate) struct SkyLight {
    uniform: wgpu::Buffer,
    passes: [Pass; 6],
    cube: [Pass; CUBE_LEVELS as usize],
    /// The inputs the tables were last drawn for.
    drawn: Cell<Option<SkyUniform>>,
    /// The day's light from the tables last drawn (`day_light` in `skylight.wgsl`), read back once they are.
    day: Cell<Option<DayLight>>,
    readback: wgpu::Buffer,
    /// What the stage shader binds (`sky_lut.wgsl`).
    pub(crate) sky_view: wgpu::TextureView,
    pub(crate) aerial: wgpu::TextureView,
    /// The volume reads this alongside `aerial` where trees, terrain or clouds block the sun.
    pub(crate) aerial_shade: wgpu::TextureView,
    pub(crate) cube_view: wgpu::TextureView,
    pub(crate) light: wgpu::Buffer,
}

/// One compute pass: its pipeline, bind groups and workgroup counts.
struct Pass {
    pipeline: wgpu::ComputePipeline,
    groups: Vec<wgpu::BindGroup>,
    workgroups: (u32, u32, u32),
}

impl SkyLight {
    pub(crate) fn new(device: &wgpu::Device) -> SkyLight {
        let texture = |label, (width, height): (u32, u32), layers: u32, dimension, levels: u32| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: layers },
                mip_level_count: levels,
                sample_count: 1,
                dimension,
                format: FORMAT,
                // The air fit's probe reads the tables back (`fit`).
                usage: wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | if cfg!(test) { wgpu::TextureUsages::COPY_SRC } else { wgpu::TextureUsages::empty() },
                view_formats: &[],
            })
        };
        let d2 = wgpu::TextureDimension::D2;
        let transmittance = texture("sky transmittance", TRANSMITTANCE_SIZE, 1, d2, 1);
        let multiscatter = texture("sky multiple scattering", (MULTISCATTER_SIZE, MULTISCATTER_SIZE), 1, d2, 1);
        let sky_view = texture("sky view", SKY_VIEW_SIZE, 1, d2, 1);
        let shown = texture("sky view shown", SKY_VIEW_SIZE, 1, d2, 1);
        let aerial = |label| texture(label, (AERIAL_SIZE, AERIAL_SIZE), AERIAL_SIZE, wgpu::TextureDimension::D3, 1);
        let cube = texture("sky cube", (CUBE_SIZE, CUBE_SIZE), 6, d2, CUBE_LEVELS);
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let uniform = gpu_util::uniform_buffer(device, "sky", size_of::<SkyUniform>());
        // Nine harmonics, the scale, the sunlight, the nine of the sky alone, the white balance and the day's light
        // (`SkyLight` in `skylight.wgsl`).
        let light = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky light"),
            size: LIGHT_SIZE,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("day light"),
            size: DAY_SIZE,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = gpu_util::linear_clamp(device, "sky tables");
        let shader = gpu_util::shader(device, "sky tables", SHADER);
        let views = [&transmittance, &multiscatter, &sky_view].map(view);
        let aerial_view = view(&aerial("sky aerial"));
        let aerial_shade = view(&aerial("sky aerial shade"));
        let shown_view = view(&shown);
        // Each pass's bindings in group 0 (`skylight.wgsl`), as its entry point uses them.
        let resource = |binding: u32| match binding {
            0 => uniform.as_entire_binding(),
            1 => wgpu::BindingResource::Sampler(&sampler),
            2..=4 => wgpu::BindingResource::TextureView(&views[binding as usize - 2]),
            5..=7 => wgpu::BindingResource::TextureView(&views[binding as usize - 5]),
            8 => wgpu::BindingResource::TextureView(&aerial_view),
            9 => light.as_entire_binding(),
            10 => wgpu::BindingResource::TextureView(&shown_view),
            11 => wgpu::BindingResource::TextureView(&aerial_shade),
            _ => unreachable!(),
        };
        let pass = |entry: &str,
                    bindings: &[u32],
                    workgroups: (u32, u32, u32),
                    extra: Option<&[wgpu::BindGroupEntry]>| {
            let pipeline = gpu_util::compute_pipeline(device, entry, &shader, entry);
            let entries: Vec<_> =
                bindings.iter().map(|&binding| wgpu::BindGroupEntry { binding, resource: resource(binding) }).collect();
            let mut groups = vec![device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(entry),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            })];
            if let Some(extra) = extra {
                groups.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(entry),
                    layout: &pipeline.get_bind_group_layout(1),
                    entries: extra,
                }));
            }
            Pass { pipeline, groups, workgroups }
        };
        let groups = |(width, height): (u32, u32)| (width.div_ceil(8), height.div_ceil(8), 1);
        let passes = [
            pass("cs_transmittance", &[0, 5], groups(TRANSMITTANCE_SIZE), None),
            pass("cs_multiscatter", &[0, 1, 2, 6], groups((MULTISCATTER_SIZE, MULTISCATTER_SIZE)), None),
            pass("cs_skyview", &[0, 1, 2, 3, 7], groups(SKY_VIEW_SIZE), None),
            // The light before the aerial table, which holds the haze's colour at its scale.
            pass("cs_light", &[0, 1, 2, 4, 9], (1, 1, 1), None),
            pass("cs_shown", &[0, 4, 9, 10], groups(SKY_VIEW_SIZE), None),
            pass("cs_aerial", &[0, 1, 2, 3, 8, 9, 11], groups((AERIAL_SIZE, AERIAL_SIZE)), None),
        ];
        let cube_passes = std::array::from_fn(|level| {
            let level = level as u32;
            let size = CUBE_SIZE >> level;
            let blur = level as f32 / (CUBE_LEVELS - 1) as f32;
            let level_uniform = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("sky cube level"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM,
                mapped_at_creation: true,
            });
            level_uniform.slice(..).get_mapped_range_mut().expect("mapped at creation").copy_from_slice(bytes_of(&[
                blur,
                size as f32,
                0.0,
                0.0,
            ]));
            level_uniform.unmap();
            let target = cube.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            });
            let extra = [
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&target) },
                wgpu::BindGroupEntry { binding: 1, resource: level_uniform.as_entire_binding() },
            ];
            let (x, y, _) = groups((size, size));
            pass("cs_cube", &[0, 1, 4, 9], (x, y, 6), Some(&extra))
        });
        SkyLight {
            uniform,
            passes,
            cube: cube_passes,
            drawn: Cell::new(None),
            day: Cell::new(None),
            readback,
            sky_view: shown_view,
            aerial: aerial_view,
            aerial_shade,
            cube_view: cube.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::Cube),
                ..Default::default()
            }),
            light,
        }
    }

    /// Whether the tables hold `sky` already, or a sky too close to it to tell apart (a clock's sun moves a tenth of a
    /// degree in about 25 s).
    pub(crate) fn holds(&self, sky: &SkyUniform) -> bool {
        self.drawn.get().is_some_and(|drawn| drawn.close_to(sky))
    }

    /// Draws the tables for `sky` into `encoder`; the air's tables only when the air changed.
    pub(crate) fn update(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, sky: &SkyUniform) {
        let drawn = self.drawn.get();
        queue.write_buffer(&self.uniform, 0, bytes_of(sky));
        let air = drawn.is_none_or(|d| d.medium() != sky.medium());
        let mut pass = encoder
            .begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("sky tables"), timestamp_writes: None });
        let first = if air { 0 } else { 2 };
        for p in self.passes[first..].iter().chain(&self.cube) {
            pass.set_pipeline(&p.pipeline);
            for (index, group) in p.groups.iter().enumerate() {
                pass.set_bind_group(index as u32, group, &[]);
            }
            pass.dispatch_workgroups(p.workgroups.0, p.workgroups.1, p.workgroups.2);
        }
        drop(pass);
        encoder.copy_buffer_to_buffer(&self.light, LIGHT_SIZE - DAY_SIZE, &self.readback, 0, DAY_SIZE);
        self.drawn.set(Some(*sky));
        self.day.set(None);
    }

    /// The day's light of the tables last drawn, read back (waiting for the GPU) the first time after they are.
    pub(crate) fn day(&self, device: &wgpu::Device) -> Option<DayLight> {
        self.drawn.get()?;
        if self.day.get().is_none() {
            let slice = self.readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |_| {});
            device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
            let v: [f32; 12] = bytemuck::pod_read_unaligned(&slice.get_mapped_range().ok()?);
            self.readback.unmap();
            self.day.set(Some(DayLight {
                sun: v[..4].try_into().unwrap(),
                sky: v[4..8].try_into().unwrap(),
                mean_radiance: v[8..].try_into().unwrap(),
            }));
        }
        self.day.get()
    }
}

#[cfg(test)]
mod fit;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shade_follows_the_sun_unless_the_stage_sets_it() {
        let mut a = Atmosphere::default();
        assert_eq!(shade_settings(&a, -2.0), [0.0, NIGHT_AMBIENT_SHARE]);
        assert_eq!(shade_settings(&a, 45.0), [0.0, AMBIENT_SHARE]);
        let [grey, share] = shade_settings(&a, 10.0);
        assert!((grey - 0.3).abs() < 1e-6);
        assert_eq!(share, AMBIENT_SHARE);
        a.section = Some("41M_heavyrain_heavycloud".into());
        assert_eq!(shade_settings(&a, 10.0), [0.0, OVERCAST_AMBIENT_SHARE]);
        assert_eq!(shade_settings(&a, -2.0), [0.0, NIGHT_AMBIENT_SHARE]);
        assert_eq!(shade_settings(&Atmosphere { night: true, ..a.clone() }, 10.0), [0.0, NIGHT_AMBIENT_SHARE]);
        a.sky_tint = Some(0.75);
        a.ambient_share = Some(1.0);
        assert_eq!(shade_settings(&a, 10.0), [0.25, 1.0]);
    }

    #[test]
    fn the_volume_reads_the_tables_air() {
        // At the eye's altitude the clear air's extinction is Rayleigh's mean plus the aerosol's and the haze's, per km.
        let sum = |a: &Atmosphere| {
            let [e, h] = air_extinction(a);
            assert!(h[0] == 8.0 && e[3] == EYE_HEIGHT);
            (e[0] * (-e[3] / h[0]).exp() + e[1] * (-e[3] / h[1]).exp() + e[2] * (-e[3] / h[2]).exp()) * 1e-3
        };
        let clear = sum(&Atmosphere::default());
        let hazy = sum(&Atmosphere { section: Some("10O_E_hazy_clear".into()), ..Atmosphere::default() });
        assert!((5e-5..3e-4).contains(&clear), "{clear}");
        assert!(hazy > clear);
    }

    #[test]
    fn a_snow_row_an_arctic_map_or_a_snow_stage_is_snow() {
        let of = |section: &str| snowy(&Atmosphere { section: Some(section.into()), ..Atmosphere::default() });
        assert!(of("54O_E_lightsnow_heavycloud") && of("10O_N_nosnow_lightcloud"));
        assert!(!of("54E_crisp_clear") && !of("54O_E_heavyrain_heavycloud"));
        let stage = Atmosphere { section: Some("54E_crisp_clear".into()), snow_stage: true, ..Atmosphere::default() };
        assert!(snowy(&stage));
    }

    #[test]
    fn the_air_is_ours_and_the_fog_sets_only_its_reach() {
        let clear = Atmosphere { section: Some("54E_crisp_clear".into()), fog_end: 975.0, ..Atmosphere::default() };
        let plain = Atmosphere { section: Some("54E_clear".into()), fog_end: 80_000.0, ..clear.clone() };
        let warm = Atmosphere { fog_color: Vec3::new(0.9, 0.6, 0.3), ..clear.clone() };
        let [haze, plain_haze, warm_haze] = [&clear, &plain, &warm].map(|a| sky_uniform(a).unwrap().haze);
        // Without fog neither the section's `FogEnd`, its fog colour nor a plain word moves the clear day's blue haze.
        assert_eq!(plain_haze, haze);
        assert_eq!(warm_haze, haze);
        assert!(haze[2] > haze[0]);
        // Fog: the section's `FogEnd` its reach, grey.
        let fog = sky_uniform(&Atmosphere { use_fog: true, fog_end: 300.0, ..warm.clone() }).unwrap().haze;
        assert!(fog[1] > 10.0 * haze[1]);
        assert!(fog[0] < fog[2]);
        // `hazy` keeps a thicker, deeper haze and aerosol; the place's climate only on a clear day.
        let hazy = Atmosphere { section: Some("54E_hazy_clear".into()), ..clear.clone() };
        let [hazy_sky, clear_sky] = [&hazy, &clear].map(|a| sky_uniform(a).unwrap());
        assert!(hazy_sky.haze[3] > haze[3] && hazy_sky.mie[0] > clear_sky.mie[0]);
        let arid = |a: &Atmosphere| Atmosphere { climate: Climate::Arid, ..a.clone() };
        assert!(sky_uniform(&arid(&clear)).unwrap().mie[0] > clear_sky.mie[0]);
        assert_eq!(sky_uniform(&arid(&hazy)).unwrap().mie, hazy_sky.mie);
    }

    #[test]
    fn the_climates_thicken_from_clean_to_arid_under_the_hazy_row() {
        let sky = |climate| {
            sky_uniform(&Atmosphere { section: Some("54E_crisp_clear".into()), climate, ..Atmosphere::default() })
                .unwrap()
        };
        let skies = [Climate::Clean, Climate::Maritime, Climate::Continental, Climate::Arid].map(sky);
        assert!(skies.windows(2).all(|w| w[0].mie[0] <= w[1].mie[0]) && skies[0].mie[0] < skies[3].mie[0]);
        // The haze and the aerosol together: the arid air's is all aerosol.
        let ground = |s: &SkyUniform| luminance(Vec3::from_slice(&s.haze[..3])) + s.mie[0];
        assert!(skies[1..].iter().all(|s| ground(s) > ground(&skies[0])));
        const { assert!(ARID_AIR.aerosol < HAZY_AIR.aerosol && ARID_AIR.reach > HAZY_AIR.reach) };
    }

    #[test]
    fn an_overcast_sky_sees_farther_than_rain_whatever_the_climate() {
        use crate::atmosphere::{Clouds, Rain};
        let grey = Atmosphere {
            section: Some("54E_crisp_clear".into()),
            clouds: Some(Clouds::Heavy),
            ..Atmosphere::default()
        };
        let wet = Atmosphere { rain: Some(Rain::Heavy), ..grey.clone() };
        let [grey_haze, wet_haze] = [&grey, &wet].map(|a| sky_uniform(a).unwrap().haze);
        assert!(wet_haze[1] > 2.0 * grey_haze[1]);
        let arid = sky_uniform(&Atmosphere { climate: Climate::Arid, ..grey.clone() }).unwrap().haze;
        assert_eq!(arid, grey_haze);
    }

    #[test]
    fn the_sun_keeps_its_true_elevation_and_the_gain_follows_dusk() {
        let mut a = Atmosphere::default();
        let day = sky_uniform(&a).unwrap();
        assert!((Vec3::from_slice(&day.to_sun[..3]) + a.sun_direction).length() < 1e-5);
        assert_eq!(day.shape[2], 1.0);
        a.sun_elevation = Some(-5.0);
        let dusk = sky_uniform(&a).unwrap();
        assert!((dusk.to_sun[1] - (-5f32).to_radians().sin()).abs() < 1e-6);
        assert!((dusk.shape[2] - 100.0).abs() < 1e-3);
        // The air is the same, so only the sun's tables are drawn again.
        assert_eq!(day.medium(), dusk.medium());
    }

    /// The visibility drawn, km (95 % hidden: optical depth 3), is 2.5 times the air's reach, or the row's fog's: the
    /// haze, the aerosol and the air together. The aerosol alone holds the arid and the overcast air nearer.
    #[test]
    fn the_whole_air_hides_the_stage_at_its_reach() {
        let visibility = |a: &Atmosphere| {
            let s = sky_uniform(a).unwrap();
            let at_eye = |c: [f32; 4]| luminance(Vec3::from_slice(&c[..3])) * (-EYE_HEIGHT / c[3]).exp();
            3.0 / (at_eye(s.rayleigh) + at_eye(s.mie) * (1.0 + MIE_ABSORPTION) + at_eye(s.haze))
        };
        let row = |name: &str, climate| Atmosphere { section: Some(name.into()), climate, ..Atmosphere::default() };
        let clear = |climate| row("54E_crisp_clear", climate);
        let airs = [
            (clear(Climate::Clean), 47.0),
            (clear(Climate::Maritime), 32.5),
            (clear(Climate::Continental), 37.0),
            (clear(Climate::Arid), 29.7),
            (row("54E_crisp_heavycloud", Climate::Maritime), 35.9),
            (row("54E_hazy_clear", Climate::Maritime), 10.0),
            (row("54E_lightrain_heavycloud", Climate::Maritime), 7.0),
            (Atmosphere { use_fog: true, fog_end: 1000.0, ..clear(Climate::Maritime) }, 2.5),
        ];
        for (air, km) in airs {
            let drawn = visibility(&air);
            assert!((drawn / km - 1.0).abs() < 0.02, "{:?} {:?}: {drawn} km, not {km}", air.section, air.climate);
        }
    }

    #[test]
    fn a_moving_clock_redraws_every_tenth_of_a_degree() {
        let sky = |elevation: f32| {
            sky_uniform(&Atmosphere { sun_elevation: Some(elevation), ..Atmosphere::default() }).unwrap()
        };
        assert!(sky(20.0).close_to(&sky(20.05)));
        assert!(!sky(20.0).close_to(&sky(20.2)));
        let cloudy = Atmosphere { section: Some("54E_crisp_partcloud".into()), ..Atmosphere::default() };
        assert!(!sky(20.0).close_to(&sky_uniform(&cloudy).unwrap()));
    }

    #[test]
    fn snow_stages_have_a_bright_ground() {
        let snow = Atmosphere { section: Some("10O_N_heavysnow_heavycloud".into()), ..Atmosphere::default() };
        let gravel = Atmosphere { section: Some("54E_crisp_clear".into()), ..Atmosphere::default() };
        assert!(sky_uniform(&snow).unwrap().ground[0] > sky_uniform(&gravel).unwrap().ground[0]);
    }
}

#[cfg(test)]
crate::shader_check::wgsl_layout!(
    the_sky_keeps_the_shaders_layout,
    SHADER,
    "Sky",
    SkyUniform { to_sun, rayleigh, mie, haze, ground, shape, level, moon, night_sky, sun_tint }
);
