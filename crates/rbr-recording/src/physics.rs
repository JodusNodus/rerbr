//! A run's physics (ours): the `--physics` profile it stepped and the version of that profile's models, so times and
//! ghosts of different physics are never ranked together. NGP 7's version is NGP's own. Each ReRBR profile has its own
//! number, raised whenever a change moves the car differently.
//! Records, times and ghosts are kept per line ([`PhysicsId::line`]): a major or minor raise starts them afresh, a patch
//! keeps them. A replay runs only on its exact version ([`PhysicsId::is_current`]), since it is stepped again.
//!
//! The NGP-based experimental profiles were retired 2026-12-22: `ngp-frozen`'s build still runs them. Their names and
//! last versions stay known ([`RETIRED_VERSIONS`]) so times pages still list and label their runs, but no retired id is
//! current and a replay recorded under one is refused (it plays on the `ngp-frozen` build).

/// Every `--physics` profile and its version now: NGP 7's, and our physical car on its Pro and on its Classic tyres.
pub const VERSIONS: [(&str, &str); 3] =
    [("ngp", NGP_VERSION), (PHYSICAL, PHYSICAL_VERSION), (PHYSICAL_CLASSIC, PHYSICAL_VERSION)];

/// Our physical car, on today's rally tyres, and the same car on the Classic ones: a profile of its own, so its records,
/// ghosts, times and championships are kept apart.
pub const PHYSICAL: &str = "physical";
pub const PHYSICAL_CLASSIC: &str = "physical-classic";
const PHYSICAL_VERSION: &str = "0.1.64";

/// Whether `profile` steps our physical car, on either set of tyres.
pub fn is_physical(profile: &str) -> bool {
    matches!(profile, PHYSICAL | PHYSICAL_CLASSIC)
}

/// Experimental A/B drive. Both sessions show the gauge pressures. Only Dynamic changes the car.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressureTrial {
    Fixed,
    Dynamic,
}

impl PressureTrial {
    pub const ENV: &str = "RERBR_EXPERIMENTAL_TYRE_PRESSURE";

    pub fn name(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Dynamic => "dynamic",
        }
    }
}

/// Selected at launch so the launcher, viewer and stepping process agree for the entire session.
pub fn pressure_trial() -> Option<PressureTrial> {
    static TRIAL: std::sync::OnceLock<Option<PressureTrial>> = std::sync::OnceLock::new();
    *TRIAL.get_or_init(|| {
        let choice = std::env::var(PressureTrial::ENV).ok()?;
        [PressureTrial::Fixed, PressureTrial::Dynamic].into_iter().find(|mode| mode.name() == choice)
    })
}

/// The retired experimental profiles and their last versions (`ngp-frozen`'s build runs them).
pub const RETIRED_VERSIONS: [(&str, &str); 6] = [
    ("experimental", "0.3.2"),
    ("experimental-engine", "0.2.1"),
    ("ngp-brush", "0.1.1"),
    ("ngp-path", "0.2.0"),
    ("experimental-path-full", "0.1.2"),
    ("ngp-path-full", "0.1.0"),
];

/// The profile `--physics` named before `experimental` took the tyre as well: the engine and the tyre (0.1.0 was its
/// last version), now `experimental`. Its old times and replays still read.
pub const RETIRED_BRUSH: &str = "experimental-brush";

/// The profile `--physics` named before `experimental` took the force path as well (0.2.0 was its last version), now
/// `experimental`. Its old times and replays still read.
pub const RETIRED_PATH: &str = "experimental-path";

/// The retired profile `name` names, aliases normalized to `experimental`; `None` for any other name. A retired
/// profile is known but never current: its runs keep their labels, and a replay under one plays on the
/// `ngp-frozen` build.
pub fn retired(name: &str) -> Option<&'static str> {
    match name {
        RETIRED_BRUSH | RETIRED_PATH => Some("experimental"),
        name => RETIRED_VERSIONS.iter().find(|(profile, _)| *profile == name).map(|(profile, _)| *profile),
    }
}

/// Whether `name` names a retired profile, aliases included ([`retired`]).
pub fn is_retired(name: &str) -> bool {
    retired(name).is_some()
}

/// Whether `name` is a profile this build or a retired one knows, aliases included.
fn known(name: &str) -> bool {
    VERSIONS.iter().chain(RETIRED_VERSIONS.iter()).any(|(profile, _)| *profile == name) || retired(name).is_some()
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
    /// The physics a run on profile `profile` steps now; `None` for a name no current profile has (retired
    /// profiles included: they are known, never current).
    pub fn current(profile: &str) -> Option<PhysicsId> {
        Self::session(profile, pressure_trial())
    }

    fn session(profile: &str, trial: Option<PressureTrial>) -> Option<PhysicsId> {
        let (profile, version) = VERSIONS.iter().find(|(name, _)| *name == profile)?;
        let mut version = (*version).to_owned();
        if is_physical(profile) && trial == Some(PressureTrial::Dynamic) {
            // A non-release version has its own records line as well as its own replay id.
            version.push_str("-pressure1");
        }
        Some(PhysicsId { profile: (*profile).to_owned(), version })
    }

    /// The physics of a run on `profile` recorded before the profiles had numbers: NGP's is NGP's version (it never
    /// changes), a ReRBR profile's is [`UNVERSIONED`].
    pub fn unversioned(profile: &str) -> Option<PhysicsId> {
        known(profile).then(|| match profile {
            "ngp" => PhysicsId::current("ngp").unwrap(),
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

    /// Whether this build steps it: its profile's version now is its own. A retired profile's id never is.
    pub fn is_current(&self) -> bool {
        PhysicsId::current(&self.profile).as_ref() == Some(self)
    }

    /// Whether it was recorded under a retired profile (aliases included): it plays on the `ngp-frozen` build.
    pub fn is_retired(&self) -> bool {
        is_retired(&self.profile)
    }

    /// The major and minor of a ReRBR profile's `major.minor.patch`; `None` for NGP's (one version, kept whole) and
    /// for any other version (before versioning).
    fn major_minor(&self) -> Option<(u32, u32)> {
        let parts: Vec<u32> = self.version.split('.').map(str::parse).collect::<Result<_, _>>().ok()?;
        match parts[..] {
            [major, minor, _] if !self.is_ngp() => Some((major, minor)),
            _ => None,
        }
    }

    /// The line its records, times and ghosts are kept under: its profile with the version's patch at 0
    /// (`experimental@0.3.0` for every 0.3 release), named after the line's first release so the folders and files
    /// from before the lines keep their names. NGP's and an unversioned one are their own line.
    pub fn line(&self) -> PhysicsId {
        match self.major_minor() {
            Some((major, minor)) => PhysicsId { profile: self.profile.clone(), version: format!("{major}.{minor}.0") },
            None => self.clone(),
        }
    }

    /// The player's name for its line: `ReRBR 0.3` for every 0.3 release; NGP's and an unversioned one as
    /// [`PhysicsId::label`].
    pub fn line_label(&self) -> String {
        match self.major_minor() {
            Some((major, minor)) => PhysicsId { version: format!("{major}.{minor}"), ..self.clone() }.label(),
            None => self.label(),
        }
    }

    /// The player's name for it: `NGP 7.4.778`, `ReRBR experimental 0.1.3` (the physical car), `ReRBR on NGP 0.3.0`
    /// (the old experimental physics), `ReRBR engine 0.2.0`,
    /// `NGP 7.4.778 with ReRBR tyre 0.1.0`; an unversioned one says "before versioning". An `experimental` of 0.1.0
    /// or before versioning was the engine alone.
    pub fn label(&self) -> String {
        let version = match self.version.as_str() {
            UNVERSIONED => "before versioning".to_owned(),
            version => version.to_owned(),
        };
        match self.profile.as_str() {
            "ngp" => format!("NGP {version}"),
            "experimental" if matches!(self.version.as_str(), "0.1.0" | "0.1" | UNVERSIONED) => {
                format!("ReRBR engine {version}")
            }
            "experimental" => format!("ReRBR on NGP {version}"),
            "experimental-engine" => format!("ReRBR engine {version}"),
            RETIRED_BRUSH => format!("ReRBR engine and tyre {version}"),
            "ngp-brush" => format!("NGP {NGP_VERSION} with ReRBR tyre {version}"),
            RETIRED_PATH => format!("ReRBR with hub force path {version}"),
            "ngp-path" => format!("NGP {NGP_VERSION} with ReRBR hub force path {version}"),
            "experimental-path-full" => format!("ReRBR with full hub force path {version}"),
            "ngp-path-full" => format!("NGP {NGP_VERSION} with ReRBR full hub force path {version}"),
            PHYSICAL => format!("ReRBR experimental {version}"),
            PHYSICAL_CLASSIC => format!("ReRBR experimental {version}, Classic tyres"),
            other => format!("{other} {version}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_dynamic_physical_drive_needs_separate_records_and_replays() {
        for profile in [PHYSICAL, PHYSICAL_CLASSIC, "ngp"] {
            let normal = PhysicsId::session(profile, None).unwrap();
            assert_eq!(PhysicsId::session(profile, Some(PressureTrial::Fixed)).unwrap(), normal);
            let trial = PhysicsId::session(profile, Some(PressureTrial::Dynamic)).unwrap();
            assert_eq!(PhysicsId::parse(&trial.text()), Some(trial.clone()));
            if profile == "ngp" {
                assert_eq!(trial, normal);
            } else {
                assert_ne!(trial.line(), normal.line());
                assert_ne!(trial, normal);
            }
        }
    }

    #[test]
    fn each_profile_has_a_version_written_and_read_back() {
        for (profile, version) in VERSIONS {
            let id = PhysicsId::session(profile, None).unwrap();
            assert_eq!(id.version, version);
            assert_eq!(PhysicsId::parse(&id.text()), Some(id.clone()));
        }
        assert_eq!(PhysicsId::current("brush"), None);
        // The Classic tyres are the physical car's, on a line of their own.
        let [pro, classic] = [PHYSICAL, PHYSICAL_CLASSIC].map(|profile| PhysicsId::session(profile, None).unwrap());
        assert!(is_physical(&pro.profile) && is_physical(&classic.profile) && !is_physical("ngp"));
        assert!(pro.version == classic.version && pro.line() != classic.line());
        assert_eq!(classic.line_label(), "ReRBR experimental 0.1, Classic tyres");
        // A retired profile is known at its last version but never current.
        for (profile, version) in RETIRED_VERSIONS {
            assert_eq!(PhysicsId::current(profile), None);
            assert!(is_retired(profile));
            assert!(!PhysicsId::parse(&format!("{profile}@{version}")).unwrap().is_current());
        }
        assert!(is_retired("experimental-brush") && is_retired("experimental-path"));
        assert_eq!(retired("experimental-brush"), Some("experimental"));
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
        // A retired name's runs keep their own labels; none of them is current any more.
        assert_eq!(PhysicsId::current("experimental-brush"), None);
        assert_eq!(PhysicsId::parse("experimental-brush@0.1.0").unwrap().label(), "ReRBR engine and tyre 0.1.0");
        assert_eq!(PhysicsId::current("experimental-path"), None);
        assert_eq!(PhysicsId::parse("experimental-path@0.2.0").unwrap().label(), "ReRBR with hub force path 0.2.0");
        assert_eq!(PhysicsId::parse("experimental@0.3.2").unwrap().label(), "ReRBR on NGP 0.3.2");
        assert_eq!(PhysicsId::parse("experimental-engine@0.2.1").unwrap().label(), "ReRBR engine 0.2.1");
        assert!(PhysicsId::current("ngp").unwrap().is_ngp());
        assert!(PhysicsId::parse("ngp-brush@0.1.1").unwrap().is_retired());
        assert!(!PhysicsId::current("physical").unwrap().is_retired());
    }

    #[test]
    fn a_patch_keeps_the_line_and_only_the_exact_version_is_current() {
        let id = |text: &str| PhysicsId::parse(text).unwrap();
        let (first, patch) = (id("experimental@0.3.0"), id("experimental@0.3.1"));
        assert_eq!(patch.line(), first);
        assert_eq!(first.line(), first);
        assert_ne!(id("experimental@0.4.0").line(), first);
        assert_ne!(id("experimental@1.3.0").line(), first);
        assert_eq!(patch.line_label(), "ReRBR on NGP 0.3");
        assert_eq!(id("experimental@0.1.4").line_label(), "ReRBR engine 0.1");
        // NGP's and the unversioned are their own line.
        let ngp = PhysicsId::current("ngp").unwrap();
        assert_eq!((ngp.line(), ngp.line_label()), (ngp.clone(), "NGP 7.4.778".to_owned()));
        let old = PhysicsId::unversioned("experimental").unwrap();
        assert_eq!(old.line(), old);
        // Every current profile's version now is current; a patch of it, an older one or a retired name's is not.
        assert!(VERSIONS.iter().all(|(profile, _)| PhysicsId::current(profile).unwrap().is_current()));
        assert!(!RETIRED_VERSIONS
            .iter()
            .all(|(profile, version)| { PhysicsId::parse(&format!("{profile}@{version}")).unwrap().is_current() }));
        assert!(!patch.is_current() && !old.is_current() && !id("experimental-brush@0.1.0").is_current());
    }
}
