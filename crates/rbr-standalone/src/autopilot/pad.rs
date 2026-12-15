//! `--manoeuvre`: open-loop handling manoeuvres on a pad stage (ours, test only; `harness/handling.py`
//! runs the set). The schedules themselves live in `rerbr-car-tests` (`manoeuvre`), shared with the
//! closeness tests; this module is the autopilot's adapter: it maps the driver's `Sense` to the
//! pad's, quantizes the pedals to the payload's u8 steps as the driver always has (the steering
//! stays the exact float, overlaid on the payload in `drive`), and keeps the driver's own shift
//! state out of the manoeuvre (the pad owns its gear pulses). Behaviour is the pre-move pad's.

use rbr_gameplay::control::QuantizedControl;

use super::{Driver, Sense, FIRST};

#[allow(unused_imports)] // `Kind` is read by the args tests through this module.
pub use rerbr_car_tests::manoeuvre::{Kind, Manoeuvre, Pad};

impl<'a> Driver<'a> {
    /// The driver running `man` (`--manoeuvre`).
    pub fn with_manoeuvre(self, man: Manoeuvre) -> Self {
        Self { pad: Some(Pad::new(man)), ..self }
    }

    /// The control for `step` of a manoeuvre: the pad's schedule, pedals quantized to u8.
    pub(super) fn pad_control(&mut self, step: u32, sense: &Sense) -> QuantizedControl {
        let pad = self.pad.as_mut().expect("a manoeuvre");
        // The pad reads the contract gear (0 neutral, 1 first); the sense's HUD gear is one more.
        let sense = rerbr_car_tests::PadSense {
            pose: sense.pose,
            gear: sense.gear as i32 - (FIRST as i32 - 1),
            engine: sense.engine,
        };
        let c = pad.control(step, self.per.max(1), self.limit, &sense);
        self.pulling = false;
        let pedal = |x: f32| (x * 255.0).round() as u8;
        QuantizedControl {
            flags: c.flags as u8,
            throttle: pedal(c.throttle),
            brake: pedal(c.brake),
            ..QuantizedControl::default()
        }
    }

    /// The manoeuvre's steering for the payload (the exact float), if one runs.
    pub fn pad_steering(&self) -> Option<f32> {
        self.pad.as_ref().map(|p| p.steering())
    }

    /// Whether the manoeuvre has run its length.
    pub fn pad_done(&self) -> bool {
        self.pad.as_ref().is_some_and(|p| p.done())
    }
}
