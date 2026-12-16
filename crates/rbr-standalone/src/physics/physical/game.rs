//! [`PhysicalStep`]: the gameplay loop's [`PhysicsStep`] over our car.

use rbr_formats::trk::DriveLineRecord;
use rbr_gameplay::control::CarControl;
use rbr_gameplay::game::{PhysicsStep, StepSample};
use rbr_physics::step::read::StageWorld;
use rbr_physics::step::runner::Playback;
use rerbr_car_contract::{CarPhysics, CarPose};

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

/// The velocity at the centre of gravity projected onto the car's own -Y and +X axes.
fn driving_sample(pose: CarPose, parameter: f32, track: &[DriveLineRecord]) -> StepSample {
    let along = |axis: [f32; 3]| (0..3).map(|i| pose.velocity[i] * axis[i]).sum::<f32>();
    let state = CarState {
        driveline_parameter: parameter,
        velocity: pose.velocity,
        position: pose.position,
        // `CCar` +0x15f8: the body's forward velocity (`-MB560[1]`).
        notify_a_speed: along(pose.forward()),
    };
    StepSample { stick_lateral_speed: Some(along(pose.rotate([1.0, 0.0, 0.0]))), ..state.sample(track) }
}

impl PhysicsStep for PhysicalStep<'_, '_> {
    fn step(&mut self, control: Option<CarControl>, _index: u32, inside_step: &mut dyn FnMut(StepSample)) {
        let control = self.car.assisted(start_hold(control.unwrap_or_default(), self.start_pending));
        self.car.step(self.dt, control, self.world);
        self.car.after_assisted_step(self.dt, self.world);
        let sample = driving_sample(self.car.pose(), self.car.parameter(), self.track);
        let outside_assistance = self.car.take_outside_assistance();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_slide_releases_the_stick_in_the_cars_frame() {
        use rbr_formats::markers::StageMarkers;
        use rbr_gameplay::filter::Grid;
        use rbr_gameplay::game::{FrameInput, Game};
        use rbr_gameplay::ini::Ini;
        use rbr_gameplay::markers::MarkerSettings;
        use rbr_gameplay::stage::Stage;
        use rbr_gameplay::steering::{Steering, Stick, BUTTON_CELL, STICK_CELL};

        struct Motion(StepSample);
        impl PhysicsStep for Motion {
            fn step(&mut self, _: Option<CarControl>, _: u32, inside_step: &mut dyn FnMut(StepSample)) {
                inside_step(self.0);
            }
        }

        let stick = Stick::default();
        let drive = |slip: f32, cell| {
            // Pitch and yaw keep the test independent of the world's horizontal axes. Vertical
            // motion in the car's frame must not change the slip angle.
            let mut pose = CarPose {
                position: [0.0; 3],
                orientation: glam::Quat::from_euler(glam::EulerRot::ZYX, 1.2, 0.3, -0.2).to_array(),
                velocity: [0.0; 3],
            };
            pose.velocity = pose.rotate([25.0 * slip.to_radians().tan(), -25.0, 6.0]);
            let mut physics = Motion(driving_sample(pose, 0.0, &[]));
            let dt = 0.007_f32;
            let mut game = Game::new(
                Stage::driving(11, 5),
                Grid::from_settings(&Ini::parse("")),
                &StageMarkers { keys: Vec::new() },
                Vec::new(),
                dt,
                0.0,
                MarkerSettings::default(),
            );
            game.set_steering(Steering { stick: Some(stick), keys: Some(stick.rates) });
            let mut input = FrameInput::default();
            input.raw.select[0] = cell;
            input.raw.channels[0] = if cell == STICK_CELL { 0.5 } else { 1.0 };
            let mut output = 0.0;
            for i in 1..=120 {
                let frame = game.frame(f64::from(dt) * f64::from(i), input, &mut physics);
                output = frame.substeps.last().unwrap().control.unwrap().steering;
            }
            output
        };
        for slip in [0.0, -20.0, 20.0, -40.0, 40.0, 55.0] {
            let actual = drive(slip, STICK_CELL);
            let expected = stick.preview(25.0, slip).target(0.5);
            assert!((actual - expected).abs() < 1e-5, "{slip}°: {actual} vs {expected}");
        }
        assert!((drive(40.0, BUTTON_CELL) - drive(0.0, BUTTON_CELL)).abs() < 1e-5);
    }
}
