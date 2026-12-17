//! The car's setup figures for the setup being edited, next to the default's: what the Physical car's build makes of
//! the values (ride frequencies, roll stiffness share, CG height, stability factor, the brake split against the ideal,
//! the speed at the limiter per gear), from `rerbr_car_physics::figures`. Computed in process when the edited values
//! change, never per frame: the edited setup goes through `rbr_ngp_car::player::with_player_setup` into the spec, which
//! is built as a physical drive builds it. A failure shows its reason; nothing here panics into the page.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use egui::{RichText, Ui};
use rbr_car_spec::car::Car as Spec;
use rbr_gameplay::setup::Setup;
use rerbr_car_physics::figures::{Figures, BRAKE_DECELERATIONS_G};

use super::charts::DIFF;
use crate::catalog;
use crate::theme;

/// Where the car's spec comes from: a pack's import or a spec car's file.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Pack(PathBuf),
    Spec(PathBuf),
}

impl Source {
    /// The source of a catalogue car; none for an archive (retail slot) car, which the physical car does not drive.
    pub fn of(physics: &catalog::Physics) -> Option<Source> {
        match physics {
            catalog::Physics::Pack(path) => Some(Source::Pack(path.clone())),
            catalog::Physics::Spec(path) => Some(Source::Spec(path.clone())),
            catalog::Physics::Archive => None,
        }
    }

    fn load(&self) -> Result<Spec, String> {
        match self {
            Source::Spec(path) => rbr_ngp_car::read_car(path),
            Source::Pack(path) => {
                let pack = rbr_formats::car_pack::Pack::open(path)?;
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let files: Vec<rbr_ngp_car::PackFile> =
                    pack.files()?.into_iter().map(|(name, bytes)| rbr_ngp_car::PackFile { name, bytes }).collect();
                Ok(rbr_ngp_car::import(&name, &files).map_err(|e| format!("{}: {e}", path.display()))?.car)
            }
        }
    }
}

/// The tyre kind a drive on `surface` runs (`rbr-standalone`'s `boot::default_tyre`).
fn tyre_kind(surface: &str) -> u32 {
    match surface {
        "tarmac" => 0,
        "snow" => 6,
        _ => 4,
    }
}

/// The figures of `spec` with `setup`'s values over its default on `surface`; `None` the spec's own default.
fn compute(spec: &Spec, surface: &str, setup: Option<&Setup>) -> Result<Figures, String> {
    let run = || match setup {
        None => rerbr_car_physics::figures::of_spec(spec, surface, None, tyre_kind(surface)),
        Some(setup) => {
            let file = rbr_formats::lsp::parse(&setup.to_text()).map_err(|e| e.to_string())?;
            let root = rbr_gameplay::setup::root(&file).ok_or("the setup has no values")?;
            let with = rbr_ngp_car::player::with_player_setup(spec, surface, root)?;
            rerbr_car_physics::figures::of_spec(&with, surface, Some(rbr_ngp_car::player::PLAYER), tyre_kind(surface))
        }
    };
    catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| Err("the car could not be built".into()))
}

/// What a computation hands back.
struct Done {
    epoch: u64,
    spec: Result<Arc<Spec>, String>,
    /// The default's figures, when they were asked for.
    default: Option<Result<Figures, String>>,
    edited: (Setup, Result<Figures, String>),
}

/// The page's figures: shown only on the Physical profile, for the car and surface selected. A build and settle of the
/// car takes a moment, so it runs on a thread, the newest edited values after the one running.
#[derive(Default)]
pub struct Panel {
    /// The Physical profile is the drive's (`SetupPage::set_physical`).
    on: bool,
    source: Option<Source>,
    spec: Option<Arc<Spec>>,
    surface: &'static str,
    /// Counts the car and surface changes: a result of an earlier one is dropped.
    epoch: u64,
    default: Option<Result<Figures, String>>,
    /// The values the edited figures were computed for, and the figures.
    edited: Option<(Setup, Result<Figures, String>)>,
    pending: Option<Receiver<Done>>,
    /// How many times a figure was computed (for the tests).
    pub computed: usize,
}

impl Panel {
    pub fn shown(&self) -> bool {
        self.on && self.source.is_some()
    }

    pub fn set_on(&mut self, on: bool) {
        self.on = on;
    }

    /// Whether a computation is running.
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Points the figures at a car and surface: nothing is computed until they are shown.
    pub fn select(&mut self, source: Option<Source>, surface: &'static str) {
        if self.source != source {
            self.spec = None;
        }
        self.source = source;
        self.surface = surface;
        self.epoch += 1;
        self.default = None;
        self.edited = None;
        self.pending = None;
    }

    /// Takes in a finished computation and starts one for the edited `values` when theirs are not the figures'.
    /// Does nothing off the Physical profile.
    pub fn update(&mut self, ctx: &egui::Context, values: &Setup) {
        if !self.shown() {
            return;
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return ctx.request_repaint_after(Duration::from_millis(50)),
                Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.edited = Some((*values, Err("the figures stopped".into())));
                    return;
                }
                Ok(done) => {
                    self.pending = None;
                    if done.epoch == self.epoch {
                        match done.spec {
                            Ok(spec) => self.spec = Some(spec),
                            Err(e) => self.default = Some(Err(e)),
                        }
                        if let Some(default) = done.default {
                            self.default = Some(default);
                            self.computed += 1;
                        }
                        self.edited = Some(done.edited);
                        self.computed += 1;
                    }
                }
            }
        }
        let loaded_wrong = matches!(&self.default, Some(Err(_))) && self.spec.is_none();
        if loaded_wrong || self.edited.as_ref().is_some_and(|(v, _)| v == values) && self.default.is_some() {
            return;
        }
        let (source, surface, epoch) = (self.source.clone().unwrap(), self.surface, self.epoch);
        let (spec, want_default, values) = (self.spec.clone(), self.default.is_none(), *values);
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let spec = match spec {
                Some(spec) => Ok(spec),
                None => source.load().map(Arc::new),
            };
            let (default, edited) = match &spec {
                Ok(spec) => (
                    want_default.then(|| compute(spec, surface, None)),
                    (values, compute(spec, surface, Some(&values))),
                ),
                Err(e) => (None, (values, Err(e.clone()))),
            };
            let _ = tx.send(Done { epoch, spec, default, edited });
            ctx.request_repaint();
        });
    }

    /// The edited setup's figures, once computed.
    pub fn edited(&self) -> Option<&Result<Figures, String>> {
        self.edited.as_ref().map(|(_, f)| f)
    }

    /// The figures table, or the reason there is none.
    pub fn ui(&self, ui: &mut Ui) {
        if !self.shown() {
            return;
        }
        let title = if self.pending() { "Car figures (updating…)" } else { "Car figures" };
        ui.label(RichText::new(title).color(theme::TEXT_2))
            .on_hover_text("What the Physical car's build makes of these values, at rest on a flat road");
        let (Some(Ok(default)), Some(Ok(edited))) = (&self.default, self.edited()) else {
            let why = [self.default.as_ref(), self.edited()].into_iter().flatten().find_map(|r| r.as_ref().err());
            ui.label(
                RichText::new(format!("No figures: {}", why.map_or("computing", |e| e.as_str()))).color(theme::WARN),
            );
            return;
        };
        egui::Grid::new("setup-figures").num_columns(3).spacing([8.0, 2.0]).show(ui, |ui| {
            for row in rows(default, edited) {
                match row {
                    Row::Section(name) => {
                        ui.label(RichText::new(name).color(theme::TEXT_2));
                        ui.label("");
                        ui.label("");
                    }
                    Row::Figure { name, default, edited } => {
                        ui.label(RichText::new(name).color(theme::TEXT_LIST));
                        ui.label(RichText::new(&default).font(theme::mono(11.0)).color(theme::TEXT_2));
                        let colour = if default != edited { DIFF } else { theme::TEXT_LIST };
                        ui.label(RichText::new(edited).font(theme::mono(11.0)).color(colour));
                    }
                }
                ui.end_row();
            }
        });
    }
}

/// One line of the table.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Section(&'static str),
    Figure { name: String, default: String, edited: String },
}

/// The table's lines: each figure as shown for the default and the edited setup (equal strings are not a difference).
pub fn rows(default: &Figures, edited: &Figures) -> Vec<Row> {
    let mut rows = vec![Row::Section("Springs and body")];
    let mut figure = |name: &str, f: &dyn Fn(&Figures) -> String| {
        rows.push(Row::Figure { name: name.to_owned(), default: f(default), edited: f(edited) })
    };
    figure("Ride frequency, front", &|f| format!("{:.2} Hz", f.axles[0].ride_frequency));
    figure("Ride frequency, rear", &|f| format!("{:.2} Hz", f.axles[1].ride_frequency));
    figure("Roll stiffness, front", &|f| format!("{:.1} %", 100.0 * f.front_roll_share));
    figure("CG height", &|f| format!("{:.0} mm", 1000.0 * f.cg_height));
    figure("Stability factor", &|f| format!("{:.2}", f.static_stability_factor));
    rows.push(Row::Section("Brake front share"));
    let mut figure = |name: String, f: &dyn Fn(&Figures) -> String| {
        rows.push(Row::Figure { name, default: f(default), edited: f(edited) })
    };
    figure("Set".to_owned(), &|f| format!("{:.1} %", 100.0 * f.brake_front_share));
    for (n, g) in BRAKE_DECELERATIONS_G.iter().enumerate() {
        figure(format!("Ideal at {g:.1} g"), &|f| format!("{:.1} %", 100.0 * f.ideal_brake_front_share[n]));
    }
    figure("Rear locks first above".to_owned(), &|f| match f.rear_locks_first_above_g() {
        g if g <= 0.0 => "any braking".to_owned(),
        g => format!("{g:.2} g"),
    });
    rows.push(Row::Section("Limiter, km/h"));
    let gears = default.gear_speed_at_limit_kmh.len().max(edited.gear_speed_at_limit_kmh.len());
    for n in 0..gears {
        let speed = |f: &Figures| f.gear_speed_at_limit_kmh.get(n).map_or("-".to_owned(), |v| format!("{v:.0}"));
        rows.push(Row::Figure { name: format!("Gear {}", n + 1), default: speed(default), edited: speed(edited) });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_mark_what_the_shown_figures_differ_by() {
        let mut a = Figures { gear_speed_at_limit_kmh: vec![60.0, 100.0], cg_height: 0.5, ..Default::default() };
        a.brake_front_share = 0.6;
        a.front_weight_share = 0.55;
        a.wheelbase = 2.5;
        let mut b = a.clone();
        b.axles[0].ride_frequency = 1.5;
        b.gear_speed_at_limit_kmh[1] = 90.0;
        let rows = rows(&a, &b);
        let differing: Vec<&str> = rows
            .iter()
            .filter_map(|r| match r {
                Row::Figure { name, default, edited } if default != edited => Some(name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(differing, ["Ride frequency, front", "Gear 2"]);
        // The rear locks first above (0.6 - 0.55) * 2.5 / 0.5 = 0.25 g.
        assert!(rows.contains(&Row::Figure {
            name: "Rear locks first above".into(),
            default: "0.25 g".into(),
            edited: "0.25 g".into()
        }));
    }
}
