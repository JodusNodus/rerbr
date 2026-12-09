//! The physics the launcher drives with (Settings page, Experimental): NGP 7's, or ReRBR's experimental physics over it
//! (its engine and brush tyre together, one switch; `rbr-standalone --physics`); `rerbr --physics NAME` drives one
//! for a session, unsaved, the engine alone and the tyre alone among them.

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
    /// drivetrain loss, and the brush tyre (`rbr_tyre`) (`rbr_standalone`'s `Profile::EXPERIMENTAL`).
    Experimental,
    /// The same without the tyre: a dev profile, `rerbr --physics` only.
    ExperimentalEngine,
    /// NGP 7's with the brush tyre alone: a dev profile, `rerbr --physics` only.
    NgpBrush,
    /// The experimental physics with the hub's own force path (`rbr_standalone`'s `Profile::EXPERIMENTAL_PATH`): a dev
    /// profile, `rerbr --physics` or `[launcher] physics = experimental-path`.
    ExperimentalPath,
    /// NGP 7's with the hub's own force path alone: a dev profile, as above (`ngp-path`).
    NgpPath,
    /// The same two with the full path (the pack's springs act on the travel as they are): dev profiles.
    ExperimentalPathFull,
    NgpPathFull,
}

/// Where each experimental switch is explained.
const DOCS: &str = "https://github.com/JodusNodus/rerbr/blob/main/docs/";
const PHYSICS_PAGE: &str = "experimental-physics.md";
const FFB_PAGE: &str = "force-feedback.md";

/// What the experimental physics keeps apart or leaves unsaved, shown beside the choice while it is picked.
pub const NO_RECORDS: &str = "Experimental: times, stage records, personal bests and ghosts are kept apart under its version; championships and the rally school are NGP's only.";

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

    /// Whether a run on it keeps championship results: NGP 7's only, while ReRBR's is experimental (a user decision).
    /// Its times, stage records, personal bests and ghosts are kept per version (`rbr_recording::physics`).
    pub fn keeps_championship(self) -> bool {
        self == PhysicsProfile::Ngp
    }

    /// The physics a run on it steps now, with its version (`rbr_recording::physics`): what times and ghosts are kept
    /// under.
    pub fn id(self) -> rbr_recording::physics::PhysicsId {
        rbr_recording::physics::PhysicsId::current(self.name()).expect("every profile has a version")
    }

    /// The profile with the suspension force path on (the rate-preserving one) or as it is: NGP 7's and the experimental
    /// take their `-path` profile; any other, a dev profile, stays.
    pub fn with_force_path(self, on: bool) -> Self {
        match (on, self) {
            (true, PhysicsProfile::Ngp) => PhysicsProfile::NgpPath,
            (true, PhysicsProfile::Experimental) => PhysicsProfile::ExperimentalPath,
            _ => self,
        }
    }

    /// `rerbr --physics NAME`'s profile.
    pub fn from_flag(name: &str) -> Option<Self> {
        Self::parse(name)
    }
}

impl Choice for PhysicsProfile {
    const ALL: &[Self] = &[
        PhysicsProfile::Ngp,
        PhysicsProfile::Experimental,
        PhysicsProfile::ExperimentalEngine,
        PhysicsProfile::NgpBrush,
        PhysicsProfile::ExperimentalPath,
        PhysicsProfile::NgpPath,
        PhysicsProfile::ExperimentalPathFull,
        PhysicsProfile::NgpPathFull,
    ];
    /// `experimental-brush`, the engine and the tyre before they were one profile, is `experimental`.
    fn parse(text: &str) -> Option<Self> {
        let text = if text == rbr_recording::physics::RETIRED_BRUSH { "experimental" } else { text };
        Self::ALL.iter().copied().find(|choice| choice.name() == text)
    }
    fn name(self) -> &'static str {
        match self {
            PhysicsProfile::Ngp => "ngp",
            PhysicsProfile::Experimental => "experimental",
            PhysicsProfile::ExperimentalEngine => "experimental-engine",
            PhysicsProfile::NgpBrush => "ngp-brush",
            PhysicsProfile::ExperimentalPath => "experimental-path",
            PhysicsProfile::NgpPath => "ngp-path",
            PhysicsProfile::ExperimentalPathFull => "experimental-path-full",
            PhysicsProfile::NgpPathFull => "ngp-path-full",
        }
    }
    fn label(self) -> &'static str {
        match self {
            PhysicsProfile::Ngp => "NGP 7 (original)",
            PhysicsProfile::Experimental => "ReRBR experimental",
            PhysicsProfile::ExperimentalEngine => "experimental engine only",
            PhysicsProfile::NgpBrush => "experimental tyre only",
            PhysicsProfile::ExperimentalPath => "experimental with hub force path",
            PhysicsProfile::NgpPath => "NGP 7 with hub force path",
            PhysicsProfile::ExperimentalPathFull => "experimental with full hub force path",
            PhysicsProfile::NgpPathFull => "NGP 7 with full hub force path",
        }
    }
}

/// The Settings page's Experimental group: a switch each for the force feedback from the tyres (`[ffb] tyres`), the
/// car's own levers in it (`[ffb] levers`), the road's texture added to it (`[ffb] surface`), and the experimental
/// physics (engine, aero, drivetrain and brush tyre in one), each with its help and a link to its page; the session's
/// `rerbr --physics` when it overrides the switch, and while the experimental physics drives what it keeps apart.
pub fn experimental_section(
    ui: &mut Ui,
    physics: &mut PhysicsProfile,
    force_path: &mut bool,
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
            "Car's own steering levers (with From the tyres)",
            &mut ffb.levers,
            LEVERS_HELP,
            FFB_PAGE,
        );
        experiment(
            rows,
            "Force feedback",
            "Road texture (with From the tyres)",
            &mut ffb.surface,
            SURFACE_HELP,
            FFB_PAGE,
        );
        experiment(
            rows,
            "Physics",
            "ReRBR's engine, aero, drivetrain and brush tyre",
            &mut experimental,
            PHYSICS_HELP,
            PHYSICS_PAGE,
        );
        // Switching it on or off sets the profile; a dev profile a settings file named stays while the switch is on.
        if experimental != (*physics != PhysicsProfile::Ngp) {
            *physics = if experimental { PhysicsProfile::Experimental } else { PhysicsProfile::Ngp };
        }
        experiment(
            rows,
            "Physics",
            "Suspension force path (experimental)",
            force_path,
            FORCE_PATH_HELP,
            PHYSICS_PAGE,
        );
    });
    ui.add_space(6.0);
    if let Some(session) = session {
        kit::hint(ui, &format!("This session: {} (rerbr --physics {})", session.label(), session.name()));
    }
    if session.unwrap_or_else(|| physics.with_force_path(*force_path)) != PhysicsProfile::Ngp {
        kit::status_dot(ui, WARN, NO_RECORDS);
    }
}

/// A switch row of the group: `label` over its `hint`, the switch `on` (with `help` on hover) and, left of it,
/// "What is this?" linking to the docs page `page`.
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
                            NGP 7's. Its times, stage records and ghosts are kept apart under its version.";
const FORCE_PATH_HELP: &str = "A trial: the tyre force loads the springs along the wheel's real path through the \
                               suspension's links, not along the strut as NGP 7's does, with each pack's own spring \
                               rates kept. Cars roll about a fifth less and sit a little lower. On its own it is NGP 7's \
                               physics with this; with the switch above, ReRBR's. Kept apart as the experimental is.";
const FFB_HELP: &str = "The wheel's force from the front tyres' grip, as Assetto Corsa EVO's, mapped straight: it \
                        goes light as the front lets go. Off: NGP's force and curve. Records are kept either way; the \
                        sensitivity may want a new value.";
const LEVERS_HELP: &str = "A trial, with From the tyres: each front wheel's lever is its own from the car's steering \
                           geometry, moving with the suspension and the steering angle, in place of a fixed 25 mm. \
                           Near straight ahead most cars feel the same; Rally2, S2000 and kit cars are about a quarter \
                           heavier, and every car goes lighter at big steering angles, about half at full lock.";
const SURFACE_HELP: &str = "A trial, with From the tyres: adds the road's texture from the physics, the bumps the \
                            front wheels ride over: rough on gravel and grass, smooth on tarmac and snow, so it also \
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
            assert_eq!(profile.keeps_championship(), profile == PhysicsProfile::Ngp);
            assert_eq!(profile.id().profile, profile.name());
        }
        assert_eq!(PhysicsProfile::from_flag("brush"), None);
        assert_eq!(PhysicsProfile::parse("experimental-brush"), Some(PhysicsProfile::Experimental));
        let car = Car { group: Some("Rally 2".into()), year: Some(2019), ..Car::default() };
        let args = ["--physics", "ngp-brush", "--car-group", "Rally 2", "--car-year", "2019"];
        assert_eq!(PhysicsProfile::NgpBrush.args(&car), args.map(String::from));
    }
}
