//! The extras (ours): the sounds 1.02 has no voice for, in one table. A row names the sound, its file under
//! `sounds/extras/` (built by `scripts/make-elevenlabs-set.py` from `scripts/elevenlabs-extras.tsv`, the gearbox's by
//! `scripts/make-grind-set.py`, credited in `sounds/CREDITS.md`), whether it loops, where it is heard from ([`Heard`])
//! and which of the player's levers it is on (`crate::volumes`). The cues (`crate::cues`) command them with [`Command::Extra`](crate::voice::Command::Extra) and the
//! mixer plays every one the same way (`mixer::Mixer::extra`), so a new sound is a row here and a rule in a cue.
//!
//! Only the offline 1.02 comparison bank leaves these cues off.

use crate::data::Wave;
use crate::volumes::Lever;

/// Where an extra is heard from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Heard {
    /// Made in the cabin: heard there only, as recorded.
    Cabin,
    /// At the car: from a camera outside, at the car's side with the distance gain of `range` (min and max, m);
    /// in the car through the shell, a low-pass at `shell` Hz (`None`: as recorded).
    Car { range: (f32, f32), shell: Option<f32> },
    /// Out on the stage: the cue gives its distance gain and side. In the car it comes through the shell
    /// ([`SHELL`]) at `inside` of its level.
    World { inside: f32 },
}

/// The shell's low-pass on the stage's sounds heard in the car, Hz.
pub const SHELL: f32 = 1500.0;

/// One row of the table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Def {
    /// The file under `sounds/extras/`.
    pub file: &'static str,
    /// A loop (commanded every step, silent at gain 0) or a one-shot (played once per command).
    pub looped: bool,
    pub heard: Heard,
    /// The player's lever it is on.
    pub lever: Lever,
}

macro_rules! extras {
    ($($(#[$doc:meta])* $name:ident: $kind:ident $file:literal, $lever:ident, $heard:expr;)+) => {
        /// The extras by name.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Extra {
            $($(#[$doc])* $name),+
        }

        impl Extra {
            pub const ALL: &'static [Extra] = &[$(Extra::$name),+];

            /// The extra's row.
            pub fn def(self) -> Def {
                match self {
                    $(Extra::$name => Def {
                        file: concat!($file, ".wav"),
                        looped: extras!(@looped $kind),
                        heard: $heard,
                        lever: Lever::$lever,
                    }),+
                }
            }

            pub(crate) fn bytes(self) -> &'static [u8] {
                match self {
                    $(Extra::$name => include_bytes!(concat!("../sounds/extras/", $file, ".wav"))),+
                }
            }
        }
    };
    (@looped Loop) => { true };
    (@looped Shot) => { false };
}

extras! {
    /// The cockpit rattling on a rough road (`cues::cabin`).
    CabinRattle: Loop "cabin_rattle", Knocks, Heard::Cabin;
    /// The air around the cabin at speed (`cues::weather`).
    CabinWind: Loop "cabin_wind", Surroundings, Heard::Cabin;
    /// Rain falling on the stage, heard outside the car (`cues::weather`; in the car `world::cabin_rain` plays).
    OutsideRain: Loop "outside_rain", Surroundings, Heard::World { inside: 0.0 };
    /// The woods' birds and air, where the roadside is wooded (`cues::weather`).
    Forest: Loop "forest", Surroundings, Heard::World { inside: 0.25 };
    /// Spectators along the road (`cues::crowd`).
    Spectators: Loop "spectators", Surroundings, Heard::World { inside: 0.5 };
    /// A wheel on its rim on tarmac (`cues::damage`).
    RimTarmac: Loop "rim_tarmac", Knocks, Heard::Car { range: (3.0, 60.0), shell: Some(2500.0) };
    /// Knocks of a damaged panel (`cues::damage`).
    LoosePanel1: Shot "loose_panel1", Knocks, Heard::Car { range: (2.0, 30.0), shell: None };
    LoosePanel2: Shot "loose_panel2", Knocks, Heard::Car { range: (2.0, 30.0), shell: None };
    LoosePanel3: Shot "loose_panel3", Knocks, Heard::Car { range: (2.0, 30.0), shell: None };
    LoosePanel4: Shot "loose_panel4", Knocks, Heard::Car { range: (2.0, 30.0), shell: None };
    LoosePanel5: Shot "loose_panel5", Knocks, Heard::Car { range: (2.0, 30.0), shell: None };
    LoosePanel6: Shot "loose_panel6", Knocks, Heard::Car { range: (2.0, 30.0), shell: None };
    /// The radiator fan at a standstill (`cues::car`).
    CoolingFan: Loop "cooling_fan", Engine, Heard::Car { range: (2.0, 20.0), shell: Some(600.0) };
    /// The brakes squealing at low speed (`cues::car`).
    BrakeSqueal: Loop "brake_squeal", Road, Heard::Car { range: (3.0, 40.0), shell: Some(3000.0) };
    /// The handbrake lever pulled (`cues::car`).
    Handbrake: Shot "handbrake", Gears, Heard::Cabin;
    /// A side or rear window hit, and a window cracking (`cues::damage`).
    GlassHit: Shot "glass_hit", Knocks, Heard::Car { range: (2.0, 20.0), shell: None };
    GlassCrack: Shot "glass_crack", Knocks, Heard::Car { range: (2.0, 30.0), shell: None };
    /// Thunder in heavy rain (`cues::weather`).
    Thunder: Shot "thunder", Surroundings, Heard::World { inside: 0.6 };
    /// A marshal's whistle, a photographer's shutter, a fan's air horn and cowbells (`cues::crowd`).
    Whistle: Shot "whistle", Surroundings, Heard::World { inside: 0.4 };
    Shutter: Shot "shutter", Surroundings, Heard::World { inside: 0.15 };
    AirHorn: Shot "air_horn", Surroundings, Heard::World { inside: 0.5 };
    Cowbells: Shot "cowbells", Surroundings, Heard::World { inside: 0.4 };
    /// A tyre bursting (`cues::damage`).
    Puncture: Shot "puncture", Knocks, Heard::Car { range: (3.0, 60.0), shell: Some(2500.0) };
    /// A dog box and a synchro box refusing a gear, the first hit of each and the last ones as the lever lets go
    /// (`crate::grind`).
    GrindDog: Loop "grind_dog", Gears, Heard::Car { range: (2.0, 30.0), shell: Some(5000.0) };
    GrindSynchro: Loop "grind_synchro", Gears, Heard::Car { range: (2.0, 30.0), shell: Some(5000.0) };
    BiteDog1: Shot "bite_dog1", Gears, Heard::Car { range: (2.0, 30.0), shell: Some(5000.0) };
    BiteDog2: Shot "bite_dog2", Gears, Heard::Car { range: (2.0, 30.0), shell: Some(5000.0) };
    BiteSynchro1: Shot "bite_synchro1", Gears, Heard::Car { range: (2.0, 30.0), shell: Some(5000.0) };
    BiteSynchro2: Shot "bite_synchro2", Gears, Heard::Car { range: (2.0, 30.0), shell: Some(5000.0) };
    BiteSynchro3: Shot "bite_synchro3", Gears, Heard::Car { range: (2.0, 30.0), shell: Some(5000.0) };
    BiteSynchro4: Shot "bite_synchro4", Gears, Heard::Car { range: (2.0, 30.0), shell: Some(5000.0) };
    EaseDog: Shot "ease_dog", Gears, Heard::Car { range: (2.0, 30.0), shell: Some(5000.0) };
    EaseSynchro: Shot "ease_synchro", Gears, Heard::Car { range: (2.0, 30.0), shell: Some(5000.0) };
}

/// Every extra's recording, decoded (our set's bank, `data::CarBank::extras`).
pub fn bank() -> Result<Vec<(Extra, Wave)>, String> {
    Extra::ALL
        .iter()
        .map(|&e| Wave::decode(e.bytes()).map(|w| (e, w)).map_err(|err| format!("{}: {err}", e.def().file)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row's file decodes, is not silent and is credited (`sounds/CREDITS.md`), and no file under
    /// `sounds/extras/` is left without a row.
    #[test]
    fn every_extra_has_its_file_and_its_credit() {
        let credits = include_str!("../sounds/CREDITS.md");
        let bank = bank().unwrap();
        assert_eq!(bank.len(), Extra::ALL.len());
        for (extra, wave) in &bank {
            let file = extra.def().file;
            assert!(wave.samples.iter().any(|s| s.abs() > 100.0), "{file} is silent");
            assert!(credits.contains(&format!("extras/{file}")), "{file} has no line in sounds/CREDITS.md");
        }
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("sounds/extras");
        let mut on_disk: Vec<String> =
            std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        on_disk.sort();
        let mut rows: Vec<&str> = Extra::ALL.iter().map(|e| e.def().file).collect();
        rows.sort();
        assert_eq!(on_disk, rows);
    }

    /// The loops are long enough to loop without a rhythm and sit in a level band (-30 to -12 dBFS RMS); the
    /// one-shots are short enough to be events and peak above -12 dBFS, none clipping.
    #[test]
    fn loops_and_shots_have_their_lengths_and_levels() {
        let db = |x: f32| 20.0 * (x / 32768.0).max(1e-9).log10();
        for (extra, wave) in bank().unwrap() {
            let seconds = wave.samples.len() as f32 / wave.rate as f32;
            let peak = db(wave.samples.iter().fold(0.0f32, |m, s| m.max(s.abs())));
            let rms = db((wave.samples.iter().map(|s| s * s).sum::<f32>() / wave.samples.len() as f32).sqrt());
            let file = extra.def().file;
            assert!(peak < -0.5, "{file}: peak {peak:.1} dBFS");
            if extra.def().looped {
                assert!(seconds >= 2.5 && (-30.0..-12.0).contains(&rms), "{file}: {seconds} s, RMS {rms:.1} dBFS");
            } else {
                assert!(seconds <= 8.0 && peak > -12.0, "{file}: {seconds} s, peak {peak:.1} dBFS");
            }
        }
    }
}
