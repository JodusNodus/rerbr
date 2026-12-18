//! `--telemetry-udp` for our physical car (`--physics physical --live`): the same 664-byte packet as NGP's
//! ([`super::telemetry`]), filled from the car's own state in place of the parked NGP car's memory. Units, axes and the
//! sending rules are NGP's (km/h, rpm, g, degrees, K, Pa; one packet per live frame after its last step).
//!
//! One source per field, as [`super::telemetry::packet`]'s are the exe's:
//!
//! | Field | Ours |
//! | --- | --- |
//! | stage block | the map, the race clock and the driveline's arc length at [`Physical::parameter`] (as NGP's) |
//! | steering, throttle, brake, handbrake, clutch | the CTL1 car control the frame's last step took (as NGP's) |
//! | gear | the drive's gear in the HUD's numbers, 0 reverse, 1 neutral, 2 first |
//! | foot and handbrake pressure | none: our brake torque is not kept per pedal (0) |
//! | speed | the driven wheels' mean rim speed ([`Physical::fmod_block`]'s transmission speed) |
//! | position, roll, pitch, yaw | the pose at the centre of gravity ([`Physical::pose`]); angles as NGP's from the quaternion |
//! | velocities | the pose's velocity and the body's angular velocity, in the car's axes |
//! | accelerations | the body's last step ([`rerbr_car_physics::Car::body_acceleration`]; NGP's are `(v - v_prev) / dt` as well), g and degrees/s² |
//! | rpm | the engine speed |
//! | engine and coolant temperatures | the engine heat model's ([`rerbr_car_physics::driveline::heat`]): the coolant's for both coolant fields (it is one lump: the radiator's own outlet is not kept), the oil's for the engine's (the temperature the engine model's friction reads). The dash's and the sound's water are the coolant's too (`Physical::water`, °C) |
//! | strut | each strut's length, spring, damper, anti-roll bar and whole force, the helper spring's engagement and the piston's velocity ([`rerbr_car_physics::Car::struts`]; forces positive resisting compression, NGP's sign unproved) |
//! | damper damage | none: our dampers do not fade (0) |
//! | brake disc | the disc's temperature for both temperatures; no wear is modelled (0) |
//! | tyre | the tread's report: the carcass's temperature for the inner air's and the carcass's, the tread's for the tread's, the skin's and the wear for each of the 8 sectors (our tread is one lump: no sector in contact, 0); the running pressure it was built at (spec's `tyre_pressure` else the type's reference, Pa; cold: no rise with heat), also where the tread has no temperature report |
//!
//! Reads the car and the game; writes neither.

use rbr_gameplay::game::Game;
use rerbr_car_contract::CarPhysics;

use super::telemetry::{
    angles, control_word, degrees, motion, stage, to_car, Car, Control, Engine, Frame, Packet, Suspension, Tyre, G,
    KMH, RPM,
};
use crate::physics::physical::Physical;

const KELVIN: f32 = 273.15;

/// The packet after a frame's step, the `total_steps`th driving step.
pub fn packet(car: &Physical, game: &Game, frame: &Frame, total_steps: u32) -> Packet {
    let word = |k| control_word(frame, k);
    let pose = car.pose();
    let q = pose.orientation;
    let (roll, pitch, yaw) = angles(q);
    let (acceleration, angular_acceleration) = car.car.body_acceleration();
    let v = to_car(q, pose.velocity);
    let w = car.car.body().angular_velocity;
    let (a, b) = (to_car(q, acceleration), to_car(q, angular_acceleration));
    let drive = car.car.drive();
    let heat = car.car.engine_heat();
    Packet {
        total_steps,
        stage: stage(car.parameter(), game, frame),
        control: Control {
            throttle: word(0),
            brake: word(1),
            handbrake: word(2),
            clutch: word(3),
            steering: word(4),
            gear: (drive.gear + 1).max(0),
            footbrake_pressure: 0.0,
            handbrake_pressure: 0.0,
        },
        car: Car {
            index: frame.car as i32,
            speed: car.fmod_block().transmission_speed * KMH,
            position: pose.position,
            roll: degrees(roll),
            pitch: degrees(pitch),
            yaw: degrees(yaw),
            velocities: motion(v, w.map(degrees), 1.0),
            accelerations: motion(a, b.map(degrees), G),
            engine: Engine {
                rpm: drive.engine_speed * RPM,
                radiator_coolant_temperature: heat.coolant(),
                engine_coolant_temperature: heat.coolant(),
                engine_temperature: heat.oil(),
            },
            suspension: wheels(car),
        },
    }
}

/// The four wheel blocks: strut, brake disc and tyre.
fn wheels(car: &Physical) -> [Suspension; 4] {
    let (struts, sounds) = (car.car.struts(), car.car.wheel_sounds());
    let pressures = car.car.tyre_pressures();
    let (discs, treads) = (car.car.disc_temperatures(), car.car.tread_reports());
    std::array::from_fn(|i| {
        let strut = &struts[i];
        let disc = discs[i] + KELVIN;
        Suspension {
            spring_deflection: strut.length,
            rollbar_force: strut.rollbar,
            spring_force: strut.spring,
            damper_force: strut.damper,
            strut_force: strut.total,
            helper_spring_active: i32::from(strut.helper_active),
            damper_damage: 0.0,
            piston_velocity: sounds[i].strut_velocity,
            brake_layer_temperature: disc,
            brake_temperature: disc,
            brake_wear: 0.0,
            tyre: treads[i].map_or(Tyre { pressure: pressures[i], ..Tyre::default() }, |t| {
                let kelvin = |celsius: f64| celsius as f32 + KELVIN;
                Tyre {
                    pressure: pressures[i],
                    temperature: kelvin(t.carcass),
                    carcass_temperature: kelvin(t.carcass),
                    tread_temperature: kelvin(t.tread),
                    current_segment: 0,
                    segments: [(kelvin(t.surface), t.worn as f32); 8],
                }
            }),
        }
    })
}
