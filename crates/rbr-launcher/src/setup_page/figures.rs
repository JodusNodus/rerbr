//! The Physical page's figures of the setup being edited, next to the default's: what the physical car's build makes of
//! the values (ride frequencies, roll stiffness share, CG height, stability factor, the brake split against the ideal,
//! the speed at the limiter per gear) and how its wheels stand at rest, from `rerbr_car_physics::figures`. The edited
//! setup is laid over the spec as a drive lays it (`rbr_ngp_car::player::with_spec_setup`) and built on the catalogue's
//! tyres with the realistic engine.
//! Computed on a thread when the edited values change, never per frame. A failure shows its reason, never a panic.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;

use egui::{RichText, Ui};
use rbr_car_spec::car::{Car, Setup};
use rerbr_car_physics::figures::{Figures, WheelFigures, BRAKE_DECELERATIONS_G};

use super::charts::{self, DIFF};
use super::physical::Physical;
use crate::theme;

/// The tyre kind a drive on `surface` runs (`rbr-standalone`'s `boot::default_tyre`).
fn tyre_kind(surface: &str) -> u32 {
    match surface {
        "tarmac" => 0,
        "snow" => 6,
        _ => 4,
    }
}

/// The figures of `car` on `surface` with the page's full setup over it.
fn compute(car: &Car, surface: &str, setup: &Setup) -> Result<Figures, String> {
    let run = || {
        let with = rbr_ngp_car::player::with_spec_setup(car, surface, setup)?;
        rerbr_car_physics::figures::of_spec(&with, surface, Some(rbr_ngp_car::player::PLAYER), tyre_kind(surface))
    };
    catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| Err("the car could not be built".into()))
}

/// What a computation hands back: the default's figures when they were asked for, the edited setup's with its values.
struct Done {
    default: Option<Result<Figures, String>>,
    edited: (Setup, Result<Figures, String>),
}

/// The page's figures for one car and surface (the page is made anew when either changes). A build and settle takes a
/// moment, so it runs on a thread, the newest edited values after the one running.
#[derive(Default)]
pub struct Panel {
    default: Option<Result<Figures, String>>,
    /// The values the edited figures were computed for, and the figures.
    edited: Option<(Setup, Result<Figures, String>)>,
    pending: Option<Receiver<Done>>,
    /// How many figures were computed (for the tests).
    pub computed: usize,
}

impl Panel {
    /// Whether a computation is running.
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Takes in a finished computation and starts one for the edited `values` when theirs are not the figures'.
    pub fn update(&mut self, ctx: &egui::Context, model: &Physical, values: &Setup) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return ctx.request_repaint_after(Duration::from_millis(50)),
                Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.edited = Some((values.clone(), Err("the figures stopped".into())));
                    return;
                }
                Ok(done) => {
                    self.pending = None;
                    if let Some(default) = done.default {
                        self.default = Some(default);
                        self.computed += 1;
                    }
                    self.edited = Some(done.edited);
                    self.computed += 1;
                }
            }
        }
        if self.default.is_some() && self.edited.as_ref().is_some_and(|(v, _)| v == values) {
            return;
        }
        let (car, surface, values) = (model.car.clone(), model.surface, values.clone());
        let default = self.default.is_none().then(|| model.default.clone());
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let figures = compute(&car, surface, &values);
            let default =
                default.map(|setup| if setup == values { figures.clone() } else { compute(&car, surface, &setup) });
            let _ = tx.send(Done { default, edited: (values, figures) });
            ctx.request_repaint();
        });
    }

    /// Updates until the figures are those of `values` (`--screenshot` and the tests).
    pub fn wait(&mut self, model: &Physical, values: &Setup) {
        let ctx = egui::Context::default();
        let start = std::time::Instant::now();
        loop {
            self.update(&ctx, model, values);
            if !self.pending() || start.elapsed().as_secs() > 300 {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The edited setup's figures, once computed.
    pub fn edited(&self) -> Option<&Result<Figures, String>> {
        self.edited.as_ref().map(|(_, f)| f)
    }

    /// The default's figures, once computed.
    pub fn baseline(&self) -> Option<&Result<Figures, String>> {
        self.default.as_ref()
    }

    /// The figures table, or the reason there is none.
    pub fn ui(&self, ui: &mut Ui) {
        let title = if self.pending() { "Car figures (updating…)" } else { "Car figures" };
        ui.label(RichText::new(title).color(theme::TEXT_2))
            .on_hover_text("What ReRBR experimental physics makes of these values, at rest on a flat road");
        let (Some(Ok(default)), Some(Ok(edited))) = (self.baseline(), self.edited()) else {
            let why = [self.baseline(), self.edited()].into_iter().flatten().find_map(|r| r.as_ref().err());
            ui.label(
                RichText::new(format!("No figures: {}", why.map_or("computing", |e| e.as_str()))).color(theme::WARN),
            );
            return;
        };
        stance(ui, default, edited);
        ui.label(RichText::new("default, then edited").size(11.0).color(theme::TEXT_2));
        egui::Grid::new("setup-figures").num_columns(3).spacing([10.0, 2.0]).show(ui, |ui| {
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

/// The wheels at their camber and toe at rest, the default's outlined behind the edited setup's.
fn stance(ui: &mut Ui, default: &Figures, edited: &Figures) {
    let size = egui::vec2(ui.available_width().min(280.0), 190.0);
    let mut card = |title: String, sign: f32, above: bool, angle: &dyn Fn(&WheelFigures) -> f32| {
        ui.label(RichText::new(title).size(11.0).color(theme::TEXT_2));
        charts::stance(
            ui,
            edited.wheels.each_ref().map(angle),
            default.wheels.each_ref().map(angle),
            sign,
            above,
            size,
        );
        ui.add_space(6.0);
    };
    let (camber, toe) = (charts::CAMBER_SCALE, charts::TOE_SCALE);
    card(format!("Camber to the road, from behind (drawn {camber:.0}x)"), -1.0, false, &|w| -w.camber);
    card(format!("Toe, from above, + is toe-in (drawn {toe:.0}x)"), 1.0, true, &|w| w.toe_in);
}

/// `value` with `decimals`, a rounded zero without its minus.
pub(super) fn fixed(value: f32, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    match text.strip_prefix('-') {
        Some(zero) if zero.chars().all(|c| matches!(c, '0' | '.')) => zero.to_owned(),
        _ => text,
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
    rows.push(Row::Section("Wheels at rest"));
    let mut figure =
        |name: &str, axle: usize, unit: &str, scale: f32, decimals: usize, of: fn(&WheelFigures) -> f32| {
            // Left and right in one figure where they show the same.
            let text = |f: &Figures| {
                let [l, r] = [0, 1].map(|side| fixed(scale * of(&f.wheels[2 * axle + side]), decimals));
                if l == r {
                    format!("{l}{unit}")
                } else {
                    format!("{l} / {r}{unit}")
                }
            };
            rows.push(Row::Figure { name: name.to_owned(), default: text(default), edited: text(edited) })
        };
    let degrees = 1f32.to_degrees();
    figure("Caster", 0, "°", degrees, 1, |w| w.caster);
    figure("Kingpin angle", 0, "°", degrees, 1, |w| w.kingpin);
    figure("Trail", 0, " mm", 1000.0, 0, |w| w.trail);
    figure("Bump travel, front", 0, " mm", 1000.0, 0, |w| w.bump_travel);
    figure("Bump travel, rear", 1, " mm", 1000.0, 0, |w| w.bump_travel);
    figure("Droop travel, front", 0, " mm", 1000.0, 0, |w| w.droop_travel);
    figure("Droop travel, rear", 1, " mm", 1000.0, 0, |w| w.droop_travel);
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
    use super::super::physical::tests::{fiesta, golf, pack, small_car};
    use super::*;

    fn settle(panel: &mut Panel, model: &Physical, values: &Setup) {
        panel.wait(model, values);
    }

    /// A spring step on the edited setup moves the front ride frequency and nothing else's default; it is computed
    /// once per change, not per update; the default values give the default's figures.
    fn follows_the_spring(name: &str, car: Car) {
        let model = Physical::new(car, "tarmac").unwrap();
        let mut panel = Panel::default();
        let start = std::time::Instant::now();
        settle(&mut panel, &model, &model.default);
        eprintln!("{name}: figures of the default and the edited setup: {:?}", start.elapsed());
        let base = panel.baseline().unwrap().clone().unwrap();
        let first = panel.edited().unwrap().clone().unwrap();
        assert_eq!(panel.computed, 2);
        assert!(base.axles[0].ride_frequency > 0.5 && base.gear_speed_at_limit_kmh.len() >= 4, "{name}: {base:?}");
        assert_eq!(base.axles[0].ride_frequency, first.axles[0].ride_frequency, "{name}: the default is the default");
        settle(&mut panel, &model, &model.default);
        assert_eq!(panel.computed, 2, "{name}: nothing changed, nothing is computed again");

        // A stiffer front spring: the front ride frequency rises, the rear's does not.
        let mut setup = model.default.clone();
        for path in ["corners.LF.spring_rate", "corners.RF.spring_rate"] {
            let row = model.row(path).unwrap();
            let now = model.value(&setup, row);
            model.set(&mut setup, row, now * 1.2);
        }
        let start = std::time::Instant::now();
        settle(&mut panel, &model, &setup);
        eprintln!("{name}: figures of one edit: {:?}", start.elapsed());
        let stiffer = panel.edited().unwrap().clone().unwrap();
        assert_eq!(panel.computed, 3, "{name}: only the edited setup is computed again");
        assert!(stiffer.axles[0].ride_frequency > base.axles[0].ride_frequency * 1.03, "{name}: {stiffer:?}");
        // The nose stands higher, so the rear carries a little more: its rate stays, its frequency within that.
        assert!((stiffer.axles[1].wheel_rate / base.axles[1].wheel_rate - 1.0).abs() < 1e-3, "{name}");
        assert!((stiffer.axles[1].ride_frequency - base.axles[1].ride_frequency).abs() < 3e-3, "{name}");
        let table = rows(&base, &stiffer);
        let front = table
            .iter()
            .find(|r| matches!(r, Row::Figure { name, .. } if name == "Ride frequency, front"))
            .expect("a front row");
        let Row::Figure { default, edited, .. } = front else { unreachable!() };
        assert_ne!(default, edited);

        // Back at the default values: the default's figures.
        settle(&mut panel, &model, &model.default);
        let unchanged = panel.edited().unwrap().clone().unwrap();
        assert_eq!(unchanged.axles[0].ride_frequency, base.axles[0].ride_frequency, "{name}");
    }

    #[test]
    fn the_fiesta_s_figures_follow_its_spring() {
        let Some(car) = fiesta() else { return eprintln!("RBR_RSF has no the Fiesta; skipped") };
        follows_the_spring("fiesta", car);
    }

    #[test]
    fn the_golf_s_figures_follow_its_spring() {
        let Some(car) = golf() else { return eprintln!("RBR_RSF has no the Golf pack; skipped") };
        follows_the_spring("golf", car);
    }

    /// The ride height rows (the corners' spring free length: the core's platform height alone sinks the car): a +10 mm
    /// step on every corner raises the built car's static ride by about the step times the strut's ratio, and the panel
    /// shows the CG height moved.
    fn ride_height_raises_the_car(name: &str, car: Car, range: Option<(f64, f64)>) {
        let model = Physical::new(car, "tarmac").unwrap();
        let mut setup = model.default.clone();
        for w in rbr_car_spec::car::WHEELS {
            assert!(model.row(&format!("suspension.{w}.platform_height")).is_none(), "{name} {w}");
            let row = model.row(&format!("corners.{w}.spring_free_strut_length")).expect("a ride height row");
            assert_eq!(row.meta.group, "Ride height");
            let reach = |v: f64| ((v - row.default) * 1e6).round() / 1e6;
            match range {
                Some(range) => {
                    assert_eq!((reach(row.min), reach(row.max), row.step), (range.0, range.1, 1e-3), "{name} {w}")
                }
                // The spec's own range for the free length is the row's.
                None => {
                    let stated = &model.car.setup[&row.path];
                    assert_eq!(
                        (Some(row.min), Some(row.max), Some(row.step)),
                        (stated.min, stated.max, stated.step),
                        "{name} {w}"
                    );
                }
            }
            let mut now = model.value(&setup, row);
            for _ in 0..10 {
                now = row.stepped(now, 1);
            }
            model.set(&mut setup, row, now);
            assert!((model.value(&setup, row) - row.default - 0.010).abs() < 1e-9);
        }
        let mut panel = Panel::default();
        settle(&mut panel, &model, &setup);
        let (base, raised) = (panel.baseline().unwrap().clone().unwrap(), panel.edited().unwrap().clone().unwrap());
        let rise = raised.cg_height - base.cg_height;
        eprintln!("{name}: CG height {} -> {} (+{rise})", base.cg_height, raised.cg_height);
        // The strut's travel by the wheel's rise per metre of strut (1.05 to 1.30 on the packs) with the tyre's give: 8-13 mm.
        assert!(rise > 0.008 && rise < 0.013, "{name}: +10 mm of ride height moved the CG by {rise} m");
        let table = rows(&base, &raised);
        let cg = table.iter().find(|r| matches!(r, Row::Figure { name, .. } if name.starts_with("CG"))).unwrap();
        let Row::Figure { default, edited, .. } = cg else { unreachable!() };
        assert_ne!(default, edited);
    }

    /// The page's axle tilt and toe rod rows of a pack move that wheel's camber and toe at rest, and no other wheel's.
    #[test]
    fn a_pack_s_tilt_and_toe_rod_rows_turn_the_wheel_at_rest() {
        let Some(car) = fiesta() else { return eprintln!("RBR_RSF has no the Fiesta; skipped") };
        for surface in ["tarmac", "gravel"] {
            let model = Physical::new(car.clone(), surface).unwrap();
            let mut setup = model.default.clone();
            for link in ["axle_inclination", "tie_rod_length"] {
                let row = model.row(&format!("suspension.LF.{link}")).unwrap();
                // The pack's steps are fine: 0.01° of tilt, 0.004° of toe.
                let value = (0..20).fold(row.default, |v, _| row.stepped(v, -1));
                model.set(&mut setup, row, value);
            }
            let mut panel = Panel::default();
            settle(&mut panel, &model, &setup);
            let (base, edited) = (panel.baseline().unwrap().clone().unwrap(), panel.edited().unwrap().clone().unwrap());
            let turned = |w: usize| {
                let (a, b) = (&base.wheels[w], &edited.wheels[w]);
                ((b.camber - a.camber).abs().to_degrees(), (b.toe_in - a.toe_in).abs().to_degrees())
            };
            let moved: [_; 4] = std::array::from_fn(turned);
            eprintln!("{surface}: camber and toe moved by {moved:?}");
            assert!(moved[0].0 > 0.05 && moved[0].1 > 0.02, "{surface}: {moved:?}");
            assert!(moved[1..].iter().all(|m| m.0 < 0.02 && m.1 < 0.02), "{surface}: {moved:?}");
        }
    }

    /// The final drive row chooses among the pack's sets: a choice saves into the JSON patch (that path alone) and the
    /// figures' speeds at the limiter change by the ratio.
    fn final_drive_choice_scales_the_limiter_speeds(name: &str, car: Car) {
        let model = Physical::new(car, "tarmac").unwrap();
        let row = model.row("driveline.final_drive").expect("a final drive row").clone();
        eprintln!("{name}: final drive default {} choices {:?}", row.default, row.choices);
        assert!(row.choices.len() >= 2 && row.choices.contains(&row.default), "{name}: {row:?}");
        assert!(row.choices.windows(2).all(|w| w[0] < w[1]));
        // One step down is a longer gearing (a smaller ratio) where there is one, else one up.
        let direction = if row.default > row.min { -1 } else { 1 };
        let chosen = row.stepped(row.default, direction);
        assert!(row.choices.contains(&chosen) && chosen != row.default);
        let mut setup = model.default.clone();
        model.set(&mut setup, &row, chosen);
        let moved: Vec<&String> =
            setup.patch.iter().filter(|(p, v)| model.default.patch.get(*p) != Some(*v)).map(|(p, _)| p).collect();
        assert_eq!(moved, ["driveline.final_drive"], "{name}");
        assert_eq!(setup.patch["driveline.final_drive"], serde_json::json!(chosen));
        assert_eq!(model.read_json(&setup.to_json()).unwrap(), setup);
        // A value between two sets goes to the nearest.
        let mut between = model.default.clone();
        model.set(&mut between, &row, chosen + 0.1 * (row.default - chosen));
        assert_eq!(between.patch["driveline.final_drive"], serde_json::json!(chosen), "{name}");

        let mut panel = Panel::default();
        settle(&mut panel, &model, &setup);
        let (base, edited) = (panel.baseline().unwrap().clone().unwrap(), panel.edited().unwrap().clone().unwrap());
        assert_eq!(base.gear_speed_at_limit_kmh.len(), edited.gear_speed_at_limit_kmh.len());
        for (g, (a, b)) in base.gear_speed_at_limit_kmh.iter().zip(&edited.gear_speed_at_limit_kmh).enumerate() {
            let want = a * (row.default / chosen) as f32;
            assert!((b - want).abs() < 2e-4 * want, "{name} gear {}: {b} against {want} (from {a})", g + 1);
        }
    }

    #[test]
    fn the_golf_s_final_drive_choice_scales_the_limiter_speeds() {
        let Some(car) = golf() else { return eprintln!("RBR_RSF has no the Golf pack; skipped") };
        final_drive_choice_scales_the_limiter_speeds("golf", car);
    }

    /// A pack with a drop gear choice (the Grande Punto's two rows); the Fiesta's final drive is one set, so no row.
    #[test]
    fn a_pack_s_final_drive_choice_scales_the_limiter_speeds() {
        let Some(car) = pack("Abarth_Grande_Punto_S2000_ngp6.zip") else {
            return eprintln!("no Grande Punto; skipped");
        };
        final_drive_choice_scales_the_limiter_speeds("grande punto", car);
        let fiesta = Physical::new(fiesta().unwrap(), "tarmac").unwrap();
        assert!(fiesta.row("driveline.final_drive").is_none());
    }

    #[test]
    fn the_golf_s_ride_height_row_raises_the_car() {
        let Some(car) = golf() else { return eprintln!("RBR_RSF has no the Golf pack; skipped") };
        ride_height_raises_the_car("golf", car, None);
    }

    #[test]
    fn the_fiesta_s_ride_height_row_raises_the_car() {
        let Some(car) = fiesta() else { return eprintln!("RBR_RSF has no the Fiesta; skipped") };
        // The pack's own platform range (15 to 50 mm, default 15) as the extent.
        ride_height_raises_the_car("fiesta", car, Some((0.0, 0.035)));
    }

    /// An NGP setup file's `StrutPlatformHeight` step (the legacy route, through the pack import: the platform and the
    /// re-derived init pose move together) raises our built car as it raises NGP's own rest pose: the hubs sit lower in
    /// the body by about the step times the strut's ratio, and the CG rises by that and the loaded car's give.
    #[test]
    fn an_lsp_platform_height_step_raises_the_car_as_ngps_rest_pose_does() {
        let Some(rsf) = std::env::var_os("RBR_RSF").map(std::path::PathBuf::from) else { return };
        let pack = rsf.join("rsfdata/cars/Ford_Fiesta_Rally2_ngp7.zip");
        let Some(text) = rbr_formats::car_pack::Pack::open(&pack)
            .ok()
            .and_then(|p| p.read("setups/d_tarmac.lsp").ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
        else {
            return;
        };
        let platform = text.lines().filter(|l| l.contains("StrutPlatformHeight")).count();
        assert_eq!(platform, 4);
        let edited = text
            .lines()
            .map(|l| if l.contains("StrutPlatformHeight") { l.replace("0.015000", "0.025000") } else { l.to_owned() })
            .collect::<Vec<_>>()
            .join("\n");
        let model = Physical::new(fiesta().unwrap(), "tarmac").unwrap();
        let setup = model.read_lsp(&edited).unwrap();
        // The pose's own rise: the hubs' mean drop in the body between the default and the edited import.
        let hub_z = |car: &Car, name: &str| -> f64 {
            let resolved = car.resolve(car.variant_for("tarmac"), Some(name)).unwrap();
            (0..4).map(|w| resolved.suspension[w].at_init.as_ref().unwrap().hub[2]).sum::<f64>() / 4.0
        };
        let with = rbr_ngp_car::player::with_spec_setup(&model.car, "tarmac", &setup).unwrap();
        let pose_rise = hub_z(&model.car, "default-tarmac") - hub_z(&with, rbr_ngp_car::player::PLAYER);
        let mut panel = Panel::default();
        settle(&mut panel, &model, &setup);
        let (base, raised) = (panel.baseline().unwrap().clone().unwrap(), panel.edited().unwrap().clone().unwrap());
        let rise = f64::from(raised.cg_height - base.cg_height);
        eprintln!("+10 mm PlatformHeight: NGP's rest pose rises {pose_rise:.4} m, our CG {rise:.4} m");
        assert!(pose_rise > 0.009 && pose_rise < 0.014, "the rest pose moved {pose_rise} m");
        assert!((rise - pose_rise).abs() < 0.002, "CG rose {rise} m, NGP's rest pose {pose_rise} m");
    }

    /// The figures are the Physical page's alone: the NGP profile's page has no Physical state to compute them for.
    #[test]
    fn the_ngp_page_has_no_figures() {
        let Some(car) = fiesta() else { return eprintln!("RBR_RSF has no the Fiesta; skipped") };
        let root = crate::test_dir("setup-figures-ngp");
        let rsf = std::env::var_os("RBR_RSF").map(std::path::PathBuf::from).unwrap();
        let entry = crate::catalog::Car {
            name: "Ford Fiesta Rally2".into(),
            slot: rbr_formats::car_pack::SLOT,
            physics: crate::catalog::Physics::Pack(rsf.join("rsfdata/cars/Ford_Fiesta_Rally2_ngp7.zip")),
            key: "rsf-fiesta".into(),
            ..Default::default()
        };
        let mut page = super::super::SetupPage::new(Default::default());
        page.select(&root.join("here"), &rsf, &entry, &root.join("archive.rbz"), "tarmac", false);
        assert!(page.phys.is_none());
        page.select(&root.join("here"), &rsf, &entry, &root.join("archive.rbz"), "tarmac", true);
        assert!(page.phys.as_ref().is_some_and(|p| p.model.is_ok()));
        drop(car);
        std::fs::remove_dir_all(&root).ok();
    }

    /// A car the physical car cannot build shows why, never a panic.
    #[test]
    fn a_car_that_does_not_build_says_why() {
        let model = Physical::new(small_car(), "tarmac").unwrap();
        let mut panel = Panel::default();
        settle(&mut panel, &model, &model.default);
        let both = [panel.baseline().unwrap(), panel.edited().unwrap()];
        assert!(both.iter().all(|r| r.is_ok()) || both.iter().any(|r| r.as_ref().is_err_and(|e| !e.is_empty())));
    }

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
