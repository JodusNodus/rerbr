//! The steering wheel's force feedback in live mode, through SDL3's haptic API (`notes/ngp.md` "Force feedback"): one
//! constant-force effect on the wheel's steering axis, its level the latest magnitude (`rbr_gameplay::ffb`). A thread
//! owns the device and, at `rate` Hz as NGP's FFB thread does (`ffbRate`, 1000 by default), updates and restarts the
//! effect with the latest level whether or not it changed, which is what RSF's `SetParameters(DIEP_START)` gives at
//! the wheel's evdev device under Proton (`harness/ffb_trace.sh`); under NGP it applies the dead zone there against the
//! latest steering. SDL's open sets the device's gain to 100 % and its autocentre off, as Proton's SDL bus does.
//! Ours: the thread can smooth the level first ([`smooth`], `[ffb] smoothing`; off by default, NGP's own).
//!
//! A positive magnitude turns the wheel left (SDL's level on `SDL_HAPTIC_STEERING_AXIS`, measured on a Logitech
//! G923 under Linux): the force opposes the steering, so it centres the wheel. `inverse` flips it for a wheel that
//! turns the other way.
//!
//! On Windows the haptic is opened through the wheel's joystick ([`open_device`]): DirectInput lets one open of a
//! force-feedback device take it exclusively, and SDL keeps one joystick per device in a process, which the input
//! thread's open shares. A haptic opened on its own is a second open of the device (SDL's FIXME in
//! `SDL_dinputhaptic.c`), and it or the joystick then fails.

use std::collections::BTreeMap;
use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rbr_gameplay::ffb::{self, Settings, MAX_MAGNITUDE};
use rbr_recording::realtime::{FORCE_PARTS, FORCE_SURFACE, FORCE_TYRES};
use sdl3_sys::error::SDL_GetError;
use sdl3_sys::haptic::*;
use sdl3_sys::init::{SDL_InitSubSystem, SDL_QuitSubSystem, SDL_INIT_HAPTIC, SDL_INIT_JOYSTICK};
use sdl3_sys::joystick::{
    SDL_CloseJoystick, SDL_GetJoystickGUIDForID, SDL_GetJoystickNameForID, SDL_GetJoystickProductForID,
    SDL_GetJoystickTypeForID, SDL_GetJoystickVendorForID, SDL_GetJoysticks, SDL_Joystick, SDL_JoystickID,
    SDL_OpenJoystick,
};

use crate::soft_lock;

#[cfg(windows)]
mod dinput_probe;

/// The drive log's line for the force feedback's device, before its name ([`Wheel::name`]), and for why there is
/// none, before the reason; the launcher reads the last drive's back.
pub const LOG_ON: &str = "viewer: force feedback on ";
pub const LOG_OFF: &str = "viewer: no force feedback: ";

/// The surfaces of [`Options::sensitivity`], as its keys name them.
pub const SURFACES: [&str; 3] = ["gravel", "tarmac", "snow"];

/// How the wheel is driven.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub settings: Settings,
    /// How often the thread resends the level, Hz (NGP's `ffbRate`, capped at 1000).
    pub rate: u32,
    /// A part of the device's name; `None` takes the first device with a constant force.
    pub device: Option<String>,
    /// NGP's force-feedback sensitivity for gravel, tarmac and snow, percent (`ForceFeedbackSensitivity<Surface>`;
    /// `rbr-standalone --ffb-sensitivity`): below 100 the force is stronger and its peaks flatter, above 100 lighter.
    pub sensitivity: [i32; 3],
    /// The wheel's most lock-to-lock rotation, degrees (`crate::wheel_rotation`); `None` leaves the wheel's own.
    pub rotation: Option<u16>,
    /// The rotation is the car's own lock ([`crate::wheel_rotation::car_degrees`]), up to [`Options::rotation`].
    pub rotation_per_car: bool,
    /// The degrees the wheel turns lock to lock, as its own software sets it or as [`crate::wheel_rotation`] sets it
    /// (where its driver takes it, read back): the drive's rotation below it comes through the soft lock
    /// ([`crate::soft_lock`]). `None`: the drive's rotation is set on the wheel where its driver takes it.
    pub wheel_rotation: Option<u16>,
    /// The smoothing's time constant, ms ([`smooth`]); 0 sends NGP's force as it is.
    pub smoothing: i32,
    /// The force from the tyres (the launcher's Settings > Experimental; `rbr-standalone --ffb-tyres`): a straight
    /// line in the steering torque ([`Options::linearity`]); without it NGP's force as it is. The physical car's
    /// force is always the line, whatever this says ([`Options::physical`]).
    pub tyres: bool,
    /// The ground's texture under the front tyres added to the force from the tyres (the launcher's Settings >
    /// Experimental; `rbr-standalone --ffb-surface`, a trial); nothing without [`Options::tyres`], and nothing on
    /// the physical car.
    pub surface: bool,
    /// The parts on trial in the physical car's force (Settings > Experimental; `rbr-standalone --ffb-parts`), as
    /// `FORCE_PARTS` has them, whose names are their keys; nothing on NGP's car.
    pub parts: [bool; 3],
    /// This drive is the physical car's (`--physics physical`; the viewer reads it from the live command, never the
    /// settings file): its force is always the tyres', a straight line ([`Model::linearity`]), and
    /// [`Options::tyres`] makes no difference.
    pub physical: bool,
    /// The wheel's rev lights follow the car's shift points (`crate::wheel_lights`).
    pub rev_lights: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            settings: Settings::default(),
            rate: 1000,
            device: None,
            sensitivity: [100; 3],
            rotation: None,
            rotation_per_car: false,
            wheel_rotation: None,
            smoothing: 0,
            tyres: false,
            surface: false,
            parts: [false; 3],
            physical: false,
            rev_lights: true,
        }
    }
}

impl Options {
    /// The `[ffb]` section of `text` (the launcher's settings file); the defaults for whatever it leaves out.
    pub fn parse(text: &str) -> Options {
        let mut out = Options::default();
        let sections = rbr_formats::ini::parse(text).unwrap_or_default();
        let Some(section) = sections.iter().find(|s| s.name == "ffb") else {
            return out;
        };
        let flag = |key: &str, default: bool| section.get(key).map_or(default, |v| v == "1" || v == "true");
        let number = |key: &str, default: f32| section.get(key).and_then(|v| v.parse().ok()).unwrap_or(default);
        let s = &mut out.settings;
        s.enabled = flag("enabled", s.enabled);
        s.strength = number("strength", s.strength).clamp(0.0, 1.0);
        s.inverse = flag("inverse", s.inverse);
        s.dead_zone = number("dead_zone", s.dead_zone).max(0.0);
        s.dead_zone_threshold = number("dead_zone_threshold", s.dead_zone_threshold).max(0.0);
        out.rate = section.get("rate").and_then(|v| v.parse().ok()).unwrap_or(out.rate).clamp(1, 1000);
        out.device = section.get("device").filter(|v| !v.is_empty()).map(str::to_owned);
        for (value, surface) in out.sensitivity.iter_mut().zip(SURFACES) {
            *value = section.get(&format!("sensitivity_{surface}")).and_then(|v| v.parse().ok()).unwrap_or(100);
        }
        out.rotation =
            section.get("rotation").and_then(|v| v.parse().ok()).filter(|v| crate::wheel_rotation::DEGREES.contains(v));
        out.rotation_per_car = flag("rotation_per_car", false);
        out.wheel_rotation = section
            .get("wheel_rotation")
            .and_then(|v| v.parse().ok())
            .filter(|v| crate::wheel_rotation::DEGREES.contains(v));
        out.smoothing = section
            .get("smoothing")
            .and_then(|v| v.parse().ok())
            .map_or(0, |v: i32| v.clamp(*SMOOTHING_RANGE.start(), *SMOOTHING_RANGE.end()));
        out.tyres = flag("tyres", false);
        out.surface = flag("surface", false);
        out.parts = FORCE_PARTS.map(|(name, _)| flag(name, false));
        out.rev_lights = flag("rev_lights", true);
        out
    }

    /// The force model the switches choose, and the drive's physics.
    pub fn model(&self) -> Model {
        Model { tyres: self.tyres, surface: self.surface, parts: self.parts, physical: self.physical }
    }

    /// How linear the force is in the steering torque, percent ([`shape`]): [`Model::linearity`].
    pub fn linearity(&self) -> i32 {
        self.model().linearity()
    }

    /// The rotation a drive takes, `car` the car's own lock if known.
    pub fn rotation_for(&self, car: Option<u16>) -> Option<u16> {
        let max = self.rotation?;
        let min = *crate::wheel_rotation::DEGREES.start();
        Some(car.filter(|_| self.rotation_per_car).map_or(max, |d| d.clamp(min, max)))
    }

    pub fn to_text(&self) -> String {
        let s = &self.settings;
        format!(
            "[ffb]\nenabled = {}\nstrength = {}\ninverse = {}\ndead_zone = {}\n\
             dead_zone_threshold = {}\nrate = {}\ndevice = {}\nsensitivity_gravel = {}\nsensitivity_tarmac = {}\n\
             sensitivity_snow = {}\nrotation = {}\nrotation_per_car = {}\nwheel_rotation = {}\nsmoothing = {}\n\
             tyres = {}\nsurface = {}\nshafts = {}\nspin = {}\ncolumn = {}\nrev_lights = {}\n",
            u8::from(s.enabled),
            s.strength,
            u8::from(s.inverse),
            s.dead_zone,
            s.dead_zone_threshold,
            self.rate,
            self.device.as_deref().unwrap_or(""),
            self.sensitivity[0],
            self.sensitivity[1],
            self.sensitivity[2],
            self.rotation.map_or(String::new(), |d| d.to_string()),
            u8::from(self.rotation_per_car),
            self.wheel_rotation.map_or(String::new(), |d| d.to_string()),
            self.smoothing,
            u8::from(self.tyres),
            u8::from(self.surface),
            u8::from(self.parts[0]),
            u8::from(self.parts[1]),
            u8::from(self.parts[2]),
            u8::from(self.rev_lights),
        )
    }
}

/// The wheel's force model (the launcher's Settings > Experimental, the pause menu's Force feedback page): NGP's
/// force, or the front tyres' (`rbr-standalone --ffb-tyres`, each car's own levers) and the road's texture
/// (`--ffb-surface`), that only with the tyres' and not on the physical car, whose force has the road's bumps.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Model {
    pub tyres: bool,
    pub surface: bool,
    /// The physical car's parts on trial ([`Options::parts`]).
    pub parts: [bool; 3],
    /// The drive is the physical car's: its force is the tyres' whatever [`Model::tyres`] says. Not a choice (the
    /// pause menu's page cannot change it) and not stored in the settings file.
    pub physical: bool,
}

impl Model {
    /// The live process's FORCE bits (`rbr_recording::realtime::FORCE`).
    pub fn bits(self) -> u32 {
        [(self.tyres, FORCE_TYRES), (self.surface, FORCE_SURFACE)]
            .into_iter()
            .chain(self.parts.into_iter().zip(FORCE_PARTS.map(|(_, bit)| bit)))
            .filter(|(on, _)| *on)
            .fold(0, |bits, (_, bit)| bits | bit)
    }

    /// How linear the force is in the steering torque, percent ([`shape`]): 100 with the force from the tyres, as AC
    /// EVO maps its own (`notes/ngp.md` "Force feedback"), and always on the physical car (NGP's curve is only the
    /// encoding of its torque between the step and the wheel); else 0, NGP's curve.
    pub fn linearity(self) -> i32 {
        if self.tyres || self.physical {
            100
        } else {
            0
        }
    }
}

/// The sensitivities' range, percent, in the launcher and the pause menu (community cars go up to 372).
pub const SENSITIVITY_RANGE: std::ops::RangeInclusive<i32> = 10..=500;

/// The smoothing's range, ms, in the launcher and the pause menu.
pub const SMOOTHING_RANGE: std::ops::RangeInclusive<i32> = 0..=10;

/// The smoothed level `dt` seconds after `was` with NGP's at `target` (ours): one pole with time constant `ms`,
/// which the force then trails by about `ms`; 0 gives `target`. NGP's force carries bursts of 10 to 20 Hz, about
/// 0.1 of full force, under a smooth steering input (`notes/ngp.md` "Force feedback"); 15 ms leaves 0.59 of them.
pub fn smooth(was: f32, target: f32, dt: f32, ms: i32) -> f32 {
    if ms <= 0 {
        return target;
    }
    was + (target - was) * (1.0 - (-1000.0 * dt / ms as f32).exp())
}

/// Each car's own NGP sensitivities, in place of [`Options::sensitivity`]: the `[ffb_cars]` section of the launcher's
/// settings file, by `crate::camera_prefs::car_key`, which the pause menu's Force feedback page
/// (`rbr_render::hud::ffb_page`) and the launcher's Controls page both write in place, as `[camera]`:
///
/// ```ini
/// [ffb_cars]
/// rsf-107 = 352,280,372
/// ```
///
/// An older `[ffb]` `sensitivity_car<id> = g,t,s` (RSF car `id`) is read as `rsf-<id>` where the section has none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CarSensitivity {
    pub cars: BTreeMap<String, [i32; 3]>,
}

/// [`CarSensitivity`]'s section.
pub const CARS_SECTION: &str = "ffb_cars";

impl CarSensitivity {
    /// The cars' sensitivities in `text` (a whole settings file); a malformed line is left out.
    pub fn parse(text: &str) -> CarSensitivity {
        let sections = rbr_formats::ini::parse(text).unwrap_or_default();
        let values = |value: &str| -> Option<[i32; 3]> {
            let values: Vec<i32> = value.split(',').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
            values.try_into().ok()
        };
        let mut cars = BTreeMap::new();
        for (key, value) in sections.iter().filter(|s| s.name == CARS_SECTION).flat_map(|s| &s.entries) {
            if let Some(values) = values(value) {
                cars.insert(key.clone(), values);
            }
        }
        for (key, value) in sections.iter().filter(|s| s.name == "ffb").flat_map(|s| &s.entries) {
            let id = key.strip_prefix("sensitivity_car").and_then(|c| c.parse::<u32>().ok());
            if let (Some(id), Some(values)) = (id, values(value)) {
                cars.entry(format!("rsf-{id}")).or_insert(values);
            }
        }
        CarSensitivity { cars }
    }

    /// Car `key`'s sensitivities, else `global`.
    pub fn of(&self, key: Option<&str>, global: [i32; 3]) -> [i32; 3] {
        key.and_then(|k| self.cars.get(k)).copied().unwrap_or(global)
    }

    /// The section's text.
    pub fn to_text(&self) -> String {
        let cars: String = self.cars.iter().map(|(car, [g, t, s])| format!("{car} = {g},{t},{s}\n")).collect();
        format!("[{CARS_SECTION}]\n{cars}")
    }

    /// `file` (a whole settings file) with this section in place of its own, and without the older `[ffb]` entries.
    pub fn replace_in(&self, file: &str) -> String {
        let mut section = "";
        let kept: String = file
            .lines()
            .filter(|line| {
                if let Some((name, _)) = line.trim().strip_prefix('[').and_then(|r| r.split_once(']')) {
                    section = name.trim();
                }
                !(section == "ffb" && line.trim_start().starts_with("sensitivity_car"))
            })
            .map(|line| format!("{line}\n"))
            .collect();
        rbr_formats::ini::replace_section(&kept, CARS_SECTION, &self.to_text())
    }
}

/// The steering load the player drives each car at (ours, `notes/ngp.md` "Force feedback"), tracked to show, never to
/// change a setting. NGP's force is `1 - 0.975^(|T| 100 / S)` with `S` the car's `ForceFeedbackSensitivity_NGP`
/// times the percentage / 100; [`load::torque_ratio`] reads `x = |T| 100 / S_car` back from the force, so a car's
/// histogram of `x` ([`load::Load`]) gives the force at any percentage: how often the wheel maxes out, and the
/// percentage that puts the player's usual cornering at [`load::TARGET`] of the force ([`load::suggested`]).
pub mod load {
    /// NGP's curve's base.
    const BASE: f32 = 0.975;
    /// The force the suggestion puts the player's usual cornering (the 90th percentile) at: the median of where the
    /// user's own settings put it over 22 car and surface loads (0.63; `notes/ngp.md` "Force feedback"). At 0.5 the
    /// suggestion was above the user's setting in 19 of them.
    pub const TARGET: f32 = 0.65;
    /// A force past this is the wheel maxed out.
    pub const MAXED: f32 = 0.95;
    /// The histogram's bin width in `x`, and its bins: `x` 0 to 400, then one for more.
    pub const BIN: f32 = 5.0;
    pub const BINS: usize = 81;
    /// The fewest seconds of kept driving a drive's end adds to the car's histogram.
    pub const KEEP_SECONDS: f32 = 20.0;
    /// The most seconds a stored histogram holds: past it, it is scaled down, so recent driving weighs more.
    pub const MAX_SECONDS: f32 = 600.0;
    /// The slowest kept speed, m/s.
    pub const MIN_SPEED: f32 = 10.0;

    /// NGP's percentage as its `sensitivity` takes it: 0 or less is 100.
    pub(super) fn percent(p: i32) -> f32 {
        if p > 0 {
            p as f32
        } else {
            100.0
        }
    }

    /// `|T| 100 / S_car` of a force `force` NGP gave at percentage `started` on the drive's surface: its curve
    /// inverted, `(p0 / 100) ln(1 - |f|) / ln(0.975)`. None at the curve's end (`|f| ≥ 0.9999`), where it says little.
    pub fn torque_ratio(force: f32, started: i32) -> Option<f32> {
        let f = force.abs();
        (f < 0.9999).then(|| percent(started) / 100.0 * (-f).ln_1p() / BASE.ln())
    }

    /// NGP's force for the ratio `x` at percentage `p`.
    pub fn force(x: f32, p: i32) -> f32 {
        1.0 - BASE.powf(x * 100.0 / percent(p))
    }

    /// The ratio at which the force reaches `f` at percentage `p`.
    pub fn ratio_at(f: f32, p: i32) -> f32 {
        percent(p) / 100.0 * (-f).ln_1p() / BASE.ln()
    }

    /// `linearity` percent ([`super::Options::linearity`]) as a weight, 0 to 1.
    pub(super) fn weight(linearity: i32) -> f32 {
        linearity.clamp(0, 100) as f32 / 100.0
    }

    /// The wheel's force for the ratio `x` at percentage `p` and `linearity` percent ([`super::shape`]): that share
    /// of the line through [`force`]'s [`TARGET`], held at 1, the rest of [`force`].
    pub fn shaped(x: f32, p: i32, linearity: i32) -> f32 {
        let ngp = force(x, p);
        if linearity <= 0 {
            return ngp;
        }
        let line = (TARGET * x / ratio_at(TARGET, p)).min(1.0);
        line + (ngp - line) * (1.0 - weight(linearity))
    }

    /// The ratio from which the wheel is maxed out ([`shaped`] past [`MAXED`]) at percentage `p` and `linearity`.
    pub fn maxed_from(p: i32, linearity: i32) -> f32 {
        let ngp = ratio_at(MAXED, p);
        if linearity <= 0 {
            return ngp;
        }
        // The force rises with the ratio, and the line is above the curve past the target.
        let (mut below, mut above) = (0.0, ngp);
        for _ in 0..24 {
            let middle = (below + above) / 2.0;
            if shaped(middle, p, linearity) > MAXED {
                above = middle;
            } else {
                below = middle;
            }
        }
        above
    }

    /// The percentage that puts the ratio `x` at [`TARGET`]: `100 x ln(0.975) / ln(1 - TARGET)` (≈ 2.412 x).
    pub fn percent_for(x: f32) -> f32 {
        100.0 * x * BASE.ln() / (1.0 - TARGET).ln()
    }

    /// A histogram of `x`: seconds × 10 per [`BIN`].
    #[derive(Debug, Clone, PartialEq)]
    pub struct Load {
        pub tenths: [f32; BINS],
    }

    impl Default for Load {
        fn default() -> Self {
            Load { tenths: [0.0; BINS] }
        }
    }

    impl Load {
        /// `dt` seconds at ratio `x`.
        pub fn add(&mut self, x: f32, dt: f32) {
            let bin = ((x / BIN) as usize).min(BINS - 1);
            self.tenths[bin] += dt * 10.0;
        }

        pub fn seconds(&self) -> f32 {
            self.tenths.iter().sum::<f32>() / 10.0
        }

        /// This and `other` together.
        pub fn plus(&self, other: &Load) -> Load {
            Load { tenths: std::array::from_fn(|k| self.tenths[k] + other.tenths[k]) }
        }

        /// This and a drive's `new` together, scaled down to [`MAX_SECONDS`] past it, in whole tenths.
        pub fn merge(&self, new: &Load) -> Load {
            let sum = self.plus(new);
            let scale = (MAX_SECONDS / sum.seconds()).min(1.0);
            Load { tenths: sum.tenths.map(|t| (t * scale).round()) }
        }

        /// The bin's middle ratio (the last bin: its start).
        pub fn middle(bin: usize) -> f32 {
            if bin + 1 == BINS {
                bin as f32 * BIN
            } else {
                (bin as f32 + 0.5) * BIN
            }
        }

        /// The share of the time the force would be past [`MAXED`] at percentage `p` and `linearity` ([`shaped`]).
        pub fn maxed_out(&self, p: i32, linearity: i32) -> Option<f32> {
            let total: f32 = self.tenths.iter().sum();
            let maxed: f32 = self
                .tenths
                .iter()
                .enumerate()
                .filter(|&(k, _)| shaped(Load::middle(k), p, linearity) > MAXED)
                .map(|(_, t)| t)
                .sum();
            (total > 0.0).then(|| maxed / total)
        }

        /// The 90th percentile of the ratio (the bin's middle).
        pub fn percentile90(&self) -> Option<f32> {
            let total: f32 = self.tenths.iter().sum();
            let mut seen = 0.0;
            for (k, t) in self.tenths.iter().enumerate() {
                seen += t;
                if total > 0.0 && seen >= 0.9 * total {
                    return Some(Load::middle(k));
                }
            }
            None
        }

        /// The text of a `[ffb_load]` entry: the tenths per bin, the trailing empty ones left out.
        pub fn to_text(&self) -> String {
            let n = self.tenths.iter().rposition(|t| t.round() > 0.0).map_or(0, |k| k + 1);
            self.tenths[..n].iter().map(|t| format!("{:.0}", t.round())).collect::<Vec<_>>().join(",")
        }

        pub fn parse(text: &str) -> Option<Load> {
            let mut load = Load::default();
            for (k, v) in text.split(',').filter(|v| !v.trim().is_empty()).enumerate() {
                let t: f32 = v.trim().parse().ok()?;
                (k < BINS && t.is_finite() && t >= 0.0).then_some(())?;
                load.tenths[k] = t;
            }
            Some(load)
        }
    }

    /// The fewest seconds of a car's load the page gives advice from.
    pub const ADVICE_SECONDS: f32 = 20.0;
    /// From this share maxed out the wheel maxes out often.
    pub const OFTEN: f32 = 0.05;
    /// Below this times the suggested percentage the player's usual cornering sits high in the wheel's range; above
    /// [`HIGH`] times it, the cornering uses little of the range. Between them the usual cornering (the load's 90th
    /// percentile) takes 0.53-0.78 of the wheel's force, `1 - 0.35^(1/r)` at `r` times the suggestion, so a player near
    /// the suggestion is left alone: the suggestion's force is a rule of thumb, not a target.
    pub const LOW: f32 = 0.7;
    pub const HIGH: f32 = 1.4;

    /// What the player could do at percentage `current` and `linearity` with the load `load`.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum Advice {
        /// Too little driving yet: the seconds so far.
        DriveMore(f32),
        /// The wheel maxes out often (the share): raise to the suggestion.
        Raise(f32, i32),
        /// The usual cornering sits high in the range, though the wheel rarely maxes out (the share): raise to the
        /// suggestion.
        High(f32, i32),
        /// The cornering uses little of the range: lower to the suggestion.
        Lower(i32),
        /// Mid-range (the maxed-out share).
        Good(f32),
    }

    /// The advice, its rules in order: under [`ADVICE_SECONDS`] of load, drive more; maxed out [`OFTEN`] or more,
    /// raise; below [`LOW`] times the suggestion, raise (high in the range); above [`HIGH`] times it, lower; else good.
    pub fn advice(load: &Load, current: i32, linearity: i32, range: std::ops::RangeInclusive<i32>) -> Advice {
        let (seconds, maxed) = (load.seconds(), load.maxed_out(current, linearity).unwrap_or(0.0));
        let Some(to) = suggested(load, linearity, range).filter(|_| seconds >= ADVICE_SECONDS) else {
            return Advice::DriveMore(seconds);
        };
        if maxed >= OFTEN {
            Advice::Raise(maxed, to)
        } else if percent(current) < LOW * to as f32 {
            Advice::High(maxed, to)
        } else if percent(current) > HIGH * to as f32 {
            Advice::Lower(to)
        } else {
            Advice::Good(maxed)
        }
    }

    /// The percentage that puts the player's usual cornering in `load` (its 90th percentile) at [`TARGET`], to the
    /// nearest 5 within `range`, raised by 5 until the wheel maxes out less than [`OFTEN`] at `linearity` (so
    /// [`advice`] never asks to raise to a percentage that still maxes out often): a hint, never applied.
    pub fn suggested(load: &Load, linearity: i32, range: std::ops::RangeInclusive<i32>) -> Option<i32> {
        let p = percent_for(load.percentile90()?);
        let (p, end) = (((p / 5.0).round() as i32 * 5).clamp(*range.start(), *range.end()), *range.end());
        let rarely = |&p: &i32| load.maxed_out(p, linearity).is_some_and(|share| share < OFTEN);
        Some((p..end).step_by(5).find(rarely).unwrap_or(end))
    }
}

use load::Load;

/// Each car's steering load per surface ([`load`]): the `[ffb_load]` section, keyed `<car key> <surface>`, the
/// tenths of a second per bin. The viewer writes a car's entry at a drive's end; the launcher's save carries the
/// file's over.
///
/// ```ini
/// [ffb_load]
/// rsf-81 tarmac = 0,12,340,1010,96
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Loads {
    pub cars: BTreeMap<(String, usize), Load>,
}

/// [`Loads`]'s section.
pub const LOAD_SECTION: &str = "ffb_load";

impl Loads {
    /// The loads in `text` (a whole settings file); a malformed line is left out.
    pub fn parse(text: &str) -> Loads {
        let sections = rbr_formats::ini::parse(text).unwrap_or_default();
        let entry = |key: &str, value: &str| {
            let (car, surface) = key.rsplit_once(' ')?;
            let surface = SURFACES.iter().position(|s| *s == surface.trim())?;
            Some(((car.trim().to_owned(), surface), Load::parse(value)?))
        };
        let cars = sections
            .iter()
            .filter(|s| s.name == LOAD_SECTION)
            .flat_map(|s| &s.entries)
            .filter_map(|(k, v)| entry(k, v))
            .collect();
        Loads { cars }
    }

    /// Car `key`'s load on `surface`.
    pub fn of(&self, key: &str, surface: usize) -> Option<&Load> {
        self.cars.get(&(key.to_owned(), surface.min(2)))
    }

    /// The loads saved under a car's earlier key `old` go to `now`; one already there stays.
    pub fn rename(&mut self, old: &str, now: &str) {
        for surface in 0..3 {
            if let Some(load) = self.cars.remove(&(old.to_owned(), surface)) {
                self.cars.entry((now.to_owned(), surface)).or_insert(load);
            }
        }
    }

    /// The section's text.
    pub fn to_text(&self) -> String {
        let line =
            |((car, s), load): (&(String, usize), &Load)| format!("{car} {} = {}\n", SURFACES[*s], load.to_text());
        format!("[{LOAD_SECTION}]\n{}", self.cars.iter().map(line).collect::<String>())
    }

    /// `file` (a whole settings file) with this section in place of its own.
    pub fn replace_in(&self, file: &str) -> String {
        rbr_formats::ini::replace_section(file, LOAD_SECTION, &self.to_text())
    }
}

/// The pause menu's force-feedback choices for one drive (`rbr_render::hud::ffb_page`), and the steering load it tracks:
/// the settings file the car's own choices live in (`viewer --bindings`), the car's key, every car's and the ones
/// NGP's car started with, the strength, the stored loads and this drive's ([`load`]).
#[derive(Debug, Clone, Default)]
pub struct Session {
    path: Option<PathBuf>,
    car: Option<String>,
    pub cars: CarSensitivity,
    pub loads: Loads,
    /// [`Options::sensitivity`].
    pub global: [i32; 3],
    /// What NGP's car started with ([`started`]).
    pub started: [i32; 3],
    /// The wheel's strength, 0 to 1 (`Settings::strength`).
    pub strength: f32,
    /// [`Options::smoothing`].
    pub smoothing: i32,
    /// [`Options::model`], which the pause menu changes.
    pub model: Model,
    /// [`Model::linearity`].
    pub linearity: i32,
    /// This drive's surface and load, from its first kept frame.
    drive: Option<(usize, Load)>,
}

impl Session {
    /// The choices in `path` (none without it or when it does not read) for car `car`
    /// (`crate::camera_prefs::car_key`), with `options` the file's `[ffb]`.
    pub fn load(path: Option<&Path>, car: Option<String>, options: &Options, started: [i32; 3]) -> Session {
        let text = path.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        Session {
            path: path.map(Path::to_owned),
            car,
            cars: CarSensitivity::parse(&text),
            loads: Loads::parse(&text),
            global: options.sensitivity,
            started,
            strength: options.settings.strength,
            smoothing: options.smoothing,
            model: options.model(),
            linearity: options.linearity(),
            drive: None,
        }
    }

    /// The car's sensitivities now.
    pub fn now(&self) -> [i32; 3] {
        self.cars.of(self.car.as_deref(), self.global)
    }

    /// Whether the car has its own.
    pub fn own(&self) -> bool {
        self.car.as_ref().is_some_and(|c| self.cars.cars.contains_key(c))
    }

    /// Sets the car's sensitivity on `surface` (0 gravel, 1 tarmac, 2 snow), or with `None` drops the car's own, and
    /// writes it to the file: this car's entry only, into the file as it is now.
    pub fn set(&mut self, surface: usize, value: Option<i32>) {
        let Some(car) = self.car.clone() else { return };
        let change = |cars: &mut CarSensitivity, now: [i32; 3]| match value {
            Some(value) => {
                let mut values = now;
                values[surface.min(2)] = value;
                cars.cars.insert(car.clone(), values);
            }
            None => _ = cars.cars.remove(&car),
        };
        let now = self.now();
        change(&mut self.cars, now);
        self.write(|file| {
            let mut cars = CarSensitivity::parse(file);
            change(&mut cars, now);
            cars.replace_in(file)
        });
    }

    /// Sets the wheel's strength (0 to 1) and writes it to the file's `[ffb]`.
    pub fn set_strength(&mut self, strength: f32) {
        self.strength = strength.clamp(0.0, 1.0);
        let value = self.strength.to_string();
        self.write(|file| rbr_formats::ini::set_value(file, "ffb", "strength", &value));
    }

    /// Sets the smoothing (ms, [`SMOOTHING_RANGE`]) and writes it to the file's `[ffb]`.
    pub fn set_smoothing(&mut self, ms: i32) {
        self.smoothing = ms.clamp(*SMOOTHING_RANGE.start(), *SMOOTHING_RANGE.end());
        let value = self.smoothing.to_string();
        self.write(|file| rbr_formats::ini::set_value(file, "ffb", "smoothing", &value));
    }

    /// Sets the force model and writes its switches to the file's `[ffb]`, those the drive's car has: a physical
    /// drive's page changes its parts alone, NGP's the others.
    pub fn set_model(&mut self, model: Model) {
        (self.model, self.linearity) = (model, model.linearity());
        let ngp = [("tyres", model.tyres, false), ("surface", model.surface, false)];
        let parts = FORCE_PARTS.iter().zip(model.parts).map(|((name, _), on)| (*name, on, true));
        let switches: Vec<_> = ngp.into_iter().chain(parts).filter(|(.., of)| *of == model.physical).collect();
        self.write(|file| {
            switches.iter().fold(file.to_owned(), |file, (key, on, _)| {
                rbr_formats::ini::set_value(&file, "ffb", key, &u8::from(*on).to_string())
            })
        });
    }

    /// One frame of the drive on `surface` (FFB1's), `force` NGP's: sampled when `kept` (a live NGP drive, racing,
    /// not paused, not a replay, faster than [`load::MIN_SPEED`]).
    pub fn frame(&mut self, surface: usize, force: f32, dt: f32, kept: bool) {
        let surface = surface.min(2);
        let Some(x) = load::torque_ratio(force, self.started[surface]).filter(|_| kept) else { return };
        let (on, drive) = self.drive.get_or_insert_with(|| (surface, Load::default()));
        if *on == surface {
            drive.add(x, dt);
        }
    }

    /// The car's load on `surface`: the stored one with this drive's.
    pub fn load_on(&self, surface: usize) -> Load {
        let stored = self.car.as_deref().and_then(|c| self.loads.of(c, surface)).cloned().unwrap_or_default();
        match &self.drive {
            Some((on, drive)) if *on == surface => stored.plus(drive),
            _ => stored,
        }
    }

    /// The drive's end (stage end, retire, restart, exit): with [`load::KEEP_SECONDS`] kept, its load merges into the
    /// car's and is written to the file, this car's entry only. The next kept frames start another drive.
    pub fn finish(&mut self) {
        let (Some((surface, drive)), Some(car)) = (self.drive.take(), self.car.clone()) else { return };
        if drive.seconds() < load::KEEP_SECONDS {
            return;
        }
        let key = (car.clone(), surface);
        let merged = self.loads.cars.get(&key).cloned().unwrap_or_default().merge(&drive);
        eprintln!(
            "viewer: steering load of {car} on {}: {:.0} s this drive, {:.0} s kept",
            SURFACES[surface],
            drive.seconds(),
            merged.seconds()
        );
        self.loads.cars.insert(key.clone(), merged.clone());
        self.write(|file| {
            let mut now = Loads::parse(file);
            now.cars.insert(key, merged);
            now.replace_in(file)
        });
    }

    /// Writes `change` of the file as it is now.
    fn write(&self, change: impl FnOnce(&str) -> String) {
        let Some(path) = &self.path else { return };
        if let Err(e) = rbr_formats::saves::edit_text(path, change) {
            eprintln!("viewer: {}: {e}", path.display());
        }
    }
}

/// The sensitivities a live command (`viewer --live`'s) starts NGP's car with: its `--ffb-sensitivity G,T,S`, else
/// 100 each.
pub fn started(command: &[String]) -> [i32; 3] {
    let given = command.iter().position(|a| a == "--ffb-sensitivity").and_then(|k| command.get(k + 1));
    let values = given.and_then(|v| v.split(',').map(|w| w.trim().parse().ok()).collect::<Option<Vec<i32>>>());
    values.and_then(|v| v.try_into().ok()).unwrap_or([100; 3])
}

/// The force NGP's curve gives at sensitivity percentage `now` for a force `force` it gave at `was`, both for the
/// drive's surface (`rbr_physics::car_body::ffb_curve`): its `1 - 0.975^(|T| 100 / S)` with `S` scaled by `now / was`, which
/// is `1 - (1 - |force|)^(was / now)` with the sign kept. A percentage of 0 or less, or 100, leaves `S` as it is.
/// The pause menu's changes take effect on the running drive this way, NGP's car keeping the percentage it started
/// with (`rbr-standalone --ffb-sensitivity`).
pub fn reshape(force: f32, was: i32, now: i32) -> f32 {
    let percent = load::percent;
    if percent(was) == percent(now) || force == 0.0 || force.is_nan() {
        return force;
    }
    let left = (1.0 - force.abs()).max(0.0);
    force.signum() * (1.0 - left.powf(percent(was) / percent(now)))
}

/// The wheel's force for a force `force` NGP's curve gave at sensitivity percentage `was`, at the percentage `now`,
/// `linearity` percent linear ([`Options::linearity`], ours): at 0 [`reshape`]'s, NGP's own; at 100 linear in the
/// steering torque (the curve inverted, [`load::torque_ratio`]), equal to the curve at [`load::TARGET`] and held at
/// 1 from 1.54 times that torque; between them that share of the line ([`load::shaped`]). The curve flattens what
/// the steering loses towards the limit of grip (a quarter less torque from 0.65 is 16 % less force, from 0.95 6 %);
/// the line keeps it whole, is lighter below the target and reaches full force sooner.
pub fn shape(force: f32, was: i32, now: i32, linearity: i32) -> f32 {
    let ngp = reshape(force, was, now);
    if linearity <= 0 || force.is_nan() {
        return ngp;
    }
    let ratio = load::torque_ratio(force, was).unwrap_or(f32::INFINITY);
    let line = force.signum() * (load::TARGET * ratio / load::ratio_at(load::TARGET, now)).min(1.0);
    line + (ngp - line) * (1.0 - load::weight(linearity))
}

/// The wheel's force-feedback thread; dropping it stops the force.
pub struct Wheel {
    shared: Arc<Shared>,
    settings: Settings,
    thread: Option<JoinHandle<()>>,
    /// The device's name.
    pub name: String,
}

#[derive(Default)]
struct Shared {
    magnitude: AtomicI32,
    /// The steering input's bits, for NGP's dead zone.
    steering: AtomicU32,
    /// The drive is paused: no force, whatever the step records still set.
    paused: AtomicBool,
    stop: AtomicBool,
    /// The sensitivity NGP's car gives the force at and the one it takes now, percent ([`reshape`]; 0 for none).
    was: AtomicI32,
    now: AtomicI32,
    /// `Settings::strength`'s bits, which the pause menu changes while driving.
    strength: AtomicU32,
    /// [`Options::smoothing`], which the pause menu changes too.
    smoothing: AtomicI32,
    /// [`Options::linearity`], which the pause menu's force model changes.
    linearity: AtomicI32,
    /// How far past full lock the wheel is, degrees' bits ([`crate::soft_lock`]; 0 without one).
    past_lock: AtomicU32,
}

impl Wheel {
    /// Opens the device and starts its thread, or says why it cannot.
    pub fn open(options: Options) -> Result<Wheel, String> {
        let shared = Arc::new(Shared {
            strength: options.settings.strength.to_bits().into(),
            smoothing: options.smoothing.into(),
            linearity: options.linearity().into(),
            ..Shared::default()
        });
        let (tx, rx) = mpsc::channel();
        let thread = {
            let (shared, options) = (shared.clone(), options.clone());
            std::thread::Builder::new()
                .name("ffb".into())
                .spawn(move || run(&shared, &options, &tx))
                .map_err(|e| e.to_string())?
        };
        match rx.recv() {
            Ok(Ok(name)) => Ok(Wheel { shared, settings: options.settings, thread: Some(thread), name }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err("the force-feedback thread ended".into()),
        }
    }

    /// The force for the latest step (`live::Hud::force`) and the steering input now (-1 to 1), at the sensitivity
    /// [`Wheel::set_sensitivity`] asked for.
    pub fn set(&self, force: f32, steering: f32) {
        let (was, now) = (self.shared.was.load(Ordering::Relaxed), self.shared.now.load(Ordering::Relaxed));
        let settings =
            Settings { strength: f32::from_bits(self.shared.strength.load(Ordering::Relaxed)), ..self.settings };
        let force = shape(force, was, now, self.shared.linearity.load(Ordering::Relaxed));
        self.set_magnitude(ffb::magnitude(force, &settings), steering);
    }

    /// The wheel's strength (0 to 1, `Settings::strength`) from the next step on.
    pub fn set_strength(&self, strength: f32) {
        self.shared.strength.store(strength.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// The smoothing ([`Options::smoothing`], ms) from the thread's next update on.
    pub fn set_smoothing(&self, ms: i32) {
        self.shared.smoothing.store(ms, Ordering::Relaxed);
    }

    /// How linear the force is ([`Options::linearity`]) from the next step on.
    pub fn set_linearity(&self, linearity: i32) {
        self.shared.linearity.store(linearity, Ordering::Relaxed);
    }

    /// The force at sensitivity `now` rather than `was`, NGP's car's, on the drive's surface ([`reshape`]).
    pub fn set_sensitivity(&self, was: i32, now: i32) {
        self.shared.was.store(was, Ordering::Relaxed);
        self.shared.now.store(now, Ordering::Relaxed);
    }

    /// A magnitude (-10000 to 10000) as the game passes it to DirectInput, and the steering input now (public for
    /// `examples/ffb_play.rs`, which plays recorded magnitudes).
    pub fn set_magnitude(&self, magnitude: i32, steering: f32) {
        self.shared.magnitude.store(magnitude, Ordering::Relaxed);
        self.shared.steering.store(steering.to_bits(), Ordering::Relaxed);
    }

    /// How far past full lock the wheel is now, degrees signed as the steering (`crate::devices::Input::past_lock`),
    /// for the soft lock's stop.
    pub fn set_past_lock(&self, degrees: f32) {
        self.shared.past_lock.store(degrees.to_bits(), Ordering::Relaxed);
    }

    /// Holds the force at 0 while `paused` (the pause menu, the stage result), also against the step records still on
    /// their way; the latest one's force comes back after.
    pub fn set_paused(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::Relaxed);
    }
}

impl Drop for Wheel {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(crate) fn sdl_error() -> String {
    // SAFETY: SDL_GetError returns a valid C string owned by SDL.
    unsafe { CStr::from_ptr(SDL_GetError()).to_string_lossy().into_owned() }
}

/// The evdev level Proton gives a DirectInput magnitude (-10000 to 10000): dinput's `scale_to_logical_value`
/// (`dlls/dinput/joystick_hid.c`) onto winebus's PID magnitude, logical -32768 to 32767 for physical -10000 to 10000
/// (`dlls/winebus.sys/hid.c`), passed on at the effect's 100 % gain (`bus_sdl.c`). 0 gives -1.
fn level(magnitude: i32) -> i16 {
    let m = magnitude.clamp(-MAX_MAGNITUDE, MAX_MAGNITUDE);
    (-32768 + (m + MAX_MAGNITUDE) * 65535 / (2 * MAX_MAGNITUDE)) as i16
}

/// The constant force's shapes, tried in turn until the device takes one (issue #7: a G29 under Windows took none of
/// the first, "Unable to create effect", and SDL drops DirectInput's result): SDL's steering axis, infinite (measured
/// on Linux); the same for an hour, as SDL's DirectInput passes `length * 1000` µs in a 32-bit `unsigned long`, which
/// wraps infinite to 4294966296 µs (the loop restarts the effect at every update); NGP's own direction, cartesian
/// {1, 0} on the device's force axes (`notes/ngp.md`), for an hour.
const SHAPES: [(&str, SDL_HapticDirectionType, u32); 3] = [
    ("steering axis", SDL_HAPTIC_STEERING_AXIS, SDL_HAPTIC_INFINITY),
    ("steering axis for an hour", SDL_HAPTIC_STEERING_AXIS, HOUR_MS),
    ("cartesian {1, 0} for an hour", SDL_HAPTIC_CARTESIAN, HOUR_MS),
];

const HOUR_MS: u32 = 3_600_000;

/// The soft lock's rate's smoothing, ms: the input's 1 ms steps of the wheel's encoder are noise.
const LOCK_RATE_MS: i32 = 10;

/// The magnitude `m` with the soft lock's `stop` (-1..1 of the full force, the game's sign: [`soft_lock::stop`]) over
/// it, inverted as the game's with `inverse`, clamped to the wheel's full force.
fn with_stop(m: i32, stop: f32, inverse: bool) -> i32 {
    let stop = (stop * MAX_MAGNITUDE as f32).round() as i32;
    (m + if inverse { -stop } else { stop }).clamp(-MAX_MAGNITUDE, MAX_MAGNITUDE)
}

/// The thread: opens the device, reports its name or the error on `ready`, then updates the effect until stopped.
fn run(shared: &Shared, options: &Options, ready: &mpsc::Sender<Result<String, String>>) {
    // SAFETY: the SDL calls below run on this thread only, on the haptic handle it opened and closes.
    unsafe {
        if !SDL_InitSubSystem(SDL_INIT_HAPTIC | SDL_INIT_JOYSTICK) {
            let _ = ready.send(Err(format!("SDL haptic: {}", sdl_error())));
            return;
        }
        log_devices();
        // On Windows the joysticks that open before the force takes a device: a device opened on its own holds the
        // wheel exclusively, which must not cost the drive its controls (below).
        let openable = if cfg!(windows) { openable() } else { Vec::new() };
        let (haptic, joystick, name, made) = match open_device(options.device.as_deref(), |haptic| make(haptic)) {
            Ok(found) => found,
            Err(e) => {
                SDL_QuitSubSystem(SDL_INIT_HAPTIC | SDL_INIT_JOYSTICK);
                #[cfg(windows)]
                dinput_probe::probe().iter().for_each(|line| eprintln!("ffb: DirectInput probe: {line}"));
                let _ = ready.send(Err(e));
                return;
            }
        };
        let Made { mut effect, id, shape, failed } = made;
        let lost: Vec<String> = openable
            .into_iter()
            .filter_map(|(joystick, name)| opens(joystick).err().map(|e| format!("{name}: {e}")))
            .collect();
        if !lost.is_empty() {
            SDL_StopHapticEffect(haptic, id);
            SDL_DestroyHapticEffect(haptic, id);
            close(haptic, joystick);
            SDL_QuitSubSystem(SDL_INIT_HAPTIC | SDL_INIT_JOYSTICK);
            let _ = ready.send(Err(format!(
                "{name} holds the wheel and its controls no longer open ({}); off, so the controls keep it",
                lost.join(", ")
            )));
            return;
        }
        let _ = ready.send(Ok(if shape == 0 {
            name
        } else {
            format!("{name} ({}; {})", SHAPES[shape].0, failed.join("; "))
        }));
        let features = SDL_GetHapticFeatures(haptic);
        let period = Duration::from_secs_f64(1.0 / f64::from(options.rate.clamp(1, 1000)));
        // The smoothed magnitude and when it was taken; a pause drops it to 0 at once.
        let (mut smoothed, mut then) = (0.0, Instant::now());
        // The soft lock: how far past full lock the wheel was, and how fast it moves there (smoothed).
        let (mut past, mut rate) = (0.0f32, 0.0f32);
        let mut log = Log::new(features & u32::from(SDL_HAPTIC_STATUS.0) != 0);
        while !shared.stop.load(Ordering::Relaxed) {
            let steering = f32::from_bits(shared.steering.load(Ordering::Relaxed));
            let dt = then.elapsed().as_secs_f32();
            then = Instant::now();
            let m = if shared.paused.load(Ordering::Relaxed) {
                smoothed = 0.0;
                0
            } else {
                let target = shared.magnitude.load(Ordering::Relaxed) as f32;
                smoothed = smooth(smoothed, target, dt, shared.smoothing.load(Ordering::Relaxed));
                ffb::dead_zone(smoothed.round() as i32, steering, &options.settings)
            };
            // The soft lock's stop over the force, paused or not: the wheel's end at full lock.
            let now = f32::from_bits(shared.past_lock.load(Ordering::Relaxed));
            if dt > 0.0 {
                rate = smooth(rate, (now - past) / dt, dt, LOCK_RATE_MS);
            }
            past = now;
            let m = with_stop(m, soft_lock::stop(past, rate), options.settings.inverse);
            effect.constant.level = level(m);
            let updated = SDL_UpdateHapticEffect(haptic, id, &effect);
            let update_error = if updated { None } else { Some(sdl_error()) };
            let ran = SDL_RunHapticEffect(haptic, id, 1);
            let run_error = if ran { None } else { Some(sdl_error()) };
            log.update(m, update_error, run_error, || SDL_GetHapticEffectStatus(haptic, id));
            std::thread::sleep(period);
        }
        log.end();
        SDL_StopHapticEffect(haptic, id);
        SDL_DestroyHapticEffect(haptic, id);
        close(haptic, joystick);
        SDL_QuitSubSystem(SDL_INIT_HAPTIC | SDL_INIT_JOYSTICK);
    }
}

/// The thread's account in the drive's log: the first failure of each kind at once, then every 10 s and at the end
/// the updates, the largest magnitude, the failures and, where the device tells, how often the effect was playing.
struct Log {
    start: Instant,
    window: Instant,
    status: bool,
    total: Counts,
    counts: Counts,
    update_error: Option<String>,
    run_error: Option<String>,
}

#[derive(Default, Clone, Copy)]
struct Counts {
    updates: u64,
    nonzero: u64,
    largest: i32,
    update_failed: u64,
    run_failed: u64,
    sampled: u64,
    playing: u64,
}

impl Counts {
    fn add(&mut self, other: &Counts) {
        self.updates += other.updates;
        self.nonzero += other.nonzero;
        self.largest = self.largest.max(other.largest);
        self.update_failed += other.update_failed;
        self.run_failed += other.run_failed;
        self.sampled += other.sampled;
        self.playing += other.playing;
    }

    fn show(&self) -> String {
        let playing =
            if self.sampled == 0 { String::new() } else { format!(", playing {}/{}", self.playing, self.sampled) };
        format!(
            "{} updates, {} not 0, largest |magnitude| {}, update failures {}, run failures {}{playing}",
            self.updates, self.nonzero, self.largest, self.update_failed, self.run_failed
        )
    }
}

impl Log {
    const WINDOW: Duration = Duration::from_secs(10);

    fn new(status: bool) -> Log {
        let now = Instant::now();
        Log {
            start: now,
            window: now,
            status,
            total: Counts::default(),
            counts: Counts::default(),
            update_error: None,
            run_error: None,
        }
    }

    /// One update at magnitude `m` and what SDL answered; `playing` asks the device, once a second at most.
    fn update(
        &mut self,
        m: i32,
        update_error: Option<String>,
        run_error: Option<String>,
        playing: impl FnOnce() -> bool,
    ) {
        let c = &mut self.counts;
        c.updates += 1;
        c.nonzero += u64::from(m != 0);
        c.largest = c.largest.max(m.abs());
        let at = self.start.elapsed().as_secs_f32();
        for (error, first, count, what) in [
            (update_error, &mut self.update_error, &mut c.update_failed, "update"),
            (run_error, &mut self.run_error, &mut c.run_failed, "run"),
        ] {
            if let Some(error) = error {
                *count += 1;
                if first.is_none() {
                    eprintln!("ffb: {at:.1} s: the effect's {what} failed: {error}");
                    *first = Some(error);
                }
            }
        }
        if self.status && c.updates % 1000 == 1 {
            c.sampled += 1;
            c.playing += u64::from(playing());
        }
        if self.window.elapsed() >= Self::WINDOW {
            eprintln!("ffb: {at:.0} s: {}", self.counts.show());
            self.total.add(&self.counts);
            self.counts = Counts::default();
            self.window = Instant::now();
        }
    }

    fn end(mut self) {
        self.total.add(&self.counts);
        eprintln!("ffb: the drive's {:.0} s: {}", self.start.elapsed().as_secs_f32(), self.total.show());
    }
}

/// SDL's version, joysticks and haptic devices, for the drive's log.
unsafe fn log_devices() {
    let v = sdl3_sys::version::SDL_GetVersion();
    let joysticks: Vec<String> = joysticks()
        .into_iter()
        .map(|(id, name)| {
            let mut guid = [0 as std::ffi::c_char; 33];
            sdl3_sys::guid::SDL_GUIDToString(SDL_GetJoystickGUIDForID(id), guid.as_mut_ptr(), guid.len() as i32);
            format!(
                "{name} ({:04x}:{:04x}, type {}, guid {}, gamepad {})",
                SDL_GetJoystickVendorForID(id),
                SDL_GetJoystickProductForID(id),
                SDL_GetJoystickTypeForID(id).0,
                CStr::from_ptr(guid.as_ptr()).to_string_lossy(),
                sdl3_sys::gamepad::SDL_IsGamepad(id)
            )
        })
        .collect();
    let haptics = haptics().map(|l| l.into_iter().map(|(_, name)| name).collect::<Vec<_>>());
    eprintln!(
        "ffb: SDL {}.{}.{}, joysticks {joysticks:?}, haptic devices {haptics:?}",
        v / 1_000_000,
        v / 1000 % 1000,
        v % 1000
    );
}

/// Whether a device named `name` is the one `part` (an [`Options::device`]) picks.
pub fn picks(part: &str, name: &str) -> bool {
    name.to_lowercase().contains(&part.to_lowercase())
}

/// The names of the force-feedback devices connected, each once, for the choice of [`Options::device`]. None is opened
/// (SDL's open sets a wheel's gain and autocentre), so one without a constant force is listed too; a drive says so.
pub fn devices() -> Result<Vec<String>, String> {
    // SAFETY: SDL's haptic list is read between this thread's init and quit of the subsystems.
    unsafe {
        if !SDL_InitSubSystem(SDL_INIT_HAPTIC | SDL_INIT_JOYSTICK) {
            return Err(format!("SDL haptic: {}", sdl_error()));
        }
        let haptics = haptics();
        SDL_QuitSubSystem(SDL_INIT_HAPTIC | SDL_INIT_JOYSTICK);
        let mut names: Vec<String> = Vec::new();
        for (_, name) in haptics? {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        Ok(names)
    }
}

/// SDL's haptic devices, each with its name.
unsafe fn haptics() -> Result<Vec<(SDL_HapticID, String)>, String> {
    let mut count = 0;
    let ids = SDL_GetHaptics(&mut count);
    if ids.is_null() {
        return Err(format!("SDL haptic: {}", sdl_error()));
    }
    let list = std::slice::from_raw_parts(ids, usize::try_from(count).unwrap_or(0))
        .iter()
        .map(|&id| {
            let raw = SDL_GetHapticNameForID(id);
            (id, if raw.is_null() { String::new() } else { CStr::from_ptr(raw).to_string_lossy().into_owned() })
        })
        .collect();
    sdl3_sys::stdinc::SDL_free(ids.cast());
    Ok(list)
}

/// The haptic and the joystick it is opened through (null when on its own).
unsafe fn close(haptic: *mut SDL_Haptic, joystick: *mut SDL_Joystick) {
    SDL_CloseHaptic(haptic);
    if !joystick.is_null() {
        SDL_CloseJoystick(joystick);
    }
}

/// The constant force made on a device ([`make`]): the effect, its id, the [`SHAPES`] index it took and the shapes
/// that failed before.
struct Made {
    effect: SDL_HapticEffect,
    id: SDL_HapticEffectID,
    shape: usize,
    failed: Vec<String>,
}

/// The constant force on `haptic`, running, in the first of [`SHAPES`] it takes; or each shape's failure.
unsafe fn make(haptic: *mut SDL_Haptic) -> Result<Made, String> {
    let mut failed = Vec::new();
    for (k, (shape, direction, length)) in SHAPES.into_iter().enumerate() {
        let mut effect: SDL_HapticEffect = std::mem::zeroed();
        effect.constant.r#type = SDL_HAPTIC_CONSTANT;
        effect.constant.direction.r#type = direction;
        effect.constant.direction.dir[0] = 1;
        effect.constant.length = length;
        let id = SDL_CreateHapticEffect(haptic, &effect);
        if id.0 >= 0 && SDL_RunHapticEffect(haptic, id, 1) {
            eprintln!("ffb: {shape}: created (effect {}) and running", id.0);
            return Ok(Made { effect, id, shape: k, failed });
        }
        let step = if id.0 < 0 { "create" } else { "run" };
        eprintln!("ffb: {shape}: {step}: {}", sdl_error());
        failed.push(format!("{shape}: {}", sdl_error()));
        if id.0 >= 0 {
            SDL_DestroyHapticEffect(haptic, id);
        }
    }
    Err(failed.join("; "))
}

/// The first haptic device with a constant force that `part` [`picks`] (any, without one) and on which `take` makes
/// it, with the joystick it is opened through: on Windows the joysticks' own first (the module's note), then the haptic
/// devices on their own. Every one that fails is passed over (issue #7: with Logitech Gaming Software a G29 lists two
/// haptic devices of its own before the wheel's, one that cannot reset and one with no axes, which takes no effect).
unsafe fn open_device<T>(
    part: Option<&str>,
    mut take: impl FnMut(*mut SDL_Haptic) -> Result<T, String>,
) -> Result<(*mut SDL_Haptic, *mut SDL_Joystick, String, T), String> {
    let mut seen = Vec::new();
    if cfg!(windows) {
        if let Some(found) = open_joystick_device(part, &mut seen, &mut take) {
            log_passed(&seen);
            return Ok(found);
        }
    }
    for (id, name) in haptics()? {
        if part.is_some_and(|p| !picks(p, &name)) {
            seen.push(name);
            continue;
        }
        let haptic = SDL_OpenHaptic(id);
        if haptic.is_null() {
            seen.push(format!("{name} (cannot open: {})", sdl_error()));
            continue;
        }
        if SDL_GetHapticFeatures(haptic) & u32::from(SDL_HAPTIC_CONSTANT.0) == 0 {
            SDL_CloseHaptic(haptic);
            seen.push(format!("{name} (no constant force)"));
            continue;
        }
        log_opened(haptic, &name, "on its own");
        match take(haptic) {
            Ok(made) => {
                log_passed(&seen);
                return Ok((haptic, std::ptr::null_mut(), name, made));
            }
            Err(e) => {
                SDL_CloseHaptic(haptic);
                seen.push(format!("{name} (on its own: {e})"));
            }
        }
    }
    Err(if seen.is_empty() {
        "no force-feedback device".to_owned()
    } else {
        format!("no force-feedback device fits: {}", seen.join(", "))
    })
}

/// A haptic device opened, for the drive's log.
unsafe fn log_opened(haptic: *mut SDL_Haptic, name: &str, route: &str) {
    eprintln!(
        "ffb: opened {name} {route}: features {:#x}, {} axes, {} effects, {} playing",
        SDL_GetHapticFeatures(haptic),
        SDL_GetNumHapticAxes(haptic),
        SDL_GetMaxHapticEffects(haptic),
        SDL_GetMaxHapticEffectsPlaying(haptic)
    );
}

/// The devices [`open_device`] passed over before the one it opened, for the drive's log.
fn log_passed(seen: &[String]) {
    if !seen.is_empty() {
        eprintln!("ffb: passed over: {}", seen.join(", "));
    }
}

/// The first joystick whose haptic has a constant force and a name `part` picks and on which `take` makes it, opened
/// through it; the others go to `seen`. A joystick's haptic takes the name of the haptic device's list entry, which
/// [`devices`] lists.
unsafe fn open_joystick_device<T>(
    part: Option<&str>,
    seen: &mut Vec<String>,
    take: &mut impl FnMut(*mut SDL_Haptic) -> Result<T, String>,
) -> Option<(*mut SDL_Haptic, *mut SDL_Joystick, String, T)> {
    for (id, joystick_name) in joysticks() {
        let joystick = SDL_OpenJoystick(id);
        if joystick.is_null() {
            seen.push(format!("{joystick_name} (cannot open the joystick: {})", sdl_error()));
            continue;
        }
        if !SDL_IsJoystickHaptic(joystick) {
            seen.push(format!("{joystick_name} (joystick not haptic)"));
            SDL_CloseJoystick(joystick);
            continue;
        }
        let haptic = SDL_OpenHapticFromJoystick(joystick);
        if haptic.is_null() {
            seen.push(format!("{joystick_name} (cannot open its haptic: {})", sdl_error()));
            SDL_CloseJoystick(joystick);
            continue;
        }
        let raw = SDL_GetHapticName(haptic);
        let name = if raw.is_null() { String::new() } else { CStr::from_ptr(raw).to_string_lossy().into_owned() };
        if part.is_some_and(|p| !picks(p, &name)) {
            seen.push(name);
        } else if SDL_GetHapticFeatures(haptic) & u32::from(SDL_HAPTIC_CONSTANT.0) == 0 {
            seen.push(format!("{name} (no constant force)"));
        } else {
            log_opened(haptic, &name, "through its joystick");
            match take(haptic) {
                Ok(made) => return Some((haptic, joystick, name, made)),
                Err(e) => seen.push(format!("{name} (through its joystick: {e})")),
            }
        }
        close(haptic, joystick);
    }
    None
}

/// SDL's joysticks, each with its name.
unsafe fn joysticks() -> Vec<(SDL_JoystickID, String)> {
    let mut count = 0;
    let ids = SDL_GetJoysticks(&mut count);
    if ids.is_null() {
        return Vec::new();
    }
    let list = std::slice::from_raw_parts(ids, usize::try_from(count).unwrap_or(0))
        .iter()
        .map(|&id| {
            let raw = SDL_GetJoystickNameForID(id);
            (id, if raw.is_null() { String::new() } else { CStr::from_ptr(raw).to_string_lossy().into_owned() })
        })
        .collect();
    sdl3_sys::stdinc::SDL_free(ids.cast());
    list
}

/// Whether the joystick opens now, closed again; or SDL's error.
unsafe fn opens(id: SDL_JoystickID) -> Result<(), String> {
    let joystick = SDL_OpenJoystick(id);
    if joystick.is_null() {
        return Err(sdl_error());
    }
    SDL_CloseJoystick(joystick);
    Ok(())
}

/// The joysticks that open now.
unsafe fn openable() -> Vec<(SDL_JoystickID, String)> {
    joysticks().into_iter().filter(|&(id, _)| opens(id).is_ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::load::{self, Load};
    use super::{level, reshape, shape, smooth, CarSensitivity, Loads, Options, Session, SENSITIVITY_RANGE};

    #[test]
    fn the_soft_locks_stop_goes_over_the_force_as_the_game_inverts_it() {
        use super::with_stop;
        assert_eq!(with_stop(2000, 0.0, false), 2000);
        assert_eq!(with_stop(2000, 0.5, false), 7000);
        assert_eq!(with_stop(2000, 0.5, true), -3000);
        assert_eq!(with_stop(-9000, -1.0, false), -10000);
    }

    #[test]
    fn options_round_trip_and_default() {
        let mut o = Options {
            rate: 500,
            device: Some("G923".into()),
            sensitivity: [80, 100, 120],
            rotation: Some(540),
            rotation_per_car: true,
            wheel_rotation: Some(900),
            smoothing: 8,
            surface: true,
            rev_lights: false,
            ..Options::default()
        };
        o.settings.strength = 0.6;
        o.settings.inverse = true;
        o.settings.dead_zone = 0.04;
        assert_eq!(Options::parse(&o.to_text()), o);
        assert_eq!(Options::parse("[controls]\nbrake = KeyB\n"), Options::default());
        assert_eq!(Options::parse("[ffb]\nstrength = 3\nrate = 0\n").settings.strength, 1.0);
        assert_eq!(Options::parse("[ffb]\nsmoothing = 900\n").smoothing, 10);
        assert_eq!(
            (o.rotation_for(Some(479)), o.rotation_for(Some(565)), o.rotation_for(None)),
            (Some(479), Some(540), Some(540))
        );
        o.rotation_per_car = false;
        assert_eq!(o.rotation_for(Some(479)), Some(540));
        o.rotation = None;
        assert_eq!(o.rotation_for(Some(479)), None);
    }

    #[test]
    fn each_car_keeps_its_own_sensitivity_in_place() {
        let file = "[ffb]\nstrength = 1\nsensitivity_car88 = 300,250,280\nsensitivity_car24 = 1,2\n\n\
                    [ffb_cars]\nrsf-24 = 90,100,110\nCOROLLA = 120, 120, 130\nrsf-9 = x,1,2\n\n[camera]\nview = bonnet\n";
        let cars = CarSensitivity::parse(file);
        let expected = [("COROLLA", [120, 120, 130]), ("rsf-24", [90, 100, 110]), ("rsf-88", [300, 250, 280])];
        assert_eq!(cars.cars, expected.map(|(k, v)| (k.to_owned(), v)).into());
        assert_eq!(
            (cars.of(Some("rsf-88"), [100; 3]), cars.of(Some("rsf-1"), [7; 3]), cars.of(None, [7; 3])),
            ([300, 250, 280], [7; 3], [7; 3])
        );
        // Written back as its own section: the older entries go, the rest of the file stays.
        let mut changed = cars.clone();
        changed.cars.remove("COROLLA");
        let text = changed.replace_in(file);
        assert_eq!(CarSensitivity::parse(&text), changed);
        assert!(text.starts_with("[ffb]\nstrength = 1\n\n") && text.contains("[camera]\nview = bonnet\n"), "{text}");
        assert!(!text.contains("sensitivity_car") && !text.contains("COROLLA"), "{text}");
        assert_eq!(Options::parse(&text).settings.strength, 1.0);
    }

    #[test]
    fn the_session_keeps_the_cars_own_in_the_file() {
        let dir = std::env::temp_dir().join(format!("rerbr-ffb-session-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("launcher-settings.ini");
        std::fs::write(&path, "[ffb]\nsensitivity_gravel = 280\n\n[camera]\nview = chase\n").unwrap();
        let options = Options { sensitivity: [280, 250, 280], ..Options::default() };
        let mut session = super::Session::load(Some(&path), Some("rsf-107".into()), &options, [280, 250, 280]);
        assert_eq!((session.now(), session.own()), ([280, 250, 280], false));
        // Another writer's car meanwhile is kept.
        let other = std::fs::read_to_string(&path).unwrap() + "\n[ffb_cars]\nrsf-67 = 300,300,300\n";
        std::fs::write(&path, other).unwrap();
        session.set(0, Some(350));
        assert_eq!((session.now(), session.own()), ([350, 250, 280], true));
        let text = std::fs::read_to_string(&path).unwrap();
        let cars = CarSensitivity::parse(&text).cars;
        assert_eq!((cars.get("rsf-107"), cars.get("rsf-67")), (Some(&[350, 250, 280]), Some(&[300; 3])));
        assert!(text.contains("[camera]\nview = chase\n"), "{text}");
        session.set(0, None);
        assert!(!CarSensitivity::parse(&std::fs::read_to_string(&path).unwrap()).cars.contains_key("rsf-107"));
        std::fs::remove_dir_all(&dir).unwrap();
        let live = ["rbr-standalone", "--ffb-sensitivity", "280,250,300", "--boot"].map(String::from);
        assert_eq!((super::started(&live), super::started(&live[..1])), ([280, 250, 300], [100; 3]));
    }

    #[test]
    fn a_new_sensitivity_reshapes_the_curve() {
        // NGP's curve at S = 100 and at 150: the force at 100 reshaped to 150 is the one at 150.
        let curve = |t: f32, s: f32| 1.0 - 0.975f32.powf(t * 100.0 / s);
        for t in [5.0, 27.4, 90.0] {
            assert!((reshape(curve(t, 100.0), 100, 150) - curve(t, 150.0)).abs() < 1e-5);
            assert!((reshape(-curve(t, 280.0), 280, 140) + curve(t, 140.0)).abs() < 1e-5);
        }
        assert_eq!((reshape(0.4, 100, 100), reshape(0.4, 0, 100), reshape(0.0, 100, 300)), (0.4, 0.4, 0.0));
        assert_eq!(reshape(1.0, 100, 300), 1.0);
    }

    /// NGP's curve at `S` = `s` scaled by `p` percent.
    fn curve(t: f32, s: f32, p: i32) -> f32 {
        1.0 - 0.975f32.powf(t * 100.0 / (s * p as f32 / 100.0))
    }

    #[test]
    fn the_ratio_inverts_ngps_curve() {
        for (t, s, p) in [(44.0, 75.0, 100), (183.0, 105.0, 280), (90.0, 130.0, 40), (5.0, 110.0, 477)] {
            let x = load::torque_ratio(-curve(t, s, p), p).unwrap();
            assert!((x - t * 100.0 / s).abs() < 2e-3 * x.max(1.0), "{t} {s} {p}: {x}");
            assert!((load::force(x, p) - curve(t, s, p)).abs() < 1e-5);
        }
        assert_eq!(load::torque_ratio(0.0, 300), Some(0.0));
        assert_eq!(load::torque_ratio(0.99995, 100), None);
        // 0 or less is 100, as NGP's sensitivity takes it.
        assert_eq!(load::torque_ratio(0.4, 0), load::torque_ratio(0.4, 100));
        assert!((load::force(load::ratio_at(0.95, 250), 250) - 0.95).abs() < 1e-5);
    }

    #[test]
    fn the_histogram_bins_merges_scales_and_round_trips() {
        let mut l = Load::default();
        l.add(0.0, 1.0);
        l.add(4.99, 1.0);
        l.add(122.0, 2.5);
        l.add(9000.0, 0.5);
        assert_eq!((l.tenths[0], l.tenths[24], l.tenths[load::BINS - 1]), (20.0, 25.0, 5.0));
        assert_eq!(l.seconds(), 5.0);
        assert_eq!(Load::parse(&l.to_text()), Some(l.clone()));
        assert_eq!(
            Load::parse("20,0,1"),
            Some(Load { tenths: std::array::from_fn(|k| [20.0, 0.0, 1.0].get(k).copied().unwrap_or(0.0)) })
        );
        assert_eq!((Load::parse("1,x"), Load::parse(&vec!["1"; load::BINS + 1].join(","))), (None, None));
        // Merged: added up; past 600 s scaled down to 600.
        let mut a = Load::default();
        a.add(50.0, 500.0);
        let mut b = Load::default();
        b.add(150.0, 300.0);
        let m = a.merge(&b);
        assert_eq!((m.tenths[10], m.tenths[30], m.seconds()), (3750.0, 2250.0, 600.0));
        assert_eq!(Load::default().merge(&b).seconds(), 300.0);
    }

    #[test]
    fn the_maxed_out_share_and_the_suggestion_follow_the_sensitivity() {
        let mut l = Load::default();
        l.add(40.0, 80.0);
        l.add(140.0, 20.0);
        // x 142.5 maxes out (> 0.95) at 100 % (0.97), not at 200 % (0.83); x 42.5 at neither.
        assert_eq!((l.maxed_out(100, 0), l.maxed_out(200, 0)), (Some(0.2), Some(0.0)));
        assert_eq!(Load::default().maxed_out(100, 0), None);
        // The 90th percentile is the second bin's middle: the suggestion puts it at 0.65 of the force, to 5 %.
        assert_eq!(l.percentile90(), Some(142.5));
        let p = load::suggested(&l, 0, SENSITIVITY_RANGE).unwrap();
        assert_eq!(p, 345);
        assert!((load::force(142.5, (load::percent_for(142.5)) as i32) - load::TARGET).abs() < 2e-3);
        assert!((load::percent_for(1.0) - 2.4116).abs() < 1e-3);
        // A heavier car's reaches the range's end.
        let mut heavy = Load::default();
        heavy.add(300.0, 30.0);
        assert_eq!(load::suggested(&heavy, 0, SENSITIVITY_RANGE), Some(*SENSITIVITY_RANGE.end()));
        let mut small = Load::default();
        small.add(22.0, 10.0);
        assert_eq!(load::suggested(&small, 0, SENSITIVITY_RANGE), Some(55));
        assert_eq!(load::suggested(&Load::default(), 0, SENSITIVITY_RANGE), None);
    }

    #[test]
    fn the_advice_rules_go_in_order() {
        use load::Advice;
        let mut l = Load::default();
        l.add(40.0, 15.0);
        assert_eq!(load::advice(&l, 100, 0, SENSITIVITY_RANGE), Advice::DriveMore(15.0));
        l.add(40.0, 15.0);
        // The p90 is x 42.5: suggested 100 %. 0.7 and 1.4 times it are 70 and 140.
        assert_eq!(load::suggested(&l, 0, SENSITIVITY_RANGE), Some(100));
        assert_eq!(load::advice(&l, 65, 0, SENSITIVITY_RANGE), Advice::High(0.0, 100), "high, rarely maxed out");
        assert_eq!(load::advice(&l, 70, 0, SENSITIVITY_RANGE), Advice::Good(0.0));
        assert_eq!(load::advice(&l, 140, 0, SENSITIVITY_RANGE), Advice::Good(0.0));
        assert_eq!(load::advice(&l, 145, 0, SENSITIVITY_RANGE), Advice::Lower(100));
        // x 42.5 maxes out at 30 %: raise, whatever else.
        assert_eq!(load::advice(&l, 30, 0, SENSITIVITY_RANGE), Advice::Raise(1.0, 100));
        // 5 % maxed out (x 397.5 at 200 %) is often; just under is not.
        let mut edge = l.clone();
        edge.tenths[79] = 300.0 * load::OFTEN / (1.0 - load::OFTEN) * 1.001;
        assert!(matches!(load::advice(&edge, 200, 0, SENSITIVITY_RANGE), Advice::Raise(_, _)));
        edge.tenths[79] *= 0.9;
        assert!(!matches!(load::advice(&edge, 200, 0, SENSITIVITY_RANGE), Advice::Raise(_, _)));
    }

    #[test]
    fn the_loads_round_trip_and_move_with_the_car() {
        let file = "[ffb]\nstrength = 1\n\n[ffb_load]\nrsf-81 tarmac = 0,12,340\npack-a b gravel = 5\n\
                    rsf-9 mud = 1\nrsf-9 = 1\nrsf-7 snow = 1,x\n\n[camera]\nview = chase\n";
        let loads = Loads::parse(file);
        assert_eq!(
            loads.cars.keys().cloned().collect::<Vec<_>>(),
            [("pack-a b".to_owned(), 0), ("rsf-81".to_owned(), 1)]
        );
        assert_eq!(loads.of("rsf-81", 1).unwrap().tenths[2], 340.0);
        let text = loads.replace_in(file);
        assert_eq!(Loads::parse(&text), loads);
        assert!(text.contains("[ffb_load]\npack-a b gravel = 5\nrsf-81 tarmac = 0,12,340\n"), "{text}");
        assert!(text.contains("[camera]\nview = chase\n"), "{text}");
        let mut moved = loads.clone();
        moved.rename("rsf-81", "pack-x");
        assert!(moved.of("pack-x", 1).is_some() && moved.of("rsf-81", 1).is_none());
    }

    /// `seconds` of frames of 1/8 s (exact in binary) at force `force`.
    fn drive(session: &mut Session, surface: usize, force: f32, seconds: f32, kept: bool) {
        for _ in 0..(seconds * 8.0).round() as usize {
            session.frame(surface, force, 0.125, kept);
        }
    }

    #[test]
    fn the_force_is_as_linear_as_asked() {
        // S 100 at 250 %, shown at 250 % and at 125 %.
        let at = |t: f32, now: i32, linearity: i32| shape(self::curve(t, 100.0, 250), 250, now, linearity);
        let target = load::ratio_at(load::TARGET, 250);
        // Off: NGP's own, bit for bit.
        for t in [0.0, 3.0, target, 400.0] {
            let force = -self::curve(t, 100.0, 250);
            assert_eq!(shape(force, 250, 250, 0).to_bits(), force.to_bits());
            assert_eq!(shape(force, 250, 125, 0).to_bits(), reshape(force, 250, 125).to_bits());
        }
        // All of it: the line through the target, twice the force at half the percentage.
        assert!((at(target, 250, 100) - load::TARGET).abs() < 1e-4);
        assert!((at(target / 2.0, 250, 100) - load::TARGET / 2.0).abs() < 1e-4);
        assert!((at(target / 2.0, 125, 100) - load::TARGET).abs() < 1e-4);
        // Held at 1 from the target's torque over the target, the sign kept, and at the curve's end.
        assert_eq!(
            (at(target / load::TARGET * 1.01, 250, 100), shape(-1.0, 250, 250, 100), shape(0.0, 250, 250, 100)),
            (1.0, -1.0, 0.0)
        );
        // Half of it: halfway between the two, as the page's graph draws it; every share meets at the target.
        let (line, ngp) = (at(target / 2.0, 250, 100), at(target / 2.0, 250, 0));
        assert!(line < ngp && (at(target / 2.0, 250, 50) - (line + ngp) / 2.0).abs() < 1e-5);
        assert!((load::shaped(target / 2.0, 250, 50) - at(target / 2.0, 250, 50)).abs() < 1e-4);
        assert!((at(target, 250, 70) - load::TARGET).abs() < 1e-4);
        assert!(shape(f32::NAN, 250, 250, 100).is_nan());
        // The wheel maxes out sooner the more linear the force.
        let (off, half, all) = (load::maxed_from(250, 0), load::maxed_from(250, 50), load::maxed_from(250, 100));
        assert!(all < half && half < off, "{all} {half} {off}");
        assert!((all - 0.95 / load::TARGET * target).abs() < 1e-2 && off == load::ratio_at(load::MAXED, 250));
    }

    #[test]
    fn the_suggestion_rises_until_a_linear_force_rarely_maxes_out() {
        use load::Advice;
        // A tenth of the driving at 1.6 times the usual cornering's load: under NGP's 0.95 at the suggestion (100 %),
        // past the line's full force (from 1.46 times).
        let mut l = Load::default();
        l.add(40.0, 270.0);
        l.add(65.0, 30.0);
        assert_eq!((load::suggested(&l, 0, SENSITIVITY_RANGE), l.maxed_out(100, 0)), (Some(100), Some(0.0)));
        assert_eq!(l.maxed_out(100, 100), Some(0.1));
        let to = load::suggested(&l, 100, SENSITIVITY_RANGE).unwrap();
        assert_eq!((to, l.maxed_out(to, 100), l.maxed_out(to - 5, 100)), (115, Some(0.0), Some(0.1)));
        // The advice asks to raise to it, and is content there.
        assert_eq!(load::advice(&l, 100, 100, SENSITIVITY_RANGE), Advice::Raise(0.1, 115));
        assert_eq!(load::advice(&l, 115, 100, SENSITIVITY_RANGE), Advice::Good(0.0));
        // A load that maxes out at any percentage: the range's end.
        let mut top = Load::default();
        top.tenths[load::BINS - 1] = 300.0;
        assert_eq!(load::suggested(&top, 100, SENSITIVITY_RANGE), Some(*SENSITIVITY_RANGE.end()));
    }

    #[test]
    fn a_drive_tracks_its_load_and_changes_no_setting() {
        let options = Options { sensitivity: [200; 3], ..Options::default() };
        let mut session = Session::load(None, Some("rsf-81".into()), &options, [200; 3]);
        let force = curve(121.0, 100.0, 200);
        drive(&mut session, 1, force, 5.0, false);
        assert_eq!(session.load_on(1).seconds(), 0.0, "nothing kept");
        drive(&mut session, 1, force, 90.0, true);
        let load = session.load_on(1);
        assert_eq!((load.seconds(), load.percentile90()), (90.0, Some(122.5)));
        assert_eq!((session.now(), session.load_on(0).seconds()), ([200; 3], 0.0));
    }

    #[test]
    fn the_drives_end_writes_the_cars_load_in_place() {
        let dir = std::env::temp_dir().join(format!("rerbr-ffb-load-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("launcher-settings.ini");
        std::fs::write(&path, "[ffb]\nstrength = 1\n\n[ffb_load]\nrsf-81 tarmac = 0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,3000\n").unwrap();
        let options = Options::parse(&std::fs::read_to_string(&path).unwrap());
        let mut session = Session::load(Some(&path), Some("rsf-81".into()), &options, [100; 3]);
        // Another writer meanwhile: kept.
        let other = std::fs::read_to_string(&path).unwrap() + "rsf-7 snow = 10\n\n[camera]\nview = chase\n";
        std::fs::write(&path, other).unwrap();
        // Under 20 s kept: nothing written.
        drive(&mut session, 1, curve(130.0, 100.0, 100), 19.0, true);
        session.finish();
        assert_eq!(Loads::parse(&std::fs::read_to_string(&path).unwrap()).of("rsf-81", 1).unwrap().seconds(), 300.0);
        drive(&mut session, 1, curve(130.0, 100.0, 100), 450.0, true);
        session.finish();
        let text = std::fs::read_to_string(&path).unwrap();
        let loads = Loads::parse(&text);
        let l = loads.of("rsf-81", 1).unwrap();
        // 300 s at bin 25 and 450 s at bin 26, scaled to 600 s.
        assert_eq!((l.tenths[25], l.tenths[26], l.seconds()), (2400.0, 3600.0, 600.0));
        assert_eq!(loads.of("rsf-7", 2).unwrap().seconds(), 1.0);
        assert!(text.contains("[camera]\nview = chase\n"), "{text}");
        // The strength goes into the file as it is.
        session.set_strength(0.35);
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(Options::parse(&text).settings.strength, 0.35);
        assert!(text.contains("[camera]\nview = chase\n") && text.contains("rsf-7 snow = 10"), "{text}");
        // The smoothing too.
        session.set_smoothing(8);
        let options = Options::parse(&std::fs::read_to_string(&path).unwrap());
        assert_eq!((options.smoothing, options.settings.strength), (8, 0.35));
        // And the force model, with the tyres' a straight line.
        let model = super::Model { tyres: true, surface: true, ..Default::default() };
        session.set_model(model);
        let options = Options::parse(&std::fs::read_to_string(&path).unwrap());
        assert_eq!((options.model(), options.smoothing, session.linearity), (model, 8, 100));
        // A physical drive's force is the line with the switch off too, and its page writes its parts alone.
        let physical = super::Model { parts: [false, true, true], physical: true, ..Default::default() };
        assert_eq!(physical.bits(), 16 | 32);
        assert_eq!((super::Model { physical: true, ..Default::default() }).linearity(), 100);
        assert_eq!(super::Model::default().linearity(), 0);
        session.set_model(physical);
        let options = Options::parse(&std::fs::read_to_string(&path).unwrap());
        assert_eq!((session.linearity, options.tyres, options.surface), (100, true, true));
        assert_eq!(options.parts, physical.parts);
        assert_eq!(Options::parse(&options.to_text()).parts, physical.parts);
        // NGP's page leaves them.
        session.set_model(super::Model::default());
        let options = Options::parse(&std::fs::read_to_string(&path).unwrap());
        assert_eq!((options.tyres, options.parts), (false, physical.parts));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn smoothing_trails_a_step_by_its_time_constant_and_off_is_ngps_own() {
        assert_eq!(smooth(-250.0, 4000.0, 0.001, 0), 4000.0);
        // A step of 10000 at 1 kHz with 15 ms: 63 % after 15 ms, there after 150 ms, never past it.
        let mut m = 0.0;
        let after: Vec<f32> = (0..150)
            .map(|_| {
                let was = m;
                m = smooth(m, 10_000.0, 0.001, 15);
                was
            })
            .collect();
        assert!((after[15] - 6321.0).abs() < 1.0, "{}", after[15]);
        assert!(after.windows(2).all(|w| w[0] <= w[1]) && m > 9999.0 && m <= 10_000.0, "{m}");
        // The same after one long update as after many short ones.
        assert!((smooth(0.0, 10_000.0, 0.015, 15) - after[15]).abs() < 1.0);
        // 15 Hz at 1000 either way comes out at 0.57 of it; 1 Hz at more than 0.99.
        let swing = |hz: f32| {
            let mut m = 0.0;
            let out = (0..2000).map(|k| {
                m = smooth(m, 1000.0 * (std::f32::consts::TAU * hz * k as f32 / 1000.0).sin(), 0.001, 15);
                m
            });
            out.skip(1000).fold(0.0, f32::max)
        };
        assert!(swing(15.0) < 580.0 && swing(15.0) > 560.0, "{}", swing(15.0));
        assert!(swing(1.0) > 990.0, "{}", swing(1.0));
    }

    #[test]
    fn levels_are_protons() {
        // Measured at the G923's evdev device for these magnitudes (harness/ffb_trace.sh probe).
        assert_eq!(level(-263), -863);
        assert_eq!(level(0), -1);
        assert_eq!(level(10_000), 32767);
        assert_eq!(level(-10_000), -32768);
        assert_eq!(level(5_000), 16383);
        assert_eq!(level(20_000), 32767);
    }
}
