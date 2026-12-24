//! Gear shifts: a request from the control's flags, and the phases a shift runs through (latency, gear out,
//! engage) with the engine inputs and clutch capacity each passes (see the module doc of [`super`]).

use super::clutch::bite_fraction;
use super::Driveline;
use crate::defaults;
use rerbr_car_contract::CarControl;

/// One direction's shift phases, s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShiftPhases {
    /// From the request to the actuator starting: the old gear drives on.
    pub latency: f32,
    /// The gear out: no drive, the torque cut (or the downshift's blip).
    pub disengage: f32,
    /// The next gear in, the clutch's capacity ramping back.
    pub engage: f32,
}

impl ShiftPhases {
    /// From the core: each phase time the core states (`shift_latency`, `gear_disengage_time`, `gear_engage_time`:
    /// both directions), else the gearbox kind's fallback for the direction ([`defaults::shift_phases`]); a stated
    /// whole-shift time for the direction (`shift_time_up`/`_down`) then scales gear out and engage to its length.
    pub fn from_core(spec: &rbr_car_spec::car::Driveline, down: bool) -> ShiftPhases {
        let [latency, disengage, engage] = defaults::shift_phases(spec.gearbox_kind, down);
        let mut p = ShiftPhases {
            latency: spec.shift_latency.map(|v| v as f32).unwrap_or(latency),
            disengage: spec.gear_disengage_time.map(|v| v as f32).unwrap_or(disengage),
            engage: spec.gear_engage_time.map(|v| v as f32).unwrap_or(engage),
        };
        let total = if down { spec.shift_time_down } else { spec.shift_time_up };
        if let Some(total) = total.map(|t| t as f32).filter(|t| t.is_finite() && *t > 0.0) {
            let scale = total / (p.disengage + p.engage).max(1e-6);
            p.disengage *= scale;
            p.engage *= scale;
        }
        p
    }
}

/// What kind of shift a request is, for the engine inputs each phase passes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ShiftKind {
    /// To a smaller-magnitude ratio (or out to neutral): cut while the gear is out, speed falls.
    Up,
    /// To a larger-magnitude forward ratio: blip while the gear is out, speed rises to sync.
    Down,
    /// Out of neutral into a gear: no gear is out (the clutch pedal is the disconnection), so there is
    /// no cut phase; the engage phase only ramps the clutch's capacity factor.
    NeutralIn,
}

/// A shift in progress's timers: seconds left in the latency (the request has not reached the
/// actuator: the old gear stays in and drives as before), in the gear-out phase (disengage) and in
/// the engage phase, with the engage phase's total for its ramp.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shift {
    target: i32,
    kind: ShiftKind,
    latency_left: f32,
    out_left: f32,
    engage_left: f32,
    engage_total: f32,
}

/// What the shift passes the rest of the step: the clutch capacity's factor, the throttle and the cut flag the
/// engine model gets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ShiftInputs {
    pub factor: f32,
    pub throttle: f32,
    pub cut: bool,
}

impl ShiftInputs {
    /// No shift acting: full capacity, the pedal's throttle, no cut.
    pub fn none(pedal_throttle: f32) -> ShiftInputs {
        ShiftInputs { factor: 1.0, throttle: pedal_throttle, cut: false }
    }
}

/// One step of a shift: what remains of it, the gear it put in (if it did) and the inputs it passes.
pub(super) struct ShiftStep {
    pub next: Option<Shift>,
    pub gear: Option<i32>,
    pub inputs: ShiftInputs,
}

impl Shift {
    /// The shift the control's flags ask for from `gear` (bit 0 up, bit 1 down, bit 2 select `control.gear`), if
    /// it asks for another gear; its phases are the core's for the direction. A gear the driver shifts by lever and
    /// pedals takes none ([`by_hand`]).
    pub fn request(d: &Driveline, gear: i32, control: &CarControl) -> Option<Shift> {
        let want = if control.flags & 0x04 != 0 {
            control.gear.map(|g| g as i32).filter(|g| *g >= -1 && *g <= d.top_gear())
        } else if control.flags & 0x01 != 0 {
            Some((gear + 1).min(d.top_gear()))
        } else if control.flags & 0x02 != 0 {
            Some((gear - 1).max(-1))
        } else {
            None
        };
        let target = want.filter(|target| *target != gear)?;
        let kind = if gear == 0 {
            ShiftKind::NeutralIn
        } else if target != 0 && d.ratio(target).abs() > d.ratio(gear).abs() {
            ShiftKind::Down
        } else {
            ShiftKind::Up
        };
        // Out of neutral there is no gear to come out, and into it none to engage.
        let [latency, out, engage] = match d.shifts[usize::from(kind == ShiftKind::Down)] {
            _ if by_hand(target, control) => [0.0; 3],
            p if kind == ShiftKind::NeutralIn => [p.latency, 0.0, p.engage],
            p if target == 0 => [p.latency, p.disengage, 0.0],
            p => [p.latency, p.disengage, p.engage],
        };
        Some(Shift { target, kind, latency_left: latency, out_left: out, engage_left: engage, engage_total: engage })
    }

    /// The blip a downshift asks for now: proportional to the error between the target gear's speed at the
    /// driven wheels' mean spin and the engine's.
    pub fn blip(&self, d: &Driveline, driven_mean: f32, engine_speed: f32) -> f32 {
        ((driven_mean * d.ratio(self.target) - engine_speed) * defaults::SHIFT_BLIP_GAIN).clamp(0.0, 1.0)
    }

    /// Runs the shift one step of `dt` through its phase and the engine inputs each passes (the engine model's
    /// `shift_cut` stays the interface; the driveline decides the throttle it carries):
    /// - latency: the old gear drives on the pedals as they are (the actuator has not started).
    /// - gear out (disengage): no clutch capacity. An upshift passes zero throttle with
    ///   `shift_cut`, so the unloaded engine's own braking pulls its speed down toward the next
    ///   gear's instead of flaring on the cut share alone; a downshift passes a blip throttle
    ///   (no cut) proportional to the error to the target gear's gearbox speed, the sources'
    ///   downshift blip (`notes/vehicle-dynamics-driveline.md` "Gearbox and shifting").
    /// - engage: the gear is in, capacity ramps with `factor`, the cut is off and the
    ///   throttle passed ramps back to the pedal over the phase (an out-of-neutral engagement
    ///   passes the pedal uncut throughout: the driver works the clutch pedal there).
    pub fn advance(mut self, dt: f32, pedal_throttle: f32, blip: f32) -> ShiftStep {
        let mut inputs = ShiftInputs::none(pedal_throttle);
        if self.latency_left > 0.0 {
            // The latency: the core's delay between the request and the actuator starting. Nothing
            // has moved yet, so the old gear drives on the pedals as they are.
            self.latency_left -= dt;
            ShiftStep { next: Some(self), gear: None, inputs }
        } else if self.out_left > 0.0 {
            self.out_left -= dt;
            inputs.factor = 0.0;
            match self.kind {
                ShiftKind::Down => inputs.throttle = pedal_throttle.max(blip),
                _ => {
                    inputs.throttle = 0.0;
                    inputs.cut = true;
                }
            }
            let gear = (self.out_left <= 0.0).then_some(self.target);
            ShiftStep { next: Some(self), gear, inputs }
        } else {
            // The gear is in from the engage phase's first step (for an out-of-neutral shift it
            // was set as the gear-out phase ended; a neutral engagement sets it here).
            self.engage_left -= dt;
            let ramp = if self.engage_total > 0.0 {
                1.0 - (self.engage_left / self.engage_total).clamp(0.0, 1.0)
            } else {
                1.0
            };
            inputs.factor = ramp;
            inputs.throttle = match self.kind {
                ShiftKind::Down => pedal_throttle.max(blip) * ramp,
                ShiftKind::NeutralIn => pedal_throttle,
                ShiftKind::Up => pedal_throttle * ramp,
            };
            ShiftStep { next: (self.engage_left > 0.0).then_some(self), gear: Some(self.target), inputs }
        }
    }
}

/// Whether the driver's own hand and foot make the shift, so none of the phases' simulated ones run: a gear selected
/// directly (the lever) with the clutch pedal in, or taken out with the throttle lifted.
fn by_hand(target: i32, control: &CarControl) -> bool {
    let clutch_in = bite_fraction(control.clutch) < defaults::HAND_SHIFT_CLUTCH;
    let lifted = target == 0 && control.throttle <= defaults::HAND_SHIFT_THROTTLE;
    control.flags & 0x04 != 0 && (clutch_in || lifted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shift_by_lever_and_pedals_is_the_driver_s() {
        let select = CarControl { flags: 0x04, ..CarControl::default() };
        // The clutch in: any gear, at any throttle.
        assert!(by_hand(3, &CarControl { clutch: 1.0, throttle: 1.0, ..select }));
        assert!(by_hand(0, &CarControl { clutch: 0.35, throttle: 1.0, ..select }));
        // Without it only out of gear, the throttle lifted.
        assert!(by_hand(0, &CarControl { throttle: 0.1, ..select }));
        assert!(!by_hand(0, &CarControl { throttle: 0.5, ..select }));
        assert!(!by_hand(3, &CarControl { throttle: 0.1, ..select }));
        // The gear up and down actions keep the simulated shift.
        assert!(!by_hand(3, &CarControl { clutch: 1.0, flags: 0x01, ..select }));
    }

    #[test]
    fn shift_phases_come_from_the_core_then_the_gearbox_kind() {
        use rbr_car_spec::car::{Driveline as Core, GearboxKind};
        let phases = |d: &Core, down| {
            let p = ShiftPhases::from_core(d, down);
            [p.latency, p.disengage, p.engage]
        };
        // Nothing stated: the old constants both ways.
        let none = Core::default();
        assert_eq!(phases(&none, false), [0.05, 0.08, 0.12]);
        assert_eq!(phases(&none, true), [0.05, 0.08, 0.12]);
        // An NGP pack states all three: they stand both ways, whatever the kind.
        let ngp = Core {
            shift_latency: Some(0.02),
            gear_disengage_time: Some(0.03),
            gear_engage_time: Some(0.04),
            gearbox_kind: Some(GearboxKind::HPattern),
            ..Core::default()
        };
        assert_eq!(phases(&ngp, false), [0.02, 0.03, 0.04]);
        assert_eq!(phases(&ngp, true), [0.02, 0.03, 0.04]);
        // A kind alone: its fallback, the paddle's down 1.5 x its up.
        let paddle = Core { gearbox_kind: Some(GearboxKind::SequentialPaddle), ..Core::default() };
        assert_eq!(phases(&paddle, false), [0.01, 0.015, 0.025]);
        assert_eq!(phases(&paddle, true), [0.015, 0.0225, 0.0375]);
        assert_eq!(
            phases(&Core { gearbox_kind: Some(GearboxKind::HPattern), ..Core::default() }, false),
            [0.05, 0.2, 0.15]
        );
        // AC's whole-shift times set each direction's gear out plus engage, split as the phases are.
        let ac = Core { shift_time_up: Some(0.1), shift_time_down: Some(0.25), ..Core::default() };
        let (up, down) = (phases(&ac, false), phases(&ac, true));
        assert!((up[1] + up[2] - 0.1).abs() < 1e-6 && (up[1] / up[2] - 0.08 / 0.12).abs() < 1e-5, "{up:?}");
        assert!((down[1] + down[2] - 0.25).abs() < 1e-6 && down[0] == 0.05, "{down:?}");
    }
}
