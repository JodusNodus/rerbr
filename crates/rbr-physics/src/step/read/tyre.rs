use crate::spring_damper::DamperSignal;
use crate::wheel::layout::{slot as wheel_slot, WheelStore, STRUT, TYRE_SCRATCH};

use super::state;
use crate::step::runner::Runner;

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

/// Each of `wheels`' strut velocity and damper signal for a frame: the payload its strut emitted (`events`, by strut),
/// whose peak is the frame's velocity, else what `rest` reads of the wheel as it stands.
fn damper_frame_of(
    wheels: [u32; 4],
    events: &[(u32, DamperSignal)],
    mut rest: impl FnMut(u32) -> (f32, DamperSignal),
) -> [(f32, DamperSignal); 4] {
    wheels.map(|wheel| match events.iter().find(|&&(strut, _)| strut == wheel + STRUT) {
        Some(&(_, signal)) => (signal.peak_velocity, signal),
        None => rest(wheel),
    })
}

/// Each wheel's strut velocity and damper signal for a frame of the sound: the damper payload its strut emitted
/// (`events`), falling back to the strut's velocity and signal for one with no event.
pub fn damper_frame(runner: &Runner, events: &[(u32, DamperSignal)]) -> [(f32, DamperSignal); 4] {
    state(runner, |s| {
        damper_frame_of(s.wheels(), events, |wheel| {
            let signal = if wheel == 0 { DamperSignal::default() } else { s.strut(wheel).controller.signal };
            (s.wheel_view().get(wheel, wheel_slot::strut_velocity), signal)
        })
    })
}

/// [`damper_frame`] with the wheel frame finish's damper reset, which the physics step does not run: the reset, then
/// the emitted signals' frame.
pub fn damper_payloads(runner: &Runner) -> [(f32, DamperSignal); 4] {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strut_s_emitted_payload_stands_for_what_its_wheel_reads() {
        let stands = (2.5, DamperSignal { bump_velocity: 1.0, valid: 1, ..DamperSignal::default() });
        let sent = DamperSignal { peak_velocity: 3.5, bump_velocity: 0.5, valid: 1, ..DamperSignal::default() };
        let wheels = [0x20000, 0x21000, 0x22000, 0x23000];
        let frame = damper_frame_of(wheels, &[(wheels[1] + STRUT, sent)], |_| stands);
        assert_eq!(frame, [stands, (3.5, sent), stands, stands]);
    }
}
