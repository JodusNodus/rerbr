//! The Drive page's weather: the stage's and the Custom one.

use rbr_gameplay::weather::{self, Preset};
use rbr_lang::t;
use rbr_render::atmosphere::{Clouds, Fog, Rain};
use rbr_render::options::Args;

use crate::pages::Choice;
use crate::settings::keys::{choice, text, Keys, Line};
use crate::time_of_day::StartTime;

/// Parses the Stage weather: a game preset, or one season row of the map (its `TrackSettings.ini` section name), which
/// launches like Random with that row.
pub(super) fn parse_weather(text: &str) -> Option<(Preset, Option<String>)> {
    match text {
        "" => None,
        "good" => Some((Preset::Good, None)),
        "random" => Some((Preset::Random, None)),
        "bad" => Some((Preset::Bad, None)),
        section => Some((Preset::Random, Some(section.to_owned()))),
    }
}

pub(super) fn weather_text(preset: Preset, row: Option<&str>) -> Option<String> {
    text(row.unwrap_or(weather::name(preset)))
}

/// The Custom weather, over the stage in place of the season's; on once its clouds are chosen.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CustomWeather {
    /// The road's wetness (`rbr-standalone --wetness`): 0 dry, 1 damp, 2 wet.
    pub wetness: Option<u32>,
    /// Our fog, clouds and rain or snow (`viewer --fog`, `--clouds`, `--precipitation`).
    pub fog: Option<Fog>,
    pub clouds: Option<Clouds>,
    pub precipitation: Option<Rain>,
    /// The Time of day (`viewer --sun`).
    pub start_time: StartTime,
}

impl CustomWeather {
    pub fn on(&self) -> bool {
        self.clouds.is_some()
    }

    pub fn read(&self, keys: &Keys) -> Self {
        CustomWeather {
            wetness: keys.parsed("wetness", parse_wetness),
            fog: keys.choice("fog"),
            clouds: keys.choice("clouds"),
            precipitation: keys.choice("precipitation"),
            start_time: keys.parsed("start_time", StartTime::parse).unwrap_or(self.start_time),
        }
    }

    /// The viewer's flags for the season row's exact `sky` and, when on, for ours over it. The time of day is given to
    /// the start board too.
    pub fn args(&self, sky: Option<String>) -> Args {
        let on = self.on();
        Args::default()
            .value("--sun", self.start_time.sun().filter(|_| on))
            .value("--sky", sky)
            .value("--fog", self.fog.filter(|_| on).and_then(choice))
            .value("--clouds", self.clouds.and_then(choice))
            .value("--precipitation", self.precipitation.filter(|_| on).and_then(choice))
    }

    /// `rbr-standalone`'s flags: the wetness over the row's, unless a ghost brings its own.
    pub fn road_args(&self, ghosted: bool) -> Args {
        Args::default().value("--wetness", self.wetness.filter(|_| self.on() && !ghosted).map(wetness_name))
    }

    /// The weather's, then the time's.
    pub fn lines(&self) -> [Vec<Line>; 2] {
        [
            vec![
                ("wetness", self.wetness.map(wetness_name).and_then(text)),
                ("fog", self.fog.and_then(choice)),
                ("clouds", self.clouds.and_then(choice)),
                ("precipitation", self.precipitation.and_then(choice)),
            ],
            vec![("start_time", text(self.start_time.to_text()))],
        ]
    }
}

/// The fogs offered, in the dropdown's order.
pub const FOGS: [Fog; 3] = [Fog::Off, Fog::Light, Fog::Heavy];
/// The cloud covers offered.
pub const CLOUDS: [Clouds; 5] = [Clouds::Clear, Clouds::Dimpled, Clouds::Partly, Clouds::Broken, Clouds::Heavy];
/// What falls, offered.
pub const RAINS: [Rain; 4] = [Rain::None, Rain::Light, Rain::Moderate, Rain::Heavy];

impl Choice for Fog {
    const ALL: &[Self] = &FOGS;
    fn name(self) -> &'static str {
        match self {
            Fog::Off => "off",
            Fog::Light => "light",
            Fog::Heavy => "heavy",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Fog::Off => t!("common.off"),
            Fog::Light => t!("conditions.fog_density.light"),
            Fog::Heavy => t!("conditions.fog_density.heavy"),
        }
    }
}

impl Choice for Clouds {
    const ALL: &[Self] = &CLOUDS;
    fn name(self) -> &'static str {
        ["clear", "dimpled", "partly", "broken", "heavy"][self as usize]
    }
    fn label(self) -> &'static str {
        match self {
            Clouds::Clear => t!("conditions.cloud_cover.clear"),
            Clouds::Dimpled => t!("conditions.cloud_cover.dimpled"),
            Clouds::Partly => t!("conditions.cloud_cover.partly"),
            Clouds::Broken => t!("conditions.cloud_cover.broken"),
            Clouds::Heavy => t!("conditions.cloud_cover.overcast"),
        }
    }
    /// `light`, the word the broken cover had, still reads as it.
    fn parse(text: &str) -> Option<Self> {
        Clouds::parse(text)
    }
}

impl Choice for Rain {
    const ALL: &[Self] = &RAINS;
    fn name(self) -> &'static str {
        ["none", "light", "moderate", "heavy"][self as usize]
    }
    fn label(self) -> &'static str {
        match self {
            Rain::None => t!("common.none"),
            Rain::Light => t!("conditions.precipitation.light"),
            Rain::Moderate => t!("conditions.precipitation.moderate"),
            Rain::Heavy => t!("conditions.precipitation.heavy"),
        }
    }
}

/// The road wetness word of `wetness` (0 dry, 1 damp, 2 wet).
pub fn wetness_name(wetness: u32) -> &'static str {
    ["dry", "damp", "wet"][wetness.min(2) as usize]
}

/// Parses a road wetness word.
fn parse_wetness(text: &str) -> Option<u32> {
    match text {
        "dry" => Some(0),
        "damp" => Some(1),
        "wet" => Some(2),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The row's exact sky, our fog, clouds and rain for the viewer, and the wetness for `rbr-standalone` (a ghost keeps
    /// its own, while the others stay); without clouds the Stage weather drives, and the rest is kept for later.
    #[test]
    fn the_custom_weather_goes_over_the_row() {
        let args = |weather: &CustomWeather, sky: Option<&str>, ghosted| {
            [weather.args(sky.map(str::to_owned)), weather.road_args(ghosted)].map(|args| args.0.join(" "))
        };
        let mut weather = CustomWeather {
            wetness: Some(2),
            fog: Some(Fog::Heavy),
            clouds: Some(Clouds::Partly),
            precipitation: Some(Rain::None),
            start_time: StartTime::Baked,
        };
        let viewer = "--sky 54O_E_heavyfog_heavycloud --fog heavy --clouds partly --precipitation none";
        let sky = Some("54O_E_heavyfog_heavycloud");
        assert_eq!(args(&weather, sky, false), [viewer, "--wetness wet"]);
        assert_eq!(args(&weather, sky, true), [viewer, ""]);
        weather.start_time = StartTime::default();
        assert_eq!(args(&weather, None, true)[0], "--sun best --fog heavy --clouds partly --precipitation none");
        weather.clouds = None;
        assert_eq!(args(&weather, sky, false), ["--sky 54O_E_heavyfog_heavycloud", ""]);
        assert_eq!(args(&CustomWeather::default(), None, false), ["", ""]);
    }
}
