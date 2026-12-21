use crate::car_body::layout::wheel_list_at;
use crate::spring_damper::DamperSignal;
use crate::wheel::layout::{slot as wheel_slot, WheelStore, DAMPER_SIGNAL, STRUT, STRUT_VEL, TYRE_SCRATCH};
use rbr_recording::sound::DAMPER_WORDS;

use super::state;
use crate::step::runner::{Runner, CAR_PTR};

/// The tyre terms of the last step by wheel index: each kept term with the wheel whose scratch it ran on.
pub fn tyre_terms(runner: &Runner) -> Vec<(usize, Option<f32>)> {
    let wheels = state(runner, |s| s.wheels());
    runner
        .take_tyre_terms()
        .into_iter()
        .filter_map(|(scratch, term)| {
            let k = wheels.iter().position(|&wheel| wheel != 0 && wheel.wrapping_add(TYRE_SCRATCH) == scratch)?;
            Some((k, term))
        })
        .collect()
}

/// One wheel's tyre tables and per-class friction, as NGP's car init left them.
pub struct TyreWheelSpec {
    pub scratch: u32,
    pub setup: crate::tyre::layout::Setup,
    pub class_friction: [f32; 6],
    pub class_wet_slope: [f32; 6],
    pub design_wetness: f32,
}

/// The car's wheels' tyres, for a tyre model: each one's scratch with its type's tables, as NGP's car init left
/// them.
pub fn tyre_wheels(runner: &Runner) -> Vec<TyreWheelSpec> {
    state(runner, |s| {
        let t = s.held.expect("the tyres are read from the held state");
        s.wheels()
            .into_iter()
            .filter(|&wheel| wheel != 0)
            .map(|wheel| {
                let scratch = wheel + TYRE_SCRATCH;
                let def = crate::tyre::layout::car::def_pointer(t, scratch);
                let def = t.defs.tyre(def).expect("the tyre's definition is held");
                let setup = def.setup();
                TyreWheelSpec {
                    scratch,
                    setup,
                    class_friction: def.base_friction,
                    class_wet_slope: def.wet_slope,
                    design_wetness: def.design_wetness,
                }
            })
            .collect()
    })
}

/// Each wheel's tyre temperatures and wear for the HUD (TYR1), from the tyre after the step; zeros for a wheel not
/// built.
pub fn tyre_temperatures(runner: &Runner) -> [rbr_recording::tyre::Tyre; 4] {
    state(runner, |s| {
        s.wheels().map(|wheel| {
            if wheel == 0 || !s.tyre_built(wheel) {
                return rbr_recording::tyre::Tyre::default();
            }
            let tyre = s.tyre(wheel);
            let (axis, friction) = (&tyre.setup.temperature_axis, &tyre.setup.rubber_friction_by_temperature);
            let best = (0..friction.count() as i32)
                .max_by(|a, b| friction.at(*a).unwrap_or(0.0).total_cmp(&friction.at(*b).unwrap_or(0.0)));
            let mean = |values: &[f32]| values.iter().sum::<f32>() / values.len() as f32;
            rbr_recording::tyre::Tyre {
                surface: mean(&tyre.state.surface_temperature),
                tread: tyre.state.tread_temperature,
                grip: tyre.scratch.temperature_grip,
                optimum: best.and_then(|i| axis.at(i)).unwrap_or(0.0),
                wear: mean(&tyre.scratch.wear),
            }
        })
    })
}

/// Each wheel's first material tag as the last probe blend left it (`CWheel::Unk9900`'s stored first tag);
/// `None` for a wheel not built.
pub fn wheel_surface_tags(runner: &Runner) -> [Option<u32>; 4] {
    use crate::wheel::layout::{slot as wheel_slot, WheelStore};
    state(runner, |s| {
        let wheels = s.wheels();
        let view = s.wheel_view();
        wheels.map(|wheel| (wheel != 0).then(|| view.get(wheel, wheel_slot::last_tags)[0]))
    })
}

/// Each wheel's spin rate the step stores (rad/s, the drive's word at `+0xa50`); 0 for a wheel not built.
pub fn wheel_spins(runner: &Runner) -> [f32; 4] {
    use crate::wheel::layout::slot as wheel_slot;
    state(runner, |s| {
        let wheels = s.wheels();
        let view = s.wheel_view();
        wheels.map(|wheel| if wheel == 0 { 0.0 } else { view.get(wheel, wheel_slot::spin_rate) })
    })
}

/// Each wheel's tyre `HubOffset`, 0 for a wheel not built.
pub fn hub_offsets(runner: &Runner) -> [f32; 4] {
    use crate::wheel::layout::{TYRE_DEF, TYRE_DEF_HUB_OFFSET};
    state(runner, |s| {
        s.wheels().map(|wheel| {
            let def = match (wheel, s.held) {
                (0, _) => 0,
                (_, Some(t)) => t.car.wheels.pointers_of(wheel).expect("the car's wheel").tyre_def,
                (_, None) => s.consts.u32(wheel + TYRE_DEF),
            };
            if def == 0 {
                return 0.0;
            }
            match s.held.and_then(|t| t.defs.tyre(def)) {
                Some(held) => held.hub_offset,
                None => s.consts.f32(def + TYRE_DEF_HUB_OFFSET),
            }
        })
    })
}

/// A damper signal as SND1's five words.
fn signal_words(signal: DamperSignal) -> [u32; DAMPER_WORDS] {
    [
        signal.owner_id,
        signal.peak_velocity.to_bits(),
        signal.bump_velocity.to_bits(),
        signal.droop_velocity.to_bits(),
        signal.valid as u32,
    ]
}

/// SND1's damper words and strut velocities of `wheels` for a frame: each wheel's emitted damper payload in
/// `events` (by strut), else what `rest` gives for the wheel (its signal words and strut velocity as they stand).
fn damper_frame_of(
    wheels: [u32; 4],
    events: &[(u32, DamperSignal)],
    mut rest: impl FnMut(u32) -> ([u32; DAMPER_WORDS], f32),
) -> ([[u32; DAMPER_WORDS]; 4], [f32; 4]) {
    let frames = wheels.map(|wheel| match events.iter().find(|&&(strut, _)| strut == wheel + STRUT) {
        Some(&(_, signal)) => (signal_words(signal), signal.peak_velocity),
        None => rest(wheel),
    });
    (frames.map(|(words, _)| words), frames.map(|(_, velocity)| velocity))
}

/// SND1's damper words and strut velocities for a frame: each wheel's emitted damper payload, falling back to its
/// strut's signal and its strut velocity for a strut with no event.
pub fn damper_frame(runner: &Runner, events: &[(u32, DamperSignal)]) -> ([[u32; DAMPER_WORDS]; 4], [f32; 4]) {
    state(runner, |s| {
        damper_frame_of(s.wheels(), events, |wheel| {
            let words = if wheel == 0 { [0; DAMPER_WORDS] } else { signal_words(s.strut(wheel).controller.signal) };
            (words, s.wheel_view().get(wheel, wheel_slot::strut_velocity))
        })
    })
}

/// [`damper_frame`] on an image alone, for the standalone's tests (which build a `Mem` directly).
pub fn damper_frame_mem(mem: &crate::mem::Mem, events: &[(u32, DamperSignal)]) -> ([[u32; DAMPER_WORDS]; 4], [f32; 4]) {
    let car = mem.u32(CAR_PTR);
    let wheels = std::array::from_fn(|k| mem.u32(wheel_list_at(car, k as u32)));
    damper_frame_of(wheels, events, |wheel| {
        let words = if wheel == 0 {
            [0; DAMPER_WORDS]
        } else {
            std::array::from_fn(|i| mem.u32(wheel + DAMPER_SIGNAL + 4 * i as u32))
        };
        (words, mem.f32(wheel + STRUT_VEL))
    })
}

/// SND1's damper payloads for a frame, with the wheel frame finish's damper reset the physics step does not run:
/// the reset, then the emitted signals' frame.
pub fn damper_payloads(runner: &Runner) -> ([[u32; DAMPER_WORDS]; 4], [f32; 4]) {
    let struts = state(runner, |s| s.wheels()).map(|wheel| wheel + STRUT);
    runner.reset_strut_dampers(struts);
    damper_frame(runner, &runner.take_damper_signals())
}

/// Each wheel's current damper peak velocity (m/s), for checking the frame reset without touching the image.
pub fn damper_peaks(runner: &Runner) -> [f32; 4] {
    state(runner, |s| {
        s.wheels().map(|wheel| if wheel == 0 { 0.0 } else { s.strut(wheel).controller.signal.peak_velocity })
    })
}

/// Each wheel's tyre scratch, for the replay trace's wheel columns.
pub fn replay_scratches(runner: &Runner) -> [crate::tyre::layout::Scratch; 4] {
    state(runner, |s| s.wheels().map(|wheel| s.tyre(wheel).scratch))
}
