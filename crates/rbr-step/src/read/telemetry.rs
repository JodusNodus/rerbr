//! NGP's UDP telemetry packet's inputs: [`TelemetryState`] is what `live/telemetry.rs::packet` takes as plain values
//! (one call per frame), filled by [`telemetry_state`].

use rbr_physics::car_body::layout::{brake_disc, brake_pressures, drive_line_position_at, BrakeDisc};
use rbr_physics::car_body::store::CarStore;
use rbr_physics::engine_driveline::layout::{engine_telemetry, EngineObjects, EngineTelemetry};
use rbr_physics::rigid_body::layout::{car_motion, CarMotion};
use rbr_physics::tyre::layout::{is_built, Frame};
use rbr_physics::wheel::layout::{wheel_strut, WheelStrut, TYRE_SCRATCH};

use super::state;
use crate::runner::Runner;

/// A wheel's inputs for the packet, in the image's units.
#[derive(Clone, Debug, PartialEq)]
pub struct TelemetryWheel {
    pub exists: bool,
    pub brake: BrakeDisc,
    pub strut: Option<WheelStrut>,
    pub helper_spring_active: i32,
    pub damper_damage: f32,
    pub tyre: Option<TelemetryTyre>,
}

/// A wheel's tyre inputs for the packet, in the image's units.
#[derive(Clone, Debug, PartialEq)]
pub struct TelemetryTyre {
    pub frame: Frame,
    pub inner_air_temperature: f32,
}

/// What [`crate::live::telemetry::packet`] takes besides the game: the
/// image's words in plain structs, filled in one call.
#[derive(Clone, Debug, PartialEq)]
pub struct TelemetryState {
    pub parameter: f32,
    pub drive_speed_key: f32,
    pub eff_wheel_radius: f32,
    pub gear: u32,
    pub motion: CarMotion,
    pub pressures: rbr_physics::car_body::layout::BrakePressures,
    pub engine: EngineTelemetry,
    pub wheels: [TelemetryWheel; 4],
}

/// [`TelemetryState`] for the car after the step.
pub fn telemetry_state(runner: &Runner) -> TelemetryState {
    state(runner, |s| {
        let car = s.car;
        let drive = s.drive();
        let (eff_wheel_radius, motion) = s.car(|view, car| (view.eff_wheel_radius(car), car_motion(view, car)));
        let wheels = std::array::from_fn(|i| {
            let wheel = s.wheel(i as u32);
            let brake = brake_disc(&s.mem, car, i as u32);
            if wheel == 0 {
                return TelemetryWheel {
                    exists: false,
                    brake,
                    strut: None,
                    helper_spring_active: 0,
                    damper_damage: 0.0,
                    tyre: None,
                };
            }
            let strut = s.strut(wheel);
            let tyre = is_built(&s.mem, wheel + TYRE_SCRATCH).then(|| {
                let frame = s.tyre(wheel);
                TelemetryTyre { frame, inner_air_temperature: frame.state.inner_air_temperature }
            });
            TelemetryWheel {
                exists: true,
                brake,
                strut: Some(wheel_strut(&s.wheel_view(), wheel)),
                helper_spring_active: strut.controller.mode,
                damper_damage: strut.fade.amount,
                tyre,
            }
        });
        TelemetryState {
            parameter: s.solid_f32(drive_line_position_at(car)),
            drive_speed_key: drive.drive_speed_key,
            eff_wheel_radius,
            gear: drive.gear as u32,
            motion,
            pressures: brake_pressures(&s.mem, car),
            engine: s.engine(
                |e, engine| engine_telemetry(e, EngineObjects::at(e, engine).state),
                |mem, engine| engine_telemetry(mem, EngineObjects::at(mem, engine).state),
            ),
            wheels,
        }
    })
}
