//! A car's own engine loops (ours; `docs/cars.md` "Sound"): the folder `Engine/` of steady-rpm loops, laid out as an
//! in-memory FMOD bank like [`crate::default_bank`]'s, so they play as a bank car's engine does.
//!
//! A loop is `<view>_<load>_<rpm>.ogg`: `ext` outside or `int` in the car, `on` or `off` the throttle, mono at
//! 44.1 kHz. Each plays between its neighbours' rpm at the engine's pitch with an equal-power crossfade, and the two
//! loads crossfade over the throttle. The level comes from `fmod`'s trims like any bank's. No turbo event.

use std::path::Path;

use rbr_formats::fmod;

use crate::data::Wave;
use crate::default_bank::{xfade, RATE};
use crate::mixer::FULL_SCALE;

/// Past the top loop it keeps playing, pitched up.
const TOP_RPM: f32 = 25_000.0;
/// The throttle over which off load gives way to on: an engine draws nearly all it can well before the pedal's end.
const ON_LOAD: [f32; 2] = [0.02, 0.55];

/// One loop of the folder.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Loop {
    outside: bool,
    on: bool,
    rpm: f32,
}

/// The loop a file name says it is.
fn named(file: &str) -> Option<Loop> {
    let mut parts = file.strip_suffix(".ogg")?.split('_');
    let outside = match parts.next()? {
        "ext" => true,
        "int" => false,
        _ => return None,
    };
    let on = match parts.next()? {
        "on" => true,
        "off" => false,
        _ => return None,
    };
    let rpm = parts.next()?.parse::<u32>().ok().filter(|&rpm| rpm > 0)?;
    parts.next().is_none().then_some(Loop { outside, on, rpm: rpm as f32 })
}

/// The equal-power gain over [`ON_LOAD`] of the loops `on` load, or off it: (throttle, gain) points.
fn load_fade(on: bool) -> Vec<[f32; 2]> {
    let [lo, hi] = ON_LOAD;
    (0..=10)
        .map(|k| k as f32 / 10.0)
        .map(|t| [lo + (hi - lo) * t, (if on { t } else { 1.0 - t } * std::f32::consts::FRAC_PI_2).sin()])
        .collect()
}

/// The folder's loops as a bank. An `.ogg` not named as a loop, a view or load with fewer than two loops, or a loop that
/// does not decode or is not at 44.1 kHz is an error; other files (a file manager's) are left alone.
pub fn bank(dir: &Path) -> Result<fmod::Bank, String> {
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", dir.display());
    let mut loops = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| fail(&e))? {
        let path = entry.map_err(|e| fail(&e))?.path();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !name.ends_with(".ogg") {
            continue;
        }
        let what = named(&name).ok_or_else(|| fail(&format!("{name} is not <ext|int>_<on|off>_<rpm>.ogg")))?;
        loops.push((what, path));
    }
    loops.sort_by(|(a, _), (b, _)| a.rpm.total_cmp(&b.rpm));
    let (mut bytes, mut samples, mut events) = (Vec::new(), Vec::new(), Vec::new());
    for (name, outside) in [("event:/engine_ext", true), ("event:/engine_int", false)] {
        let mut layers = Vec::new();
        for on in [true, false] {
            let set: Vec<_> = loops.iter().filter(|(l, _)| (l.outside, l.on) == (outside, on)).collect();
            if set.len() < 2 {
                return Err(fail(&format!("{} {name} loops {} load", set.len(), if on { "on" } else { "off" })));
            }
            for (i, (what, path)) in set.iter().enumerate() {
                let file = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
                let wave = Wave::decode_ogg(&file).map_err(|e| format!("{}: {e}", path.display()))?;
                if wave.rate != RATE || wave.samples.is_empty() {
                    return Err(format!("{}: {} samples at {} Hz", path.display(), wave.samples.len(), wave.rate));
                }
                let start = bytes.len();
                for s in &wave.samples {
                    bytes.extend_from_slice(&(s.clamp(-FULL_SCALE, FULL_SCALE - 1.0).round() as i16).to_le_bytes());
                }
                let lo = if i == 0 { 0.0 } else { set[i - 1].0.rpm };
                let hi = set.get(i + 1).map_or(TOP_RPM, |(next, _)| next.rpm);
                let gain = |param, points| fmod::Automation { param, property: fmod::Property::Gain, points };
                // The last loop holds its level above its rpm: there is no next to take over.
                let mut over_rpm = xfade(lo, what.rpm, hi);
                if i + 1 == set.len() {
                    over_rpm.retain(|p| p[0] < what.rpm);
                    over_rpm.push([what.rpm, 1.0]);
                }
                layers.push(fmod::Layer {
                    samples: vec![samples.len()],
                    regions: vec![fmod::Region { param: 0, start: lo, end: hi }],
                    auto_pitch: Some(fmod::AutoPitch { param: 0, reference: what.rpm, min: 0.0 }),
                    volume_db: 0.0,
                    semitones: 0.0,
                    loop_count: -1,
                    probability: 100.0,
                    automations: vec![gain(0, over_rpm), gain(1, load_fade(on))],
                    bus: Some(0),
                });
                samples.push(fmod::Sample {
                    name: path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                    rate: RATE,
                    channels: 1,
                    frames: wave.samples.len() as u32,
                    vorbis_crc: None,
                    codec: fmod::PCM16,
                    data: start..bytes.len(),
                });
            }
        }
        events.push(fmod::Event { name: name.into(), layers, fluctuation_length: None });
    }
    let param = |name: &str, max| fmod::Param { name: name.into(), min: 0.0, max };
    let master = fmod::Bus {
        name: "bus:/".into(),
        parent: None,
        volume_db: 0.0,
        automations: Vec::new(),
        pre: Vec::new(),
        post: Vec::new(),
    };
    let params = vec![param("rpms", TOP_RPM), param("throttle", 1.0)];
    Ok(fmod::Bank { bytes, samples, params, events, buses: vec![master] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fmod::{FmodCar, Role};

    /// The built-in cars' `Engine/` folders.
    fn folders() -> Vec<std::path::PathBuf> {
        let cars = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/cars");
        let mut found: Vec<_> =
            std::fs::read_dir(cars).unwrap().map(|e| e.unwrap().path().join("Engine")).filter(|p| p.is_dir()).collect();
        found.sort();
        found
    }

    #[test]
    fn a_file_name_says_which_loop_it_is() {
        assert_eq!(named("ext_on_4500.ogg"), Some(Loop { outside: true, on: true, rpm: 4500.0 }));
        assert_eq!(named("int_off_1000.ogg"), Some(Loop { outside: false, on: false, rpm: 1000.0 }));
        for bad in ["ext_on_0.ogg", "ext_on.ogg", "in_on_1000.ogg", "ext_on_1000_b.ogg", "ext_on_1000.wav", "x.ogg"] {
            assert_eq!(named(bad), None, "{bad}");
        }
    }

    /// Each built-in car's loops play in both views at every rpm it can turn, at an even level over the rpm and the
    /// throttle.
    #[test]
    fn the_built_in_cars_loops_play_over_their_whole_range() {
        assert!(!folders().is_empty());
        for dir in folders() {
            let bank = bank(&dir).unwrap();
            let car = crate::fmod::FmodCar::load(&dir).unwrap();
            for outside in [false, true] {
                assert!(car.slots.iter().any(|s| s.role == Role::Engine(outside)), "{}", dir.display());
            }
            assert!(!car.slots.iter().any(|s| s.role == Role::Turbo));
            assert!(car.trims().iter().all(|t| t.is_finite() && *t > 0.0));
            for event in &bank.events {
                for rpm in (1000..12_000).step_by(50) {
                    for throttle in [0.0, 0.2, 0.5, 1.0] {
                        let at = |k: usize| Some([rpm as f32, throttle][k]);
                        let power: f32 =
                            event.layers.iter().filter_map(|l| crate::fmod::play(l, at)).map(|(g, _)| g * g).sum();
                        assert!((power - 1.0).abs() < 0.05, "{} {rpm} {throttle}: {power}", event.name);
                    }
                }
            }
        }
    }

    #[test]
    fn a_folder_that_is_not_loops_says_why() {
        let dir = std::env::temp_dir().join(format!("rbr-loop-bank-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(FmodCar::load(&dir).err().unwrap().contains("loops on load"));
        std::fs::write(dir.join("desktop.ini"), "x").unwrap();
        assert!(FmodCar::load(&dir).err().unwrap().contains("loops on load"), "not ours to judge");
        std::fs::write(dir.join("idle.ogg"), "x").unwrap();
        assert!(FmodCar::load(&dir).err().unwrap().contains("idle.ogg"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
