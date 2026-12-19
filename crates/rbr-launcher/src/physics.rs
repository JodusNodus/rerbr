//! The physics the launcher drives with (Settings page, Experimental): NGP 7's, or ReRBR's experimental physics over it
//! (its engine, brush tyre and suspension force path together, one switch; `rbr-standalone --physics`);
//! `rerbr --physics NAME` drives one for a session, unsaved, the dev profiles with a part alone among them. Behind
//! `RBR_PHYSICAL=1` the same switch drives ReRBR experimental physics, our physical car (`rbr-standalone --physics
//! physical`), in place of that, whose times, records, ghosts and replays are kept under its own version.

use egui::Ui;

use crate::catalog::Car;
use crate::kit;
use crate::pages::Choice;
use crate::theme::WARN;

/// The physics every drive runs (`[launcher] physics`): the Settings page's experimental physics switch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PhysicsProfile {
    /// NGP 7's, as the original drives.
    #[default]
    Ngp,
    /// ReRBR experimental physics, built on NGP 7: its engine model (`rbr_engine`), aero and four-wheel-drive
    /// drivetrain loss, the brush tyre (`rbr_tyre`) and the hub's own force path (`rbr_standalone`'s
    /// `Profile::EXPERIMENTAL`).
    Experimental,
    /// The same without the tyre: a dev profile, `rerbr --physics` only.
    ExperimentalEngine,
    /// NGP 7's with the brush tyre alone: a dev profile, `rerbr --physics` only.
    NgpBrush,
    /// NGP 7's with the hub's own force path alone: a dev profile, `rerbr --physics` only (`ngp-path`).
    NgpPath,
    /// The experimental and NGP 7's with the full path (the pack's springs act on the travel as they are): dev profiles.
    ExperimentalPathFull,
    NgpPathFull,
    /// ReRBR experimental physics behind `RBR_PHYSICAL=1`: our physical car (`rerbr-car-physics`) in place of NGP's
    /// (`notes/physical-car.md` "Live drive"): pack and spec cars only, the player's clutch help and automatic gears;
    /// times, records, ghosts and replays kept per version.
    Physical,
}

/// Where each experimental switch is explained.
const DOCS: &str = "https://github.com/JodusNodus/rerbr/blob/main/";
const PHYSICS_PAGE: &str = "docs/experimental-physics.md";
const FFB_PAGE: &str = "docs/force-feedback.md";

/// What the experimental physics keeps apart or leaves unsaved, shown beside the choice while it is picked.
pub const NO_RECORDS: &str = "Experimental: times, stage records, personal bests and ghosts are kept apart under its version; championships and the rally school are NGP's.";
/// What the physical car drives and keeps, shown beside the choice while it is picked.
pub const PHYSICAL_PREVIEW: &str = "ReRBR experimental physics: quick rallies, circuits, the rally school and championships in a pack or spec car, with the Car setup page's setup; times, stage records, personal bests, ghosts, replays and its own championships are kept apart under its version.";

impl PhysicsProfile {
    /// `rbr-standalone`'s arguments for it on `car`: none for NGP 7's, so its command lines stay as they were; else
    /// the profile and the car's group and year where the catalog has them.
    pub fn args(self, car: &Car) -> Vec<String> {
        if self == PhysicsProfile::Ngp {
            return Vec::new();
        }
        let group = car.group.iter().flat_map(|g| ["--car-group".to_owned(), g.clone()]);
        let year = car.year.iter().flat_map(|y| ["--car-year".to_owned(), y.to_string()]);
        ["--physics".to_owned(), self.name().to_owned()].into_iter().chain(group).chain(year).collect()
    }

    /// Whether a run on it keeps championship results: NGP 7's and the physical car's, which keeps its seasons under its
    /// own line ([`PhysicsProfile::season_physics`]); the experimental physics' stays NGP-only (a user decision). Its
    /// times, stage records, personal bests and ghosts are kept per version (`rbr_recording::physics`).
    pub fn keeps_championship(self) -> bool {
        matches!(self, PhysicsProfile::Ngp | PhysicsProfile::Physical)
    }

    /// The physics line a season started on this profile runs on (`rbr_season::event::Event::physics`): the physical
    /// car's line for it, NGP's for every other profile (the others keep no season of their own, so a season built on
    /// them is NGP's).
    pub fn season_physics(self) -> rbr_recording::physics::PhysicsId {
        match self {
            PhysicsProfile::Physical => self.id().line(),
            _ => rbr_season::event::ngp_physics(),
        }
    }

    /// The physics a run on it steps now, with its version (`rbr_recording::physics`): what times and ghosts are kept
    /// under.
    pub fn id(self) -> rbr_recording::physics::PhysicsId {
        rbr_recording::physics::PhysicsId::current(self.name()).expect("every profile has a version")
    }

    /// The tyre a drive on it runs for the game's tyre `kind`, as `rbr-standalone`'s `Profile::tyre_kind`: the brush
    /// tyre has a dry and a wet tarmac tyre and no damp one, so the damp tarmac tyre (1) is the dry one (0).
    pub fn tyre_kind(self, kind: u32) -> u32 {
        use PhysicsProfile::{Experimental, ExperimentalPathFull, NgpBrush, Physical};
        match (self, kind) {
            (Experimental | NgpBrush | ExperimentalPathFull | Physical, 1) => 0,
            _ => kind,
        }
    }

    /// Why this profile cannot drive `car`, as `rbr-standalone --live` would refuse it (in every mode: quick rally,
    /// circuit, school and championship): the physical car does not drive a retail slot car, and every other profile
    /// needs the car's NGP data, which a spec car with no `ngp` namespace has none of.
    pub fn refusal(self, car: &Car) -> Option<&'static str> {
        match self {
            PhysicsProfile::Physical => matches!(car.physics, crate::catalog::Physics::Archive)
                .then_some("ReRBR experimental physics needs a pack car (RSF or added), not a retail slot car"),
            _ => car.no_ngp.then_some("This car has no NGP data: it drives on ReRBR experimental physics only"),
        }
    }

    /// `rerbr --physics NAME`'s profile.
    pub fn from_flag(name: &str) -> Option<Self> {
        Self::parse(name)
    }
}

/// Whether the experimental switch drives the physical car rather than the experimental physics over NGP: not for the
/// public yet, so it stays behind `RBR_PHYSICAL=1` (the tests drive it without).
pub fn physical_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(test) || *ON.get_or_init(|| std::env::var("RBR_PHYSICAL").is_ok_and(|v| !matches!(v.as_str(), "" | "0")))
}

impl PhysicsProfile {
    /// The profile a drive runs for this choice: the experimental switch's, the physical car where `physical`
    /// ([`physical_enabled`]) and the experimental physics over NGP without, whichever of the two a settings file or
    /// `rerbr --physics` names; every other profile as it is.
    pub fn offered(self, physical: bool) -> Self {
        match self {
            PhysicsProfile::Experimental | PhysicsProfile::Physical if physical => PhysicsProfile::Physical,
            PhysicsProfile::Experimental | PhysicsProfile::Physical => PhysicsProfile::Experimental,
            other => other,
        }
    }
}

impl Choice for PhysicsProfile {
    const ALL: &[Self] = &[
        PhysicsProfile::Ngp,
        PhysicsProfile::Experimental,
        PhysicsProfile::ExperimentalEngine,
        PhysicsProfile::NgpBrush,
        PhysicsProfile::NgpPath,
        PhysicsProfile::ExperimentalPathFull,
        PhysicsProfile::NgpPathFull,
        PhysicsProfile::Physical,
    ];
    /// A retired name (`experimental-brush`, `experimental-path`: parts before they joined it) is `experimental`.
    fn parse(text: &str) -> Option<Self> {
        let text = rbr_recording::physics::retired(text).unwrap_or(text);
        Self::ALL.iter().copied().find(|choice| choice.name() == text)
    }
    fn name(self) -> &'static str {
        match self {
            PhysicsProfile::Ngp => "ngp",
            PhysicsProfile::Experimental => "experimental",
            PhysicsProfile::ExperimentalEngine => "experimental-engine",
            PhysicsProfile::NgpBrush => "ngp-brush",
            PhysicsProfile::NgpPath => "ngp-path",
            PhysicsProfile::ExperimentalPathFull => "experimental-path-full",
            PhysicsProfile::NgpPathFull => "ngp-path-full",
            PhysicsProfile::Physical => "physical",
        }
    }
    fn label(self) -> &'static str {
        match self {
            PhysicsProfile::Ngp => "NGP 7 (original)",
            PhysicsProfile::Experimental => "ReRBR experimental",
            PhysicsProfile::ExperimentalEngine => "experimental engine only",
            PhysicsProfile::NgpBrush => "experimental tyre only",
            PhysicsProfile::NgpPath => "NGP 7 with hub force path",
            PhysicsProfile::ExperimentalPathFull => "experimental with full hub force path",
            PhysicsProfile::NgpPathFull => "NGP 7 with full hub force path",
            PhysicsProfile::Physical => "ReRBR experimental physics",
        }
    }
}

/// The Settings page's Experimental group: a switch each for the force feedback from the tyres (`[ffb] tyres`), the
/// road's texture added to it (`[ffb] surface`), and the experimental physics (engine, aero, drivetrain, brush tyre
/// and force path in one over NGP; the physical car in NGP's place behind `RBR_PHYSICAL=1`), each with its help and a
/// link to its page; the session's `rerbr --physics` when it overrides the switch, and while a physics but NGP's
/// drives what it keeps apart.
pub fn experimental_section(
    ui: &mut Ui,
    physics: &mut PhysicsProfile,
    session: Option<PhysicsProfile>,
    ffb: &mut rbr_input::ffb::Options,
) {
    kit::group_label(ui, "Experimental", None);
    kit::panel(ui, |rows| {
        let mut experimental = *physics != PhysicsProfile::Ngp;
        experiment(rows, "Force feedback", "From the tyres", &mut ffb.tyres, FFB_HELP, FFB_PAGE);
        experiment(
            rows,
            "Force feedback",
            "Road texture (with From the tyres, or on the physical car)",
            &mut ffb.surface,
            SURFACE_HELP,
            FFB_PAGE,
        );
        let (hint, help) = if physical_enabled() {
            ("ReRBR experimental physics", PHYSICAL_HELP)
        } else {
            ("ReRBR's engine, aero, drivetrain, brush tyre and suspension", PHYSICS_HELP)
        };
        experiment(rows, "Physics", hint, &mut experimental, help, PHYSICS_PAGE);
        // Switching it sets the profile (saved as `experimental` either way); a dev profile a settings file named
        // stays while the switch is on.
        if experimental != (*physics != PhysicsProfile::Ngp) {
            *physics = if experimental { PhysicsProfile::Experimental } else { PhysicsProfile::Ngp };
        }
    });
    ui.add_space(6.0);
    if let Some(session) = session {
        kit::hint(ui, &format!("This session: {} (rerbr --physics {})", session.label(), session.name()));
    }
    match session.unwrap_or(*physics).offered(physical_enabled()) {
        PhysicsProfile::Ngp => {}
        PhysicsProfile::Physical => kit::status_dot(ui, WARN, PHYSICAL_PREVIEW),
        _ => kit::status_dot(ui, WARN, NO_RECORDS),
    }
}

/// A switch row of the group: `label` over its `hint`, the switch `on` (with `help` on hover) and, left of it,
/// "What is this?" linking to the repository page `page`.
fn experiment(rows: &mut kit::Rows, label: &str, hint: &str, on: &mut bool, help: &str, page: &str) {
    rows.full(|ui| {
        kit::label_over(ui, label, hint, crate::theme::TEXT_3, 150.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            kit::switch(ui, on).on_hover_text(help);
            ui.add_space(8.0);
            let url = format!("{DOCS}{page}");
            if kit::link(ui, "What is this?").on_hover_text(&url).clicked() {
                crate::crash::open(url.as_ref());
            }
        });
    });
}

const PHYSICS_HELP: &str = "ReRBR's engine model, aero, four-wheel-drive drivetrain loss and brush tyre, in place of \
                            NGP 7's, and the tyre force loading the springs along the wheel's real path through the \
                            suspension, not along the strut (cars roll about a fifth less). Its times, stage records \
                            and ghosts are kept apart under its version.";
const PHYSICAL_HELP: &str = "ReRBR's own car physics in place of NGP 7's, built from the car's data: its own tyres, \
                             suspension, engine and damage. Pack and spec cars only, not the retail slot cars. Your \
                             times, stage records, personal bests, ghosts and replays are kept on their own line, \
                             apart from NGP's.";
const FFB_HELP: &str = "The wheel's force from the front tyres' grip, as Assetto Corsa EVO's, mapped straight: it \
                        goes light as the front lets go. Each front wheel's lever is the car's own from its steering \
                        geometry, moving with the suspension and the steering angle, so it goes lighter at big \
                        steering angles. Off: NGP's force and curve. The physical car's force is always this, switch \
                        on or off. Records are kept either way; the sensitivity may want a new value.";
const SURFACE_HELP: &str = "A trial, with From the tyres (the physical car's own, without it): adds the road's \
                            texture from the physics, the bumps the front wheels ride over: rough on gravel and grass, smooth on tarmac and snow, so it also \
                            tells when a wheel leaves the road. Capped so a rock kicks without slamming the wheel.";

#[cfg(test)]
mod tests {
    use super::PhysicsProfile;
    use crate::catalog::Car;
    use crate::pages::Choice;

    /// Each switch pair is one profile, saved and passed by its name.
    #[test]
    fn the_switches_name_a_profile() {
        for profile in PhysicsProfile::ALL.iter().copied() {
            assert_eq!(PhysicsProfile::from_flag(profile.name()), Some(profile));
            assert_eq!(PhysicsProfile::parse(profile.name()), Some(profile));
            assert_eq!(profile.keeps_championship(), matches!(profile, PhysicsProfile::Ngp | PhysicsProfile::Physical));
            assert_eq!(profile.id().profile, profile.name());
            assert_eq!([0, 2, 3, 4, 5, 6].map(|kind| profile.tyre_kind(kind)), [0, 2, 3, 4, 5, 6]);
        }
        // The brush has no damp tarmac tyre: the dry one.
        assert_eq!(PhysicsProfile::Experimental.tyre_kind(1), 0);
        assert_eq!(PhysicsProfile::Ngp.tyre_kind(1), 1);
        assert_eq!(PhysicsProfile::ExperimentalEngine.tyre_kind(1), 1);
        // The experimental switch drives the physical car behind `RBR_PHYSICAL`, the experimental physics without;
        // the dev profiles are theirs either way.
        for profile in PhysicsProfile::ALL.iter().copied() {
            let (on, off) = match profile {
                PhysicsProfile::Experimental | PhysicsProfile::Physical => {
                    (PhysicsProfile::Physical, PhysicsProfile::Experimental)
                }
                other => (other, other),
            };
            assert_eq!((profile.offered(true), profile.offered(false)), (on, off), "{profile:?}");
        }
        assert_eq!(PhysicsProfile::from_flag("brush"), None);
        assert_eq!(PhysicsProfile::parse("experimental-brush"), Some(PhysicsProfile::Experimental));
        assert_eq!(PhysicsProfile::parse("experimental-path"), Some(PhysicsProfile::Experimental));
        let car = Car { group: Some("Rally 2".into()), year: Some(2019), ..Car::default() };
        let args = ["--physics", "ngp-brush", "--car-group", "Rally 2", "--car-year", "2019"];
        assert_eq!(PhysicsProfile::NgpBrush.args(&car), args.map(String::from));
    }
}
