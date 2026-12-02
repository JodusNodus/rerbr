//! A stage's light and haze from its weather (ours, phase 6e): the weather row's words (`NN[MNEO]_[E_]preset_cloud`,
//! for example `54E_crisp_clear`, `54O_E_lightrain_heavycloud`; the names of the 1.02 `Maps/TrackSettings.ini`
//! sections, which are no longer read) give the fog, the cloud cover and the car's light ([`Atmosphere::of_words`]);
//! the sun comes from the bake's fit and the clock (`relight`), the sky and its haze from `skylight`. Without a row the
//! stage's season row is picked by a preference per weather ([`row_name`]): a renderer choice, not the game's rule.
//!
//! The linear fog (`FogStart`, `FogEnd`, `Fog*`) is the haze with the lighting off, also when `UseFog` is false (then
//! a far, sky-blue haze that stands in for the game's scattering). `Superbowl_Scale` scales the backdrop's view depth
//! as the game's scattering shader (`c66.x`): [`Atmosphere::superbowl_fog`].

use glam::Vec3;
use rbr_formats::{ini, rsf, stage_files};

use crate::stage::Weather;

/// The light and haze a stage is drawn with.
#[derive(Debug, Clone, PartialEq)]
pub struct Atmosphere {
    /// The weather row's words (`54O_E_lightrain_heavycloud`, the name of its 1.02 `TrackSettings.ini` section) the
    /// values come from ([`Atmosphere::of_words`]), `None` for the defaults.
    pub section: Option<String>,
    /// The direction the sunlight travels (stage space, pointing down): the bake fit's moved by the clock
    /// (`relight::own_sun`).
    pub sun_direction: Vec3,
    /// The sun the stage's author states for its bake, which wins over a weak bake fit (`relight::own_sun`): a converted
    /// stage's scene sun, an RSF section's `SunDir`.
    pub stated_sun: Option<Vec3>,
    /// `Ambient{Red,Green,Blue}` and `Diffuse{Red,Green,Blue}`.
    pub ambient: Vec3,
    pub diffuse: Vec3,
    /// `Fog{Red,Green,Blue}`, `FogStart` and `FogEnd`, metres from the eye. `UseFog` picks the sky colour
    /// ([`Atmosphere::zenith`]): a fogged weather's sky is its fog ([`Look`]).
    pub fog_color: Vec3,
    pub fog_start: f32,
    pub fog_end: f32,
    pub use_fog: bool,
    /// `Car_Ambient_Lighting` and `Car_Diffuse_Lighting`: scales of the two terms on the car (the lighting off).
    pub car_ambient: f32,
    pub car_diffuse: f32,
    /// `Car_Shadow_Alpha`: how much the car's sun shadow darkens the stage with the lighting off; with it, 0 means the
    /// car casts no sun shadow (the sun hidden), else the sun's light decides ([`Atmosphere::of_words`]).
    pub car_shadow: f32,
    /// `Car_Deep_Shadow_Alpha`: how much the car's contact shadow darkens the ground under it (the game's default, 1).
    pub car_deep_shadow: f32,
    /// Under the weather's fog, rain or snow, the visibility (meteorological optical range, metres: 95 % of the land
    /// hidden, optical depth 3) the height fog has at its base (`height_fog.rs`, [`Look`]; an author's within the
    /// weather's band, [`Atmosphere::with_author`]); `None` in clear weather.
    pub visibility: Option<f32>,
    /// An author's fog colour under the weather's fog (`Atmosphere::with_author`): the lit fog's hue in place of ours
    /// (`skylight::FOG_HUE`).
    pub fog_tint: Option<Vec3>,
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

    /// Our rain or snow for the road's `weather` (ours, without `--precipitation`): the wet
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
pub(crate) const NIGHT_ZENITH: Vec3 = Vec3::new(0.015, 0.025, 0.06);
/// The moon's light on the stage under a clear sky, as a share of the day's on open ground: a moonlit night as the eye
/// adapted to it sees it, the land and the tree lines readable in blue-grey ([`Atmosphere::moonlight`]).
const MOONLIGHT: Vec3 = Vec3::new(0.275, 0.325, 0.475);
/// The night's light under heavy cloud, as a share of a clear night's: the cloud hides the moon.
const OVERCAST_NIGHT: f32 = 0.4;

/// `Car_Shadow_Alpha` of the clear retail sections (their median, 0.24), the clear day's ([`Atmosphere::sun_shadow`]).
const CLEAR_CAR_SHADOW: f32 = 0.24;
/// The clear sky's cover, oktas over 8 ([`Atmosphere::cloud_cover`]).
const CLEAR_COVER: f32 = 0.12;

/// The most the haze covers when the section has no fog (`UseFog = false`; ours).
const CLEAR_HAZE: f32 = 0.6;

/// `Superbowl_Scale` of 383 of the 387 retail sections.
const SUPERBOWL_SCALE: f32 = 0.2;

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
            stated_sun: None,
            ambient: Vec3::splat(0.5),
            diffuse: Vec3::splat(0.5),
            fog_color: Vec3::new(0.49, 0.62, 0.79),
            fog_start: 259.0,
            fog_end: 975.0,
            use_fog: false,
            car_ambient: 1.74,
            car_diffuse: 1.9,
            car_shadow: CLEAR_CAR_SHADOW,
            car_deep_shadow: 1.0,
            visibility: None,
            fog_tint: None,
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
    /// The weather of stage `name` (for example `track-54_E`): the row `sky` names (the weather row's words,
    /// `stage::Sky`), else the stage's season row for `weather` (`dry`, `damp` or `wet`; [`row_name`]). Its light and
    /// haze come from the words ([`Look`]); the 1.02 `Maps/TrackSettings.ini` is not read. A stage in a folder of its
    /// own (RallySimFans) keeps its author's section as content ([`Atmosphere::with_author`]), and a time of day its
    /// folder's name states.
    pub fn load(name: &str, weather: &str, sky: Option<&str>) -> Atmosphere {
        let Some(section) = sky.map(str::to_owned).or_else(|| row_name(stage_files::name(name), weather)) else {
            return Atmosphere::default();
        };
        let folder = stage_files::folder(name);
        let own = folder
            .zip(stage_files::parts(name))
            .and_then(|(folder, (id, _))| rsf::settings_section(folder, id, &section));
        let words = Atmosphere::of_words(&section);
        let mut atmosphere = match &own {
            Some(own) => words.with_author(own),
            None => words,
        };
        let named = || {
            let folder = folder?.file_name()?.to_str()?;
            TimeWord::parse(folder, true).map(|word| (word, TimeSource::Name))
        };
        atmosphere.stated_time = atmosphere.stated_time.or_else(named);
        atmosphere
    }

    /// The weather with a RallySimFans author's own section over it (decided 2026-12-02): the author owns what is about
    /// the place, the weather row how much weather there is. Kept: the time of day its `Comment` states, its `SunDir`
    /// (the bake's sun where the fit is weak, `relight::own_sun`) and, under the weather's fog, rain or snow, its fog's
    /// colour as the fog's tint ([`Atmosphere::fog_tint`]) and its fog's visibility (`FogEnd` read as the height fog
    /// reads it, `height_fog::kind`) held within the weather's band ([`Look::band`]): a valley author's thicker fog
    /// takes the band's dense end, never past it. Its `UseFog`, fog ranges under a clear weather, backdrop range,
    /// light and cloud face are not read.
    fn with_author(self, own: &ini::Section) -> Atmosphere {
        let number = |key: &str| own.get(key).and_then(|v| v.parse::<f32>().ok());
        let fogs = own.get("UseFog").is_some_and(|v| v.eq_ignore_ascii_case("true"));
        let preset = self.section.as_deref().unwrap_or("").to_ascii_lowercase();
        let preset = preset.rsplit('_').nth(1).unwrap_or("").to_owned();
        let band = Look::of(&preset).band;
        let visibility = match (self.visibility, band, number("FogEnd").filter(|_| fogs)) {
            (Some(_), Some([dense, thin]), Some(end)) => {
                let section = self.section.as_deref().unwrap_or("");
                Some((crate::height_fog::kind(section).0 * end.max(1.0)).clamp(dense, thin))
            }
            (visibility, ..) => visibility,
        };
        let tint = match (number("FogRed"), number("FogGreen"), number("FogBlue")) {
            (Some(r), Some(g), Some(b)) if fogs && visibility.is_some() => Some(Vec3::new(r, g, b)),
            _ => None,
        };
        Atmosphere {
            stated_sun: sun_dir(own).or(self.stated_sun),
            fog_tint: tint,
            fog_color: tint.unwrap_or(self.fog_color),
            fog_end: visibility.unwrap_or(self.fog_end),
            superbowl_fog_end: visibility.map_or(self.superbowl_fog_end, |v| v / SUPERBOWL_SCALE),
            visibility,
            stated_time: own
                .get("Comment")
                .and_then(|comment| TimeWord::parse(comment, false))
                .map(|word| (word, TimeSource::Comment)),
            ..self
        }
    }

    /// A retail stage's (no folder of its own) `SunDir` from its section in the install's `Maps/TrackSettings.ini`
    /// (`maps`), as [`Atmosphere::stated_sun`]: the RBR source's content, the bake's sun where the fit is weak
    /// (`relight::own_sun`). Nothing else of the section is read; without the file, nothing changes.
    pub fn with_retail_sun(self, name: &str, maps: &std::path::Path) -> Atmosphere {
        if self.stated_sun.is_some() || stage_files::folder(name).is_some() {
            return self;
        }
        let sun = self.section.as_deref().and_then(|section| {
            let text = std::fs::read(maps.join("TrackSettings.ini")).ok()?;
            let sections = ini::parse(&String::from_utf8_lossy(&text)).ok()?;
            sections.iter().find(|s| s.name.eq_ignore_ascii_case(section)).and_then(sun_dir)
        });
        Atmosphere { stated_sun: sun, ..self }
    }

    /// The light and haze of a weather row's words (`54O_E_lightrain_heavycloud`): ours, the preset's visibility
    /// ([`Look`]) and the cloud word's face.
    pub fn of_words(section: &str) -> Atmosphere {
        let lower = section.to_ascii_lowercase();
        let mut words = lower.rsplit('_');
        let (cloud, preset) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
        let look = Look::of(preset);
        let falls = matches!(preset, "lightrain" | "heavyrain" | "lightsnow" | "heavysnow");
        let snow = preset.ends_with("snow");
        let base = Atmosphere {
            section: Some(section.to_owned()),
            // The retail snow sections' car light (their medians: the snow's bright ground).
            car_ambient: if snow { 1.94 } else { 1.74 },
            car_diffuse: if snow { 1.8 } else { 1.9 },
            cloud_name: Some(cloud_face(cloud, falls).to_owned()),
            superbowl_scale: SUPERBOWL_SCALE,
            ..Atmosphere::default()
        };
        let base = Atmosphere { car_shadow: base.sun_shadow(preset, look.visibility), ..base };
        let Some(visibility) = look.visibility else { return base };
        Atmosphere {
            fog_color: look.fog_color,
            // The linear fog (the lighting off) from the eye to the visibility, the backdrop's at its view depth's
            // scale ([`Atmosphere::superbowl_fog`]).
            fog_start: 0.0,
            fog_end: visibility,
            use_fog: true,
            visibility: Some(visibility),
            superbowl_fog_start: 0.0,
            superbowl_fog_end: visibility / SUPERBOWL_SCALE,
            skybox_saturation: look.skybox_saturation,
            ..base
        }
    }

    /// How much the car's sun shadow darkens the ground ([`Atmosphere::car_shadow`]): the share of the light on open
    /// ground the sun gives, against the clear day's ([`CLEAR_CAR_SHADOW`]). Under `n` oktas over 8 of cover
    /// ([`Atmosphere::cloud_cover`]) the diffuse share is Kasten and Czeplak's `0.3 + 0.7 n^2`, so the sun's is
    /// `0.7 (1 - n^2)`; `hazy` air's sun gives 0.85 of the clear air's share (an aerosol depth of 0.2 against 0.05
    /// about doubles the clear sky's diffuse share at noon, 0.13 to 0.27: Gueymard's REST2 and Ineichen's clear-sky
    /// model). None when the sun is hidden: overcast, or a fog thicker than 200 m (thick fog).
    fn sun_shadow(&self, preset: &str, visibility: Option<f32>) -> f32 {
        let fogged = Atmosphere { use_fog: visibility.is_some(), ..self.clone() };
        if fogged.overcast() || visibility.is_some_and(|v| v < 200.0) {
            return 0.0;
        }
        let sun = |n: f32| 1.0 - n * n;
        let hazy = if preset == "hazy" { 0.85 } else { 1.0 };
        CLEAR_CAR_SHADOW * sun(self.cloud_cover()) / sun(CLEAR_COVER) * hazy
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

    /// How cloudy the section is (ours), the share of the sky covered in oktas over 8, by the section name's cloud
    /// word: `clear` (1 okta), `partcloud` (scattered, 3 to 4), `lightcloud` (broken, 5 to 7: 6, as much as its cloud
    /// face draws, [`Atmosphere::cloud_layer`]), `heavycloud` (overcast) (or [`Atmosphere::clouds`], the same and
    /// the dimpled sky's 2). The physically based sky greys and its diffuse light grows by it (Kasten and Czeplak 1980,
    /// `skylight.wgsl`).
    pub fn cloud_cover(&self) -> f32 {
        if let Some(clouds) = self.clouds {
            return [CLEAR_COVER, 0.25, 0.42, 0.75, 0.9][clouds as usize];
        }
        let word = self.section.as_deref().and_then(|s| s.rsplit('_').next()).unwrap_or("");
        match word.to_ascii_lowercase().as_str() {
            "clear" => CLEAR_COVER,
            "partcloud" => 0.42,
            "lightcloud" => 0.75,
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
        let cloud = ((self.cloud_cover() - CLEAR_COVER) / (0.9 - CLEAR_COVER)).clamp(0.0, 1.0);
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

/// The section name of stage `name`'s season row for `weather` (ours): of the retail season's rows of its map and
/// letter (`Season::load`), the first whose words hold one of the weather's presets, else the first; a stage without
/// rows (RallySimFans, BTB) the weather's own words under the stage's map and letter.
fn row_name(name: &str, weather: &str) -> Option<String> {
    let (number, letter) = stage_files::parts(name)?;
    let presets: &[&str] = match weather {
        "damp" => &["lightrain", "lightsnow", "lightfog", "crisp_partcloud"],
        "wet" => &["heavyrain", "heavysnow", "hazy_partcloud", "hazy_clear"],
        _ => &["norain_lightcloud", "nosnow_lightcloud", "crisp_clear"],
    };
    let season = rbr_gameplay::weather::Season::load();
    let letter_id = rsf::LETTERS.iter().position(|&l| l == letter)? as u32;
    let rows: Vec<String> = season
        .rows_of(number)
        .filter_map(|i| season.rows.get(i))
        .filter(|row| row.letter == letter_id)
        .filter_map(|row| rsf::WeatherRow::section_name(number, row.letter, row.cloud_letter, row.preset, row.cloud))
        .collect();
    let own = match weather {
        "damp" => "crisp_partcloud",
        "wet" => "heavyrain_heavycloud",
        _ => "crisp_clear",
    };
    presets
        .iter()
        .find_map(|preset| rows.iter().find(|r| r.contains(preset)).cloned())
        .or_else(|| rows.first().cloned())
        .or_else(|| Some(format!("{number}{letter}_{own}")))
}

/// A section's `SunDir`, normalised (the direction the sunlight travels).
fn sun_dir(section: &ini::Section) -> Option<Vec3> {
    let n: Vec<f32> = section.get("SunDir")?.split_whitespace().filter_map(|n| n.parse().ok()).collect();
    (n.len() == 3).then(|| Vec3::new(n[0], n[1], n[2]).try_normalize()).flatten()
}

/// The global cloud face a cover word shows with the lighting off (`stage::cloud_shows`): the face most retail
/// sections of the word name, the rain's under a falling sky.
fn cloud_face(cloud: &str, falls: bool) -> &'static str {
    match cloud {
        "clear" => "Us_clear02",
        "partcloud" => "Us_clouded02",
        "heavycloud" if falls => "Us_precipitation02_pc",
        "lightcloud" | "heavycloud" => "Us_overcast02",
        _ => "Us_partly_clouded02",
    }
}

/// The light and the thick fog's visibility, metres ([`Look`]; our fog over any weather too, `height_fog.rs`).
pub(crate) const LIGHT_FOG: f32 = 700.0;
pub(crate) const HEAVY_FOG: f32 = 100.0;

/// A weather preset's fog (ours): its visibility, the meteorological optical range in metres (WMO: the distance at
/// which 95 % of a black object's contrast is lost, optical depth 3; Koschmieder's relation `V = 3 / extinction`), and
/// the fog's colour and the clouds' share through it (`SkyboxSaturation`) with the lighting off, the medians of the 387
/// retail sections of the preset (2026-12-02). The clear presets (`crisp`, `hazy`, `norain`, any word of a community
/// row) have none: their air is `skylight::Air`'s.
///
/// Each has a band ([`Look::band`]), an author's fog's limits:
///
/// - Fog: the International Visibility Code's bands, at their geometric middle: light fog 500 to 1000 m (700), thick
///   fog 50 to 200 m (100).
/// - Rain: Koschmieder over the rain's extinction, `0.248 R^0.67` per km (Carbonneau's `1.076 R^0.67` dB/km, the
///   free-space optics fit), at the US Federal Meteorological Handbook No. 1's rates: light rain 0.5 to 2.5 mm/h
///   (19 to 6.5 km; 7000), heavy rain 7.6 to 50 mm/h (3.1 to 0.9 km; at 16 mm/h 1.9 km: 2000).
/// - Snow: the Handbook's intensity by visibility: light snow over 1/2 mile (800 m to 3 km; 1500), heavy snow
///   1/4 mile (400 m) and less (100 to 400 m; 300).
/// - `nosnow`, a snow stage's dry overcast: no fog or falling snow, the light haze's 4 to 10 km (10000).
struct Look {
    visibility: Option<f32>,
    /// The weather's band of visibilities, densest first, metres: an author's fog stays within it
    /// ([`Atmosphere::with_author`]).
    band: Option<[f32; 2]>,
    fog_color: Vec3,
    skybox_saturation: f32,
}

impl Look {
    fn of(preset: &str) -> Look {
        let fogged = |visibility, band, fog_color: [f32; 3], skybox_saturation| Look {
            visibility: Some(visibility),
            band: Some(band),
            fog_color: Vec3::from(fog_color),
            skybox_saturation,
        };
        match preset {
            "lightfog" => fogged(LIGHT_FOG, [500.0, 1000.0], [0.68, 0.69, 0.76], 0.16),
            "heavyfog" => fogged(HEAVY_FOG, [50.0, 200.0], [0.59, 0.63, 0.72], 0.16),
            "lightrain" => fogged(7000.0, [6500.0, 19000.0], [0.63, 0.64, 0.70], 0.16),
            "heavyrain" => fogged(2000.0, [900.0, 3100.0], [0.45, 0.48, 0.57], 0.12),
            "nosnow" => fogged(10000.0, [4000.0, 10000.0], [0.67, 0.67, 0.73], 0.22),
            "lightsnow" => fogged(1500.0, [800.0, 3000.0], [0.67, 0.67, 0.72], 0.18),
            "heavysnow" => fogged(300.0, [100.0, 400.0], [0.67, 0.67, 0.70], 0.03),
            _ => {
                let base = Atmosphere::default();
                Look {
                    visibility: None,
                    band: None,
                    fog_color: base.fog_color,
                    skybox_saturation: base.skybox_saturation,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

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
    fn the_row_follows_the_stage_and_weather() {
        // A retail map's season rows; a stage without rows takes the weather's own words.
        let dry = row_name("track-41_M", "dry").unwrap();
        assert!(dry.starts_with("41M_"), "{dry}");
        assert_eq!(row_name("track-777_O", "wet").as_deref(), Some("777O_heavyrain_heavycloud"));
        assert_eq!(row_name("track-777_E", "dry").as_deref(), Some("777E_crisp_clear"));
        assert_eq!(row_name("tanner", "dry"), None);
    }

    #[test]
    fn the_words_give_the_light() {
        let a = Atmosphere::of_words("10O_N_heavyfog_heavycloud");
        assert!(a.use_fog && a.overcast());
        assert_eq!((a.fog_start, a.fog_end, a.visibility), (0.0, 100.0, Some(100.0)));
        assert_eq!(a.zenith(), a.fog_color * 0.9);
        let clear = Atmosphere::of_words("54E_crisp_clear");
        assert!(!clear.use_fog && !clear.overcast());
        assert_eq!((clear.fog_end, clear.visibility, clear.car_shadow), (975.0, None, CLEAR_CAR_SHADOW));
        assert_eq!(clear.cloud_name.as_deref(), Some("Us_clear02"));
        let snow = Atmosphere::of_words("12O_M_heavysnow_heavycloud");
        assert_eq!((snow.visibility, snow.cloud_name.as_deref()), (Some(300.0), Some("Us_precipitation02_pc")));
        assert_eq!(snow.car_ambient, 1.94);
        // The car's sun shadow fades with cover (Kasten and Czeplak) and haze, and goes under thick fog or overcast.
        let shadow = |words: &str| Atmosphere::of_words(words).car_shadow;
        assert!(
            shadow("45O_crisp_partcloud") < CLEAR_CAR_SHADOW
                && shadow("45O_hazy_partcloud") < shadow("45O_crisp_partcloud")
        );
        assert!(
            shadow("45O_N_norain_lightcloud") < shadow("45O_crisp_partcloud")
                && shadow("45O_N_norain_lightcloud") > 0.0
        );
        assert_eq!(
            [shadow("45O_N_norain_heavycloud"), shadow("45O_heavyfog_clear"), shadow("21O_M_lightfog_lightcloud")],
            [0.0; 3]
        );
        assert!(shadow("45O_lightrain_partcloud") > 0.0, "the sun out in a shower");
        // Rain sees farther than fog, snow nearer than rain (the Handbook's and the rain's extinction).
        let [light_fog, light_rain, heavy_rain, light_snow] =
            ["lightfog", "lightrain", "heavyrain", "lightsnow"].map(|p| Look::of(p).visibility.unwrap());
        assert!(light_fog < 1000.0 && heavy_rain < light_rain && light_snow < heavy_rain);
    }

    #[test]
    fn night_keeps_the_stage_and_darkens_its_light() {
        let day = Atmosphere::default();
        let night = day.night();
        assert!(night.night && !day.night);
        assert_eq!((night.sun_direction, night.use_fog), (day.sun_direction, day.use_fog));
        assert_eq!(night.zenith(), NIGHT_ZENITH * night.night_level());
        assert!(night.ambient.max_element() < 0.4 && night.fog_color.max_element() < 0.2);
        let fogged = Atmosphere { use_fog: true, ..day }.night();
        assert_eq!(fogged.zenith(), fogged.fog_color * 0.9);
    }

    #[test]
    fn an_authors_fog_stays_within_the_weathers_band() {
        let own = &ini::parse(
            "[176M_hazy_lightcloud]\nUseFog = true\nFogEnd = 2000\nFogRed = 1\nFogGreen = 0.9\nFogBlue = 0.8\n\
             SunDir = 0 -1 0\nComment = Night\n\
             [176M_lightfog_clear]\nUseFog = true\nFogEnd = 4430\nFogRed = 0.4\nFogGreen = 0.5\nFogBlue = 0.6\n\
             [176M_heavyfog_clear]\nUseFog = true\nFogEnd = 130\n\
             [176M_heavyrain_heavycloud]\nUseFog = true\nFogEnd = 315\n\
             [176M_lightsnow_heavycloud]\nUseFog = false\nFogEnd = 100\n",
        )
        .unwrap();
        let with = |i: usize| Atmosphere::of_words(own[i].name.as_str()).with_author(&own[i]);
        // A clear weather stays clear: the author's fog does not set density; its place (sun, time) is kept.
        let hazy = with(0);
        assert_eq!(
            hazy,
            Atmosphere {
                stated_sun: hazy.stated_sun,
                stated_time: hazy.stated_time,
                ..Atmosphere::of_words("176M_hazy_lightcloud")
            }
        );
        assert!(!hazy.use_fog && hazy.fog_tint.is_none());
        assert_eq!(hazy.stated_sun, Some(Vec3::NEG_Y));
        assert_eq!(hazy.stated_time, Some((TimeWord::Night, TimeSource::Comment)));
        // A thin author's light fog takes the band's thin end, in the author's tint.
        let light = with(1);
        assert_eq!((light.visibility, light.fog_end), (Some(1000.0), 1000.0));
        assert_eq!(light.fog_tint, Some(Vec3::new(0.4, 0.5, 0.6)));
        // A valley's thick fog within the band stays (half its `FogEnd`, as the height fog reads it).
        assert_eq!(with(2).visibility, Some(65.0));
        // A thick author's heavy rain takes the band's dense end; no fog of the author's leaves the weather's.
        assert_eq!(with(3).visibility, Some(900.0));
        assert_eq!(with(4).visibility, Atmosphere::of_words("176M_lightsnow_heavycloud").visibility);
    }

    #[test]
    fn a_retail_stage_takes_only_its_sections_sun() {
        let maps = std::env::temp_dir().join(format!("rbr-retail-sun-{}", std::process::id()));
        std::fs::create_dir_all(&maps).unwrap();
        std::fs::write(maps.join("TrackSettings.ini"), "[21O_M_norain_lightcloud]\nSunDir = 0 -2 0\nUseFog = true\n")
            .unwrap();
        let words = Atmosphere::of_words("21O_M_norain_lightcloud");
        let retail = words.clone().with_retail_sun("track-21_O", &maps);
        assert_eq!(retail.stated_sun, Some(Vec3::NEG_Y));
        assert_eq!(Atmosphere { stated_sun: None, ..retail }, words, "nothing else is read");
        let missing = std::env::temp_dir().join("rbr-retail-sun-none");
        assert_eq!(
            Atmosphere::of_words("21O_M_norain_lightcloud").with_retail_sun("track-21_O", &missing).stated_sun,
            None
        );
        let _ = std::fs::remove_dir_all(&maps);
    }

    #[test]
    fn fog_fades_the_clouds_and_the_backdrop() {
        let rain = Atmosphere::of_words("41O_M_heavyrain_heavycloud");
        let clear = Atmosphere::of_words("41O_M_norain_lightcloud");
        // Under fog the clouds fade by `1 - SkyboxSaturation`, at most `CLOUD_HAZE`; clear, not at all.
        assert!((rain.cloud_haze() - CLOUD_HAZE).abs() < 1e-6);
        assert_eq!(clear.cloud_haze(), 0.0);
        let partly = Atmosphere { skybox_saturation: 0.5, ..rain.clone() };
        assert!((partly.cloud_haze() - 0.5).abs() < 1e-6);
        // The clouds' cover follows the cloud word, the layer the face.
        assert!(rain.cloud_cover() > clear.cloud_cover());
        assert_eq!(Atmosphere::default().cloud_cover(), 0.35);
        assert_eq!((rain.cloud_layer(), clear.cloud_layer()), (0.92, 0.72));
        // The backdrop's range: the superbowl's under fog, else the stage's at the depth times `Superbowl_Scale`.
        assert_eq!(rain.superbowl_fog(), [0.0, 2000.0 / SUPERBOWL_SCALE]);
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
}
