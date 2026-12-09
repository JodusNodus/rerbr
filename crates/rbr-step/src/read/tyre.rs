use rbr_physics::car_body::layout::wheel_list_at;

use crate::runner::{Runner, CAR_PTR};

/// The tyre terms of the last step by wheel index: each kept term with the
/// wheel whose scratch it ran on. The wheels' pointers are not held, so the
/// image is not lowered. Same semantics as the previous
/// `accumulate_tyre_terms` (unheld image).
pub fn tyre_terms(runner: &Runner) -> Vec<(usize, Option<f32>)> {
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    let wheels: [u32; 4] = std::array::from_fn(|k| mem.u32(wheel_list_at(car, k as u32)));
    let scratch_of = |wheel: u32| wheel.wrapping_add(rbr_physics::wheel::layout::TYRE_SCRATCH);
    let mut out = Vec::new();
    for (scratch, term) in runner.take_tyre_terms() {
        if let Some(k) = wheels.iter().position(|&w| w != 0 && scratch_of(w) == scratch) {
            out.push((k, term));
        }
    }
    out
}

/// The car's wheels' tyres, for a tyre model: each one's scratch with its
/// type's tables, as NGP's car init left them.
pub fn tyre_wheels(runner: &Runner) -> Vec<rbr_tyre::Wheel> {
    use rbr_physics::tyre::layout::{TyreDef, TyreImage, DEF};
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    (0..4)
        .map(|k| mem.u32(wheel_list_at(car, k)))
        .filter(|&w| w != 0)
        .map(|w| w + rbr_physics::wheel::layout::TYRE_SCRATCH)
        .map(|scratch| {
            let def = mem.u32(scratch + DEF);
            let (friction, slope, wetness, setup) = runner
                .with_held(|t| {
                    t.defs.tyre(def).map(|held| {
                        (held.base_friction, held.wet_slope, held.design_wetness, held.setup(mem, def))
                    })
                })
                .flatten()
                .unwrap_or_else(|| {
                    let lifted = TyreDef::lift(mem, def);
                    (
                        lifted.base_friction,
                        lifted.wet_slope,
                        lifted.design_wetness,
                        TyreImage::of(mem, scratch).setup(mem),
                    )
                });
            rbr_tyre::Wheel {
                class_friction: friction,
                class_wet_slope: slope,
                design_wetness: wetness,
                ..rbr_tyre::Wheel::new(scratch, &setup)
            }
        })
        .collect()
}

/// Each wheel's tyre temperatures and wear for the HUD (TYR1), from the
/// tyre's frame after the step; zeros for a wheel not built.
pub fn tyre_temperatures(runner: &Runner) -> [rbr_recording::tyre::Tyre; 4] {
    use super::tyre_frame;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::TYRE_SCRATCH;
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    std::array::from_fn(|k| {
        let wheel = mem.u32(wheel_list_at(car, k as u32));
        if wheel == 0 {
            return rbr_recording::tyre::Tyre::default();
        }
        let scratch = wheel + TYRE_SCRATCH;
        if !rbr_physics::tyre::layout::is_built(mem, scratch) {
            return rbr_recording::tyre::Tyre::default();
        }
        let frame = runner
            .with_held(|t| tyre_frame(mem, Some(t), scratch))
            .unwrap_or_else(|| frame_of(mem, scratch));
        let (state, setup) = (&frame.state, &frame.setup);
        let (axis, friction) = (&setup.temperature_axis, &setup.rubber_friction_by_temperature);
        let best = (0..friction.count() as i32)
            .max_by(|a, b| friction.at(*a).unwrap_or(0.0).total_cmp(&friction.at(*b).unwrap_or(0.0)));
        rbr_recording::tyre::Tyre {
            surface: state.surface_temperature.iter().sum::<f32>() / state.surface_temperature.len() as f32,
            tread: state.tread_temperature,
            grip: frame.scratch.temperature_grip,
            optimum: best.and_then(|i| axis.at(i)).unwrap_or(0.0),
            wear: frame.scratch.wear.iter().sum::<f32>() / frame.scratch.wear.len() as f32,
        }
    })
}

/// Each wheel's tyre `HubOffset`, 0 for a wheel not built.
pub fn hub_offsets(runner: &Runner) -> [f32; 4] {
    use super::held_or;
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    std::array::from_fn(|k| {
        let wheel = mem.u32(wheel_list_at(car, k as u32));
        if wheel == 0 {
            return 0.0;
        }
        let tail = mem.u32(wheel + rbr_physics::wheel::layout::TYRE_DEF);
        if tail == 0 {
            return 0.0;
        }
        held_or(
            runner,
            |_, held| held.defs.tyre(tail).map(|d| d.hub_offset),
            |mem| mem.f32(tail + rbr_physics::wheel::layout::TYRE_DEF_HUB_OFFSET),
        )
    })
}

/// SND1's damper words and strut velocities for a frame: each wheel's emitted
/// damper payload, falling back to its image words for a strut with no event.
pub fn damper_frame(
    runner: &Runner,
    events: &[(u32, rbr_physics::spring_damper::DamperSignal)],
) -> ([[u32; rbr_recording::sound::DAMPER_WORDS]; 4], [f32; 4]) {
    use rbr_physics::wheel::layout::{slot as wheel_slot, DAMPER_SIGNAL, STRUT, STRUT_VEL};
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    let wheels: [u32; 4] = std::array::from_fn(|k| mem.u32(wheel_list_at(car, k as u32)));
    // The struts' signal words and the wheels' strut velocities where the step holds them (the reset ran on the held
    // state): the image's words are the same numbers once lowered.
    let held = runner.with_held(|t| {
        let struts = t.car.struts.borrow();
        wheels.map(|wheel| {
            let signal = struts
                .id_of(wheel + STRUT)
                .and_then(|id| struts.struts.0[id.0].as_ref().map(|s| s.controller.signal));
            let velocity = t.car.wheels.read(wheel, wheel_slot::strut_velocity);
            (signal, velocity)
        })
    });
    let by_strut = |k: usize| {
        let wheel = wheels[k];
        events.iter().find(|&&(strut, _)| strut == wheel + STRUT).map(|&(_, signal)| signal)
    };
    let words = std::array::from_fn(|k| match by_strut(k) {
        Some(signal) => [
            signal.owner_id,
            signal.peak_velocity.to_bits(),
            signal.bump_velocity.to_bits(),
            signal.droop_velocity.to_bits(),
            signal.valid as u32,
        ],
        None => match held.as_ref().and_then(|held| held[k].0) {
            Some(signal) => [
                signal.owner_id,
                signal.peak_velocity.to_bits(),
                signal.bump_velocity.to_bits(),
                signal.droop_velocity.to_bits(),
                signal.valid as u32,
            ],
            None => {
                let wheel = wheels[k];
                if wheel == 0 {
                    [0; rbr_recording::sound::DAMPER_WORDS]
                } else {
                    std::array::from_fn(|i| mem.u32(wheel + DAMPER_SIGNAL + 4 * i as u32))
                }
            }
        },
    });
    let velocity = std::array::from_fn(|k| match by_strut(k) {
        Some(signal) => signal.peak_velocity,
        None => held
            .as_ref()
            .and_then(|held| held[k].1)
            .unwrap_or_else(|| mem.f32(wheels[k] + STRUT_VEL)),
    });
    (words, velocity)
}

/// The damper frame from its image, for the standalone's tests (which build a
/// `Mem` directly). Production calls [`damper_frame`].
pub fn damper_frame_mem(
    mem: &rbr_physics::mem::Mem,
    events: &[(u32, rbr_physics::spring_damper::DamperSignal)],
) -> ([[u32; rbr_recording::sound::DAMPER_WORDS]; 4], [f32; 4]) {
    use rbr_physics::wheel::layout::{DAMPER_SIGNAL, STRUT, STRUT_VEL};
    use rbr_recording::sound::DAMPER_WORDS;
    let car = mem.u32(CAR_PTR);
    let wheel_at = |k: usize| mem.u32(wheel_list_at(car, k as u32));
    let by_strut = |k: usize| {
        let wheel = wheel_at(k);
        events.iter().find(|&&(strut, _)| strut == wheel + STRUT).map(|&(_, signal)| signal)
    };
    let words = std::array::from_fn(|k| match by_strut(k) {
        Some(signal) => [
            signal.owner_id,
            signal.peak_velocity.to_bits(),
            signal.bump_velocity.to_bits(),
            signal.droop_velocity.to_bits(),
            signal.valid as u32,
        ],
        None => {
            let wheel = wheel_at(k);
            if wheel == 0 {
                [0; DAMPER_WORDS]
            } else {
                std::array::from_fn(|i| mem.u32(wheel + DAMPER_SIGNAL + 4 * i as u32))
            }
        }
    });
    let velocity = std::array::from_fn(|k| match by_strut(k) {
        Some(signal) => signal.peak_velocity,
        None => mem.f32(wheel_at(k) + STRUT_VEL),
    });
    (words, velocity)
}

/// SND1's damper payloads for a frame, with the wheel frame finish's damper
/// reset the physics step does not run: the strut addresses via layout (no
/// new offsets), reset, then the emitted signals' frame. Uses the unheld
/// image for the pointers, as before, lowering once after the reset.
pub fn damper_payloads(runner: &Runner) -> ([[u32; rbr_recording::sound::DAMPER_WORDS]; 4], [f32; 4]) {
    use rbr_physics::wheel::layout::STRUT;
    let struts = {
        let mem = runner.unheld_image();
        let car = mem.u32(CAR_PTR);
        std::array::from_fn(|k| mem.u32(wheel_list_at(car, k as u32)) + STRUT)
    };
    runner.reset_strut_dampers(struts);
    damper_frame(runner, &runner.take_damper_signals())
}

/// Each wheel's tyre scratch, for the replay trace's wheel columns.
pub fn replay_scratches(runner: &Runner) -> [rbr_physics::tyre::layout::Scratch; 4] {
    use super::tyre_frame;
    use rbr_physics::tyre::layout::frame_of;
    use rbr_physics::wheel::layout::TYRE_SCRATCH;
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    std::array::from_fn(|k| {
        let scratch = mem.u32(wheel_list_at(car, k as u32)) + TYRE_SCRATCH;
        runner
            .with_held(|t| tyre_frame(mem, Some(t), scratch))
            .unwrap_or_else(|| frame_of(mem, scratch))
            .scratch
    })
}
