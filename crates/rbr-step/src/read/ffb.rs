use crate::runner::{Runner, CAR_PTR};
use rbr_physics::store::typed::Typed;

/// Force-feedback inputs from the lowered image: the rack ratio, the
/// sensitivity, whether the output is muted and the override timer, plus the
/// forward speed. Plain values for the wheel-force curve and the texture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FfbInputs {
    pub rack_ratio: f32,
    pub max_torque: f32,
    pub muted: bool,
    pub override_timer: f32,
    pub forward_speed: f32,
}

/// [`FfbInputs`] for the car after the step.
pub fn ffb_inputs(runner: &Runner) -> FfbInputs {
    use super::car_view;
    use rbr_physics::car_body::store::CarStore;
    use rbr_physics::mem::Mem;
    let mut mem = runner.unheld_image().clone();
    let car = mem.u32(CAR_PTR);
    let inputs = |mem: &mut Mem, held: Option<&Typed>| {
        let view = car_view(mem, held);
        FfbInputs {
            rack_ratio: view.steering_rack_ratio(car),
            max_torque: view.max_ff_torque(car),
            muted: view.ffb_muted(car),
            override_timer: view.override_timer(car),
            forward_speed: view.forward_speed(car),
        }
    };
    runner.with_held(|t| inputs(&mut mem, Some(t))).unwrap_or_else(|| inputs(&mut mem, None))
}

/// The steering torque from the front tyres with the mechanical trail
/// `trail` (m), in the units of the car's filtered torque. Same value as the
/// previous standalone `tyre_ffb::torque` (lowers once): the aligning moment
/// plus the trail times the lateral force, about the contact normal, through
/// the steering gain and the rack ratio, faded below 1 m/s.
pub fn tyre_torque(runner: &Runner, trail: f32) -> f32 {
    use super::{car_view, tyre_frame};
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::car_body::store::CarStore;
    use rbr_physics::mem::Mem;
    use rbr_physics::wheel::layout::{slot as wheel_slot, WheelView, TYRE_SCRATCH};
    use rbr_physics::wheel::layout::WheelStore;
    const ROLLING_SPEED: f32 = 1.0;
    let mut mem = runner.unheld_image().clone();
    let car = mem.u32(CAR_PTR);
    let wheels = [mem.u32(wheel_list_at(car, 0)), mem.u32(wheel_list_at(car, 1))];
    let torque = |mem: &mut Mem, held: Option<&Typed>| {
        let scratches = wheels.map(|wheel| tyre_frame(mem, held, wheel + TYRE_SCRATCH).scratch);
        let rack = car_view(mem, held).steering_rack_ratio(car);
        let view = WheelView::new(mem, held.map(|t| &t.car.wheels));
        let sum: f32 = wheels
            .into_iter()
            .zip(scratches)
            .filter(|(wheel, _)| view.get(*wheel, wheel_slot::on_ground) != 0)
            .map(|(wheel, s)| {
                let rolling = (s.contact_velocity[1] / ROLLING_SPEED).clamp(-1.0, 1.0);
                let moment = rolling * (s.pneumatic_trail + trail) * s.lateral_force;
                moment * s.contact_frame.normal.z * (view.get(wheel, wheel_slot::inv_arm) * view.get(wheel, wheel_slot::inv_rack)).abs()
            })
            .sum();
        -rack.abs() * sum
    };
    runner.with_held(|t| torque(&mut mem, Some(t))).unwrap_or_else(|| torque(&mut mem, None))
}

/// A steered wheel's tyre for the caster trail: its effective radius (m)
/// and its contact's longitudinal velocity (m/s, for the low-speed fade).
/// `None` for a wheel not built.
pub fn steered_wheel_tyre(runner: &Runner, wheel: u32) -> Option<(f32, f32)> {
    use super::tyre_frame;
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::TYRE_SCRATCH;
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    let addr = mem.u32(wheel_list_at(car, wheel));
    if addr == 0 {
        return None;
    }
    let scratch = addr + TYRE_SCRATCH;
    let tyre = runner
        .with_held(|t| tyre_frame(mem, Some(t), scratch))
        .unwrap_or_else(|| frame_of(mem, scratch));
    Some((tyre.state.effective_radius, tyre.scratch.contact_velocity[1]))
}

/// [`steered_wheel_tyre`] for each entry of `step` (the frame's last step),
/// in order, with the rack ratio that puts their sum in NGP's torque units.
pub fn caster_inputs(
    runner: &Runner,
    step: &[rbr_physics::wheel::layout::SteerTorque],
) -> (Vec<Option<(f32, f32)>>, f32) {
    use super::{car_view, tyre_frame};
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::car_body::store::CarStore;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::TYRE_SCRATCH;
    let mut mem = runner.unheld_image().clone();
    let car = mem.u32(CAR_PTR);
    let inputs = step
        .iter()
        .map(|t| {
            let addr = mem.u32(wheel_list_at(car, t.wheel));
            (addr != 0).then(|| {
                let scratch = addr + TYRE_SCRATCH;
                let tyre = runner
                    .with_held(|t| tyre_frame(&mem, Some(t), scratch))
                    .unwrap_or_else(|| frame_of(&mem, scratch));
                (tyre.state.effective_radius, tyre.scratch.contact_velocity[1])
            })
        })
        .collect();
    let rack = runner
        .with_held(|t| car_view(&mut mem, Some(t)).steering_rack_ratio(car))
        .unwrap_or_else(|| mem.steering_rack_ratio(car));
    (inputs, rack)
}

/// The force the wheel gets, in [-1, 1] before the player's settings:
/// `torque` through NGP's curve at the car's sensitivity, 0 while muted or
/// the override timer runs.
pub fn ffb_force(runner: &Runner, torque: f32) -> f32 {
    use super::car_view;
    use rbr_physics::car_body::store::CarStore;
    use rbr_physics::mem::Mem;
    let mut mem = runner.unheld_image().clone();
    let car = mem.u32(CAR_PTR);
    let force = |mem: &mut Mem, held: Option<&Typed>| {
        let view = car_view(mem, held);
        let torque = if view.override_timer(car) > 0.0 { 0.0 } else { torque };
        rbr_physics::car_body::ffb_curve::curve(torque, view.ffb_muted(car), view.max_ff_torque(car))
    };
    runner.with_held(|t| force(&mut mem, Some(t))).unwrap_or_else(|| force(&mut mem, None))
}

/// A wheel's tyre for the synthetic road profile: its vertical stiffness
/// (N/m) and normal load (N) to work the elevation through, and the surface
/// blend for its roughness: the two classes and the second's weight, plus
/// the loose soil's thickness (m). `None` for a wheel not built. Lowers once
/// per call; batch callers use [`synthetic_batch`].
pub fn synthetic_inputs(runner: &Runner, wheel: u32) -> SyntheticInput {
    use super::tyre_frame;
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::{surface_classes, TYRE_SCRATCH};
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    let addr = mem.u32(wheel_list_at(car, wheel));
    if addr == 0 {
        return None;
    }
    let scratch = addr + TYRE_SCRATCH;
    let frame = runner
        .with_held(|t| tyre_frame(mem, Some(t), scratch))
        .unwrap_or_else(|| frame_of(mem, scratch));
    let (classes, blend) = surface_classes(mem, scratch);
    Some((frame.state.vertical_stiffness, frame.scratch.normal_force, classes, blend, frame.scratch.soil_thickness))
}

/// A wheel's synthetic input: [`synthetic_inputs`]'s return.
pub type SyntheticInput = Option<(f32, f32, [u32; 2], f32, f32)>;

/// [`synthetic_inputs`] for the wheels of `torques` (their `wheel` fields),
/// in order. Lowers once.
pub fn synthetic_batch(runner: &Runner, torques: &[rbr_physics::wheel::layout::SteerTorque]) -> Vec<SyntheticInput> {
    use super::tyre_frame;
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::{surface_classes, TYRE_SCRATCH};
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    torques
        .iter()
        .map(|t| {
            let addr = mem.u32(wheel_list_at(car, t.wheel));
            (addr != 0).then(|| {
                let scratch = addr + TYRE_SCRATCH;
                let frame = runner
                    .with_held(|t| tyre_frame(mem, Some(t), scratch))
                    .unwrap_or_else(|| frame_of(mem, scratch));
                let (classes, blend) = surface_classes(mem, scratch);
                (
                    frame.state.vertical_stiffness,
                    frame.scratch.normal_force,
                    classes,
                    blend,
                    frame.scratch.soil_thickness,
                )
            })
        })
        .collect()
}

/// The car's filtered steering torque value after the step (for the
/// autopilot trace).
pub fn ffb_torque_value(runner: &Runner) -> f32 {
    use super::car_view;
    use rbr_physics::car_body::store::CarStore;
    let mut mem = runner.unheld_image().clone();
    let car = mem.u32(CAR_PTR);
    runner
        .with_held(|t| car_view(&mut mem, Some(t)).ffb_torque(car).value)
        .unwrap_or_else(|| mem.ffb_torque(car).value)
}

/// NGP's steering force after the frame, without lowering the held typed
/// state: the car's store over the held state where held, else the unheld
/// image's. Same value as the standalone's previous NGP `wheel_force` path.
pub fn ngp_wheel_force(runner: &Runner) -> f32 {
    use super::car_view;
    let mut mem = runner.unheld_image().clone();
    let car = mem.u32(CAR_PTR);
    runner
        .with_held(|t| {
            rbr_physics::car_body::steering_ffb::force(&car_view(&mut mem, Some(t)), car)
        })
        .unwrap_or_else(|| rbr_physics::car_body::steering_ffb::force(&car_view(&mut mem, None), car))
}

/// The steering record's force after the step (NGP's).
pub fn picture_steering_force(runner: &Runner) -> f32 {
    ngp_wheel_force(runner)
}

/// A wheel's steer-breakdown inputs: its scratch with the surface classes
/// and blend, or `None` when the wheel is missing or not on the ground.
/// Plain values, no addresses.
pub struct SteerWheel {
    pub scratch: rbr_physics::tyre::layout::Scratch,
    pub classes: [u32; 2],
    pub blend: f32,
}

/// The steer breakdown's inputs: the rack, sensitivity, speed, yaw, torque
/// sum and forward speed, with each wheel's steer inputs.
pub struct SteerState {
    pub rack_ratio: f32,
    pub sensitivity: f32,
    pub speed: f32,
    pub yaw: f32,
    pub sum: f32,
    pub forward: f32,
    pub wheels: [Option<SteerWheel>; 4],
}

/// The steer breakdown's inputs.
pub fn steer_state(runner: &Runner) -> SteerState {
    use super::{car_view, tyre_frame};
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::car_body::store::CarStore;
    use rbr_physics::mem::Mem;
    use rbr_physics::wheel::layout::{slot as wheel_slot, surface_classes, TYRE_SCRATCH};
    let mut mem = runner.unheld_image().clone();
    let car = mem.u32(CAR_PTR);
    let wheels: [u32; 4] = std::array::from_fn(|k| mem.u32(wheel_list_at(car, k as u32)));
    let state = |mem: &mut Mem, held: Option<&Typed>| {
        let on_ground: [u32; 4] = wheels.map(|wheel| match held {
            Some(t) => t.car.wheels.read(wheel, wheel_slot::on_ground).unwrap_or_else(|| mem.u32(wheel + wheel_slot::on_ground.at)),
            None => mem.u32(wheel + wheel_slot::on_ground.at),
        });
        let view = car_view(mem, held);
        SteerState {
            rack_ratio: view.steering_rack_ratio(car),
            sensitivity: view.max_ff_torque(car),
            speed: view.speed(car),
            yaw: view.angular_velocity(car).z,
            sum: view.steer_torque_sum(car).value,
            forward: view.forward_speed(car),
            wheels: std::array::from_fn(|k| {
                let wheel = wheels[k];
                if wheel == 0 || on_ground[k] == 0 {
                    return None;
                }
                let scratch = tyre_frame(mem, held, wheel + TYRE_SCRATCH).scratch;
                let (classes, blend) = surface_classes(mem, wheel + TYRE_SCRATCH);
                Some(SteerWheel { scratch, classes, blend })
            }),
        }
    };
    runner.with_held(|t| state(&mut mem, Some(t))).unwrap_or_else(|| state(&mut mem, None))
}
