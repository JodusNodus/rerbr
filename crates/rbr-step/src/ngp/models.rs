//! The experimental physics models (ours) a run steps in place of NGP 7's, one value on the [`Runner`](crate::runner::Runner):
//! the engine model (`rbr_engine`) and the tyre model (`rbr_tyre`); the aero model and the drivetrain loss follow.
//! The default is NGP's physics: nothing replaced. There is no hidden per-thread state: `Live::restart` leaves this
//! alone (a snapshot restore does not touch it) and calls the restarts below, as the thread-locals' restarts ran there.

use std::cell::RefCell;

use rbr_physics::tyre::model::{ForceInput, Model as Forces};

/// The set of things "ours" can replace: one value per run, each system in its own cell (the tyre model's borrow
/// below nests host calls, so one cell around the whole struct could double-borrow).
pub struct Models {
    engine: RefCell<Option<Box<dyn rbr_engine::Model>>>,
    tyre: RefCell<Option<Box<dyn rbr_tyre::Model>>>,
}

// The live run moves the runner to its thread (`rbr_standalone::physics::on_big_stack`): `Models` goes with it.
const fn assert_send<T: Send>() {}
const _: () = assert_send::<Models>();

impl Default for Models {
    fn default() -> Self {
        Models { engine: RefCell::new(None), tyre: RefCell::new(None) }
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
    pub fn set_tyre(&self, model: Option<Box<dyn rbr_tyre::Model>>) -> Option<Box<dyn rbr_tyre::Model>> {
        self.tyre.replace(model)
    }

    /// The set model back to a new one's state (the stage's restart), its car's calibration kept.
    pub fn restart_tyre(&self) {
        if let Some(m) = self.tyre.borrow_mut().as_mut() {
            m.restart();
        }
    }

    /// Whether a tyre model is set.
    pub fn tyre_is_set(&self) -> bool {
        self.tyre.borrow().is_some()
    }

    /// `run` with the set model's forces for the tyre at `tyre` (`None` without one), the input's surface classes and
    /// blend `surface` (`ForceInput::surface_classes`, which NGP's step leaves unknown).
    pub(crate) fn with_tyre<T>(
        &self,
        tyre: u32,
        surface: ([u32; 2], f32),
        run: impl FnOnce(Option<Forces>) -> T,
    ) -> T {
        let (surface_classes, surface_blend) = surface;
        match &mut *self.tyre.borrow_mut() {
            Some(m) => {
                run(Some(&mut |x| m.forces(tyre, &ForceInput { surface_classes, surface_blend, ..*x })))
            }
            None => run(None),
        }
    }
}
