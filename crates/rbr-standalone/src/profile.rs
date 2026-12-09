//! Physics profiles (`--physics`): NGP 7's, or ReRBR experimental physics (built on NGP 7), each naming the model of
//! every system ReRBR can replace. A new system is one more field, set in each profile.

use rbr_physics::wheel::layout::ForcePath;
use rbr_tyre::Tuning;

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
    };
    /// ReRBR experimental physics, built on NGP 7 (the launcher's Settings > Experimental): its engine model, the aero
    /// fitted on the real cars (`wings+downforce`), four-wheel-drive cars that lose 17 % from the engine's whole
    /// torque to the road, the low end of the 2017-21 World Rally Cars' 17-20 % (`notes/engine-model.md`, "Wheel
    /// power"; user 2026-11-11), and the brush tyre. Gravel's level is fitted with the profile's aero
    /// (`notes/tyre-model.md`, "Gravel's level by axis and by depth").
    pub const EXPERIMENTAL: Profile = Profile {
        name: "experimental",
        engine: "realistic",
        tyre: "brush",
        tyre_tuning: Tuning::MODEL,
        aero: "wings+downforce",
        drive_loss: Some(17),
        force_path: ForcePath::Strut,
    };
    /// The experimental physics without the brush tyre: NGP's tyre under the engine, aero and drivetrain. A dev
    /// profile (the engine's comparisons); the launcher does not offer it.
    pub const EXPERIMENTAL_ENGINE: Profile =
        Profile { name: "experimental-engine", tyre: "ngp", ..Profile::EXPERIMENTAL };
    /// NGP 7's physics with the brush tyre alone, a dev profile: NGP's engine, aero and drivetrain, so gravel's level
    /// is not the one fitted with the experimental aero.
    pub const NGP_BRUSH: Profile = Profile { name: "ngp-brush", tyre: "brush", ..Profile::NGP };
    /// The experimental physics with the hub's own force path, the pack's wheel rate kept, a dev profile (the force path's
    /// comparisons): `rerbr --physics experimental-path`, not in the launcher's Settings.
    pub const EXPERIMENTAL_PATH: Profile =
        Profile { name: "experimental-path", force_path: ForcePath::RatePreserving, ..Profile::EXPERIMENTAL };
    /// NGP 7's physics with the hub's own force path alone, the pack's wheel rate kept, a dev profile: it isolates the path
    /// from the engine and the tyre.
    pub const NGP_PATH: Profile = Profile { name: "ngp-path", force_path: ForcePath::RatePreserving, ..Profile::NGP };
    /// The same two with the full path: the pack's springs act on the travel as they are, so the wheel is `|path|²` softer.
    pub const EXPERIMENTAL_PATH_FULL: Profile =
        Profile { name: "experimental-path-full", force_path: ForcePath::Full, ..Profile::EXPERIMENTAL };
    pub const NGP_PATH_FULL: Profile = Profile { name: "ngp-path-full", force_path: ForcePath::Full, ..Profile::NGP };
    /// The profiles `--physics` takes.
    pub const ALL: [Profile; 8] = [
        Profile::NGP,
        Profile::EXPERIMENTAL,
        Profile::EXPERIMENTAL_ENGINE,
        Profile::NGP_BRUSH,
        Profile::EXPERIMENTAL_PATH,
        Profile::NGP_PATH,
        Profile::EXPERIMENTAL_PATH_FULL,
        Profile::NGP_PATH_FULL,
    ];

    /// The profile `name` names; `experimental-brush`, the engine and the tyre before they were one profile, names
    /// `experimental` (old replays carry it).
    pub fn named(name: &str) -> Option<Profile> {
        let name = if name == rbr_recording::physics::RETIRED_BRUSH { Profile::EXPERIMENTAL.name } else { name };
        Profile::ALL.into_iter().find(|p| p.name == name)
    }

    /// Whether it is NGP 7's.
    pub fn is_ngp(self) -> bool {
        self == Profile::NGP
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
        assert_eq!(Profile::named("experimental-brush"), Some(experimental), "the retired name");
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
    }
}
