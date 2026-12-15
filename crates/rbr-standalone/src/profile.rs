//! Physics profiles (`--physics`): NGP 7's, or ReRBR experimental physics (built on NGP 7), each naming the model of
//! every system ReRBR can replace. A new system is one more field, set in each profile.

use rbr_physics::wheel::layout::ForcePath;
use rbr_tyre::Tuning;

/// Which car a run steps: NGP's faithful car (the port, in the booted world), or our physical car
/// (`rerbr-car-physics`, stepped against the world through the contract; slice 4, headless stage runs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarKind {
    Ngp,
    Physical,
}

/// The model of each system a run steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Profile {
    /// `--physics`'s name for it.
    pub name: &'static str,
    /// The engine model (`rbr_engine::model`): `ngp` is NGP's torque formula.
    pub engine: &'static str,
    /// The tyre model (`rbr_tyre::model`): `ngp` is NGP's sliding model of the contact patch.
    pub tyre: &'static str,
    /// `--tyre-tuning`: the brush's experimental tuning (`rbr_tyre::Tuning`), the model's in every profile.
    pub tyre_tuning: Tuning,
    /// The aero model (`rbr_physics::step::models::Models::set_aero`): `ngp` is NGP's downforce and drag; `--aero` sets another:
    /// `yaw` takes the front downforce and the drag with the car's sideslip, `wings` adds the drag of the downforce
    /// devices, `downforce` halves the file's downforce, and their sums joined by `+`.
    pub aero: &'static str,
    /// The four-wheel-drive cars' drivetrain loss, percent (`rbr_physics::step::models::Models::set_four_wheel_drive_loss`): `None` is
    /// the car file's `DriveTrainLoss_NGP` (12).
    pub drive_loss: Option<u32>,
    /// The strut's force path (`rbr_physics::step::models::Models::set_force_path`): NGP's splits the tyre force along the
    /// strut's axis; the others along the hub's own path, with the pack's wheel rate kept or not (`notes/physics.md`,
    /// "Force path").
    pub force_path: ForcePath,
    /// Which car the profile steps ([`CarKind`]); the model names above are the NGP car's for `Ngp` and the
    /// physical car's own engine and tyre for `Physical`.
    pub car: CarKind,
}

impl Profile {
    /// NGP 7's physics, as the original steps it: nothing replaced (the default).
    pub const NGP: Profile = Profile {
        name: "ngp",
        engine: "ngp",
        tyre: "ngp",
        tyre_tuning: Tuning::MODEL,
        aero: "ngp",
        drive_loss: None,
        force_path: ForcePath::Strut,
        car: CarKind::Ngp,
    };
    /// ReRBR experimental physics, built on NGP 7 (the launcher's Settings > Experimental): its engine model, the aero
    /// fitted on the real cars (`wings+downforce`), four-wheel-drive cars that lose 17 % from the engine's whole
    /// torque to the road, the low end of the 2017-21 World Rally Cars' 17-20 % (`notes/engine-model.md`, "Wheel
    /// power"; user 2026-11-11), the brush tyre, and the hub's own force path with the pack's wheel rate kept
    /// (`notes/physics.md`, "Force path"; user 2026-12-10). Gravel's level is fitted with the profile's aero
    /// (`notes/tyre-model.md`, "Gravel's level by axis and by depth").
    pub const EXPERIMENTAL: Profile = Profile {
        name: "experimental",
        engine: "realistic",
        tyre: "brush",
        tyre_tuning: Tuning::MODEL,
        aero: "wings+downforce",
        drive_loss: Some(17),
        force_path: ForcePath::RatePreserving,
        car: CarKind::Ngp,
    };
    /// The experimental physics without the brush tyre: NGP's tyre under the engine, aero and drivetrain. A dev
    /// profile (the engine's comparisons); the launcher does not offer it.
    pub const EXPERIMENTAL_ENGINE: Profile =
        Profile { name: "experimental-engine", tyre: "ngp", ..Profile::EXPERIMENTAL };
    /// NGP 7's physics with the brush tyre alone, a dev profile: NGP's engine, aero and drivetrain, so gravel's level
    /// is not the one fitted with the experimental aero.
    pub const NGP_BRUSH: Profile = Profile { name: "ngp-brush", tyre: "brush", ..Profile::NGP };
    /// NGP 7's physics with the hub's own force path alone, the pack's wheel rate kept, a dev profile: it isolates the path
    /// from the engine and the tyre.
    pub const NGP_PATH: Profile = Profile { name: "ngp-path", force_path: ForcePath::RatePreserving, ..Profile::NGP };
    /// The experimental and NGP 7's with the full path in place of the rate-preserving one, dev profiles: the pack's
    /// springs act on the travel as they are, so the wheel is `|path|²` softer.
    pub const EXPERIMENTAL_PATH_FULL: Profile =
        Profile { name: "experimental-path-full", force_path: ForcePath::Full, ..Profile::EXPERIMENTAL };
    pub const NGP_PATH_FULL: Profile = Profile { name: "ngp-path-full", force_path: ForcePath::Full, ..Profile::NGP };
    /// Our physical car (`rerbr-car-physics`) on the booted stage's world, a dev profile for headless
    /// `--autopilot` stage runs (slice 4): the stage, timing and progress are the booted world's, the car is
    /// built from the chosen pack car's spec core (the surface's variant and default setup, the calibrated
    /// brush tyres, the `realistic` engine) and stepped at the physics step against `StageWorld` through the
    /// contract. NGP's car stays parked at the start in the booted world, never stepped (no contact between
    /// the cars exists yet: contract item 5). Not fitted into NGP's car (`fit_physics` refuses it); `--live`,
    /// recordings and replays refuse it in `args`.
    pub const PHYSICAL: Profile =
        Profile { name: "physical", engine: "realistic", tyre: "brush", car: CarKind::Physical, ..Profile::NGP };
    /// The profiles `--physics` takes.
    pub const ALL: [Profile; 8] = [
        Profile::NGP,
        Profile::EXPERIMENTAL,
        Profile::EXPERIMENTAL_ENGINE,
        Profile::NGP_BRUSH,
        Profile::NGP_PATH,
        Profile::EXPERIMENTAL_PATH_FULL,
        Profile::NGP_PATH_FULL,
        Profile::PHYSICAL,
    ];

    /// The profile `name` names; a retired name (`rbr_recording::physics::retired`) names `experimental` (old replays
    /// carry it).
    pub fn named(name: &str) -> Option<Profile> {
        let name = rbr_recording::physics::retired(name).unwrap_or(name);
        Profile::ALL.into_iter().find(|p| p.name == name)
    }

    /// Whether it is NGP 7's.
    pub fn is_ngp(self) -> bool {
        self == Profile::NGP
    }

    /// Whether it steps our physical car.
    pub fn is_physical(self) -> bool {
        self.car == CarKind::Physical
    }

    /// The tyre a run on it loads for the game's tyre `kind`: the brush has a dry and a wet tarmac tyre and no damp
    /// one (user 2026-12-13, `notes/tyre-model.md`), so NGP's damp tarmac tyre (1) is the dry one (0).
    pub fn tyre_kind(self, kind: u32) -> u32 {
        match (self.tyre, kind) {
            ("brush", 1) => 0,
            _ => kind,
        }
    }
}

impl Default for Profile {
    fn default() -> Profile {
        Profile::NGP
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profiles_name_each_system_s_model() {
        assert_eq!(Profile::named("ngp"), Some(Profile::NGP));
        assert!(Profile::default().is_ngp());
        let experimental = Profile::named("experimental").unwrap();
        assert!(!experimental.is_ngp());
        assert!(rbr_engine::NAMES.contains(&experimental.engine) && experimental.engine != "ngp");
        assert!(rbr_tyre::NAMES.contains(&experimental.tyre) && experimental.tyre != "ngp", "the tyre is in it");
        assert!(rbr_physics::step::car_body::AERO_NAMES.contains(&experimental.aero) && experimental.aero != "ngp");
        assert_eq!((Profile::NGP.drive_loss, experimental.drive_loss), (None, Some(17)));
        assert_eq!(experimental.force_path, ForcePath::RatePreserving, "the force path is in it");
        assert_eq!(Profile::named("experimental-brush"), Some(experimental), "a retired name");
        assert_eq!(Profile::named("experimental-path"), Some(experimental), "a retired name");
        let engine = Profile::named("experimental-engine").unwrap();
        assert_eq!(engine, Profile { name: engine.name, tyre: "ngp", ..experimental }, "the tyre alone differs");
        let ngp_brush = Profile::named("ngp-brush").unwrap();
        assert!(!ngp_brush.is_ngp());
        assert_eq!(
            ngp_brush,
            Profile { name: ngp_brush.name, tyre: experimental.tyre, ..Profile::NGP },
            "the tyre alone"
        );
        assert_eq!(Profile::named("realistic"), None);
        let physical = Profile::named("physical").unwrap();
        assert!(physical.is_physical() && !physical.is_ngp());
        assert_eq!(
            physical,
            Profile { name: "physical", engine: "realistic", tyre: "brush", car: CarKind::Physical, ..Profile::NGP }
        );
        assert!(!experimental.is_physical() && !ngp_brush.is_physical());
    }

    #[test]
    fn the_brush_runs_the_dry_tarmac_tyre_for_the_damp_one() {
        for profile in Profile::ALL {
            let damp = if profile.tyre == "brush" { 0 } else { 1 };
            assert_eq!((0..=6).map(|kind| profile.tyre_kind(kind)).collect::<Vec<_>>(), [0, damp, 2, 3, 4, 5, 6]);
        }
    }
}
