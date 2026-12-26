//! Physics profiles (`--physics`): NGP 7's, or our physical car. The NGP-based experimental profiles were
//! retired 2026-12-22; the `ngp-frozen` tag's build still runs them.

use rbr_recording::physics::{retired, PHYSICAL, PHYSICAL_CLASSIC};
use rerbr_tyre_model::catalogue::{own_kind, Set};

/// Which car a run steps: NGP's faithful car (the port, in the booted world), or our physical car
/// (`rerbr-car-physics`, stepped against the world through the contract; slice 4, headless stage runs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarKind {
    Ngp,
    Physical,
}

/// The physics a run steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    /// `--physics`'s name for it.
    pub name: &'static str,
    /// The physical car's engine model (`rbr_engine::model`): `ngp` is NGP's torque formula, unused there.
    pub engine: &'static str,
    /// Which car the profile steps ([`CarKind`]).
    pub car: CarKind,
    /// The physical car's set of tyres (unused by NGP's car).
    pub tyres: Set,
}

impl Profile {
    /// NGP 7's physics, as the original steps it: nothing replaced (the default).
    pub const NGP: Profile = Profile { name: "ngp", engine: "ngp", car: CarKind::Ngp, tyres: Set::Pro };
    /// Our physical car (`rerbr-car-physics`) on the booted stage's world: the stage, timing and progress are
    /// the booted world's, the car is built from the chosen pack car's spec core (the surface's variant and
    /// default setup, the catalogue tyres, the `realistic` engine) and stepped at the physics step against
    /// `StageWorld` through the contract. NGP's car stays parked at the start in the booted world, never
    /// stepped (no contact between the cars exists yet: contract item 5).
    pub const PHYSICAL: Profile =
        Profile { name: PHYSICAL, engine: "realistic", car: CarKind::Physical, tyres: Set::Pro };
    /// The same car on the Classic tyres: a profile, so that its records and replays are its own.
    pub const PHYSICAL_CLASSIC: Profile = Profile { name: PHYSICAL_CLASSIC, tyres: Set::Classic, ..Profile::PHYSICAL };
    /// The profiles `--physics` takes.
    pub const ALL: [Profile; 3] = [Profile::NGP, Profile::PHYSICAL, Profile::PHYSICAL_CLASSIC];

    /// The profile `name` names.
    pub fn named(name: &str) -> Option<Profile> {
        Profile::ALL.into_iter().find(|p| p.name == name)
    }

    /// The refusal for a retired profile's name (`rbr_recording::physics::retired`).
    pub fn retired_refusal(name: &str) -> String {
        format!(
            "--physics {name}: the experimental profiles were retired; use --physics physical, or the ngp-frozen build to run {name}"
        )
    }

    /// Whether `name` names a retired profile, aliases included ([`retired`]).
    pub fn is_retired(name: &str) -> bool {
        retired(name).is_some()
    }

    /// Whether it steps our physical car.
    pub fn is_physical(self) -> bool {
        self.car == CarKind::Physical
    }

    /// The tyre a run on it loads for the game's tyre `kind`: on our physical car the kind its set's type goes by
    /// ([`own_kind`]), so NGP's wet gravel tyre (5) is the Pro set's soft one (4).
    pub fn tyre_kind(self, kind: u32) -> u32 {
        if self.is_physical() {
            own_kind(self.tyres, kind)
        } else {
            kind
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
    fn the_profiles_are_ngp_and_physical() {
        assert_eq!(Profile::named("ngp"), Some(Profile::NGP));
        assert_eq!(Profile::default(), Profile::NGP);
        assert_eq!(Profile::named("experimental"), None);
        assert_eq!(Profile::named("realistic"), None);
        let physical = Profile::named("physical").unwrap();
        assert!(physical.is_physical() && physical != Profile::NGP);
        assert_eq!((physical.name, physical.engine, physical.tyres), ("physical", "realistic", Set::Pro));
        let classic = Profile::named("physical-classic").unwrap();
        assert!(classic.is_physical() && classic.tyres == Set::Classic && classic.engine == physical.engine);
        assert!(!Profile::NGP.is_physical());
        for name in [
            "experimental",
            "experimental-engine",
            "ngp-brush",
            "ngp-path",
            "experimental-path-full",
            "ngp-path-full",
            "experimental-brush",
            "experimental-path",
        ] {
            assert!(Profile::is_retired(name), "{name}");
            assert!(Profile::retired_refusal(name).contains("ngp-frozen"), "{name}");
        }
    }

    #[test]
    fn the_physical_car_runs_its_set_s_tyres() {
        assert_eq!((0..=6).map(|kind| Profile::PHYSICAL.tyre_kind(kind)).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 4, 6]);
        let classic = (0..=6).map(|kind| Profile::PHYSICAL_CLASSIC.tyre_kind(kind));
        assert_eq!(classic.collect::<Vec<_>>(), [0, 0, 2, 3, 3, 3, 6]);
        assert_eq!((0..=6).map(|kind| Profile::NGP.tyre_kind(kind)).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 6]);
    }
}
