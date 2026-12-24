//! Our engine loops (`scripts/engine-loops`) as an in-memory FMOD bank, so they play as a bank car's engine does: a
//! car's own, the folder `Engine/` (`docs/cars.md` "Sound"), and the default banks' ([`crate::default_bank`]).
//!
//! A loop is `<view>_<load>_<rpm>.ogg`: `ext` outside or `int` in the car, `on` or `off` the throttle, mono at
//! 44.1 kHz, whole engine cycles from the crank angle its neighbours start at. Each plays between its neighbours' rpm
//! at the engine's pitch and in step with them ([`crate::fmod::FmodCar::of_loops`]), and the two loads crossfade over
//! the throttle. The level comes from `fmod`'s trims like any bank's. No turbo event: the 1.02 turbo voices play.

use std::path::Path;

use rbr_formats::fmod;

use crate::data::Wave;
use crate::mixer::FULL_SCALE;

const RATE: u32 = 44_100;
/// Past the top loop it keeps playing, pitched up.
const TOP_RPM: f32 = 25_000.0;
/// The throttle over which off load gives way to on: an engine draws nearly all it can well before the pedal's end.
const ON_LOAD: [f32; 2] = [0.02, 0.55];
/// The power [`rise`] takes the sine to: 1 for unlike loops, near 2 for alike ones.
const CROSSING: f32 = 1.5;

/// One loop of the folder.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Loop {
    outside: bool,
    on: bool,
    rpm: f32,
}

/// The loop `name` (a file's, without its `.ogg`) says it is.
fn named(name: &str) -> Option<Loop> {
    let mut parts = name.split('_');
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

/// How the gains of two loops that cross over run from 0 to 1 at `t` of the way: between a straight line, which keeps
/// the level of two alike, and a quarter sine, which keeps that of two that have nothing in common. Ours are mostly
/// alike in their tones and not in their noise.
fn rise(t: f32) -> f32 {
    (t.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2).sin().powf(CROSSING)
}

/// The gain over the rpm of a loop at `rpm` between its neighbours `lo` and `hi` (none: it holds its level that way).
fn over_rpm(lo: Option<f32>, rpm: f32, hi: Option<f32>) -> Vec<[f32; 2]> {
    let from = |end: f32, k: u8| {
        let t = f32::from(k) / 16.0;
        [end + (rpm - end) * t, rise(t)]
    };
    let up = lo.into_iter().flat_map(|lo| (0..16).map(move |k| from(lo, k)));
    let down = hi.into_iter().flat_map(|hi| (0..16).rev().map(move |k| from(hi, k)));
    up.chain([[rpm, 1.0]]).chain(down).collect()
}

/// The gain over the throttle of the loops `on` load, or off it.
fn over_throttle(on: bool) -> Vec<[f32; 2]> {
    let [lo, hi] = ON_LOAD;
    let at = |t: f32| [lo + (hi - lo) * t, rise(if on { t } else { 1.0 - t })];
    (0..=16).map(|k| at(k as f32 / 16.0)).collect()
}

/// The samples each end of a loop bends over to meet the other.
const JOIN: usize = 441;

/// Brings a loop's ends together. The codec rounds each for itself, up to a tenth of the loop's level apart, which ticks
/// once a turn: half the step goes to each side.
fn join(samples: &mut [f32]) {
    let last = samples.len() - 1;
    let over = JOIN.min(samples.len() / 4);
    if over < 2 {
        return;
    }
    let slope = (samples[1] - samples[0] + samples[last] - samples[last - 1]) / 2.0;
    let half = (samples[0] - samples[last] - slope) / 2.0;
    for k in 0..over {
        let share = half * (1.0 - k as f32 / over as f32);
        samples[k] -= share;
        samples[last - k] += share;
    }
}

/// The folder's loops as a bank. An `.ogg` not named as a loop is an error, as what [`bank`] refuses is; other files (a
/// file manager's) are left alone.
pub fn folder(dir: &Path) -> Result<fmod::Bank, String> {
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", dir.display());
    let mut loops = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| fail(&e))? {
        let path = entry.map_err(|e| fail(&e))?.path();
        if path.extension().is_some_and(|x| x == "ogg") {
            let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            loops.push((name, std::fs::read(&path).map_err(|e| fail(&e))?));
        }
    }
    let loops: Vec<_> = loops.iter().map(|(name, file)| (name.as_str(), file.as_slice())).collect();
    bank(&loops).map_err(|e| fail(&e))
}

/// `loops`, each a name and its OGG, as a bank. A name that is not a loop's, a view or load with fewer than two loops,
/// or a loop that does not decode or is not at 44.1 kHz is an error.
pub fn bank(loops: &[(&str, &[u8])]) -> Result<fmod::Bank, String> {
    let mut named_loops = Vec::new();
    for &(name, file) in loops {
        let what = named(name).ok_or_else(|| format!("{name}.ogg is not <ext|int>_<on|off>_<rpm>.ogg"))?;
        named_loops.push((what, name, file));
    }
    named_loops.sort_by(|a, b| a.0.rpm.total_cmp(&b.0.rpm));
    let (mut bytes, mut samples, mut events) = (Vec::new(), Vec::new(), Vec::new());
    for (event, outside) in [("event:/engine_ext", true), ("event:/engine_int", false)] {
        let mut layers = Vec::new();
        for on in [true, false] {
            let set: Vec<_> = named_loops.iter().filter(|l| (l.0.outside, l.0.on) == (outside, on)).collect();
            if set.len() < 2 {
                return Err(format!("{} {event} loops {} load", set.len(), if on { "on" } else { "off" }));
            }
            for (i, (what, name, file)) in set.iter().enumerate() {
                let mut wave = Wave::decode_ogg(file).map_err(|e| format!("{name}: {e}"))?;
                if wave.rate != RATE || wave.samples.is_empty() {
                    return Err(format!("{name}: {} samples at {} Hz", wave.samples.len(), wave.rate));
                }
                join(&mut wave.samples);
                let start = bytes.len();
                for s in &wave.samples {
                    bytes.extend_from_slice(&(s.clamp(-FULL_SCALE, FULL_SCALE - 1.0).round() as i16).to_le_bytes());
                }
                let below = i.checked_sub(1).map(|k| set[k].0.rpm);
                let above = set.get(i + 1).map(|next| next.0.rpm);
                let gain = |param, points| fmod::Automation { param, property: fmod::Property::Gain, points };
                let region = fmod::Region { param: 0, start: below.unwrap_or(0.0), end: above.unwrap_or(TOP_RPM) };
                layers.push(fmod::Layer {
                    samples: vec![samples.len()],
                    regions: vec![region],
                    auto_pitch: Some(fmod::AutoPitch { param: 0, reference: what.rpm, min: 0.0 }),
                    volume_db: 0.0,
                    semitones: 0.0,
                    loop_count: -1,
                    probability: 100.0,
                    automations: vec![gain(0, over_rpm(below, what.rpm, above)), gain(1, over_throttle(on))],
                    bus: Some(0),
                });
                samples.push(fmod::Sample {
                    name: (*name).to_owned(),
                    rate: RATE,
                    channels: 1,
                    frames: wave.samples.len() as u32,
                    vorbis_crc: None,
                    codec: fmod::PCM16,
                    data: start..bytes.len(),
                });
            }
        }
        events.push(fmod::Event { name: event.into(), layers, fluctuation_length: None });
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
    fn a_name_says_which_loop_it_is() {
        assert_eq!(named("ext_on_4500"), Some(Loop { outside: true, on: true, rpm: 4500.0 }));
        assert_eq!(named("int_off_1000"), Some(Loop { outside: false, on: false, rpm: 1000.0 }));
        for bad in ["ext_on_0", "ext_on", "in_on_1000", "ext_on_1000_b", "ext_on_1000.ogg", "x"] {
            assert_eq!(named(bad), None, "{bad}");
        }
    }

    /// Each built-in car's loops play in both views at every rpm it can turn, one alone at its own and its neighbours
    /// sharing the level between, and hold whole engine cycles.
    #[test]
    fn the_built_in_cars_loops_play_over_their_whole_range() {
        assert!(!folders().is_empty());
        for dir in folders() {
            let bank = folder(&dir).unwrap();
            let car = FmodCar::load(&dir).unwrap();
            for outside in [false, true] {
                assert!(car.slots.iter().any(|s| s.role == Role::Engine(outside)), "{}", dir.display());
            }
            assert!(!car.slots.iter().any(|s| s.role == Role::Turbo));
            assert!(car.trims().iter().all(|t| t.is_finite() && *t > 0.0));
            for (l, slot) in car.loop_waves().iter().zip(&car.slots) {
                let cycles =
                    l.list[0].samples.len() as f32 / RATE as f32 * slot.layer.auto_pitch.unwrap().reference / 120.0;
                assert!((cycles - l.cycles.unwrap()).abs() < 1e-3, "{}: {cycles} engine cycles", dir.display());
            }
            for event in &bank.events {
                for rpm in (500..12_000).step_by(50) {
                    for throttle in [0.0, 0.2, 0.5, 1.0] {
                        let at = |k: usize| Some([rpm as f32, throttle][k]);
                        let gains = event.layers.iter().filter_map(|l| crate::fmod::play(l, at)).map(|(g, _)| g);
                        let sum: f32 = gains.sum();
                        assert!((0.99..1.75).contains(&sum), "{} {rpm} {throttle}: {sum}", event.name);
                    }
                }
            }
        }
    }

    #[test]
    fn a_loops_ends_meet() {
        let turns = |k: usize| (k as f32 / 4410.0 * std::f32::consts::TAU * 3.0).sin() * 9000.0;
        let mut samples: Vec<f32> = (0..4410).map(|k| turns(k) + if k < 2205 { 700.0 } else { 0.0 }).collect();
        let step = |s: &[f32]| (s[0] - s[s.len() - 1]).abs();
        assert!(step(&samples) > 700.0);
        join(&mut samples);
        // As far apart as any two samples of the sine.
        assert!(step(&samples) < 40.0, "{}", step(&samples));
        assert_eq!(samples[1000], turns(1000) + 700.0);
        join(&mut [1.0]);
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
