//! Physics profiles (`--physics`): NGP 7's, or our physical car. The NGP-based experimental profiles were
//! retired 2026-12-22; the `ngp-frozen` tag's build still runs them.

use rbr_recording::physics::retired;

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
}

impl Profile {
    /// NGP 7's physics, as the original steps it: nothing replaced (the default).
    pub const NGP: Profile = Profile { name: "ngp", engine: "ngp", car: CarKind::Ngp };
    /// Our physical car (`rerbr-car-physics`) on the booted stage's world: the stage, timing and progress are
    /// the booted world's, the car is built from the chosen pack car's spec core (the surface's variant and
    /// default setup, the catalogue tyres, the `realistic` engine) and stepped at the physics step against
    /// `StageWorld` through the contract. NGP's car stays parked at the start in the booted world, never
    /// stepped (no contact between the cars exists yet: contract item 5).
    pub const PHYSICAL: Profile = Profile { name: "physical", engine: "realistic", car: CarKind::Physical };
    /// The profiles `--physics` takes.
    pub const ALL: [Profile; 2] = [Profile::NGP, Profile::PHYSICAL];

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

    /// The tyre a run on it loads for the game's tyre `kind`: our physical car's catalogue has two gravel tyres, a hard
    /// and a soft one, so NGP's wet gravel tyre (5) is the damp one (4). Its tarmac tyre 1 is the soft compound.
    pub fn tyre_kind(self, kind: u32) -> u32 {
        match (self.is_physical(), kind) {
            (true, 5) => 4,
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
    fn the_profiles_are_ngp_and_physical() {
        assert_eq!(Profile::named("ngp"), Some(Profile::NGP));
        assert_eq!(Profile::default(), Profile::NGP);
        assert_eq!(Profile::named("experimental"), None);
        assert_eq!(Profile::named("realistic"), None);
        let physical = Profile::named("physical").unwrap();
        assert!(physical.is_physical() && physical != Profile::NGP);
        assert_eq!(physical, Profile { name: "physical", engine: "realistic", car: CarKind::Physical });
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
    fn the_physical_car_has_one_soft_gravel_tyre() {
        assert_eq!((0..=6).map(|kind| Profile::PHYSICAL.tyre_kind(kind)).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 4, 6]);
        assert_eq!((0..=6).map(|kind| Profile::NGP.tyre_kind(kind)).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 6]);
    }
}
