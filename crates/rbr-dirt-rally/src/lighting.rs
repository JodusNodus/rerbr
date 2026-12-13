//! The look a stage's `settings.ini` states (`[ReRbrAir]`), from the area's `lighting_day.xml` and the day's post
//! effect in `postprocess/effects.xml` (`t~<location>~<area>~day`): the grade, the sun's tint, and from the haze the
//! area's own weathers. The haze's amount and colour are the renderer's, by the weather and the country's climate. Which
//! variant a DiRT Rally event runs is not on disk, so the `day` one stands for the stage; our weather rows still
//! draw wet and overcast on top. Constants are calibrated against gameplay frames (`notes/dirt-rally.md`).
use crate::binxml::{self, Element};
use crate::install::Route;
use std::fmt::Write;

/// The values of one stage's `[ReRbrAir]`; `None` leaves the renderer's own.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lighting {
    /// The post grade's saturation (`ColourBalance.colour`) and exposure bias (`ToneMap.targetLuminance`).
    pub saturation: Option<f32>,
    pub exposure: Option<f32>,
    /// The sun's colour, as a tint of unit luminance (`specular_colour`).
    pub sun_tint: Option<[f32; 3]>,
    /// The `TrackSettings.ini` sections of map 41's rows its Good and Bad weathers take (`track.ini`'s `weather_good`,
    /// `weather_bad`): DiRT Rally's own conditions for the area.
    pub weather_good: Option<&'static str>,
    pub weather_bad: Option<&'static str>,
}

/// The day's `HDRRange` under which its light is overcast (Hafren's 0.7; the others' 2.2 to 2.4).
const OVERCAST_HDR: f32 = 1.5;
/// A day is hazy when its sun-side haze is this bright (`fogHazeBrightness2`: Greece 1.37, Turini 1.3, Sweden 1.46,
/// Finland 1.19, Germany 1.0) or reaches under [`HAZY_REACH`] metres (Turini 3000, Sweden 6000).
const HAZY_BRIGHTNESS: f32 = 1.3;
const HAZY_REACH: f32 = 6000.0;
/// DiRT Rally 2.0's `ColourBalance.saturation` scaled to our chain (see [`Lighting::from_files`]): 0.75 to 0.85
/// becomes 1.2 to 1.36. At 1.25 absolute the seven areas measured (Spain, Greece, Australia, Wales, Finland, New
/// Zealand, USA at 1 and 3 km) sit in the colourfulness of DiRT Rally 2.0's own daytime frames, Australia's red
/// dirt included, without going garish.
const DR2_SATURATION: f32 = 1.6;
/// Map 41's rows by their sections: overcast, hazy, and the rain a wet variant stands for.
const OVERCAST: &str = "41O_M_norain_lightcloud";
const HAZY: &str = "41M_hazy_clear";
const RAIN: &str = "41O_M_lightrain_heavycloud";

fn param<'a>(lighting: &'a Element, name: &str) -> Option<&'a str> {
    lighting.children.iter().find_map(|p| p.attr(name))
}

fn number(lighting: &Element, name: &str) -> Option<f32> {
    param(lighting, name)?.trim().parse().ok()
}

fn colour(lighting: &Element, name: &str) -> Option<[f32; 3]> {
    binxml::numbers(param(lighting, name)?)
}

/// The `<param name="value" />` lines of a plain XML file (DiRT Rally 2.0's `lighting_*.xml`) as the binary files'
/// elements: one `param` child per line with the one attribute.
fn plain_params(text: &str) -> Element {
    let attr = |tag: &str| -> Option<(String, String)> {
        let (name, rest) = tag.split_once('=')?;
        let value = rest.trim().strip_prefix('"')?.split('"').next()?;
        Some((name.trim().to_owned(), value.to_owned()))
    };
    let children = text
        .split("<param ")
        .skip(1)
        .filter_map(|tag| attr(tag.split('>').next()?))
        .map(|a| Element { name: "param".into(), attrs: vec![a], ..Element::default() })
        .collect();
    Element { name: "sky_lighting".into(), children, ..Element::default() }
}

/// The effect `name`'s `group.param` value as text.
pub(crate) fn effect_param<'a>(effects: &'a Element, name: &str, group: &str, key: &str) -> Option<&'a str> {
    let effect = effects.children.iter().find(|e| e.attr("name") == Some(name))?;
    let group = effect.children_named("ParameterGroup").find(|g| g.attr("name") == Some(group))?;
    group.children_named("Param").find(|p| p.attr("name") == Some(key))?.text.as_deref()
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

impl Lighting {
    /// The `day` variant of `route`'s area (DiRT Rally 2.0: midday, dry); `None` where the files are missing.
    pub fn day(route: &Route) -> Option<Lighting> {
        let Some(light) = route.read_area("lighting_day.xml").ok().and_then(|b| binxml::parse(&b).ok()) else {
            return Lighting::day_2(route);
        };
        let wet = route.has_area("lighting_wet.xml");
        let effects = route.read_data("postprocess/effects.xml").and_then(|bytes| binxml::parse(&bytes).ok());
        Some(Lighting::from_files(&light, effects.as_ref(), &format!("t~{}~{}~day", route.location, route.area), wet))
    }

    /// DiRT Rally 2.0's area: `lighting_midday_dry_00.xml` (plain XML, `<param name="value" />`), a wet variant when
    /// the area has a `rain` or `wet` file. Its post effect (`<location>_<area>_midday_dry_00` in `game_1.dat`'s
    /// `postprocess/effects.xml`) has no `ToneMap` `targetLuminance` nor `ColourBalance` `colour`: its
    /// `ColourBalance.saturation` (0.75 to 0.85) is read by [`Lighting::from_files`] and scaled there; its palette
    /// is the grade (`grade::Grade::day`).
    fn day_2(route: &Route) -> Option<Lighting> {
        let files = route.area_names();
        let named = |keep: &dyn Fn(&str) -> bool| -> Vec<&String> {
            files.iter().filter(|n| n.starts_with("lighting_") && n.ends_with(".xml") && keep(n)).collect()
        };
        let dry = named(&|n| n == "lighting_midday_dry_00.xml");
        let any = named(&|n| n.starts_with("lighting_midday_"));
        let light = plain_params(&String::from_utf8(route.read_area(dry.first().or(any.first())?).ok()?).ok()?);
        let wet = !named(&|n| n.contains("_wet_") || n.contains("_rain_")).is_empty();
        let effects = route.read_data("postprocess/effects.xml").and_then(|bytes| binxml::parse(&bytes).ok());
        let effect = format!("{}_{}_midday_dry_00", route.location, route.area);
        Some(Lighting::from_files(&light, effects.as_ref(), &effect, wet))
    }

    /// `wet`: the area has a wet variant of its light, so its Bad weather is rain.
    pub fn from_files(light: &Element, effects: Option<&Element>, effect: &str, wet: bool) -> Lighting {
        let reach = number(light, "fogHazeDistance").zip(number(light, "fogHazeDistance2")).map(|(a, b)| a.min(b));
        let post =
            |group: &str, key: &str| -> Option<f32> { effect_param(effects?, effect, group, key)?.trim().parse().ok() };
        // DiRT Rally 2.0 names the sun `sunColour`, and its haze values have other units (`fogHazeBrightness2` 1000 and up, a
        // `fogHazeDistance` of 5000 everywhere): the haze and overcast rules below are DiRT Rally's own, so 2.0's keep the
        // renderer's clear row.
        let dr2 = param(light, "sunColour").is_some();
        let sun_tint = colour(light, "specular_colour")
            .or_else(|| colour(light, "sunColour"))
            .map(|c| c.map(|v| v / luma(c).max(1e-3)));
        Lighting {
            // DiRT Rally's `colour` is its saturation as is. DiRT Rally 2.0's `saturation` is scaled by
            // [`DR2_SATURATION`]: in its chain the 0.75 to 0.85 sits on an HDR scene behind its tonemap, where ours
            // sits on the display-coded frame behind the renderer's photo curve and meter, which already hold a
            // sunny day down; written as is, the converted stages measured against its own frames came out flat
            // (Spain 01's open road: mean saturation 0.162 unscaled, 0.196 scaled.)
            saturation: post("ColourBalance", "colour")
                .or_else(|| post("ColourBalance", "saturation").map(|s| s * DR2_SATURATION)),
            exposure: post("ToneMap", "targetLuminance"),
            sun_tint,
            weather_good: if dr2 {
                None
            } else if number(light, "HDRRange").is_some_and(|r| r < OVERCAST_HDR) {
                Some(OVERCAST)
            } else if number(light, "fogHazeBrightness2").is_some_and(|b| b >= HAZY_BRIGHTNESS)
                || reach.is_some_and(|m| m <= HAZY_REACH)
            {
                Some(HAZY)
            } else {
                None
            },
            weather_bad: wet.then_some(RAIN),
        }
    }

    /// The exposure taken back by the light the area's grade adds to a sunlit road (`Grade::lift`), so the frame keeps the
    /// brightness the stage had without the grade (the gameplay frames' roads were matched before it).
    pub fn graded(mut self, lift: f32) -> Lighting {
        self.exposure = Some(self.exposure.unwrap_or(1.0) / lift.max(0.1));
        self
    }

    /// The `track.ini` `[INFO]` lines of its own weathers.
    pub fn info_ini(&self) -> String {
        let mut text = String::new();
        for (key, value) in [("weather_good", self.weather_good), ("weather_bad", self.weather_bad)] {
            if let Some(v) = value {
                let _ = writeln!(text, "{key}={v}");
            }
        }
        text
    }

    /// The `[ReRbrAir]` lines (each ends in a newline) after the stage's fixed ones.
    pub fn ini(&self) -> String {
        let mut text = String::new();
        let triple = |c: [f32; 3]| format!("{:.3}, {:.3}, {:.3}", c[0], c[1], c[2]);
        if let Some(v) = self.saturation {
            let _ = writeln!(text, "saturation={v:.3}");
        }
        if let Some(v) = self.exposure {
            let _ = writeln!(text, "exposure={v:.3}");
        }
        if let Some(c) = self.sun_tint {
            let _ = writeln!(text, "sun_tint={}", triple(c));
        }
        // DiRT Rally's sunny day is not held 1.5 stops down as the renderer's photographic one is (the gameplay frames'
        // sunlit gravel reads 175 to 200 of 255 against 100 here; cloud and haze rows keep the meter's exposure either way).
        text.push_str("sun_stops=0\n");
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, value: &str) -> Element {
        Element { name: "param".into(), attrs: vec![(name.into(), value.into())], ..Element::default() }
    }

    #[test]
    fn the_haze_grade_and_sun_come_from_the_files() {
        let light = Element {
            children: vec![
                p("fogHazeDistance", "12000"),
                p("fogHazeDistance2", "12000"),
                p("fogHazeColour", "0.5 0.6 0.8"),
                p("fogHazeBrightness", "1.0"),
                p("fogHazeColour2", "1.0 0.9 0.8"),
                p("fogHazeBrightness2", "1.4"),
                p("specular_colour", "1.0 0.9 0.8"),
            ],
            ..Element::default()
        };
        let l = Lighting::from_files(&light, None, "t", true);
        assert_eq!((l.saturation, l.exposure), (None, None));
        let tint = l.sun_tint.unwrap();
        assert!((luma(tint) - 1.0).abs() < 1e-5 && tint[0] > tint[2]);
        assert!(!l.ini().contains("aerosol") && !l.ini().contains("fog_color"));
        assert!(l.ini().ends_with("sun_stops=0\n"));
        // Brightness 1.4 of the sun-side haze: hazy; a wet variant makes the Bad weather rain.
        assert_eq!(l.info_ini(), "weather_good=41M_hazy_clear\nweather_bad=41O_M_lightrain_heavycloud\n");
    }

    #[test]
    fn dirt_rally_2_saturation_is_scaled_and_the_dry_effect_has_no_exposure() {
        // The midday effect as dumped from the install: `ColourBalance.saturation` 0.8, no `ToneMap` group.
        let param = |group: &str, key: &str, text: &str| Element {
            name: "ParameterGroup".into(),
            attrs: vec![("name".into(), group.into())],
            children: vec![Element {
                name: "Param".into(),
                attrs: vec![("name".into(), key.into())],
                text: Some(text.into()),
                ..Element::default()
            }],
            ..Element::default()
        };
        let effects = Element {
            children: vec![Element {
                name: "Effect".into(),
                attrs: vec![("name".into(), "spain_spain_rally_01_midday_dry_00".into())],
                children: vec![param("ColourBalance", "saturation", "0.8")],
                ..Element::default()
            }],
            ..Element::default()
        };
        let light = plain_params(r#"<param sunColour="1.0 0.9 0.8" />"#);
        let l = Lighting::from_files(&light, Some(&effects), "spain_spain_rally_01_midday_dry_00", false);
        assert_eq!(l.saturation, Some(0.8 * DR2_SATURATION));
        assert_eq!(l.exposure, None);
        assert!(l.ini().contains("saturation=1.280"));
    }

    #[test]
    fn dirt_rally_2_plain_params_give_the_sun_and_no_haze_row() {
        let text = r#"<sky_lighting>
	<param sunColour="0.988 0.918 0.796" />
	<param fogHazeDistance="5000.00000" />
	<param fogHazeBrightness2="1000.00000" />
	<param skyName="Midday_L_1-89" />
</sky_lighting>"#;
        let light = plain_params(text);
        assert_eq!(light.children.len(), 4);
        assert_eq!(param(&light, "skyName"), Some("Midday_L_1-89"));
        let l = Lighting::from_files(&light, None, "", true);
        // Its haze values have other units than DiRT Rally's: no hazy or overcast row, the sun's tint at unit luminance.
        assert_eq!((l.weather_good, l.weather_bad), (None, Some(RAIN)));
        let tint = l.sun_tint.unwrap();
        assert!((luma(tint) - 1.0).abs() < 1e-5 && tint[0] > tint[2]);
    }
}
