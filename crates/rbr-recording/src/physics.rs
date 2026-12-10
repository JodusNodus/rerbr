//! A run's physics (ours): the `--physics` profile it stepped and the version of that profile's models, so times and
//! ghosts of different physics are never ranked together. NGP 7's version is NGP's own. Each ReRBR profile has its own
//! number, raised whenever a change moves the car differently; `rbr-standalone` pins a drive of each to its number.

/// Every `--physics` profile and its version now. `experimental` is ReRBR's physics: its engine, its tyre and the hub's own
/// force path (`notes/physics.md`) together (0.3.0); the dev profiles take parts of it: `experimental-engine` without the
/// tyre, `ngp-brush` the tyre alone, `ngp-path` the force path alone, and the `-full` two the full path.
pub const VERSIONS: [(&str, &str); 7] = [
    ("ngp", NGP_VERSION),
    ("experimental", "0.3.0"),
    ("experimental-engine", "0.2.0"),
    ("ngp-brush", "0.1.0"),
    ("ngp-path", "0.2.0"),
    ("experimental-path-full", "0.1.0"),
    ("ngp-path-full", "0.1.0"),
];

/// The profile `--physics` named before `experimental` took the tyre as well: the engine and the tyre (0.1.0 was its
/// last version), now `experimental`. Its old times and replays still read.
pub const RETIRED_BRUSH: &str = "experimental-brush";

/// The profile `--physics` named before `experimental` took the force path as well (0.2.0 was its last version), now
/// `experimental`. Its old times and replays still read.
pub const RETIRED_PATH: &str = "experimental-path";

/// The profile a retired name is now: `experimental` for both; `None` for any other name.
pub fn retired(name: &str) -> Option<&'static str> {
    [RETIRED_BRUSH, RETIRED_PATH].contains(&name).then_some("experimental")
}

/// The only NGP read (`notes/ngp.md`).
pub const NGP_VERSION: &str = "7.4.778";

/// The version of a ReRBR profile's run recorded before the profiles had numbers.
pub const UNVERSIONED: &str = "unversioned";

/// The physics a run stepped: its profile (`ngp`, `experimental`, `experimental-engine`, `ngp-brush`) and version.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PhysicsId {
    pub profile: String,
    pub version: String,
}

impl PhysicsId {
    /// The physics a run on profile `profile` steps now; `None` for a name no profile has.
    pub fn current(profile: &str) -> Option<PhysicsId> {
        let profile = retired(profile).unwrap_or(profile);
        let (profile, version) = VERSIONS.iter().find(|(name, _)| *name == profile)?;
        Some(PhysicsId { profile: (*profile).to_owned(), version: (*version).to_owned() })
    }

    /// The physics of a run on `profile` recorded before the profiles had numbers: NGP's is NGP's version (it never
    /// changes), a ReRBR profile's is [`UNVERSIONED`].
    pub fn unversioned(profile: &str) -> Option<PhysicsId> {
        let current = PhysicsId::current(profile)?;
        Some(match current.profile.as_str() {
            "ngp" => current,
            _ => PhysicsId { profile: profile.to_owned(), version: UNVERSIONED.to_owned() },
        })
    }

    /// Reads [`PhysicsId::text`]'s `profile@version`.
    pub fn parse(text: &str) -> Option<PhysicsId> {
        let (profile, version) = text.split_once('@')?;
        let valid = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c));
        (valid(profile) && valid(version))
            .then(|| PhysicsId { profile: profile.to_owned(), version: version.to_owned() })
    }

    /// `profile@version`, as files keep it (`experimental@0.2.1`).
    pub fn text(&self) -> String {
        format!("{}@{}", self.profile, self.version)
    }

    /// Whether it is NGP's: the physics whose records are the game's own files; every other keeps its own
    /// (`rbr_formats::saves::SaveDir::physics`).
    pub fn is_ngp(&self) -> bool {
        self.profile == "ngp"
    }

    /// The player's name for it: `NGP 7.4.778`, `ReRBR 0.3.0`, `ReRBR engine 0.2.0`,
    /// `NGP 7.4.778 with ReRBR tyre 0.1.0`; an unversioned one says "before versioning". An `experimental` of 0.1.0
    /// or before versioning was the engine alone.
    pub fn label(&self) -> String {
        let version = match self.version.as_str() {
            UNVERSIONED => "before versioning".to_owned(),
            version => version.to_owned(),
        };
        match self.profile.as_str() {
            "ngp" => format!("NGP {version}"),
            "experimental" if matches!(self.version.as_str(), "0.1.0" | UNVERSIONED) => {
                format!("ReRBR engine {version}")
            }
            "experimental" => format!("ReRBR {version}"),
            "experimental-engine" => format!("ReRBR engine {version}"),
            RETIRED_BRUSH => format!("ReRBR engine and tyre {version}"),
            "ngp-brush" => format!("NGP {NGP_VERSION} with ReRBR tyre {version}"),
            RETIRED_PATH => format!("ReRBR with hub force path {version}"),
            "ngp-path" => format!("NGP {NGP_VERSION} with ReRBR hub force path {version}"),
            "experimental-path-full" => format!("ReRBR with full hub force path {version}"),
            "ngp-path-full" => format!("NGP {NGP_VERSION} with ReRBR full hub force path {version}"),
            other => format!("{other} {version}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_profile_has_a_version_written_and_read_back() {
        for (profile, version) in VERSIONS {
            let id = PhysicsId::current(profile).unwrap();
            assert_eq!(id.version, version);
            assert_eq!(PhysicsId::parse(&id.text()), Some(id.clone()));
        }
        assert_eq!(PhysicsId::current("brush"), None);
        assert_eq!(PhysicsId::current("ngp").unwrap().text(), "ngp@7.4.778");
        assert_eq!(PhysicsId::current("ngp").unwrap().label(), "NGP 7.4.778");
        for bad in ["", "ngp", "@1", "ngp@", "ngp@7 4", "a@b@c"] {
            assert_eq!(PhysicsId::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_run_from_before_the_versions_keeps_ngp_and_marks_rerbr() {
        assert_eq!(PhysicsId::unversioned("ngp"), PhysicsId::current("ngp"));
        let old = PhysicsId::unversioned("experimental-brush").unwrap();
        assert_eq!(old.text(), "experimental-brush@unversioned");
        assert_eq!(old.label(), "ReRBR engine and tyre before versioning");
        assert_ne!(Some(old), PhysicsId::current("experimental-brush"));
        // The retired name reads as the combined physics now; its runs from before keep theirs.
        assert_eq!(PhysicsId::current("experimental-brush"), PhysicsId::current("experimental"));
        assert_eq!(PhysicsId::parse("experimental-brush@0.1.0").unwrap().label(), "ReRBR engine and tyre 0.1.0");
        assert_eq!(PhysicsId::current("experimental-path"), PhysicsId::current("experimental"));
        assert_eq!(PhysicsId::parse("experimental-path@0.2.0").unwrap().label(), "ReRBR with hub force path 0.2.0");
        assert_eq!(PhysicsId::current("experimental").unwrap().label(), "ReRBR 0.3.0");
        assert_eq!(PhysicsId::current("experimental-engine").unwrap().label(), "ReRBR engine 0.2.0");
        assert!(PhysicsId::current("ngp").unwrap().is_ngp() && !PhysicsId::current("ngp-brush").unwrap().is_ngp());
    }
}
