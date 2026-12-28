//! The player's volumes: a lever for each sound one tells apart by ear, in the launcher and the pause menu. Every voice is
//! on one lever ([`shot`], [`named_loop`], the extras' own rows), and all of them under the overall one. 1 is our balance,
//! which the co-driver's trim ([`CODRIVER`]) belongs to; the player sees percent.

use crate::voice::{Loop, Shot};

/// How much louder than its recordings the co-driver speaks: over the cabin of [`crate::cabin`], as loud as real onboards,
/// a pack at its own level is hard to follow. The owner's setting by ear (1.61 on the old co-driver volume).
pub const CODRIVER: f32 = 1.6;

/// The most a lever goes up to, percent, and its step.
pub const MOST: i32 = 200;
pub const STEP: i32 = 5;

/// One lever.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lever {
    Overall,
    CoDriver,
    Engine,
    Gears,
    Road,
    Knocks,
    Surroundings,
}

impl Lever {
    /// In the order they are shown and [`Volumes::parse`] takes them.
    pub const ALL: [Lever; 7] =
        [Lever::Overall, Lever::CoDriver, Lever::Engine, Lever::Gears, Lever::Road, Lever::Knocks, Lever::Surroundings];

    pub fn name(self) -> &'static str {
        match self {
            Lever::Overall => "Overall",
            Lever::CoDriver => "Co-driver",
            Lever::Engine => "Engine",
            Lever::Gears => "Gears",
            Lever::Road => "Road",
            Lever::Knocks => "Knocks and crashes",
            Lever::Surroundings => "Surroundings",
        }
    }

    /// What it turns up and down, in a line.
    pub fn covers(self) -> &'static str {
        match self {
            Lever::Overall => "Everything",
            Lever::CoDriver => "The pace notes, the countdown and the damage calls",
            Lever::Engine => {
                "The engine, the turbo and the exhaust's bangs. A car's own recordings can have its gears in them"
            }
            Lever::Gears => "The gearbox's and the final drive's whine, and the shifts",
            Lever::Road => "Gravel, stones and tyres",
            Lever::Knocks => "The suspension, the body, crashes and what is broken",
            Lever::Surroundings => "Wind, rain, people and the helicopter",
        }
    }

    /// Its key in the launcher's settings.
    pub fn key(self) -> &'static str {
        match self {
            Lever::Overall => "volume",
            Lever::CoDriver => "codriver_volume",
            Lever::Engine => "engine_volume",
            Lever::Gears => "gears_volume",
            Lever::Road => "road_volume",
            Lever::Knocks => "knocks_volume",
            Lever::Surroundings => "surroundings_volume",
        }
    }
}

/// Every lever's gain, linear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volumes([f32; Lever::ALL.len()]);

impl Default for Volumes {
    fn default() -> Volumes {
        Volumes([1.0; Lever::ALL.len()])
    }
}

impl std::ops::Index<Lever> for Volumes {
    type Output = f32;

    fn index(&self, lever: Lever) -> &f32 {
        &self.0[lever as usize]
    }
}

impl std::ops::IndexMut<Lever> for Volumes {
    fn index_mut(&mut self, lever: Lever) -> &mut f32 {
        &mut self.0[lever as usize]
    }
}

impl Volumes {
    /// `O,C,E,G,R,K,S`: a gain for each of [`Lever::ALL`] (`--volumes`).
    pub fn parse(text: &str) -> Result<Volumes, String> {
        let gains: Vec<f32> =
            text.split(',').map(str::parse).collect::<Result<_, _>>().map_err(|e| format!("{text}: {e}"))?;
        if !gains.iter().all(|v| v.is_finite() && *v >= 0.0) {
            return Err(format!("{text}: each needs 0 or more"));
        }
        gains.try_into().map(Volumes).map_err(|_| {
            format!("{text}: overall, co-driver, engine, gears, road, knocks and surroundings, seven numbers")
        })
    }

    /// As [`Volumes::parse`] takes them.
    pub fn list(&self) -> String {
        self.0.map(|v| v.to_string()).join(",")
    }

    pub fn percent(&self, lever: Lever) -> i32 {
        (self[lever] * 100.0).round() as i32
    }

    /// Sets `lever` to `percent`, kept within 0 to [`MOST`].
    pub fn set_percent(&mut self, lever: Lever, percent: i32) {
        self[lever] = percent.clamp(0, MOST) as f32 / 100.0;
    }
}

/// A one-shot's lever.
pub fn shot(shot: Shot) -> Lever {
    match shot {
        Shot::Go => Lever::CoDriver,
        Shot::BlowOff | Shot::ExhaustPop(_) | Shot::Pop(_) | Shot::Bang(_) | Shot::Fire | Shot::Ignition => {
            Lever::Engine
        }
        Shot::GearChange | Shot::DogRing(_) | Shot::DriveShaft(_) => Lever::Gears,
        Shot::Grus(_) => Lever::Road,
        Shot::Offroad(_) | Shot::Ranged(_) | Shot::Scream(_) | Shot::Squeak(_) | Shot::Bottoming(_) => Lever::Knocks,
        Shot::Bird(_)
        | Shot::BirdHit
        | Shot::WiperEngine
        | Shot::WiperUp
        | Shot::WiperDown
        | Shot::WiperWet(_)
        | Shot::WiperDry(_) => Lever::Surroundings,
    }
}

/// A named loop's lever.
pub fn named_loop(voice: Loop) -> Lever {
    match voice {
        Loop::Engine | Loop::Turbo | Loop::Cooler => Lever::Engine,
        Loop::Gearbox | Loop::Diff | Loop::Grind => Lever::Gears,
        Loop::Grass | Loop::Brush => Lever::Road,
        Loop::Slide => Lever::Knocks,
        Loop::Wind | Loop::Siren | Loop::Helicopter | Loop::WiperMotor => Lever::Surroundings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seven_gains_parse_and_print() {
        let volumes = Volumes::parse("1,0.5,1,2,0,1,1").unwrap();
        assert_eq!((volumes[Lever::CoDriver], volumes[Lever::Gears], volumes[Lever::Road]), (0.5, 2.0, 0.0));
        assert_eq!(volumes.list(), "1,0.5,1,2,0,1,1");
        for bad in ["1,1,1", "1,1,1,1,1,1,1,1", "1,x,1,1,1,1,1", "1,-1,1,1,1,1,1", "1,1,NaN,1,1,1,1", ""] {
            assert!(Volumes::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn percent_goes_there_and_back_within_its_range() {
        let mut volumes = Volumes::default();
        for percent in (0..=MOST).step_by(STEP as usize) {
            volumes.set_percent(Lever::Road, percent);
            assert_eq!(volumes.percent(Lever::Road), percent);
        }
        volumes.set_percent(Lever::Road, MOST + 5);
        assert_eq!(volumes.percent(Lever::Road), MOST);
        volumes.set_percent(Lever::Road, -5);
        assert_eq!((volumes.percent(Lever::Road), volumes.percent(Lever::Engine)), (0, 100));
    }

    #[test]
    fn the_levers_index_in_the_order_they_are_listed() {
        assert!(Lever::ALL.iter().enumerate().all(|(k, l)| *l as usize == k));
    }
}
