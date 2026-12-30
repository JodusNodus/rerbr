//! NGP's car as the rest of the program reads it ([`car_record`]): the one place where its memory's words become
//! [`CarState`]'s values.

use rbr_recording::car::{
    Body, Brake, Brakes, CarState, Contact, Driveline, Engine, Gears, Motion, Sector, Strut, Tyre, Wheel,
    BATTERY_SCALE, SECTORS,
};
use rbr_recording::pose::to_car;
use rbr_recording::{CAR_BYTES, WHEELS};

use super::{
    car_speed, carried_damage, damage_zones, damper_frame, frame_bytes, gearbox, hub_offsets, model_root, shift_points,
};
use super::{state, State};
use crate::car_body::layout::{
    brake_disc, brake_pressures, drive_at, scratch_at, sensor_brakes_and_battery, BrakeDisc, BrakePressures,
};
use crate::car_body::store::CarStore;
use crate::engine_driveline::layout::{
    boost_pressure, engine_running, engine_telemetry, options_first_gate, EngineObjects,
};
use crate::engine_driveline::store::EngineTables;
use crate::rigid_body::layout::car_motion;
use crate::spring_damper::DamperSignal;
use crate::step::runner::Runner;
use crate::store::Raw;
use crate::tyre::layout::{sig, Frame};
use crate::vcu::layout::ScratchObj;
use crate::wheel::layout::{slot as wheel_slot, wheel_strut, WheelStore};

/// The engine state's `+0x2c` on, the 1.02 `EngineNoise` payload: 0 the speed (rad/s), 1 the throttle, 2 the turbo's
/// speed, 3 its boost, 4 the misfire, 5 the cooler's flow, 6 the blow-off valve's flow, 7 its lift, 8 to 11 the
/// cylinders' flags.
const STATE_NOISE: u32 = 0x2c;
const ENGINE_WORDS: usize = 12;
/// The brake wear counter's unit: NGP scales it by `0x338f2a63`.
const BRAKE_WEAR: f32 = 6.666_666_5e-8;
/// The disc's temperatures' unit, K.
const BRAKE_KELVIN: f32 = 1.0e6;

/// The car after the step, but for the frame's emits ([`TyreMax`](rbr_recording::car::TyreMax)). `dampers` is the
/// frame's ([`super::damper_payloads`]), or as the struts stand ([`car_now`]).
///
/// The words are those of 1.02's payloads (`EngineNoise`, `DrivetrainState` as `CDrive::M8480` 0x508480 builds it,
/// `CSigTyreNoise`, `CDamperSignal`, `CSigCarSensorData` as `CCar::Sample9800` 0x4e9800 packs it), those NGP's sound
/// patches read from NGP.dll (the whine's load caps of `CCarSound::Me510` 0x4ae510, the engine voice's low rpm of
/// `CCarSound::M6a0` 0x4b06a0), those `NGP.dll`'s `FUN_100b3470` copies into its FMOD daemon's block (the brake, the gear,
/// the transmission's and the wheels' speeds) and those of its UDP telemetry.
pub fn car_record(runner: &Runner, dampers: [(f32, DamperSignal); WHEELS]) -> CarState {
    let (speed, body) = (car_speed(runner), body(runner));
    let (ratios, shift_points) = (gearbox(runner), shift_points(runner));
    let bodywork = rbr_gameplay::car_damage::bodywork(&carried_damage(runner));
    let dents = damage_zones(runner);
    state(runner, |s| {
        let (driveline, broken_shafts) = driveline(s);
        let [brake, handbrake] = pedals(s);
        let held = s.held.expect("the car is read from the held state");
        let options = held.damage_options.borrow();
        let (working, battery_scale) =
            sensor_brakes_and_battery(options.drive_base(), |at| options.word(at).unwrap_or_else(|| s.consts.u32(at)));
        CarState {
            speed,
            body,
            motion: motion(s),
            engine: engine(s),
            driveline: Driveline { ratios, shift_points, ..driveline },
            wheels: std::array::from_fn(|k| wheel(s, k, dampers[k], broken_shafts[k])),
            brake,
            handbrake,
            brakes: brakes(s, working),
            battery: battery_scale * BATTERY_SCALE,
            bodywork,
            dents,
            launch: rbr_recording::car::Launch::Unreported,
        }
    })
}

/// [`car_record`] between frames, its struts as they stand.
pub fn car_now(runner: &Runner) -> CarState {
    car_record(runner, damper_frame(runner, &[]))
}

/// Where the car is, from its frame's blocks with the tyres' offsets and the model's origin, which they lack.
fn body(runner: &Runner) -> Body {
    let bytes = frame_bytes(runner);
    let (car, wheels) = bytes.split_at(CAR_BYTES);
    let mut body = Body::of_blocks(car, wheels).expect("the frame's blocks are whole");
    for (wheel, offset) in body.wheels.iter_mut().zip(hub_offsets(runner)) {
        wheel.hub_offset = offset;
    }
    Body { root: Some(model_root(runner)), ..body }
}

fn motion(s: &mut State) -> Motion {
    let motion = s.car(car_motion);
    let turned = |v| to_car(motion.orientation, v);
    Motion {
        angular_velocity: turned(motion.angular_velocity),
        acceleration: turned(motion.linear_acceleration),
        angular_acceleration: turned(motion.angular_acceleration),
    }
}

/// The words the engine's own store and the image both answer.
fn engine_words<S: EngineTables + Raw>(e: &S, engine: u32) -> Engine {
    let state = EngineObjects::at(e, engine).state;
    let noise: [f32; ENGINE_WORDS] = std::array::from_fn(|i| e.f32(state + STATE_NOISE + 4 * i as u32));
    let own = engine_telemetry(e, state);
    Engine {
        speed: own.speed,
        runs: engine_running(e, engine) != 0,
        throttle: noise[1],
        misfire: noise[4],
        cylinders: std::array::from_fn(|k| noise[8 + k] != 0.0),
        turbo_speed: noise[2],
        boost: noise[3],
        boost_pressure: boost_pressure(e, engine),
        blow_off: noise[6],
        steam: noise[5],
        coolant: own.engine_coolant,
        radiator: own.radiator_coolant,
        temperature: own.engine_temperature,
        health: options_first_gate(e, engine),
        ..Engine::default()
    }
}

fn engine(s: &mut State) -> Engine {
    let words = s.engine(engine_words, engine_words);
    let held = s.held.expect("the engine's figures are read from the held state");
    let [_, _, min_rpm] = held.defs.ngp().sound;
    Engine {
        idle_rpm: held.setup_options.engine.idle_rpm as i32 as f32,
        min_rpm,
        starter: held.car.drive.typed.borrow().own.speed_factor,
        ..words
    }
}

/// The driveline but for its ratios and shift points, and each wheel's broken driveshaft's speed.
fn driveline(s: &mut State) -> (Driveline, [f32; WHEELS]) {
    let eff_wheel_radius = s.car(|view, car| view.eff_wheel_radius(car));
    let objects = s.drive_objects();
    let held = s.held.expect("the car's drive is read from the held state");
    let [gear_load_cap, diff_load_cap, _] = held.defs.ngp().sound;
    let d = held.car.drive.typed.borrow();
    // The gear's teeth are the drive definition's words past its ratio, the final drive's its `+0x9d4` word.
    let teeth = &held.defs.drive.as_ref().expect("the drive definition is held").def.tables;
    let state = &d.state;
    let driveline = Driveline {
        gear: state.gear as i32,
        gearbox: Gears::new(
            f32::from_bits(d.own.speed_copy),
            teeth.gear_words[state.gear as usize],
            d.own.clutch_magnitude,
            gear_load_cap,
        ),
        final_drive: Gears::new(state.drive_speed_key, teeth.word_9d4, state.drive_gain.abs(), diff_load_cap),
        shift: d.own.gear_level,
        grind_speed: d.own.shift_speed,
        grind: f32::from_bits(d.own.shift_trim),
        road_speed: state.drive_speed_key * eff_wheel_radius,
        ..Driveline::default()
    };
    // The drive's damage block is the held damage options' (retired from the image), else the image's. M8480 copies a
    // wheel's speed only while its driveshaft is broken.
    let damage = |at: u32| held.damage_options.borrow().word(at).unwrap_or_else(|| s.consts.u32(at));
    let broken = |k: usize| damage(objects.damage.wrapping_add(0x18 + 0xc * k as u32)) == 0;
    (driveline, std::array::from_fn(|k| if broken(k) { d.wheels[k].force.value } else { 0.0 }))
}

/// The driver's brake and handbrake.
fn pedals(s: &State) -> [f32; 2] {
    let scratch = scratch_at(s.car);
    match s.held.filter(|t| t.car.vcu.is(scratch)) {
        Some(t) => {
            let pedals = &t.car.vcu.unit.get().scratch.pedals;
            [pedals.brake, pedals.handbrake]
        }
        None => [ScratchObj::brake, ScratchObj::handbrake].map(|word| word.load(&s.consts, scratch)),
    }
}

/// The brakes with the pressures of the drive's typed brake-torque and lane-scaled lanes.
fn brakes(s: &State, working: u32) -> Brakes {
    let BrakePressures { foot, hand } = match s.held.filter(|t| t.car.drive.is(drive_at(s.car))) {
        Some(t) => {
            let own = &t.car.drive.typed.borrow().own;
            BrakePressures { foot: own.brake_torque.value, hand: own.lane_scaled.value }
        }
        None => brake_pressures(&s.consts, s.car),
    };
    Brakes { working, foot, hand }
}

/// Wheel `k`; one not built keeps its strut's velocity and its disc.
fn wheel(s: &mut State, k: usize, (strut_velocity, damper): (f32, DamperSignal), broken_shaft: f32) -> Wheel {
    let slot = s.wheel(k as u32);
    let wheel = Wheel { strut_velocity, brake: brake(s, k), ..Wheel::default() };
    if slot == 0 {
        return wheel;
    }
    let strut = s.strut(slot);
    let forces = wheel_strut(&s.wheel_view(), slot);
    let wheel = Wheel {
        strut: Strut {
            travel: forces.deflection,
            rollbar: forces.rollbar,
            spring: forces.spring,
            damper: forces.damper,
            total: forces.strut,
            piston_velocity: forces.piston_velocity,
            helper: strut.controller.mode,
            faded: strut.fade.amount,
        },
        ..wheel
    };
    if !s.tyre_built(slot) {
        return wheel;
    }
    let frame = s.tyre(slot);
    let signal = frame.scratch.signal;
    let f = |i: usize| f32::from_bits(signal[i]);
    // The larger slip phase, as the signal's scaled one takes it.
    let [across, along] = [frame.scratch.lateral_phase, frame.scratch.longitudinal_phase];
    let slide = if across > along { across } else { along };
    let contact = (signal[sig::FLAG] != 0).then(|| Contact {
        surfaces: [signal[sig::DEBUG_WORDS], signal[sig::DEBUG_WORDS + 1]],
        share: f(sig::DEBUG_WORDS + 2),
        speed: f(sig::SPEED),
        slide,
        spin_slip: f(sig::SPIN_SLIP),
        load: f(sig::NORMAL_FORCE),
        soil: f(sig::FORCE_SUM),
        press: f(sig::MAX),
    });
    let view = s.wheel_view();
    Wheel {
        at: std::array::from_fn(|i| f(sig::CONTACT_POINT + i)),
        contact,
        rim_speed: view.get(slot, wheel_slot::speed_scale) * view.get(slot, wheel_slot::spin_rate),
        bump: damper.bump_velocity,
        damper_broken: damper.valid == 0,
        broken_shaft,
        // NGP cuts no tyre: no air lost, no load on a rim.
        tyre: Tyre { studded: s.tyre_type(slot) == Some(STUDDED), ..tyre(&frame) },
        ..wheel
    }
}

/// The disc of wheel `k`: the drive's wheel blocks' typed `pos`, `lane` and `counter` values.
fn brake(s: &State, k: usize) -> Brake {
    let disc = match s.held.filter(|t| t.car.drive.is(drive_at(s.car))) {
        Some(t) => {
            let w = &t.car.drive.typed.borrow().wheels[k];
            BrakeDisc { layer: w.pos.value as u32, temperature: w.lane.value as u32, wear: w.counter.value as u32 }
        }
        None => brake_disc(&s.consts, s.car, k as u32),
    };
    let float = |count: u32| f64::from(count) as f32;
    Brake {
        layer: float(disc.layer) / BRAKE_KELVIN,
        disc: float(disc.temperature) / BRAKE_KELVIN,
        wear: float(disc.wear) * BRAKE_WEAR,
    }
}

/// The snow tyre's type, the only one with studs.
const STUDDED: u32 = 6;

/// The tyre itself. Its grip follows 0.6 of the surface's temperature and 0.4 of the tread's (the tyre step's weights;
/// the surface's mean here, the step's is the sector's on the ground).
fn tyre(frame: &Frame) -> Tyre {
    let (state, wear) = (&frame.state, &frame.scratch.wear);
    let (axis, friction) = (&frame.setup.temperature_axis, &frame.setup.rubber_friction_by_temperature);
    let best = (0..friction.count() as i32)
        .max_by(|a, b| friction.at(*a).unwrap_or(0.0).total_cmp(&friction.at(*b).unwrap_or(0.0)));
    let surface = state.surface_temperature.iter().sum::<f32>() / SECTORS as f32;
    Tyre {
        pressure: state.air_pressure,
        air: state.inner_air_temperature,
        carcass: state.carcass_temperature,
        tread: state.tread_temperature,
        sector: state.sector,
        sectors: std::array::from_fn(|k| Sector { temperature: state.surface_temperature[k], wear: wear[k] }),
        grip: frame.scratch.temperature_grip,
        grip_temperature: 0.6 * surface + 0.4 * state.tread_temperature,
        optimum: best.and_then(|i| axis.at(i)).unwrap_or(0.0),
        ..Tyre::default()
    }
}
