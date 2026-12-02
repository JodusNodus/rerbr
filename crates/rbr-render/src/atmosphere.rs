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
    /// `Car_Ambient_Lighting` and `Car_Diffuse_Lighting`: scales of the two terms on the car.
    pub car_ambient: f32,
    pub car_diffuse: f32,
    /// `Car_Shadow_Alpha`: how much the car's sun shadow darkens the stage (0 in the overcast sections).
    pub car_shadow: f32,
    /// `Car_Deep_Shadow_Alpha`: how much the car's contact shadow darkens the ground under it (in 22 sections; the
    /// game's default, 1, elsewhere).
    pub car_deep_shadow: f32,
    /// `Fog{Red,Green,Blue}`, `FogStart` and `FogEnd`, metres from the eye. `UseFog` picks the sky colour
    /// ([`Atmosphere::zenith`]): a fogged weather's sky is its fog ([`Look`]).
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

/// The most the haze covers when the section has no fog (`UseFog = false`; ours).
const CLEAR_HAZE: f32 = 0.6;
/// The nearest an author's section without fog has its haze end, metres (ours): the game draws no linear fog then, so
/// `FogEnd` is left over, and some RSF ones end at 120 to 215 m (`580M_crisp_clear`, 307, 509) or below zero (568),
/// which hid the stage in a white wall.
const CLEAR_FOG_END: f32 = 600.0;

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

    /// The weather with a RallySimFans author's own section over it, kept as the stage's content as a BTB stage's dome
    /// is: its linear fog (`UseFog`, `FogStart`, `FogEnd`, `Fog*`, the backdrop's `SuperbowlFog*`), the time of day
    /// its `Comment` states and its `SunDir` (the bake's sun where the fit is weak, `relight::own_sun`). Its light and
    /// cloud face are not read (ours: the clock's light, the cover).
    fn with_author(self, own: &ini::Section) -> Atmosphere {
        let number = |key: &str, default: f32| own.get(key).and_then(|v| v.parse::<f32>().ok()).unwrap_or(default);
        let colour = |prefix: &str, d: Vec3| {
            Vec3::new(
                number(&format!("{prefix}Red"), d.x),
                number(&format!("{prefix}Green"), d.y),
                number(&format!("{prefix}Blue"), d.z),
            )
        };
        let use_fog = own.get("UseFog").map_or(self.use_fog, |v| v.eq_ignore_ascii_case("true"));
        let fog_end = number("FogEnd", self.fog_end);
        Atmosphere {
            stated_sun: sun_dir(own).or(self.stated_sun),
            fog_color: colour("Fog", self.fog_color),
            fog_start: number("FogStart", self.fog_start),
            fog_end: if use_fog { fog_end } else { fog_end.max(CLEAR_FOG_END) },
            use_fog,
            superbowl_fog_start: number("SuperbowlFogStart", self.superbowl_fog_start),
            superbowl_fog_end: number("SuperbowlFogEnd", self.superbowl_fog_end),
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

    /// The light and haze of a weather row's words (`54O_E_lightrain_heavycloud`): ours, the values most retail
    /// sections of the same preset and cloud share ([`Look`]).
    pub fn of_words(section: &str) -> Atmosphere {
        let lower = section.to_ascii_lowercase();
        let mut words = lower.rsplit('_');
        let (cloud, preset) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
        let look = Look::of(preset);
        let snow = preset.ends_with("snow");
        let falls = matches!(preset, "lightrain" | "heavyrain" | "lightsnow" | "heavysnow");
        let base = Atmosphere::default();
        Atmosphere {
            section: Some(section.to_owned()),
            car_ambient: if snow { 1.94 } else { base.car_ambient },
            car_diffuse: if snow { 1.8 } else { base.car_diffuse },
            car_shadow: match (look.use_fog, preset, cloud) {
                (true, ..) | (_, _, "heavycloud") => 0.0,
                (_, "hazy", _) => 0.13,
                (_, _, "lightcloud") => 0.15,
                _ => base.car_shadow,
            },
            fog_color: look.fog_color,
            fog_start: look.fog[0],
            fog_end: look.fog[1],
            use_fog: look.use_fog,
            superbowl_fog_start: look.superbowl_fog[0],
            superbowl_fog_end: look.superbowl_fog[1],
            cloud_name: Some(cloud_face(cloud, falls).to_owned()),
            superbowl_scale: SUPERBOWL_SCALE,
            skybox_saturation: look.skybox_saturation,
            ..base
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

/// The linear fog and the cloud and backdrop haze of a weather preset (ours): the median of the 387 retail
/// `TrackSettings.ini` sections of the preset (2026-12-02), the clear presets' alike.
struct Look {
    use_fog: bool,
    /// `FogStart`, `FogEnd`, metres.
    fog: [f32; 2],
    fog_color: Vec3,
    skybox_saturation: f32,
    superbowl_fog: [f32; 2],
}

impl Look {
    fn of(preset: &str) -> Look {
        let fogged = |fog, fog_color: [f32; 3], skybox_saturation, superbowl_fog| Look {
            use_fog: true,
            fog,
            fog_color: Vec3::from(fog_color),
            skybox_saturation,
            superbowl_fog,
        };
        match preset {
            "lightfog" => fogged([25.0, 585.0], [0.68, 0.69, 0.76], 0.16, [-5060.0, 6280.0]),
            "heavyfog" => fogged([-40.0, 300.0], [0.59, 0.63, 0.72], 0.16, [-6750.0, 400.0]),
            "lightrain" => fogged([-66.0, 405.0], [0.63, 0.64, 0.70], 0.16, [-6490.0, 2920.0]),
            "heavyrain" => fogged([-105.0, 315.0], [0.45, 0.48, 0.57], 0.12, [-6880.0, 2200.0]),
            "nosnow" => fogged([-79.0, 570.0], [0.67, 0.67, 0.73], 0.22, [-5840.0, 10000.0]),
            "lightsnow" => fogged([-144.0, 285.0], [0.67, 0.67, 0.72], 0.18, [-7660.0, 880.0]),
            "heavysnow" => fogged([-118.0, 195.0], [0.67, 0.67, 0.70], 0.03, [-7400.0, -1040.0]),
            // crisp, hazy, norain and any word of a community row.
            _ => {
                let base = Atmosphere::default();
                Look {
                    use_fog: false,
                    fog: [base.fog_start, base.fog_end],
                    fog_color: base.fog_color,
                    skybox_saturation: base.skybox_saturation,
                    superbowl_fog: [base.superbowl_fog_start, base.superbowl_fog_end],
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
        assert_eq!((a.fog_start, a.fog_end, a.car_shadow), (-40.0, 300.0, 0.0));
        assert_eq!(a.zenith(), a.fog_color * 0.9);
        let clear = Atmosphere::of_words("54E_crisp_clear");
        assert!(!clear.use_fog && !clear.overcast());
        assert_eq!((clear.fog_end, clear.car_shadow), (975.0, 0.24));
        assert_eq!(clear.cloud_name.as_deref(), Some("Us_clear02"));
        let snow = Atmosphere::of_words("12O_M_heavysnow_heavycloud");
        assert_eq!((snow.car_ambient, snow.cloud_name.as_deref()), (1.94, Some("Us_precipitation02_pc")));
        assert_eq!(Atmosphere::of_words("45O_N_norain_lightcloud").car_shadow, 0.15);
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
    fn an_authors_section_keeps_its_fog_and_time() {
        let own = &ini::parse(
            "[450M_hazy_lightcloud]\nUseFog = true\nFogEnd = 2000\nFogRed = 1\nSunDir = 0 -1 0\nComment = Night\n\
             [580M_crisp_clear]\nUseFog = false\nFogStart = 25\nFogEnd = 215\n",
        )
        .unwrap();
        let fogged = Atmosphere::of_words("450M_hazy_lightcloud").with_author(&own[0]);
        assert!(fogged.use_fog);
        assert_eq!((fogged.fog_end, fogged.fog_color.x), (2000.0, 1.0));
        assert_eq!(fogged.sun_direction, Atmosphere::default().sun_direction, "the sun stays the fit's");
        assert_eq!(fogged.stated_sun, Some(Vec3::NEG_Y));
        assert_eq!(fogged.stated_time, Some((TimeWord::Night, TimeSource::Comment)));
        let clear = Atmosphere::of_words("580M_crisp_clear").with_author(&own[1]);
        assert_eq!((clear.fog_start, clear.fog_end, clear.use_fog), (25.0, CLEAR_FOG_END, false));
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
}
