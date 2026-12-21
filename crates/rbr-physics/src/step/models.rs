//! The experimental physics models (ours) a run steps in place of NGP 7's, one value on the [`Runner`](crate::step::runner::Runner):
//! the engine model (`rbr_engine`), the tyre model (`rbr_tyre`), the aero model ([`crate::step::car_body::aero_model`]) and the
//! four-wheel-drive drivetrain loss. The default is NGP's physics: nothing replaced. A snapshot restore leaves it
//! alone: a restart calls the restarts below.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use crate::tyre::model::{ForceInput, Model as Forces, TyreModel};

use crate::step::car_body::aero_model;
use crate::wheel::layout::ForcePath;

/// The set of things "ours" can replace: one value per run, each system in its own cell (the tyre model's borrow
/// below nests host calls, so one cell around the whole struct could double-borrow).
pub struct Models {
    engine: RefCell<Option<Box<dyn rbr_engine::Model>>>,
    tyre: RefCell<Option<Box<dyn TyreModel>>>,
    aero: Cell<aero_model::Model>,
    drive_loss: Cell<Option<u32>>,
    force_path: Cell<ForcePath>,
    /// The stage's water map (`rerbr_water`, `notes/water.md`): our tyre's wheels take their surface's wetness and
    /// the standing water from it, and the stage world's queries (the physical car) too. Not NGP's tyre's.
    water: RefCell<Option<Arc<rerbr_water::Field>>>,
    /// The standing water at each tyre's contact at its wheel's last ground probe, by the tyre's scratch.
    depths: RefCell<Vec<(u32, Option<f32>)>>,
}

// The live run moves the runner to its thread (`rbr_standalone::physics::on_big_stack`): `Models` goes with it.
const fn assert_send<T: Send>() {}
const _: () = assert_send::<Models>();

impl Default for Models {
    fn default() -> Self {
        Models {
            engine: RefCell::new(None),
            tyre: RefCell::new(None),
            aero: Cell::new(aero_model::NGP),
            drive_loss: Cell::new(None),
            force_path: Cell::new(ForcePath::Strut),
            water: RefCell::new(None),
            depths: RefCell::new(Vec::new()),
        }
    }
}

impl Models {
    /// The engine model the run steps from now on (`None`: NGP's formula); returns the one it replaces.
    /// The host sets a fresh one at each start and restart: its state is the model's own, which snapshots don't carry.
    pub fn set_engine(&self, model: Option<Box<dyn rbr_engine::Model>>) -> Option<Box<dyn rbr_engine::Model>> {
        self.engine.replace(model)
    }

    /// The model's telemetry after its last step, when one is set.
    pub fn engine_telemetry(&self) -> Option<rbr_engine::Telemetry> {
        self.engine.borrow().as_ref().map(|m| m.telemetry())
    }

    /// The set model back to a new one's state (the stage's restart), its car's calibration kept.
    pub fn restart_engine(&self) {
        if let Some(m) = self.engine.borrow_mut().as_mut() {
            m.restart();
        }
    }

    /// Whether an engine model is set.
    pub fn engine_is_set(&self) -> bool {
        self.engine.borrow().is_some()
    }

    /// The set model's torque for `input` (`None` without one).
    pub(crate) fn torque(&self, input: &rbr_engine::Inputs) -> Option<f32> {
        self.engine.borrow_mut().as_mut().map(|m| m.torque(input))
    }

    /// The tyre model the run steps from now on (`None`: NGP's sliding model); returns the one it replaces.
    /// The host sets a fresh one at each start and restart: its state is the model's own, which snapshots don't carry.
    pub fn set_tyre(&self, model: Option<Box<dyn TyreModel>>) -> Option<Box<dyn TyreModel>> {
        self.tyre.replace(model)
    }

    /// The set model back to a new one's state (the stage's restart), its car's calibration kept.
    pub fn restart_tyre(&self) {
        self.depths.borrow_mut().clear();
        if let Some(m) = self.tyre.borrow_mut().as_mut() {
            m.restart();
        }
    }

    /// Whether a tyre model is set.
    pub fn tyre_is_set(&self) -> bool {
        self.tyre.borrow().is_some()
    }

    /// `run` with the set model's forces for the tyre at `tyre` (`None` without one), the input's surface classes and
    /// blend `surface` (`ForceInput::surface_classes`, which NGP's step leaves unknown) and the standing water at its
    /// contact ([`Models::water_at`]).
    pub(crate) fn with_tyre<T>(&self, tyre: u32, surface: ([u32; 2], f32), run: impl FnOnce(Option<Forces>) -> T) -> T {
        let (surface_classes, surface_blend) = surface;
        let water_depth = self.depths.borrow().iter().find(|(t, _)| *t == tyre).and_then(|(_, d)| *d);
        match &mut *self.tyre.borrow_mut() {
            Some(m) => {
                run(Some(&mut |x| m.forces(tyre, &ForceInput { surface_classes, surface_blend, water_depth, ..*x })))
            }
            None => run(None),
        }
    }

    /// The stage's water map from now on (`None`: none). A restart keeps it.
    pub fn set_water(&self, field: Option<Arc<rerbr_water::Field>>) {
        self.depths.borrow_mut().clear();
        self.water.replace(field);
    }

    /// The stage's water map.
    pub fn water(&self) -> Option<Arc<rerbr_water::Field>> {
        self.water.borrow().clone()
    }

    /// The water at the contact `point` (physics frame) of the wheel whose tyre's scratch is `tyre`, where a tyre model
    /// is set and the map covers the point; kept as the tyre's standing water for its next step ([`Models::with_tyre`]).
    /// `None`, and none kept, without a model or a map, or off the map's roads.
    pub(crate) fn water_at(&self, tyre: u32, point: [f32; 3]) -> Option<rerbr_water::Water> {
        if !self.tyre_is_set() {
            return None;
        }
        let water = self.water.borrow().as_ref().and_then(|f| f.sample(point[0], point[1], point[2]));
        let mut depths = self.depths.borrow_mut();
        let depth = water.map(|w| w.depth);
        match depths.iter_mut().find(|(t, _)| *t == tyre) {
            Some(slot) => slot.1 = depth,
            None => depths.push((tyre, depth)),
        }
        water
    }

    /// The aero model the run steps from now on, by name ([`aero_model::AERO_NAMES`]).
    pub fn set_aero(&self, name: &str) -> Result<(), String> {
        self.aero.set(aero_model::Model::named(name)?);
        Ok(())
    }

    /// The aero model set, if any effect is.
    pub(crate) fn aero(&self) -> Option<aero_model::Model> {
        Some(self.aero.get()).filter(|m| *m != aero_model::NGP)
    }

    /// The strut's force path from now on (`wheel::layout::wheel_step`): NGP's, the hub's own, or the hub's own with the
    /// pack's wheel rate kept. A snapshot restore leaves it alone.
    pub fn set_force_path(&self, path: ForcePath) {
        self.force_path.set(path);
    }

    /// The strut's force path.
    pub fn force_path(&self) -> ForcePath {
        self.force_path.get()
    }

    /// The four-wheel-drive cars' drivetrain loss of the run from now on, percent (`None`: the car file's).
    pub fn set_four_wheel_drive_loss(&self, loss: Option<u32>) {
        self.drive_loss.set(loss);
    }

    /// The loss, percent, of a car of drivetrain type `kind` (`crate::engine_driveline::diff::drive_type`: 6 and 7 drive all
    /// four wheels) whose file gives `file`.
    pub(crate) fn loss(&self, kind: u32, file: u32) -> u32 {
        match self.drive_loss.get() {
            Some(set) if matches!(kind, 6 | 7) => file.max(set),
            _ => file,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_four_wheel_drive_car_takes_the_set_loss() {
        let models = Models::default();
        assert_eq!([4, 5, 6, 7].map(|kind| models.loss(kind, 12)), [12; 4]);
        models.set_four_wheel_drive_loss(Some(17));
        assert_eq!([4, 5, 6, 7].map(|kind| models.loss(kind, 12)), [12, 12, 17, 17]);
        assert_eq!(models.loss(6, 20), 20);
        models.set_four_wheel_drive_loss(None);
        assert_eq!(models.loss(7, 12), 12);
    }

    #[test]
    fn no_model_no_factors_and_a_slow_car_has_no_sideslip() {
        use aero_model::{wing_drag_factor, DOWNFORCE};
        let models = Models::default();
        assert!(models.aero().is_none());
        models.set_aero("yaw").unwrap();
        let yaw = models.aero().unwrap();
        assert_eq!(yaw.factors(0.1, 0.5, 3700.0, 0.9725), (1.0, 1.0, 1.0));
        assert_eq!(yaw.factors(-30.0, 30.0, 3700.0, 0.9725), (1.0, 1.0, 1.0));
        let (front, rear, drag) = yaw.factors(30.0 * 10f32.to_radians().cos(), 30.0, 3700.0, 0.9725);
        assert!((front - (1.0 - 10.0 / 17.0)).abs() < 1e-3 && (drag - 1.2333).abs() < 1e-3, "{front} {drag}");
        assert_eq!(rear, 1.0);
        models.set_aero("wings").unwrap();
        let wings = wing_drag_factor(3700.0, 0.9725);
        assert_eq!(models.aero().unwrap().factors(20.0, 30.0, 3700.0, 0.9725), (1.0, 1.0, wings));
        models.set_aero("wings+yaw").unwrap();
        assert_eq!(models.aero().unwrap().factors(30.0, 30.0, 0.0, 0.8), (1.0, 1.0, 1.0));
        models.set_aero("wings+downforce").unwrap();
        assert_eq!(models.aero().unwrap().factors(30.0, 30.0, 3700.0, 0.9725), (DOWNFORCE, DOWNFORCE, wings));
        models.set_aero("downforce+yaw").unwrap();
        let (slid, rear, _) = models.aero().unwrap().factors(30.0 * 10f32.to_radians().cos(), 30.0, 3700.0, 0.9725);
        assert_eq!((slid, rear), (front * DOWNFORCE, DOWNFORCE));
        assert!(models.set_aero("wing").is_err());
        models.set_aero("ngp").unwrap();
        assert!(models.aero().is_none());
    }
}
