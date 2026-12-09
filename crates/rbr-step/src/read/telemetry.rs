//! NGP's UDP telemetry packet's inputs: [`TelemetryState`] is what
//! `live/telemetry.rs::packet` takes as plain values (one call per frame),
//! filled by [`telemetry_state`] from the lowered image.

use rbr_physics::car_body::layout::{brake_disc, brake_pressures, drive_at, engine_at, wheel_list_at, BrakeDisc};
use rbr_physics::car_body::store::CarStore;
use rbr_physics::engine_driveline::layout::{
    engine_telemetry, DriveObjects, DriveState, EngineObjects, EngineTelemetry,
};
use rbr_physics::rigid_body::layout::{car_motion, CarMotion};
use rbr_physics::spring_damper::layout::StrutImage;
use rbr_physics::tyre::layout::{frame_of, inner_air_temperature, is_built, Frame};
use rbr_physics::wheel::layout::{wheel_strut, WheelStrut, STRUT, TYRE_SCRATCH};

use crate::runner::{Runner, CAR_PTR};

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

/// [`TelemetryState`] for the car after the step. Lowers once, as the
/// packet did (`Runner::image`).
pub fn telemetry_state(runner: &Runner) -> TelemetryState {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let parameter = mem.f32(rbr_physics::car_body::layout::drive_line_position_at(car));
    let drive = drive_at(car);
    let drive_state = DriveObjects::at(mem, drive).state;
    let drive_loaded = DriveState::load(mem, drive_state);
    let engine = engine_at(car);
    let engine_state = EngineObjects::at(mem, engine).state;
    TelemetryState {
        parameter,
        drive_speed_key: drive_loaded.drive_speed_key,
        eff_wheel_radius: mem.eff_wheel_radius(car),
        gear: drive_loaded.gear as u32,
        motion: car_motion(mem, car),
        pressures: brake_pressures(mem, car),
        engine: engine_telemetry(mem, engine_state),
        wheels: std::array::from_fn(|i| {
            let wheel = mem.u32(wheel_list_at(car, i as u32));
            let brake = brake_disc(mem, car, i as u32);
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
            let strut_image = StrutImage::of(mem, wheel + STRUT).lift(mem);
            let strut = Some(wheel_strut(mem, wheel));
            let scratch = wheel + TYRE_SCRATCH;
            let tyre = if is_built(mem, scratch) {
                Some(TelemetryTyre {
                    frame: frame_of(mem, scratch),
                    inner_air_temperature: inner_air_temperature(mem, scratch),
                })
            } else {
                None
            };
            TelemetryWheel {
                exists: true,
                brake,
                strut,
                helper_spring_active: strut_image.controller.mode,
                damper_damage: strut_image.fade.amount,
                tyre,
            }
        }),
    }
}
