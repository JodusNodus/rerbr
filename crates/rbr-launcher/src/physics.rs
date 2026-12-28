//! Settings offers NGP 7 and ReRBR's physical car. The NGP-based experimental profiles were retired
//! 2026-12-22 (the `ngp-frozen` build runs them): a saved choice naming one reads as the physical car,
//! and `rerbr --physics NAME` refuses it. Recordings keep their original profile.

use egui::Ui;

use crate::catalog::Car;
use crate::kit;
use crate::pages::Choice;
use crate::settings::TyreSet;
use crate::theme::WARN;

/// The physics every drive runs (`[launcher] physics`): the Settings page's car model.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PhysicsProfile {
    /// NGP 7's, as the original drives.
    #[default]
    Ngp,
    /// Our physical car (`rerbr-car-physics`) in place of NGP's
    /// (`notes/physical-car.md` "Live drive"): every car (a retail slot car's spec from NGP's archive), the player's clutch help and automatic gears;
    /// times, records, ghosts and replays kept per version.
    Physical,
    /// The physical car on the Classic tyres ([`TyreSet`]): a profile of its own to `rbr-standalone`, so its times,
    /// records, ghosts, replays and championships are apart. Not a choice in Settings: the tyre set's
    /// ([`PhysicsProfile::with_tyres`]).
    PhysicalClassic,
}

/// Where each experimental switch is explained.
const DOCS: &str = "https://github.com/JodusNodus/rerbr/blob/main/";
const PHYSICS_PAGE: &str = "docs/experimental-physics.md";
const FFB_PAGE: &str = "docs/force-feedback.md";
const PARTS_PAGE: &str = "docs/force-feedback.md#trials-on-the-physical-car";

const PHYSICAL_HELP: &str = "ReRBR simulates the tyres, suspension, drivetrain and damage of every car. \
                             Times, ghosts, replays and championships are kept separately from NGP.";
const NGP_HELP: &str = "Original NGP 7.4.778 physics. Requires NGP data for the car.";
const SUGGESTION: &str =
    "This car is built for Experimental (Physical), not NGP. Give it a try! You can switch back in Settings.";
/// What NGP 7 is, for a player without it.
const NGP_WHAT: &str = "Another car model: Richard Burns Rally's physics mod, version 7.4.778.";

impl PhysicsProfile {
    /// Whether it is our physical car, on either set of tyres.
    pub fn is_physical(self) -> bool {
        self != PhysicsProfile::Ngp
    }

    /// The physical car's set of tyres.
    pub fn tyres(self) -> TyreSet {
        match self {
            PhysicsProfile::PhysicalClassic => TyreSet::Classic,
            _ => TyreSet::Pro,
        }
    }

    /// It on the tyres of `set`; NGP has its own.
    pub fn with_tyres(self, set: TyreSet) -> Self {
        match (self, set) {
            (PhysicsProfile::Ngp, _) => self,
            (_, TyreSet::Pro) => PhysicsProfile::Physical,
            (_, TyreSet::Classic) => PhysicsProfile::PhysicalClassic,
        }
    }

    /// The set of tyres a season stamped `season` is driven on.
    pub fn season_tyres(season: &rbr_recording::physics::PhysicsId) -> TyreSet {
        match season.profile.as_str() {
            rbr_recording::physics::PHYSICAL_CLASSIC => TyreSet::Classic,
            _ => TyreSet::Pro,
        }
    }

    /// The physics line it drives a season stamped `season` on: its own, on the season's tyres.
    pub fn on_season(self, season: &rbr_recording::physics::PhysicsId) -> rbr_recording::physics::PhysicsId {
        self.with_tyres(Self::season_tyres(season)).season_physics()
    }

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

    /// Whether a run on it keeps championship results: all keep them, the physical car under its own line
    /// ([`PhysicsProfile::season_physics`]). Times, stage records, personal bests and ghosts are kept per
    /// version (`rbr_recording::physics`).
    pub fn keeps_championship(self) -> bool {
        matches!(self, PhysicsProfile::Ngp | PhysicsProfile::Physical | PhysicsProfile::PhysicalClassic)
    }

    /// The physics line a season started on this profile runs on (`rbr_season::event::Event::physics`): the physical
    /// car's line for it, NGP's for every other profile (the others keep no season of their own, so a season built on
    /// them is NGP's).
    pub fn season_physics(self) -> rbr_recording::physics::PhysicsId {
        if self.is_physical() {
            self.id().line()
        } else {
            rbr_season::event::ngp_physics()
        }
    }

    /// The physics a run on it steps now, with its version (`rbr_recording::physics`): what times and ghosts are kept
    /// under.
    pub fn id(self) -> rbr_recording::physics::PhysicsId {
        rbr_recording::physics::PhysicsId::current(self.name()).expect("every profile has a version")
    }

    /// The tyre a drive on it runs for the game's tyre `kind`, as `rbr-standalone`'s `Profile::tyre_kind`: the
    /// physical car's by its set (Pro has a hard and a soft gravel tyre, so the wet one (5) is the damp one (4); Classic
    /// has one compound a surface).
    pub fn tyre_kind(self, kind: u32) -> u32 {
        if self.is_physical() {
            rerbr_tyre_model::catalogue::own_kind(self.tyres(), kind)
        } else {
            kind
        }
    }

    /// The name of the tyre a drive on it runs for `kind`: the physical car's are compounds (`data/tyres`).
    pub fn tyre_label(self, kind: u32) -> &'static str {
        match (self, self.tyre_kind(kind)) {
            (PhysicsProfile::Physical, 0) => "Tarmac medium",
            (PhysicsProfile::Physical, 1) => "Tarmac soft",
            (PhysicsProfile::Physical, 3) => "Gravel hard",
            (PhysicsProfile::Physical, 4) => "Gravel soft",
            (PhysicsProfile::PhysicalClassic, 0) => "Tarmac",
            (PhysicsProfile::PhysicalClassic, 3) => "Gravel",
            (_, kind) => crate::catalog::tyre_label(kind),
        }
    }

    /// Why this profile cannot drive `car`, as `rbr-standalone --live` would refuse it (in every mode: quick rally,
    /// circuit, school and championship): every profile but the physical car needs the car's NGP data, which a spec
    /// car with no `ngp` namespace has none of.
    pub fn refusal(self, car: &Car) -> Option<&'static str> {
        (!self.is_physical() && car.no_ngp)
            .then_some("This car has no NGP data. Choose Experimental (Physical) in Settings.")
    }

    /// Whether to tell the player that `car` is made for our own physics: a ReRBR pack's car about to drive on NGP.
    pub fn suggests_ours(self, car: &Car) -> bool {
        self == PhysicsProfile::Ngp && car.pack_version.is_some()
    }

    /// Whether a drive of `car` on it reads NGP's `physics.rbz` (`--ngp-physics`): every profile but the physical car,
    /// and the physical car on a retail slot car, whose physics folder is in the archive (the catalog offers a slot
    /// only where the archive has it).
    pub fn reads_ngp_archive(self, car: &Car) -> bool {
        !self.is_physical() || matches!(car.physics, crate::catalog::Physics::Archive)
    }

    /// `rerbr --physics NAME`'s profile: `ngp` or `physical` only (a retired name is refused by the caller,
    /// naming the `ngp-frozen` build).
    pub fn from_flag(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|choice| choice.name() == name)
    }
}

impl Choice for PhysicsProfile {
    const ALL: &[Self] = &[PhysicsProfile::Ngp, PhysicsProfile::Physical];
    /// A saved choice naming a retired experimental profile (aliases included) reads as the physical car.
    fn parse(text: &str) -> Option<Self> {
        if rbr_recording::physics::is_retired(text) {
            return Some(PhysicsProfile::Physical);
        }
        Self::ALL.iter().copied().find(|choice| choice.name() == text)
    }
    fn name(self) -> &'static str {
        match self {
            PhysicsProfile::Ngp => "ngp",
            PhysicsProfile::Physical => "physical",
            PhysicsProfile::PhysicalClassic => "physical-classic",
        }
    }
    fn label(self) -> &'static str {
        match self {
            PhysicsProfile::Ngp => "NGP 7 (original)",
            PhysicsProfile::Physical => "Experimental (Physical)",
            PhysicsProfile::PhysicalClassic => "Experimental (Physical), Classic tyres",
        }
    }
}

/// NGP 7's row while it can't drive: what it is, the `problem`, and its download when it can be had (`offered`). Whether
/// that was pressed.
pub fn ngp_row(rows: &mut kit::Rows, problem: &str, offered: bool) -> bool {
    rows.full(|ui| {
        kit::label_over(ui, "NGP 7 (optional)", &format!("{NGP_WHAT} {problem}"), crate::theme::TEXT_3, 170.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            offered && ui.button("Download NGP 7…").clicked()
        })
        .inner
    })
}

/// The Drive page's word on a ReRBR car about to drive on NGP ([`PhysicsProfile::suggests_ours`]). Whether to switch
/// to our own physics.
pub fn suggestion(ui: &mut Ui) -> bool {
    kit::panel(ui, |rows| {
        rows.full(|ui| {
            kit::label_over(ui, "Made for our own physics", SUGGESTION, crate::theme::TEXT_3, 80.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.button("Try it").on_hover_text(PHYSICAL_HELP).clicked()
            })
            .inner
        })
    })
}

/// The Physics group: the car model, a choice once NGP 7 can drive (no `ngp_problem`), else our own with [`ngp_row`].
/// Whether NGP's download was asked for. The saved choice stays separate from an explicit `session` override.
pub fn settings_section(
    ui: &mut Ui,
    physics: &mut PhysicsProfile,
    session: Option<PhysicsProfile>,
    ngp_problem: Option<&str>,
    offered: bool,
) -> bool {
    if kit::group_label(ui, "Physics", Some("Compare models")) {
        crate::crash::open(format!("{DOCS}{PHYSICS_PAGE}").as_ref());
    }
    let ours = PhysicsProfile::Physical;
    let download = kit::panel(ui, |rows| {
        rows.row("Car model", |ui| match ngp_problem {
            None => _ = kit::segmented(ui, "physics", physics, &[(PhysicsProfile::Ngp, "NGP 7"), (ours, ours.label())]),
            Some(_) => _ = ui.label(ours.label()),
        });
        rows.hint(if ngp_problem.is_none() && *physics == PhysicsProfile::Ngp { NGP_HELP } else { PHYSICAL_HELP });
        ngp_problem.is_some_and(|problem| ngp_row(rows, problem, offered))
    });
    if let Some(session) = session {
        kit::status_dot(ui, WARN, &format!("Session override — {} (--physics {})", session.label(), session.name()));
    }
    download
}

/// The force feedback's experiments.
pub fn ffb_section(ui: &mut Ui, ffb: &mut rbr_input::ffb::Options) {
    kit::group_label(ui, "Experimental force feedback", None);
    kit::panel(ui, |rows| {
        experiment(rows, "Force feedback", "From the tyres", &mut ffb.tyres, FFB_HELP, FFB_PAGE);
        experiment(
            rows,
            "Force feedback",
            "Road texture (with From the tyres, on NGP 7)",
            &mut ffb.surface,
            SURFACE_HELP,
            FFB_PAGE,
        );
        for ((name, help), on) in rbr_render::hud::ffb_page::PARTS.iter().zip(&mut ffb.parts) {
            experiment(rows, "Force feedback", &format!("{name} (on the physical car)"), on, help, PARTS_PAGE);
        }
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
const SURFACE_HELP: &str = "A trial, with From the tyres: adds the road's texture from NGP 7's physics, the bumps the \
                            front wheels ride over: rough on gravel and grass, smooth on tarmac and snow, so it also \
                            tells when a wheel leaves the road. Capped so a rock kicks without slamming the wheel. The \
                            physical car's force has the bumps already.";

#[cfg(test)]
mod tests {
    use super::PhysicsProfile;
    use crate::catalog::Car;
    use crate::pages::Choice;
    use crate::settings::TyreSet;

    /// Session overrides keep the profile names used by the standalone; a saved retired name reads as physical.
    #[test]
    fn session_flags_identify_the_exact_profile() {
        for profile in PhysicsProfile::ALL.iter().copied() {
            assert_eq!(PhysicsProfile::from_flag(profile.name()), Some(profile));
            assert_eq!(PhysicsProfile::parse(profile.name()), Some(profile));
            assert!(profile.keeps_championship());
            assert_eq!(profile.id().profile, profile.name());
            assert_eq!([0, 1, 2, 3, 4, 6].map(|kind| profile.tyre_kind(kind)), [0, 1, 2, 3, 4, 6]);
        }
        // The Classic tyres are the physical car's alone, and a profile only the tyre set picks.
        let classic = PhysicsProfile::Physical.with_tyres(TyreSet::Classic);
        assert_eq!((classic, classic.tyres()), (PhysicsProfile::PhysicalClassic, TyreSet::Classic));
        assert_eq!(classic.with_tyres(TyreSet::Pro), PhysicsProfile::Physical);
        assert_eq!(PhysicsProfile::Ngp.with_tyres(TyreSet::Classic), PhysicsProfile::Ngp);
        assert_eq!(PhysicsProfile::from_flag(classic.name()), None);
        assert_eq!(classic.args(&Car::default()), ["--physics", "physical-classic"].map(String::from));
        assert_eq!([0, 1, 2, 3, 4, 5, 6].map(|kind| classic.tyre_kind(kind)), [0, 0, 2, 3, 3, 3, 6]);
        assert_eq!([0, 2, 3, 6].map(|kind| classic.tyre_label(kind)), ["Tarmac", "Tarmac wet", "Gravel", "Snow"]);
        assert_ne!(classic.id().line(), PhysicsProfile::Physical.id().line());
        // The catalogue has one soft gravel tyre, and names its tyres by compound.
        assert_eq!(PhysicsProfile::Physical.tyre_kind(5), 4);
        assert_eq!(PhysicsProfile::Ngp.tyre_kind(5), 5);
        assert_eq!([1, 5].map(|kind| PhysicsProfile::Physical.tyre_label(kind)), ["Tarmac soft", "Gravel soft"]);
        assert_eq!([1, 5].map(|kind| PhysicsProfile::Ngp.tyre_label(kind)), ["Tarmac damp", "Gravel wet"]);
        assert_eq!(PhysicsProfile::from_flag("brush"), None);
        assert_eq!(PhysicsProfile::from_flag("experimental"), None);
        assert_eq!(PhysicsProfile::from_flag("ngp-brush"), None);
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
            assert_eq!(PhysicsProfile::parse(name), Some(PhysicsProfile::Physical), "{name}");
        }
        let car = Car { group: Some("Rally 2".into()), year: Some(2019), ..Car::default() };
        // Our packs' cars are made for the physical car, wherever they are driven on NGP.
        let ours = Car { pack_version: Some("1.0.0".into()), ..car.clone() };
        let suggested = PhysicsProfile::ALL.iter().map(|p| [p.suggests_ours(&car), p.suggests_ours(&ours)]);
        assert_eq!(suggested.collect::<Vec<_>>(), [[false, true], [false, false]]);
        let args = ["--physics", "physical", "--car-group", "Rally 2", "--car-year", "2019"];
        assert_eq!(PhysicsProfile::Physical.args(&car), args.map(String::from));
    }
}
