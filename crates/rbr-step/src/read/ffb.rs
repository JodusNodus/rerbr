use crate::runner::{Runner, CAR_PTR};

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

/// [`FfbInputs`] for the car after the step (lowers once).
pub fn ffb_inputs(runner: &Runner) -> FfbInputs {
    use rbr_physics::car_body::store::CarStore;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    FfbInputs {
        rack_ratio: mem.steering_rack_ratio(car),
        max_torque: mem.max_ff_torque(car),
        muted: mem.ffb_muted(car),
        override_timer: mem.override_timer(car),
        forward_speed: mem.forward_speed(car),
    }
}

/// The steering torque from the front tyres with the mechanical trail
/// `trail` (m), in the units of the car's filtered torque. Same value as the
/// previous standalone `tyre_ffb::torque` (lowers once): the aligning moment
/// plus the trail times the lateral force, about the contact normal, through
/// the steering gain and the rack ratio, faded below 1 m/s.
pub fn tyre_torque(runner: &Runner, trail: f32) -> f32 {
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::car_body::store::CarStore;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::{INV_ARM, INV_RACK, ON_GROUND, TYRE_SCRATCH};
    const ROLLING_SPEED: f32 = 1.0;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let sum: f32 = (0..2)
        .map(|k| mem.u32(wheel_list_at(car, k)))
        .filter(|&wheel| mem.u32(wheel + ON_GROUND) != 0)
        .map(|wheel| {
            let s = frame_of(mem, wheel + TYRE_SCRATCH).scratch;
            let rolling = (s.contact_velocity[1] / ROLLING_SPEED).clamp(-1.0, 1.0);
            let moment = rolling * (s.pneumatic_trail + trail) * s.lateral_force;
            moment * s.contact_frame.normal.z * (mem.f32(wheel + INV_ARM) * mem.f32(wheel + INV_RACK)).abs()
        })
        .sum();
    -mem.steering_rack_ratio(car).abs() * sum
}

/// A steered wheel's tyre for the caster trail: its effective radius (m)
/// and its contact's longitudinal velocity (m/s, for the low-speed fade).
/// `None` for a wheel not built. Lowers once per call; callers that need
/// several wheels should take them from one image via [`caster_inputs`].
pub fn steered_wheel_tyre(runner: &Runner, wheel: u32) -> Option<(f32, f32)> {
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::TYRE_SCRATCH;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let addr = mem.u32(wheel_list_at(car, wheel));
    if addr == 0 {
        return None;
    }
    let tyre = frame_of(mem, addr + TYRE_SCRATCH);
    Some((tyre.state.effective_radius, tyre.scratch.contact_velocity[1]))
}

/// [`steered_wheel_tyre`] for each entry of `step` (the frame's last step),
/// in order, with the rack ratio that puts their sum in NGP's torque units.
/// Lowers once.
pub fn caster_inputs(
    runner: &Runner,
    step: &[rbr_physics::wheel::layout::SteerTorque],
) -> (Vec<Option<(f32, f32)>>, f32) {
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::car_body::store::CarStore;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::TYRE_SCRATCH;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let inputs = step
        .iter()
        .map(|t| {
            let addr = mem.u32(wheel_list_at(car, t.wheel));
            (addr != 0).then(|| {
                let tyre = frame_of(mem, addr + TYRE_SCRATCH);
                (tyre.state.effective_radius, tyre.scratch.contact_velocity[1])
            })
        })
        .collect();
    (inputs, mem.steering_rack_ratio(car))
}

/// The force the wheel gets, in [-1, 1] before the player's settings:
/// `torque` through NGP's curve at the car's sensitivity, 0 while muted or
/// the override timer runs. Lowers once.
pub fn ffb_force(runner: &Runner, torque: f32) -> f32 {
    use rbr_physics::car_body::store::CarStore;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let torque = if mem.override_timer(car) > 0.0 { 0.0 } else { torque };
    rbr_physics::car_body::ffb_curve::curve(torque, mem.ffb_muted(car), mem.max_ff_torque(car))
}

/// A wheel's tyre for the synthetic road profile: its vertical stiffness
/// (N/m) and normal load (N) to work the elevation through, and the surface
/// blend for its roughness: the two classes and the second's weight, plus
/// the loose soil's thickness (m). `None` for a wheel not built. Lowers once
/// per call; batch callers use [`synthetic_batch`].
pub fn synthetic_inputs(runner: &Runner, wheel: u32) -> SyntheticInput {
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::{surface_classes, TYRE_SCRATCH};
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let addr = mem.u32(wheel_list_at(car, wheel));
    if addr == 0 {
        return None;
    }
    let frame = frame_of(mem, addr + TYRE_SCRATCH);
    let (classes, blend) = surface_classes(mem, addr + TYRE_SCRATCH);
    Some((frame.state.vertical_stiffness, frame.scratch.normal_force, classes, blend, frame.scratch.soil_thickness))
}

/// A wheel's synthetic input: [`synthetic_inputs`]'s return.
pub type SyntheticInput = Option<(f32, f32, [u32; 2], f32, f32)>;

/// [`synthetic_inputs`] for the wheels of `torques` (their `wheel` fields),
/// in order. Lowers once.
pub fn synthetic_batch(runner: &Runner, torques: &[rbr_physics::wheel::layout::SteerTorque]) -> Vec<SyntheticInput> {
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::{surface_classes, TYRE_SCRATCH};
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    torques
        .iter()
        .map(|t| {
            let addr = mem.u32(wheel_list_at(car, t.wheel));
            (addr != 0).then(|| {
                let frame = frame_of(mem, addr + TYRE_SCRATCH);
                let (classes, blend) = surface_classes(mem, addr + TYRE_SCRATCH);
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
/// autopilot trace). Lowers once.
pub fn ffb_torque_value(runner: &Runner) -> f32 {
    use rbr_physics::car_body::store::CarStore;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    mem.ffb_torque(car).value
}

/// NGP's steering force after the frame, without lowering the held typed
/// state: the car's store over the held state where held, else the unheld
/// image's. Same value as the standalone's previous NGP `wheel_force` path.
pub fn ngp_wheel_force(runner: &Runner) -> f32 {
    use rbr_physics::car_body::layout::CarView;
    use rbr_physics::store::typed::Typed;
    let mut mem = runner.unheld_image().clone();
    let car = mem.u32(CAR_PTR);
    let force = |mem: &mut rbr_physics::mem::Mem, t: Option<&Typed>| {
        let view = CarView::new(mem, t.map(|t| &t.car.own), t.map(|t| &t.car.wheels));
        let view = view.with_defs(t.map(|t| &t.defs)).with_solids(t.map(|t| &t.solids));
        rbr_physics::car_body::steering_ffb::force(&view, car)
    };
    runner.with_held(|t| force(&mut mem, Some(t))).unwrap_or_else(|| force(&mut mem, None))
}

/// The steering record's force after the step (NGP's, on the lowered image).
/// Lowers once.
pub fn picture_steering_force(runner: &Runner) -> f32 {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    rbr_physics::car_body::steering_ffb::force(mem, car)
}

/// A wheel's steer-breakdown inputs: its scratch with the surface classes
/// and blend, or `None` when the wheel is missing or not on the ground.
/// Plain values, no addresses.
pub struct SteerWheel {
    pub scratch: rbr_physics::tyre::layout::Scratch,
    pub classes: [u32; 2],
    pub blend: f32,
}

/// The steer breakdown's image inputs: the rack, sensitivity, speed, yaw,
/// torque sum and forward speed, with each wheel's steer inputs. Lowers
/// once, as the breakdown did (`Runner::image`).
pub struct SteerState {
    pub rack_ratio: f32,
    pub sensitivity: f32,
    pub speed: f32,
    pub yaw: f32,
    pub sum: f32,
    pub forward: f32,
    pub wheels: [Option<SteerWheel>; 4],
}

/// The steer breakdown's image inputs. Lowers once.
pub fn steer_state(runner: &Runner) -> SteerState {
    use rbr_physics::car_body::layout::wheel_list_at;
    use rbr_physics::car_body::store::CarStore;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::{surface_classes, ON_GROUND, TYRE_SCRATCH};
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    SteerState {
        rack_ratio: mem.steering_rack_ratio(car),
        sensitivity: mem.max_ff_torque(car),
        speed: mem.speed(car),
        yaw: mem.angular_velocity(car).z,
        sum: mem.steer_torque_sum(car).value,
        forward: mem.forward_speed(car),
        wheels: std::array::from_fn(|k| {
            let wheel = mem.u32(wheel_list_at(car, k as u32));
            if wheel == 0 || mem.u32(wheel + ON_GROUND) == 0 {
                return None;
            }
            let scratch = frame_of(mem, wheel + TYRE_SCRATCH).scratch;
            let (classes, blend) = surface_classes(mem, wheel + TYRE_SCRATCH);
            Some(SteerWheel { scratch, classes, blend })
        }),
    }
}
