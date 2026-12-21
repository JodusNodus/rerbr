//! Settings offers NGP 7 and ReRBR's physical car. The NGP-based experimental profiles remain available
//! for comparisons via an unsaved `rerbr --physics NAME` override. Recordings keep their original profile.

use egui::Ui;

use crate::catalog::Car;
use crate::kit;
use crate::pages::Choice;
use crate::theme::WARN;

/// The physics every drive runs (`[launcher] physics`): the Settings page's car model.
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
    /// ReRBR experimental physics: our physical car (`rerbr-car-physics`) in place of NGP's
    /// (`notes/physical-car.md` "Live drive"): every car (a retail slot car's spec from NGP's archive), the player's clutch help and automatic gears;
    /// times, records, ghosts and replays kept per version.
    Physical,
}

/// Where each experimental switch is explained.
const DOCS: &str = "https://github.com/JodusNodus/rerbr/blob/main/";
const PHYSICS_PAGE: &str = "docs/experimental-physics.md";
const FFB_PAGE: &str = "docs/force-feedback.md";

const PHYSICAL_HELP: &str = "ReRBR simulates the tyres, suspension, drivetrain and damage of every car. \
                             Times, ghosts, replays and championships are kept separately from NGP.";
const NGP_HELP: &str = "Original NGP 7.4.778 physics. Requires NGP data for the car.";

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
    /// circuit, school and championship): every profile but the physical car needs the car's NGP data, which a spec
    /// car with no `ngp` namespace has none of.
    pub fn refusal(self, car: &Car) -> Option<&'static str> {
        (self != PhysicsProfile::Physical && car.no_ngp)
            .then_some("This car has no NGP data. Choose Experimental (Physical) in Settings.")
    }

    /// Whether a drive of `car` on it reads NGP's `physics.rbz` (`--ngp-physics`): every profile but the physical car,
    /// and the physical car on a retail slot car, whose physics folder is in the archive (the catalog offers a slot
    /// only where the archive has it).
    pub fn reads_ngp_archive(self, car: &Car) -> bool {
        self != PhysicsProfile::Physical || matches!(car.physics, crate::catalog::Physics::Archive)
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
            PhysicsProfile::Experimental => "ReRBR on NGP",
            PhysicsProfile::ExperimentalEngine => "experimental engine only",
            PhysicsProfile::NgpBrush => "experimental tyre only",
            PhysicsProfile::NgpPath => "NGP 7 with hub force path",
            PhysicsProfile::ExperimentalPathFull => "experimental with full hub force path",
            PhysicsProfile::NgpPathFull => "NGP 7 with full hub force path",
            PhysicsProfile::Physical => "Experimental (Physical)",
        }
    }
}

/// Keep the saved choice separate from an explicit session override.
pub fn settings_section(
    ui: &mut Ui,
    physics: &mut PhysicsProfile,
    session: Option<PhysicsProfile>,
    ffb: &mut rbr_input::ffb::Options,
) {
    if kit::group_label(ui, "Physics", Some("Compare models")) {
        crate::crash::open(format!("{DOCS}{PHYSICS_PAGE}").as_ref());
    }
    kit::panel(ui, |rows| {
        rows.row("Car model", |ui| {
            kit::segmented(
                ui,
                "physics",
                physics,
                &[(PhysicsProfile::Ngp, "NGP 7"), (PhysicsProfile::Physical, PhysicsProfile::Physical.label())],
            );
        });
        // A hand-edited file can also name a developer profile.
        match *physics {
            PhysicsProfile::Ngp => rows.hint(NGP_HELP),
            PhysicsProfile::Physical => rows.hint(PHYSICAL_HELP),
            other => rows.hint(&format!("Developer profile selected in settings — {}", other.label())),
        }
    });
    if let Some(session) = session {
        kit::status_dot(ui, WARN, &format!("Session override — {} (--physics {})", session.label(), session.name()));
    }
    if !session.unwrap_or(*physics).keeps_championship() {
        kit::hint(ui, "This profile keeps separate records. Championships and saved school results are unavailable.");
    }
    ui.add_space(12.0);
    kit::group_label(ui, "Experimental force feedback", None);
    kit::panel(ui, |rows| {
        experiment(rows, "Force feedback", "From the tyres", &mut ffb.tyres, FFB_HELP, FFB_PAGE);
        experiment(
            rows,
            "Force feedback",
            "Road texture (with From the tyres, or on the physical car)",
            &mut ffb.surface,
            SURFACE_HELP,
            FFB_PAGE,
        );
    });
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

    /// Session overrides keep the profile names used by the standalone.
    #[test]
    fn session_flags_identify_the_exact_profile() {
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
        assert_eq!(PhysicsProfile::from_flag("brush"), None);
        assert_eq!(PhysicsProfile::parse("experimental-brush"), Some(PhysicsProfile::Experimental));
        assert_eq!(PhysicsProfile::parse("experimental-path"), Some(PhysicsProfile::Experimental));
        let car = Car { group: Some("Rally 2".into()), year: Some(2019), ..Car::default() };
        let args = ["--physics", "ngp-brush", "--car-group", "Rally 2", "--car-year", "2019"];
        assert_eq!(PhysicsProfile::NgpBrush.args(&car), args.map(String::from));
    }
}
