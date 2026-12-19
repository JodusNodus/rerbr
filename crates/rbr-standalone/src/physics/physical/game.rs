//! [`PhysicalStep`]: the gameplay loop's [`PhysicsStep`] over our car.

use rbr_formats::trk::DriveLineRecord;
use rbr_gameplay::control::CarControl;
use rbr_gameplay::game::{PhysicsStep, StepSample};
use rbr_physics::step::read::StageWorld;
use rbr_physics::step::runner::Playback;
use rerbr_car_contract::CarPhysics;

use super::car::Physical;
use crate::physics::{layout, CarState};

/// The gameplay loop's physics over our car: one car step per game substep at the game's step, the sample after
/// the step (as NGP's runner samples the car after its `StepForward`).
pub struct PhysicalStep<'a, 'w> {
    pub car: &'a mut Physical,
    pub world: &'a mut StageWorld<'w>,
    /// The booted stage's image, for the static drive-line reads.
    pub playback: &'a Playback,
    pub track: &'a [DriveLineRecord],
    pub dt: f32,
    /// The race's start is pending (the countdown): with no throttle the car stands on its brakes
    /// ([`start_hold`]).
    pub start_pending: bool,
}

/// The load's settle in a world without a car: each substep reports the car standing at the stage's start, at the
/// drive line's first point. Our car comes after the settle ([`crate::live::Live::set_physical_car`]).
pub struct Standing(StepSample);

impl Standing {
    pub fn at(position: [f32; 3], track: &[DriveLineRecord]) -> Self {
        let sample = CarState { driveline_parameter: 0.0, velocity: [0.0; 3], position, notify_a_speed: 0.0 };
        Standing(sample.sample(track))
    }
}

impl PhysicsStep for Standing {
    fn step(&mut self, _control: Option<CarControl>, _index: u32, inside_step: &mut dyn FnMut(StepSample)) {
        inside_step(self.0);
    }
}

/// The control in the countdown: with no throttle, foot brake and handbrake on, so the car stays where it was placed
/// (NGP's parked car holds on the start's slope; ours rolled off a 3 % slope on RSF 504 into the jump start in about
/// 5 s). With throttle the player's control as it is: a launch before the go still jumps the start.
fn start_hold(control: CarControl, start_pending: bool) -> CarControl {
    match start_pending && control.throttle <= 0.0 {
        true => CarControl { brake: control.brake.max(1.0), handbrake: control.handbrake.max(1.0), ..control },
        false => control,
    }
}

impl PhysicsStep for PhysicalStep<'_, '_> {
    fn step(&mut self, control: Option<CarControl>, _index: u32, inside_step: &mut dyn FnMut(StepSample)) {
        let control = self.car.assisted(start_hold(control.unwrap_or_default(), self.start_pending));
        self.car.step(self.dt, control, self.world);
        self.car.after_assisted_step(self.dt, self.world);
        let pose = self.car.pose();
        let outside_assistance = self.car.take_outside_assistance();
        let sample = CarState {
            driveline_parameter: self.car.parameter(),
            velocity: pose.velocity,
            position: pose.position,
            // `CCar` +0x15f8: the body's forward velocity (`-MB560[1]`).
            notify_a_speed: {
                let forward = pose.forward();
                (0..3).map(|i| pose.velocity[i] * forward[i]).sum()
            },
        }
        .sample(self.track);
        // The walls' emit is the school's: inside an emitting wall, or across its edge.
        let emitted = self.car.walls().emitted();
        inside_step(StepSample {
            outside_assistance,
            character_hit: self.car.take_character_hit(),
            wall_inside: emitted == Some(false),
            wall_crossed: emitted == Some(true),
            wall_contact: Some(self.car.walls().contact()),
            ..sample
        });
    }

    /// The fall rescue's assist ([`Physical::assist`]): placed after the countdown, its code with the next sample.
    fn assist(&mut self) {
        self.car.assist();
    }

    fn assist_held(&mut self) {
        self.car.assist_held();
    }

    fn clear_wall_contact(&mut self) {
        self.car.clear_wall_contact();
    }

    fn drive_gear(&self) -> Option<u32> {
        Some((self.car.car.drive().gear + 1).max(0) as u32)
    }

    fn drive_line_point(&self, distance: f32) -> Option<[f32; 3]> {
        Some(layout::drive_line_point(self.playback, distance))
    }
}
