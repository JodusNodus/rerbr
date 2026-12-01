//! A stage's light and haze from `Maps/TrackSettings.ini`: the sun direction, the ambient and diffuse colours, the
//! car lighting scales and the fog. The file has sections named `NN[MNEO]_[E_]preset_cloud` (for example
//! `[54E_crisp_clear]`, `[54O_E_lightrain_heavycloud]`). The game builds the name from the weather daemon's state,
//! which is not decoded (`notes/formats.md` "Shaders and vertex layouts", Clouds and sky), so the section is picked here by the stage
//! name and a preference per weather ([`section_name`]): a renderer choice, not the game's rule.
//!
//! How the values are drawn is also ours. The game's stage colour comes from its scattering shaders (`c55`-`c66`,
//! not reproduced); the renderer uses the section's linear fog (`FogStart`, `FogEnd`, `Fog*`) as the haze, also when
//! `UseFog` is false (then the values are a far, sky-blue haze that stands in for the scattering).
//!
//! `Superbowl_Scale` (settings `+0x20`) scales the backdrop's view depth in the scattering shader (`c66.x`, set by
//! the superbowl draw 0x1002f0c0; the stage's draw sets 1): [`Atmosphere::superbowl_fog`]. `LoadSkySettings`
//! (0x100526f0) copies `CloudName` to `+0x60`, past the scales. `Cloud_Scale` is not used here.

use glam::Vec3;
use rbr_formats::ini::{self, Section};
use rbr_formats::{embedded, rsf, stage_files};
use std::path::Path;

use crate::stage::Weather;

/// The light and haze a stage is drawn with.
#[derive(Debug, Clone, PartialEq)]
pub struct Atmosphere {
    /// The `TrackSettings.ini` section the values come from, `None` for the defaults.
    pub section: Option<String>,
    /// The direction the sunlight travels (`SunDir`, stage space, pointing down).
    pub sun_direction: Vec3,
    /// `Ambient{Red,Green,Blue}` and `Diffuse{Red,Green,Blue}`.
    pub ambient: Vec3,
    pub diffuse: Vec3,
    /// `Car_Ambient_Lighting` and `Car_Diffuse_Lighting`: scales of the two terms on the car.
    pub car_ambient: f32,
    pub car_diffuse: f32,
    /// `Car_Shadow_Alpha`: how much the car's sun shadow darkens the stage (0 in the overcast sections).
    pub car_shadow: f32,
    /// `Car_Deep_Shadow_Alpha`: how much the car's contact shadow darkens the ground under it (in 22 sections; the
    /// game's default, 1, elsewhere).
    pub car_deep_shadow: f32,
    /// `Fog{Red,Green,Blue}`, `FogStart` and `FogEnd`, metres from the eye. `UseFog` picks the sky colour
    /// ([`Atmosphere::zenith`]): a fogged section's sky is its fog. Without `UseFog`, `FogEnd` no nearer than
    /// [`CLEAR_FOG_END`].
    pub fog_color: Vec3,
    pub fog_start: f32,
    pub fog_end: f32,
    pub use_fog: bool,
    /// `SuperbowlFogStart` and `SuperbowlFogEnd`: the fog range of the far backdrop (the stage's sky faces, `(1,3)`,
    /// named `... SUPERBOWL.KSH`).
    pub superbowl_fog_start: f32,
    pub superbowl_fog_end: f32,
    /// `Superbowl_Scale`: the backdrop's view depth scale in the game's scattering ([`Atmosphere::superbowl_fog`]).
    pub superbowl_scale: f32,
    /// `CloudName`: the global cloud face the section shows (`stage::cloud_shows`), `None` without a section.
    pub cloud_name: Option<String>,
    /// `SkyboxSaturation`: under `UseFog`, how much of the clouds shows through the fog ([`Atmosphere::cloud_haze`]).
    pub skybox_saturation: f32,
    /// Drawn at night ([`Atmosphere::night`]).
    pub night: bool,
    /// The sun's true elevation, degrees, when a clock sets it (`relight::Clock`; `sun_direction` stays at least 2
    /// degrees up): the physically based sky's twilight (`skylight.rs`).
    pub sun_elevation: Option<f32>,
    /// The clear day's aerosol optical depth and ground haze hue (display colour) in place of ours (a converted
    /// stage's `[ReRbrAir]`; `skylight::CLEAR_AIR`).
    pub aerosol: Option<f32>,
    pub haze_hue: Option<Vec3>,
    /// The distance at which the ground haze hides `skylight::FOG_COVER` of the land, km, in any weather but fog, in
    /// place of the weather's (a converted stage's `[ReRbrAir]` `reach`: the day it was made from).
    pub haze_reach: Option<f32>,
    /// The share of the height fog's dawn and dusk mist (`height_fog.rs`; a converted stage's `[ReRbrAir]`), else all.
    pub mist: Option<f32>,
    /// How much of the sky's colour the stage's ambient keeps, 0 its luminance in grey to 1 ours (a converted stage's
    /// `[ReRbrAir]` `sky_tint`, for bakes that carry their own ambient), else 1.
    pub sky_tint: Option<f32>,
    /// A converted stage's `[ReRbrAir]` grade, on top of the weather's (`post::conditions`): the saturation and the
    /// exposure scale, and the sun's tint of unit luminance (`skylight::sky_uniform`); absent leaves the frame as it was.
    pub saturation: Option<f32>,
    pub exposure: Option<f32>,
    pub sun_tint: Option<Vec3>,
    /// The stops a sunlit day is exposed down by under our sun lighting, else `post::SUN_EXPOSURE` (`[ReRbrAir]` `sun_stops`).
    pub sun_stops: Option<f32>,
    /// A converted stage's colour look-up table (`[ReRbrAir]` `grade`): [`post::GRADE_BYTES`](crate::post::GRADE_BYTES) of
    /// RGBA, 32 x 16 x 16 (x green, y red, z blue), which the post pass applies last, to the display-coded frame.
    pub grade: Option<std::sync::Arc<[u8]>>,
    /// Toward the stage's north, when the stage states it (a converted stage's `[ReRbrAir]`): the clock's sun path
    /// turns from it (`relight::Clock`), else from the bake's sun.
    pub north: Option<Vec3>,
    /// The moon's place and phase when a clock sets it with the physical light (`relight::Clock`; `sun_direction` is
    /// then from the moon), else a full moon opposite the sun.
    pub moon: Option<crate::relight::Moon>,
    /// The local solar hour when a clock sets it (`relight::Clock`): the height fog's morning mist lasts longer than
    /// the evening's (`height_fog.rs`).
    pub solar_hour: Option<f32>,
    /// The baked vertex light relit from its bake's sun to `sun_direction` (`relight`; ours).
    pub relight: Option<crate::relight::Relight>,
    /// Our fog in place of the section's (`viewer --fog`, the launcher's Fog), `None` for the section's own.
    pub fog: Option<Fog>,
    /// Our cloud cover in place of the section's (`viewer --clouds`, the launcher's Clouds), `None` for the section's.
    pub clouds: Option<Clouds>,
    /// Our rain or snow in place of the section's (`viewer --precipitation`, the launcher's Rain / snow), `None` for the
    /// section's. Presentation only: the road's wetness stays the weather's.
    pub rain: Option<Rain>,
    /// The time of day the stage's author states in words and where the words are (`TimeWord::parse`): the
    /// section's `Comment`, else the stage's name. `relight::stated_hour` turns it into the clock's start.
    pub stated_time: Option<(TimeWord, TimeSource)>,
}

/// A time of day an author states in words (ours): only these three, since the bake's fitted hour fits plain
/// morning, noon and evening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeWord {
    Night,
    Dawn,
    Sunset,
}

/// Where a [`TimeWord`] was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeSource {
    Comment,
    Name,
}

impl TimeSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Comment => "comment",
            Self::Name => "name",
        }
    }
}

impl TimeWord {
    /// The first time-of-day word in `text`, matched case-insensitively on whole words (CamelCase joins like
    /// `NocheLlovizna` split): the English, Spanish, French, Italian, German, Czech and Finnish words the installed
    /// `Comment`s and stage names use. "Dark" counts as a lone comment. A stage `name` leaves out `alba` and `noc`,
    /// which are places there. Weather words and plain morning, noon and evening are ignored.
    pub fn parse(text: &str, name: bool) -> Option<TimeWord> {
        let mut split = String::new();
        let mut last_lower = false;
        for c in text.chars() {
            if c.is_uppercase() && last_lower {
                split.push(' ');
            }
            last_lower = c.is_lowercase();
            split.push(c);
        }
        let words: Vec<String> = split
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(|w| w.to_lowercase().replace('ú', "u"))
            .collect();
        let found = words.iter().find_map(|w| match w.as_str() {
            "night" | "noche" | "nuit" | "notte" | "nacht" | "yö" => Some(TimeWord::Night),
            "noc" if !name => Some(TimeWord::Night),
            "dawn" | "amanecer" | "aube" | "sunrise" => Some(TimeWord::Dawn),
            "alba" if !name => Some(TimeWord::Dawn),
            "sunset" | "atardecer" | "dusk" | "crepusculo" | "tramonto" => Some(TimeWord::Sunset),
            _ => None,
        });
        let start_of_the_day = words.windows(4).any(|w| w == ["start", "of", "the", "day"]);
        let dark = matches!(words.as_slice(), [w] if matches!(w.as_str(), "dark" | "oscura" | "oscuro"));
        found.or(start_of_the_day.then_some(TimeWord::Dawn)).or(dark.then_some(TimeWord::Night))
    }
}

/// A fog chosen over the section's (ours, `height_fog.rs`): none, or a light or heavy fog under any sky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fog {
    Off,
    Light,
    Heavy,
}

impl Fog {
    /// `off`, `light` or `heavy`.
    pub fn parse(text: &str) -> Option<Fog> {
        Some(match text {
            "off" => Fog::Off,
            "light" => Fog::Light,
            "heavy" => Fog::Heavy,
            _ => return None,
        })
    }
}

/// A cloud cover chosen over the section's (ours): the section names' cloud words and a thin dimpled layer, under any
/// weather.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clouds {
    Clear,
    /// A thin, dimpled high layer (altocumulus) over a few low cumulus.
    Dimpled,
    Partly,
    /// Broken cloud (5 to 7 oktas), the sun breaking through.
    Broken,
    Heavy,
}

/// What falls, chosen over the section's (ours): nothing, or a light, moderate or heavy rain, snow on the snowy stages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rain {
    None,
    Light,
    /// Between the two: the wet weather where the section names no preset.
    Moderate,
    Heavy,
}

impl Rain {
    /// `none`, `light`, `moderate` or `heavy`.
    pub fn parse(text: &str) -> Option<Rain> {
        Some(match text {
            "none" => Rain::None,
            "light" => Rain::Light,
            "moderate" => Rain::Moderate,
            "heavy" => Rain::Heavy,
            _ => return None,
        })
    }

    /// How hard it falls, 0 to 1 (the weather daemon's amount over 100: 0, 50, 100).
    pub fn intensity(self) -> f32 {
        [0.0, 0.5, 0.75, 1.0][self as usize]
    }

    /// The section's weather preset (`lightrain`, `heavyrain`, `lightsnow`, `heavysnow`; weather ids 3, 4, 6 and 7):
    /// how hard it falls, and whether it snows.
    pub fn preset(section: Option<&str>) -> Option<(Rain, bool)> {
        let section = section?.to_ascii_lowercase();
        let preset = ["lightrain", "heavyrain", "lightsnow", "heavysnow"].into_iter().find(|p| section.contains(p))?;
        Some((if preset.starts_with("heavy") { Rain::Heavy } else { Rain::Light }, preset.ends_with("snow")))
    }

    /// Our rain or snow for the road's `weather` (ours, `--enhance particles` without `--precipitation`): the wet
    /// weather's by the section's preset, moderate where it names none; none on a damp road (a drying one) or a dry one.
    pub fn of_weather(section: Option<&str>, weather: Weather) -> Rain {
        match weather {
            Weather::Wet => Rain::preset(section).map_or(Rain::Moderate, |(rain, _)| rain),
            Weather::Damp | Weather::Dry => Rain::None,
        }
    }
}

impl Clouds {
    /// `clear`, `dimpled`, `partly`, `broken` or `heavy`; `light`, the word the broken cover had, still reads as it.
    pub fn parse(text: &str) -> Option<Clouds> {
        Some(match text {
            "clear" => Clouds::Clear,
            "dimpled" => Clouds::Dimpled,
            "partly" => Clouds::Partly,
            "broken" | "light" => Clouds::Broken,
            "heavy" => Clouds::Heavy,
            _ => return None,
        })
    }
}

/// The sky's colour overhead when the section has no fog (ours; the game's sky dome colour is not reproduced).
const CLEAR_ZENITH: Vec3 = Vec3::new(0.30, 0.46, 0.74);

/// The night sky overhead under a clear sky (`NIGHT_ZENITH` in `night.wgsl`).
const NIGHT_ZENITH: Vec3 = Vec3::new(0.015, 0.025, 0.06);
/// The moon's light on the stage under a clear sky, as a share of the day's on open ground: a moonlit night as the eye
/// adapted to it sees it, the land and the tree lines readable in blue-grey ([`Atmosphere::moonlight`]).
const MOONLIGHT: Vec3 = Vec3::new(0.275, 0.325, 0.475);
/// The night's light under heavy cloud, as a share of a clear night's: the cloud hides the moon.
const OVERCAST_NIGHT: f32 = 0.4;

/// The most the haze covers when the section has no fog (`UseFog = false`; ours).
const CLEAR_HAZE: f32 = 0.6;
/// The nearest a section without fog has its haze end, metres (ours). The game draws no linear fog then, so `FogEnd`
/// is left over: the retail sections end at 645 m or farther but 69's light fog (315) and the Rally School's (71, 195),
/// and some RSF ones at 120 to 215 m (`580M_crisp_clear`, 307, 509) or below zero (568), which hid the stage in a
/// white wall.
const CLEAR_FOG_END: f32 = 600.0;

/// The most the clouds fade into the sky under `UseFog` (ours). The game's `1 - SkyboxSaturation` is mostly 0.84 to 1
/// in the rain and snow sections, which leaves an almost plain sky; capped, the overcast keeps a soft structure.
const CLOUD_HAZE: f32 = 0.7;

impl Default for Atmosphere {
    /// The values most sections share (`[54E_crisp_clear]`), with a sun from the front left. Used for the car shown
    /// alone and when the file or the section is missing.
    fn default() -> Self {
        Atmosphere {
            section: None,
            sun_direction: Vec3::new(0.6, -0.6, 0.5).normalize(),
            ambient: Vec3::splat(0.5),
            diffuse: Vec3::splat(0.5),
            car_ambient: 1.74,
            car_diffuse: 1.9,
            car_shadow: 0.24,
            car_deep_shadow: 1.0,
            fog_color: Vec3::new(0.49, 0.62, 0.79),
            fog_start: 259.0,
            fog_end: 975.0,
            use_fog: false,
            superbowl_fog_start: -3760.0,
            superbowl_fog_end: 7960.0,
            superbowl_scale: 0.6,
            cloud_name: None,
            skybox_saturation: 0.45,
            night: false,
            sun_elevation: None,
            aerosol: None,
            haze_hue: None,
            haze_reach: None,
            mist: None,
            sky_tint: None,
            saturation: None,
            exposure: None,
            sun_tint: None,
            sun_stops: None,
            grade: None,
            north: None,
            moon: None,
            solar_hour: None,
            relight: None,
            fog: None,
            clouds: None,
            rain: None,
            stated_time: None,
        }
    }
}

impl Atmosphere {
    /// The section for stage `name` (for example `track-54_E`) and `weather` (`dry`, `damp` or `wet`) in
    /// `maps/TrackSettings.ini`, or the compiled-in base layer's map-41 sky sections when the file is missing
    /// (disc-less), or the defaults when neither has a matching section. A stage in a folder of
    /// its own (`rbr_formats::stage_files`) looks in its `TrackSettings<id>.ini` first (RallySimFans).
    /// The section `sky` names (the weather row's, `stage::Sky`) when the file has it, else one picked by `weather`.
    pub fn load(maps: &Path, name: &str, weather: &str, sky: Option<&str>) -> Atmosphere {
        let own = stage_files::folder(name)
            .zip(stage_files::parts(name))
            .and_then(|(folder, (id, _))| rsf::settings_text(folder, id));
        let retail = || {
            std::fs::read(maps.join("TrackSettings.ini"))
                .ok()
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                // No retail file (disc-less): the embedded map-41 sections. The maps file always wins.
                .or_else(|| embedded::get("Maps\\TrackSettings.ini").map(|b| String::from_utf8_lossy(b).into_owned()))
        };
        let track = stage_files::name(name);
        [own, retail()]
            .into_iter()
            .flatten()
            .filter_map(|text| ini::parse(&text).ok())
            .find_map(|sections| {
                let named = sky.filter(|sky| sections.iter().any(|s| s.name == *sky)).map(str::to_owned);
                let section = named.or_else(|| section_name(&sections, track, weather))?;
                let section = sections.iter().find(|s| s.name == section)?;
                let mut atmosphere = Atmosphere::from_section(section);
                // A section whose comment states no time of day takes the stage's name's (the folder's).
                if atmosphere.stated_time.is_none() {
                    atmosphere.stated_time = stage_files::folder(name)
                        .and_then(|folder| folder.file_name()?.to_str())
                        .and_then(|folder| TimeWord::parse(folder, true))
                        .map(|word| (word, TimeSource::Name));
                }
                Some(atmosphere)
            })
            .unwrap_or_default()
    }

    fn from_section(section: &Section) -> Atmosphere {
        let base = Atmosphere::default();
        let number = |key: &str, default: f32| section.get(key).and_then(|v| v.parse::<f32>().ok()).unwrap_or(default);
        let colour = |prefix: &str, default: Vec3| {
            Vec3::new(
                number(&format!("{prefix}Red"), default.x),
                number(&format!("{prefix}Green"), default.y),
                number(&format!("{prefix}Blue"), default.z),
            )
        };
        let sun_direction = section
            .get("SunDir")
            .map(|v| v.split_whitespace().filter_map(|n| n.parse().ok()))
            .map(|n| n.collect::<Vec<f32>>())
            .filter(|n| n.len() == 3)
            .map(|n| Vec3::new(n[0], n[1], n[2]).normalize_or_zero())
            .filter(|d| *d != Vec3::ZERO)
            .unwrap_or(base.sun_direction);
        let use_fog = section.get("UseFog").is_some_and(|v| v.eq_ignore_ascii_case("true"));
        let fog_end = number("FogEnd", base.fog_end);
        Atmosphere {
            section: Some(section.name.clone()),
            sun_direction,
            ambient: colour("Ambient", base.ambient),
            diffuse: colour("Diffuse", base.diffuse),
            car_ambient: number("Car_Ambient_Lighting", base.car_ambient),
            car_diffuse: number("Car_Diffuse_Lighting", base.car_diffuse),
            car_shadow: number("Car_Shadow_Alpha", base.car_shadow),
            car_deep_shadow: number("Car_Deep_Shadow_Alpha", base.car_deep_shadow),
            fog_color: colour("Fog", base.fog_color),
            fog_start: number("FogStart", base.fog_start),
            fog_end: if use_fog { fog_end } else { fog_end.max(CLEAR_FOG_END) },
            use_fog,
            superbowl_fog_start: number("SuperbowlFogStart", base.superbowl_fog_start),
            superbowl_fog_end: number("SuperbowlFogEnd", base.superbowl_fog_end),
            superbowl_scale: number("Superbowl_Scale", base.superbowl_scale),
            cloud_name: section.get("CloudName").map(str::to_owned),
            skybox_saturation: number("SkyboxSaturation", base.skybox_saturation),
            night: false,
            sun_elevation: None,
            aerosol: None,
            haze_hue: None,
            haze_reach: None,
            mist: None,
            sky_tint: None,
            saturation: None,
            exposure: None,
            sun_tint: None,
            sun_stops: None,
            grade: None,
            north: None,
            moon: None,
            solar_hour: None,
            relight: None,
            fog: None,
            clouds: None,
            rain: None,
            stated_time: section
                .get("Comment")
                .and_then(|comment| TimeWord::parse(comment, false))
                .map(|word| (word, TimeSource::Comment)),
        }
    }

    /// The most the fog covers: all under `UseFog`, else [`CLEAR_HAZE`], so that a far backdrop keeps its shape.
    pub fn haze(&self) -> f32 {
        if self.use_fog {
            1.0
        } else {
            CLEAR_HAZE
        }
    }

    /// The backdrop's fog range, metres from the eye. Under `UseFog` the superbowl's own (the game's linear fog,
    /// `SuperbowlFogStart` and `SuperbowlFogEnd`). Else the stage's haze, which stands in for the scattering, at the
    /// view depth times `Superbowl_Scale` as the game's scattering takes it: the stage's range over the scale, so
    /// that the backdrop next to the road is hazed as little as the stage there.
    /// Under `UseFog` with `Enhance::lighting` the backdrop takes the stage's range instead (`renderer/uniforms.rs`).
    pub fn superbowl_fog(&self) -> [f32; 2] {
        if self.use_fog {
            [self.superbowl_fog_start, self.superbowl_fog_end]
        } else {
            let scale = self.superbowl_scale.max(0.01);
            [self.fog_start / scale, self.fog_end / scale]
        }
    }

    /// How far the clouds fade into the sky: under `UseFog`, `1 - SkyboxSaturation`, at most [`CLOUD_HAZE`], else
    /// none. The game draws the clouds with D3D fog on under `UseFog` (`CHH_KClouds::Render`,
    /// `src/hedgehog3d/HH_KClouds.cpp`) and `CloudsSingleTexture.vso` writes `oFog = c49.w`, which `Render` loads
    /// with `SkyboxSaturation` (0.12 in `41O_M_heavyrain_heavycloud`; mostly 0 to 0.16 in the rain and snow sections,
    /// 0.33 to 0.51 in the unfogged ones).
    pub fn cloud_haze(&self) -> f32 {
        if self.use_fog {
            (1.0 - self.skybox_saturation.clamp(0.0, 1.0)).min(CLOUD_HAZE)
        } else {
            0.0
        }
    }

    /// How cloudy the section is (ours), 0 to 1, by the section name's cloud word: `clear`, `partcloud`, `lightcloud`,
    /// `heavycloud` (or [`Atmosphere::clouds`], the same four). The physically based sky greys by it (`skylight.rs`).
    pub fn cloud_cover(&self) -> f32 {
        if let Some(clouds) = self.clouds {
            return [0.12, 0.25, 0.42, 0.58, 0.9][clouds as usize];
        }
        let word = self.section.as_deref().and_then(|s| s.rsplit('_').next()).unwrap_or("");
        match word.to_ascii_lowercase().as_str() {
            "clear" => 0.12,
            "partcloud" => 0.42,
            "lightcloud" => 0.58,
            "heavycloud" => 0.9,
            _ => 0.35,
        }
    }

    /// Whether the sky is overcast (ours): the section's cloud word is `heavycloud`, or `lightcloud` under `UseFog` (the
    /// overcast stages' fogged rows, `10O_N_nosnow_lightcloud`, `21O_M_norain_lightcloud`). The sun is not seen and the
    /// sky's light comes from the cloud deck. `UseFog` alone also marks fog under a clear or broken sky
    /// (`32N_crisp_clear`, `04O_M_hazy_partcloud`), and `lightcloud` alone broken cloud with the sun out
    /// (`45O_N_norain_lightcloud`). [`Atmosphere::clouds`] is overcast when heavy.
    pub fn overcast(&self) -> bool {
        if let Some(clouds) = self.clouds {
            return clouds == Clouds::Heavy;
        }
        let cover = self.cloud_cover();
        cover >= 0.9 || (self.use_fog && cover >= 0.5)
    }

    /// How hard it rains or snows (ours), 0 to 1: [`Atmosphere::rain`], else the section's preset ([`Rain::preset`]).
    pub fn precipitation(&self) -> f32 {
        self.rain.or_else(|| Rain::preset(self.section.as_deref()).map(|(rain, _)| rain)).map_or(0.0, Rain::intensity)
    }

    /// How much of the sky the volumetric clouds cover (renderer addition, `Enhance::lighting`; ours), 0 to 1: as much
    /// as the section's cloud face shows (`CloudName`), else by the cloud word ([`Atmosphere::cloud_cover`]);
    /// [`Atmosphere::clouds`] as the faces of its word, except clear, none (the clear face's 0.15 drew a dozen
    /// fair-weather cumulus over a view: the cirrus' veil alone), heavy, raised to 0.72, which covers about 75% of the
    /// whole sky (`examples/cloud_survey.rs`; 0.5 covered 45 to 57%, no more than partly's), and dimpled, the few low
    /// cumulus under its thin layer; broken is 0.72 too.
    pub fn cloud_layer(&self) -> f32 {
        if let Some(clouds) = self.clouds {
            return [0.0, 0.2, 0.35, 0.72, 0.72][clouds as usize];
        }
        let face = self.cloud_name.as_deref().unwrap_or("").to_ascii_lowercase();
        let covers = [
            ("us_partly_clouded", 0.35),
            ("us_clouded", 0.5),
            ("us_clear", 0.15),
            ("us_overcast", 0.72),
            ("us_precipitation", 0.92),
        ];
        covers.iter().find(|(name, _)| face.starts_with(name)).map_or_else(|| self.cloud_cover(), |&(_, cover)| cover)
    }

    /// The same stage at night (renderer addition, from the time of day: `relight::Daylight::night`; the game has no night): moonlight from where the
    /// sun was for the lit draws (the car), no sun shadow from the car, and a dark haze the colour of the night sky's
    /// horizon (`NIGHT_HORIZON` in `night.wgsl`), drawn in a little nearer.
    pub fn night(&self) -> Atmosphere {
        let level = self.night_level();
        Atmosphere {
            ambient: Vec3::new(0.2, 0.225, 0.325) * level,
            diffuse: Vec3::new(0.175, 0.213, 0.3) * level,
            car_shadow: 0.0,
            fog_color: Vec3::new(0.0875, 0.105, 0.15) * level,
            fog_start: self.fog_start.min(0.0),
            fog_end: self.fog_end * 0.7,
            night: true,
            ..self.clone()
        }
    }

    /// How light the night is, as a share of a clear night's (ours): 1 under a clear sky to [`OVERCAST_NIGHT`] under
    /// heavy cloud, by [`Atmosphere::cloud_cover`], squared: through broken cloud the moon is mostly seen.
    pub fn night_level(&self) -> f32 {
        let cloud = ((self.cloud_cover() - 0.12) / (0.9 - 0.12)).clamp(0.0, 1.0);
        1.0 - (1.0 - OVERCAST_NIGHT) * cloud * cloud
    }

    /// The moon's light on the stage at night (`frame.moon` in `night.wgsl`), as a share of the day's on open ground.
    pub fn moonlight(&self) -> Vec3 {
        MOONLIGHT * self.night_level()
    }

    /// The sky's colour overhead: the fog colour, a little darker, under fog, else a clear blue.
    pub fn zenith(&self) -> Vec3 {
        if self.night && !self.use_fog {
            NIGHT_ZENITH * self.night_level()
        } else if self.use_fog {
            self.fog_color * 0.9
        } else {
            CLEAR_ZENITH
        }
    }
}

/// The section for stage `name` and `weather`: the sections of the stage's track number and letter (`54E_` for
/// `track-54_E`, `54O_` for `track-54_O`), the first whose name holds one of the weather's presets, else the first of
/// the track's. Ours (see the module docs).
fn section_name(sections: &[Section], name: &str, weather: &str) -> Option<String> {
    let (number, letter) = rbr_formats::stage_files::parts(name)?;
    let prefix = format!("{number}{letter}_");
    let presets: &[&str] = match weather {
        "damp" => &["lightrain", "lightsnow", "lightfog", "crisp_partcloud"],
        "wet" => &["heavyrain", "heavysnow", "hazy_partcloud", "hazy_clear"],
        _ => &["norain_lightcloud", "nosnow_lightcloud", "crisp_clear"],
    };
    let ours: Vec<&Section> = sections.iter().filter(|s| s.name.starts_with(&prefix)).collect();
    presets
        .iter()
        .find_map(|preset| ours.iter().find(|s| s.name.contains(preset)))
        .or(ours.first())
        .map(|s| s.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sections(text: &str) -> Vec<Section> {
        ini::parse(text).unwrap()
    }

    #[test]
    fn overcast_by_the_cloud_word_and_the_fog() {
        let row = |name: &str, use_fog: bool| Atmosphere { section: Some(name.into()), use_fog, ..Default::default() };
        assert!(row("45O_N_lightrain_heavycloud", true).overcast());
        assert!(row("71O_M_norain_heavycloud", false).overcast());
        assert!(row("21O_M_norain_lightcloud", true).overcast());
        assert!(!row("45O_N_norain_lightcloud", false).overcast(), "broken cloud, the sun out");
        assert!(!row("54M_crisp_clear", true).overcast(), "fog under a clear sky");
        assert!(!row("04O_M_hazy_partcloud", true).overcast());
    }

    #[test]
    fn the_section_follows_the_stage_and_weather() {
        let s = sections(
            "[54E_crisp_clear]\nUseFog = false\n[54E_crisp_partcloud]\n[54O_E_lightrain_heavycloud]\n\
             [54O_E_norain_lightcloud]\n[541E_crisp_clear]\n[21O_E_lightfog_heavycloud]\n\
             [21O_E_heavyfog_heavycloud]\n",
        );
        assert_eq!(section_name(&s, "track-54_E", "dry").as_deref(), Some("54E_crisp_clear"));
        assert_eq!(section_name(&s, "track-54_E", "damp").as_deref(), Some("54E_crisp_partcloud"));
        assert_eq!(section_name(&s, "track-54_O", "damp").as_deref(), Some("54O_E_lightrain_heavycloud"));
        assert_eq!(section_name(&s, "track-54_O", "dry").as_deref(), Some("54O_E_norain_lightcloud"));
        assert_eq!(section_name(&s, "track-55_O", "dry"), None);
    }

    #[test]
    fn values_are_read_from_the_section() {
        let s = sections(
            "[10O_N_x]\nSunDir = 0 -2 0\nFogStart = -40.5\nFogEnd = 165\nFogRed = 0.72\nUseFog = true\n\
             Car_Diffuse_Lighting = 0.5\nCar_Shadow_Alpha = 0.11\n",
        );
        let a = Atmosphere::from_section(&s[0]);
        assert_eq!(a.sun_direction, Vec3::NEG_Y);
        assert_eq!((a.fog_start, a.fog_end, a.fog_color.x), (-40.5, 165.0, 0.72));
        assert!(a.use_fog);
        assert_eq!(a.car_diffuse, 0.5);
        assert_eq!(a.car_ambient, Atmosphere::default().car_ambient);
        assert_eq!((a.car_shadow, a.car_deep_shadow), (0.11, 1.0));
        assert_eq!(a.zenith(), a.fog_color * 0.9);
    }

    #[test]
    fn a_clear_sections_fog_ends_no_nearer_than_the_clear_haze() {
        let s = sections(
            "[580M_crisp_clear]\nFogStart = 25\nFogEnd = 215\nUseFog = false\n\
             [54E_crisp_clear]\nFogStart = 259\nFogEnd = 975\nUseFog = false\n",
        );
        let [near, far] = [0, 1].map(|k| Atmosphere::from_section(&s[k]));
        assert_eq!((near.fog_start, near.fog_end), (25.0, CLEAR_FOG_END));
        assert_eq!((far.fog_start, far.fog_end), (259.0, 975.0));
    }

    #[test]
    fn night_keeps_the_stage_and_darkens_its_light() {
        let day = Atmosphere::default();
        let night = day.night();
        assert!(night.night && !day.night);
        assert_eq!((night.sun_direction, night.use_fog), (day.sun_direction, day.use_fog));
        assert_eq!(night.zenith(), NIGHT_ZENITH * night.night_level());
        assert_eq!(night.car_shadow, 0.0);
        assert!(night.ambient.max_element() < 0.4 && night.fog_color.max_element() < 0.2);
        let fogged = Atmosphere { use_fog: true, ..day }.night();
        assert_eq!(fogged.zenith(), fogged.fog_color * 0.9);
    }

    #[test]
    fn fog_fades_the_clouds_and_the_backdrop() {
        let s = sections(
            "[41O_M_heavyrain_heavycloud]\nUseFog = true\nCloudName = Us_precipitation02_pc\nSkyboxSaturation = 0.12\n\
             [41O_M_norain_lightcloud]\nUseFog = false\nCloudName = Us_overcast02\nSkyboxSaturation = 0.42\n\
             [10O_N_heavysnow_heavycloud]\nUseFog = true\nSkyboxSaturation = 0.0\n",
        );
        let [rain, clear, snow] = [0, 1, 2].map(|i| Atmosphere::from_section(&s[i]));
        assert_eq!(rain.cloud_name.as_deref(), Some("Us_precipitation02_pc"));
        assert_eq!(snow.cloud_name, None);
        assert_eq!(Atmosphere::default().cloud_name, None);
        // Under fog the clouds fade by `1 - SkyboxSaturation`, at most `CLOUD_HAZE`; clear, not at all.
        assert!((rain.cloud_haze() - CLOUD_HAZE).abs() < 1e-6);
        assert_eq!(snow.cloud_haze(), CLOUD_HAZE);
        assert_eq!(clear.cloud_haze(), 0.0);
        let partly = Atmosphere { skybox_saturation: 0.5, ..rain.clone() };
        assert!((partly.cloud_haze() - 0.5).abs() < 1e-6);
        // The clouds' cover follows the cloud word.
        assert!(rain.cloud_cover() > clear.cloud_cover());
        assert_eq!(Atmosphere::default().cloud_cover(), 0.35);
        // The clouds' layer follows the cloud face, else the word.
        assert_eq!((rain.cloud_layer(), clear.cloud_layer()), (0.92, 0.72));
        assert_eq!(snow.cloud_layer(), snow.cloud_cover());
        // Its range: the superbowl's under fog, else the stage's at the depth times `Superbowl_Scale`.
        let rain = Atmosphere { superbowl_fog_start: -6880.0, superbowl_fog_end: 2200.0, ..rain };
        assert_eq!(rain.superbowl_fog(), [-6880.0, 2200.0]);
        let clear = Atmosphere { fog_start: 240.0, fog_end: 960.0, superbowl_scale: 0.8, ..clear };
        assert_eq!(clear.superbowl_fog(), [300.0, 1200.0]);
    }

    #[test]
    fn time_words_are_whole_words_in_several_languages() {
        let word = |text| TimeWord::parse(text, false);
        for (text, expected) in [
            ("NIGHT/DARK", Some(TimeWord::Night)),
            ("Noche Despejada", Some(TimeWord::Night)),
            ("NocheLlovizna-NightLightRain", Some(TimeWord::Night)),
            ("Nuit", Some(TimeWord::Night)),
            ("Starry Night", Some(TimeWord::Night)),
            ("Dark", Some(TimeWord::Night)),
            ("PINK DAWN", Some(TimeWord::Dawn)),
            ("Amanecer MuchaLluvia", Some(TimeWord::Dawn)),
            ("Start of the day", Some(TimeWord::Dawn)),
            ("Atardecer Lluvia ", Some(TimeWord::Sunset)),
            ("Sunset", Some(TimeWord::Sunset)),
            ("Wet Evening", None),
            ("Manhana Nublado", None),
            ("MedioDia Despejado", None),
            ("Rainy morning", None),
            ("overcast, light fog & snowing", None),
            ("Dark road", None),
            ("Nightingale", None),
        ] {
            assert_eq!(word(text), expected, "{text}");
        }
        assert_eq!(TimeWord::parse("Alba Stage", false), Some(TimeWord::Dawn));
        assert_eq!(TimeWord::parse("Alba Stage", true), None);
        assert_eq!(TimeWord::parse("401-Vinec-Skalsko NIGHT", true), Some(TimeWord::Night));
    }

    /// Every installed `TrackSettings*.ini` comment (`RBR_DATA`'s `Maps/` and `RBR_RSF`'s stage folders): the comments
    /// naming a night, dawn or sunset in the words the installs use all classify. `--nocapture` lists the counts and
    /// the comments left unmatched.
    #[test]
    fn every_installed_comment_with_a_time_word_is_read() {
        let roots: Vec<PathBuf> = ["RBR_DATA", "RBR_RSF"]
            .iter()
            .filter_map(std::env::var_os)
            .map(|root| PathBuf::from(root).join("Maps"))
            .collect();
        if roots.is_empty() {
            eprintln!("skipping: RBR_DATA and RBR_RSF are not set");
            return;
        }
        let mut files = Vec::new();
        for root in &roots {
            for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
                let path = entry.path();
                let inner = if path.is_dir() {
                    std::fs::read_dir(&path).into_iter().flatten().flatten().map(|e| e.path()).collect()
                } else {
                    vec![path]
                };
                files.extend(inner.into_iter().filter(|p| {
                    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_lowercase();
                    name.starts_with("tracksettings") && name.ends_with(".ini")
                }));
            }
        }
        let (mut counts, mut unmatched) = ([0usize; 3], std::collections::BTreeSet::new());
        for file in &files {
            let text = String::from_utf8_lossy(&std::fs::read(file).unwrap()).into_owned();
            for section in ini::parse(&text).unwrap() {
                let Some(comment) = section.get("Comment").filter(|c| !c.is_empty()) else { continue };
                match TimeWord::parse(comment, false) {
                    Some(word) => counts[word as usize] += 1,
                    None => {
                        let lower = comment.to_lowercase();
                        let says = ["night", "noche", "dawn", "sunset", "atardecer", "amanecer", "dusk", "nuit"];
                        assert!(!says.iter().any(|w| lower.contains(w)), "{}: {comment}", file.display());
                        unmatched.insert(comment.to_owned());
                    }
                }
            }
        }
        eprintln!(
            "{} files; sections night {}, dawn {}, sunset {}; unmatched {unmatched:?}",
            files.len(),
            counts[0],
            counts[1],
            counts[2]
        );
    }

    /// The embedded map-41 sky (`RBR_DATA`): its sections read like the retail ones, so a missing `Maps`
    /// folder (disc-less) draws the same sky as the retail one. Only the 7 `41*` sections are embedded.
    #[test]
    fn embedded_sky_sections_match_retail() {
        let Some(data) = rbr_formats::data::Data::from_env() else { return };
        let retail_text =
            String::from_utf8_lossy(&data.read("Maps\\TrackSettings.ini").expect("retail sky")).into_owned();
        let embedded_text =
            String::from_utf8_lossy(rbr_formats::embedded::get("Maps\\TrackSettings.ini").expect("embedded"))
                .into_owned();
        let (retail, embedded) = (ini::parse(&retail_text).unwrap(), ini::parse(&embedded_text).unwrap());
        let sky41: Vec<&Section> = retail.iter().filter(|s| s.name.starts_with("41")).collect();
        assert_eq!(sky41.len(), 7);
        assert_eq!(embedded.len(), 7);
        for section in &embedded {
            assert!(sky41.contains(&section), "{}", section.name);
        }
        // The skies the BTB sky stage reads: identical with and without the retail `Maps` folder.
        let maps = data.install().join("Maps");
        let nowhere = Path::new("/nonexistent/Maps");
        for weather in ["dry", "damp", "wet"] {
            for sky in [None, Some("41M_crisp_clear"), Some("41O_M_heavyrain_heavycloud")] {
                assert_eq!(
                    Atmosphere::load(&maps, rbr_btb::stage::SKY_STAGE, weather, sky),
                    Atmosphere::load(nowhere, rbr_btb::stage::SKY_STAGE, weather, sky),
                    "{weather} {sky:?}"
                );
            }
        }
    }
}
