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
use rbr_physics::tyre::layout::{frame_of, is_built, Frame};
use rbr_physics::wheel::layout::{wheel_strut, WheelStrut};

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

/// [`TelemetryState`] for the car after the step.
pub fn telemetry_state(runner: &Runner) -> TelemetryState {
    use super::{car_view, tyre_frame};
    use rbr_physics::mem::Mem;
    use rbr_physics::store::typed::Typed;
    use rbr_physics::wheel::layout::{WheelView, STRUT, TYRE_SCRATCH};
    let mut mem = runner.unheld_image().clone();
    let car = mem.u32(CAR_PTR);
    let p_at = rbr_physics::car_body::layout::drive_line_position_at(car);
    let parameter = runner
        .with_held(|t| t.solids.read(p_at))
        .flatten()
        .map(f32::from_bits)
        .unwrap_or_else(|| mem.f32(p_at));
    let drive = drive_at(car);
    let drive_state = DriveObjects::at(&mem, drive).state;
    let (drive_speed_key, gear) = runner
        .with_held(|t| {
            (t.car.drive.is(drive) && t.car.drive.image.state == drive_state).then(|| {
                let state = &t.car.drive.typed.borrow().state;
                (state.drive_speed_key, state.gear)
            })
        })
        .flatten()
        .unwrap_or_else(|| {
            let loaded = DriveState::load(&mem, drive_state);
            (loaded.drive_speed_key, loaded.gear as u32)
        });
    let engine = engine_at(car);
    let engine_state = EngineObjects::at(&mem, engine).state;
    let (eff_wheel_radius, motion, engine_tel) = runner
        .with_held(|t| {
            let view = car_view(&mut mem, Some(t));
            let eff = view.eff_wheel_radius(car);
            let motion = car_motion(&view, car);
            let tel = (t.car.engine.is(engine) && t.car.engine.image.state == engine_state).then(|| {
                let eview = t.car.engine.view(&mut mem).with_defs(Some(&t.defs));
                engine_telemetry(&eview, engine_state)
            });
            (eff, motion, tel)
        })
        .unwrap_or_else(|| {
            let eff = mem.eff_wheel_radius(car);
            let motion = car_motion(&mem, car);
            (eff, motion, None)
        });
    let engine_tel = engine_tel.unwrap_or_else(|| engine_telemetry(&mem, engine_state));
    let wheel_state = |mem: &mut Mem, held: Option<&Typed>, i: u32| -> TelemetryWheel {
        let wheel = mem.u32(wheel_list_at(car, i));
        let brake = brake_disc(mem, car, i);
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
        let (mode, damage) = held
            .and_then(|t| {
                let struts = t.car.struts.borrow();
                struts.id_of(wheel + STRUT).and_then(|id| {
                    struts.struts.0[id.0].as_ref().map(|s| (s.controller.mode, s.fade.amount))
                })
            })
            .unwrap_or_else(|| {
                let strut_image = StrutImage::of(mem, wheel + STRUT).lift(mem);
                (strut_image.controller.mode, strut_image.fade.amount)
            });
        let strut = Some(match held {
            Some(t) => wheel_strut(&WheelView::new(mem, Some(&t.car.wheels)), wheel),
            None => wheel_strut(mem, wheel),
        });
        let scratch = wheel + TYRE_SCRATCH;
        let tyre = if is_built(mem, scratch) {
            let frame = held
                .map(|t| tyre_frame(mem, Some(t), scratch))
                .unwrap_or_else(|| frame_of(mem, scratch));
            Some(TelemetryTyre { frame, inner_air_temperature: frame.state.inner_air_temperature })
        } else {
            None
        };
        TelemetryWheel { exists: true, brake, strut, helper_spring_active: mode, damper_damage: damage, tyre }
    };
    let wheels = std::array::from_fn(|i| {
        runner
            .with_held(|t| wheel_state(&mut mem, Some(t), i as u32))
            .unwrap_or_else(|| wheel_state(&mut mem, None, i as u32))
    });
    TelemetryState {
        parameter,
        drive_speed_key,
        eff_wheel_radius,
        gear,
        motion,
        pressures: brake_pressures(&mem, car),
        engine: engine_tel,
        wheels,
    }
}
