//! Moving gauge needles (ours): a model's gauges file (`rbr_formats::car_gauges`, `<model>_gauges.ini` beside its
//! `.sgc`) names its needle meshes, and the loader marks them ([`crate::damage::MeshDamage::needle`]). Each frame the
//! needles turn about their pivots by the readings of the frame shown ([`dials::Values`]), in the interior set only: the
//! engine speed, the speed and the boost at once, the water's, the oil's and the voltage on the dials' spring
//! ([`Needles::ease`]), as they step when the engine starts or stops. The DiRT Rally converter writes the file; RBRHUD
//! gauges ([`crate::dials`]) are apart.
use glam::{Mat4, Vec3};
use rbr_formats::car_gauges::{self, Needle, Reading};
use rbr_formats::data::Data;
use std::path::Path;

use crate::dials;
use crate::playback::Playback;

/// Standard air pressure, Pa: the boost the game gives is absolute, the gauges show it over the air's.
const AIR: f32 = 101_325.0;
const PA_PER_BAR: f32 = 100_000.0;

/// The needles of the model at `model` (its `.sgc`); none without a gauges file, or with a bad one (reported).
pub fn of_model(model: &Path) -> Vec<Needle> {
    let Some(stem) = model.file_stem().and_then(|s| s.to_str()) else { return Vec::new() };
    let path = model.with_file_name(car_gauges::file_name(stem));
    let Ok(text) = std::fs::read_to_string(&path) else { return Vec::new() };
    car_gauges::parse(&text).unwrap_or_else(|e| {
        eprintln!("needles: {}: {e}", path.display());
        Vec::new()
    })
}

/// A car's needles, each with its state where it eases (none: at its reading).
#[derive(Debug, Clone, PartialEq)]
pub struct Needles(Vec<(Needle, Option<dials::Needle>)>);

impl Needles {
    /// Car `name`'s needles; `None` without any.
    pub fn load(data: &Data, name: &str) -> Option<Needles> {
        let model = crate::car::model_file(data, name).ok()?;
        let needles: Vec<_> = of_model(&model).into_iter().map(|needle| (needle, None)).collect();
        (!needles.is_empty()).then_some(Needles(needles))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Turns the needle meshes of `playback` to `values` (call before [`Playback::apply`]).
    pub fn turn(&self, playback: &mut Playback, values: &dials::Values) {
        for (k, (needle, state)) in self.0.iter().enumerate() {
            playback.set_needle_motion(k, motion(needle, state.map_or_else(|| angle(needle, values), |s| s.angle)));
        }
    }

    /// Moves the needles that ease towards `values` for `dt` seconds (`None`, a still frame: at them at once).
    pub fn ease(&mut self, values: &dials::Values, dt: Option<f32>) {
        for (needle, state) in &mut self.0 {
            if !matches!(needle.reading, Reading::Rpm | Reading::Kmh | Reading::Bar) {
                let target = angle(needle, values);
                *state = dt.map(|dt| state.map_or(dials::Needle::at(target), |s| s.ease(target, dt)));
            }
        }
    }
}

/// The angle of `needle` at `values`, radians.
fn angle(needle: &Needle, values: &dials::Values) -> f32 {
    needle.angle(match needle.reading {
        Reading::Rpm => values.rpm,
        Reading::Kmh => values.kmh,
        Reading::Bar => values.boost.map_or(0.0, |pa| (pa - AIR) / PA_PER_BAR),
        Reading::Water => values.coolant_temperature(),
        Reading::Oil => values.oil_temperature(),
        Reading::OilBar => values.oil_pressure(),
        Reading::Volts => values.battery_voltage(),
    })
}

/// The turn of `needle` by `angle` radians about its pivot.
fn motion(needle: &Needle, angle: f32) -> Mat4 {
    let pivot = Vec3::from(needle.pivot);
    let axis = Vec3::from(needle.axis).normalize_or(Vec3::Z);
    Mat4::from_translation(pivot) * Mat4::from_axis_angle(axis, angle) * Mat4::from_translation(-pivot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_recording::car::{Oil, KELVIN};

    #[test]
    fn the_engine_s_gauges_ease_to_their_readings() {
        let needle = |reading| Needle {
            node: "i_needle".into(),
            reading,
            from: 0.0,
            to: 100.0,
            pivot: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            sweep: 100.0,
        };
        let live = dials::Values {
            rpm: 50.0,
            water: Some(88.0),
            oil: Some(Oil { temperature: KELVIN + 97.0, pressure: 4.7 }),
            volts: Some(12.4),
            ..dials::Values::default()
        };
        let readings = [Reading::Water, Reading::Oil, Reading::OilBar, Reading::Volts];
        let degrees = |values: &dials::Values| readings.map(|r| angle(&needle(r), values).to_degrees().round());
        assert_eq!(degrees(&live), [88.0, 97.0, 5.0, 12.0]);
        assert_eq!(degrees(&dials::Values::default()), [85.0, 95.0, 4.0, 14.0], "a car that reports none");

        let mut needles = Needles(vec![(needle(Reading::Water), None), (needle(Reading::Rpm), None)]);
        needles.ease(&live, Some(0.01));
        let shown = |n: &Needles| n.0[0].1.map(|s| s.angle.to_degrees());
        assert!((shown(&needles).unwrap() - 88.0).abs() < 1e-3, "the first frame is at the reading");
        let hot = dials::Values { water: Some(98.0), ..live };
        needles.ease(&hot, Some(0.05));
        let moving = shown(&needles).unwrap();
        assert!(moving > 88.5 && moving < 97.0, "{moving}");
        (0..60).for_each(|_| needles.ease(&hot, Some(1.0 / 60.0)));
        assert!((shown(&needles).unwrap() - 98.0).abs() < 0.01);
        assert_eq!(needles.0[1].1, None, "the tachometer follows at once");
        needles.ease(&live, None);
        assert_eq!(shown(&needles), None, "a still frame shows the reading itself");
    }

    #[test]
    fn a_needle_turns_about_its_pivot_by_its_reading() {
        let needle = Needle {
            node: "i_needle_tach".into(),
            reading: Reading::Rpm,
            from: 0.0,
            to: 10000.0,
            pivot: [1.0, 2.0, 3.0],
            axis: [0.0, 0.0, 1.0],
            sweep: -270.0,
        };
        let at = |rpm: f32| motion(&needle, angle(&needle, &dials::Values { rpm, ..dials::Values::default() }));
        assert_eq!(at(0.0), Mat4::IDENTITY);
        // The pivot stays; a point above it goes 135 degrees clockwise about +z at half range.
        assert!(at(5000.0).transform_point3(Vec3::new(1.0, 2.0, 3.0)).distance(Vec3::new(1.0, 2.0, 3.0)) < 1e-5);
        let tip = at(5000.0).transform_point3(Vec3::new(1.0, 3.0, 3.0));
        let expected = Vec3::new(1.0 + (135f32).to_radians().sin(), 2.0 + (135f32).to_radians().cos(), 3.0);
        assert!(tip.distance(expected) < 1e-5, "{tip}");
    }
}
