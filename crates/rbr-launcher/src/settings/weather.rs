//! The Drive page's weather: the stage's and the Custom one.

use rbr_gameplay::weather::{self, Preset};
use rbr_render::atmosphere::{Clouds, Fog, Rain};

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
            Fog::Off => "Off",
            Fog::Light => "Light",
            Fog::Heavy => "Heavy",
        }
    }
}

impl Choice for Clouds {
    const ALL: &[Self] = &CLOUDS;
    fn name(self) -> &'static str {
        ["clear", "dimpled", "partly", "broken", "heavy"][self as usize]
    }
    fn label(self) -> &'static str {
        ["Clear", "Dimpled clouds", "Partly cloudy", "Broken clouds", "Overcast"][self as usize]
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
        ["None", "Light", "Moderate", "Heavy"][self as usize]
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
