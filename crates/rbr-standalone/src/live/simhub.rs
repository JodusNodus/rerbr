//! `--simhub ADDR:PORT`: SimHub's External Sim packet (734 bytes, packed little endian, layout 1.0), from the values
//! the HUD shows ([`super::car_data`]) and NGP's packet's ([`super::telemetry`]), so NGP's car and ours send the same.
//! The layout, units and signs are those of the sender SimHub generates from the ReRBR definition (issue 18). Sent
//! about 100 times a second of drive time, in the countdown and after the end too, and while paused
//! ([`PAUSED_EVERY`]). A value we do not have is 0, or -1 where SimHub reads that as not available.

use std::hash::{BuildHasher, Hasher, RandomState};
use std::net::SocketAddr;
use std::time::Duration;

use super::car_data::CarData;
use super::telemetry::{to_world, Packet, Udp, G, RPM};

pub const PACKET_BYTES: usize = 734;
/// The definition's identity and schema (`data/simhub/ReRBR.simdef`): the CRC32 of its unique id, and SimHub's own sum
/// over its fields, from the sender SimHub generated (SimHub works both out again when it loads the file).
const GAME_SIGNATURE: u32 = 0x2321_ADA0;
const TELEMETRY_SIGNATURE: u32 = 0x64D9_2311;
const LAYOUT: [u16; 2] = [1, 0];
/// The drive time between packets, s.
const EVERY: f64 = 0.01;
/// The wall time between packets of a paused drive.
pub const PAUSED_EVERY: Duration = Duration::from_millis(100);
const KELVIN: f32 = 273.15;
const PA_PER_PSI: f32 = 6_894.757;

/// Where the session stands, in the packet's header.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Session {
    pub emitter: u64,
    pub packets: u64,
    pub running: bool,
    pub paused: bool,
    pub id: u64,
    pub in_control: bool,
    pub seconds: f64,
    /// The times the car was moved (a rescue, a restart).
    pub jumps: u32,
}

/// The stage's part of the packet.
#[derive(Clone, Debug, Default)]
pub struct Stage {
    pub name: String,
    /// The start's and the finish's driveline distance, m.
    pub ends: Option<(f32, f32)>,
    /// The race time at each split, s; none until it is passed.
    pub splits: Vec<Option<f32>>,
}

/// Yaw (0 north, 90 east), pitch (nose down positive) and roll (right side down positive), degrees, from the car's
/// orientation: its axes are `x` left, `y` back, `z` up, and the world's `x` east, `y` north, `z` up.
fn attitude(q: [f32; 4]) -> [f32; 3] {
    let (ahead, right, up) =
        (to_world(q, [0.0, -1.0, 0.0]), to_world(q, [-1.0, 0.0, 0.0]), to_world(q, [0.0, 0.0, 1.0]));
    let yaw = libm::atan2f(ahead[0], ahead[1]).to_degrees().rem_euclid(360.0);
    [yaw, -libm::asinf(ahead[2].clamp(-1.0, 1.0)).to_degrees(), libm::atan2f(-right[2], up[2]).to_degrees()]
}

struct Writer(Vec<u8>);

impl Writer {
    fn f32s<const N: usize>(&mut self, values: [f32; N]) {
        values.iter().for_each(|v| self.0.extend(if v.is_finite() { *v } else { 0.0 }.to_le_bytes()));
    }

    fn f64s<const N: usize>(&mut self, values: [f64; N]) {
        values.iter().for_each(|v| self.0.extend(v.to_le_bytes()));
    }

    fn flag(&mut self, on: bool) {
        self.0.push(u8::from(on));
    }

    /// UTF-8 in `size` bytes, cut at a character so a NUL ends it.
    fn text(&mut self, text: &str, size: usize) {
        let end = self.0.len() + size;
        self.0.extend(&text.as_bytes()[..text.floor_char_boundary(size - 1)]);
        self.0.resize(end, 0);
    }
}

/// The packet, its fields in the layout's order.
pub fn encode(car: &CarData, packet: &Packet, stage: &Stage, session: &Session) -> [u8; PACKET_BYTES] {
    let celsius = |kelvin: f32| if kelvin > 0.0 { kelvin - KELVIN } else { 0.0 };
    let (control, body, wheels) = (&packet.control, &packet.car, &packet.car.suspension);
    let (v, a) = (body.velocities, body.accelerations);
    let limit = car.shift.limit;
    let shift = car.shift.up.get(car.gear as usize).copied().filter(|&up| up > 0.0).unwrap_or(limit);
    let gear = match car.gear {
        0 => "R".to_owned(),
        1 | u32::MAX => "N".to_owned(),
        gear => (gear - 1).to_string(),
    };
    let [yaw, pitch, roll] = attitude(car.dash.motion.orientation);
    let (length, along) = stage.ends.filter(|(start, finish)| finish > start).map_or((0.0, 0.0), |(start, finish)| {
        let length = finish - start;
        (length, ((packet.stage.drive_line_location - start) / length).clamp(0.0, 1.0))
    });
    let split = |i: usize| stage.splits.get(i).copied().flatten().map(f64::from);
    let first = split(0).unwrap_or(0.0);

    let mut w = Writer(Vec::with_capacity(PACKET_BYTES));
    w.0.extend(GAME_SIGNATURE.to_le_bytes());
    w.0.extend(TELEMETRY_SIGNATURE.to_le_bytes());
    LAYOUT.iter().for_each(|v| w.0.extend(v.to_le_bytes()));
    w.0.extend(session.emitter.to_le_bytes());
    w.0.push(0); // the packet's type
    w.0.extend(session.packets.to_le_bytes());
    w.flag(session.running);
    w.flag(session.paused);
    w.0.extend(session.id.to_le_bytes());
    w.flag(false); // a replay
    w.flag(session.in_control);
    w.flag(false); // the AI drives
    w.flag(false); // a spectator
    w.f64s([session.seconds]);
    w.0.extend(session.jumps.to_le_bytes());

    w.f32s([car.engine_speed * RPM, limit, shift, body.speed.abs()]);
    w.text(&gear, 8);
    w.f32s([control.throttle, control.brake, control.clutch, control.handbrake]);
    w.f32s([0.0]); // the steering wheel's angle
    w.f32s(wheels.map(|s| celsius(s.tyre.tread_temperature)));
    w.flag(car.dash.engine_runs);
    w.f32s([car.dash.oil.map_or(0.0, |oil| oil.temperature), car.dash.water]); // NGP's car has no oil's
    w.f32s([a.surge * G]);
    w.f64s([f64::from(packet.stage.race_time.max(0.0)), f64::from(length)]);
    w.f32s([along, yaw, pitch, roll]);
    // NGP's rates are left, nose up and right side down positive.
    w.f32s([-v.yaw, -v.pitch, v.roll]);
    w.f32s([a.sway * G, a.heave * G, v.surge, v.sway]);
    w.text(&stage.name, 256);
    w.flag(car.dash.engine_runs); // the ignition
    w.f32s([control.steering]);
    w.0.extend((car.gearbox.count.saturating_sub(2) as i32).to_le_bytes());
    w.f32s([0.0; 5]); // the damage channels
    w.f64s([0.0]); // the delta to the best
    w.f32s(wheels.map(|s| celsius(s.brake_layer_temperature)));
    w.f32s([0.0; 4]); // the wheels' slip
    w.0.extend((-1i16).to_le_bytes()); // the wipers
    w.0.extend([0xff; 3]); // the headlights, high and low beam: -1
    w.f32s(wheels.map(|s| {
        let worn = s.tyre.segments.iter().map(|&(_, wear)| wear).sum::<f32>() / s.tyre.segments.len() as f32;
        100.0 * (1.0 - worn).clamp(0.0, 1.0)
    }));
    w.f32s([0.0; 4]); // the wheels' lock
    w.text(&stage.name, 128);
    w.f64s([0.0, first, split(1).map_or(0.0, |second| second - first)]); // the best time, the sectors
    w.f32s([0.0]); // the oil's pressure: the definition does not give its unit
    w.f32s([-1.0; 2]); // the engine's and gearbox's damage
    w.f32s([car.dash.battery * rbr_recording::sound::BATTERY_SCALE]);
    w.f32s(wheels.map(|s| s.tyre.pressure / PA_PER_PSI));
    w.0.try_into().expect("the packet's fields make 734 bytes")
}

/// A number no other run is likely to have (the standard library's hash seeds).
fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}

/// The sender: the session's state and the drive time since the last packet.
pub struct SimHub {
    udp: Udp,
    pub stage: String,
    session: Session,
    since: f64,
}

impl SimHub {
    pub fn open(to: SocketAddr, stage: &str) -> std::io::Result<Self> {
        let session = Session { emitter: random(), id: random(), ..Session::default() };
        Ok(Self { udp: Udp::open(to, "--simhub")?, stage: stage.to_owned(), session, since: EVERY })
    }

    /// The stage starts over: a new session, the car moved.
    pub fn restart(&mut self) {
        (self.session.id, self.session.seconds, self.since) = (random(), 0.0, EVERY);
        self.jumped();
    }

    /// The car was moved.
    pub fn jumped(&mut self) {
        self.session.jumps = self.session.jumps.wrapping_add(1);
    }

    /// `seconds` of the drive passed: whether a packet is due.
    pub fn due(&mut self, seconds: f64) -> bool {
        self.session.seconds += seconds;
        self.since += seconds;
        let due = self.since >= EVERY;
        if due {
            self.since %= EVERY;
        }
        due
    }

    pub fn send(&mut self, state: (bool, bool, bool), car: &CarData, packet: &Packet, stage: &Stage) {
        (self.session.running, self.session.paused, self.session.in_control) = state;
        self.session.packets += 1;
        self.udp.send(&encode(car, packet, stage, &self.session));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::telemetry::{Car, Control, Motion, Suspension, Tyre};
    use rbr_recording::dash::{DashState, Oil};
    use rbr_recording::gearbox::Gearbox;
    use rbr_recording::pose::CarMotion;
    use rbr_recording::shift::ShiftPoints;

    fn car(gear: u32, orientation: [f32; 4]) -> CarData {
        let mut shift = ShiftPoints { limit: 7500.0, ..ShiftPoints::default() };
        shift.up[3] = 6800.0;
        let still = [0.0; 3];
        CarData {
            gear,
            engine_speed: 500.0,
            speed: 20.0,
            gearbox: Gearbox { count: 7, ..Gearbox::default() },
            shift,
            dash: DashState {
                parameter: 0.0,
                motion: CarMotion {
                    position: still,
                    orientation,
                    linear_velocity: still,
                    angular_velocity: still,
                    linear_acceleration: still,
                    angular_acceleration: still,
                },
                water: 85.0,
                brakes: 0,
                engine: 1.0,
                battery: 1.0,
                boost: 0.0,
                engine_runs: true,
                oil: Some(Oil { temperature: 97.0, pressure: 4.5 }),
            },
        }
    }

    fn f32_at(bytes: &[u8], at: usize) -> f32 {
        f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }

    /// Offsets worked out from the generated sender's struct, not from the encoder.
    #[test]
    fn the_packet_has_simhub_s_offsets_units_and_length() {
        let wheel = Suspension {
            brake_layer_temperature: 473.15,
            tyre: Tyre {
                pressure: 2.0 * PA_PER_PSI,
                tread_temperature: 353.15,
                segments: [(0.0, 0.25); 8],
                ..Tyre::default()
            },
            ..Suspension::default()
        };
        let packet = Packet {
            stage: super::super::telemetry::Stage { race_time: 12.5, drive_line_location: 600.0, ..Default::default() },
            control: Control { throttle: 0.5, brake: 0.25, handbrake: 1.0, clutch: 0.75, ..Control::default() },
            car: Car {
                speed: -72.0,
                accelerations: Motion { surge: 1.0, sway: 0.5, ..Motion::default() },
                velocities: Motion { yaw: -10.0, pitch: -5.0, roll: 3.0, ..Motion::default() },
                suspension: [wheel; 4],
                ..Car::default()
            },
            ..Packet::default()
        };
        let stage =
            Stage { name: "track-11".into(), ends: Some((100.0, 1100.0)), splits: vec![Some(30.0), Some(70.0)] };
        let session = Session { packets: 7, running: true, id: 9, ..Session::default() };
        let b = encode(&car(3, [0.0, 0.0, 0.0, 1.0]), &packet, &stage, &session);
        let f64_at = |at: usize| f64::from_le_bytes(b[at..at + 8].try_into().unwrap());
        assert_eq!(b[..12], [0xA0, 0xAD, 0x21, 0x23, 0x11, 0x23, 0xD9, 0x64, 1, 0, 0, 0]);
        assert_eq!((b[21], b[29], b[30], b[31]), (7, 1, 0, 9), "the counter, the flags and the session");
        assert_eq!([55, 59, 63, 67].map(|at| f32_at(&b, at)), [500.0 * RPM, 7500.0, 6800.0, 72.0]);
        assert_eq!(&b[71..79], b"2\0\0\0\0\0\0\0", "the gear");
        assert_eq!([79, 83, 87, 91].map(|at| f32_at(&b, at)), [0.5, 0.25, 0.75, 1.0], "the pedals");
        assert_eq!((f32_at(&b, 99), b[115], f32_at(&b, 120), f32_at(&b, 124)), (80.0, 1, 85.0, G));
        assert_eq!(f32_at(&b, 116), 97.0, "the oil's temperature");
        assert_eq!((f64_at(128), f64_at(136), f32_at(&b, 144)), (12.5, 1000.0, 0.5));
        assert_eq!([160, 164, 168, 172].map(|at| f32_at(&b, at)), [10.0, 5.0, 3.0, 0.5 * G], "the rates, the sway");
        assert_eq!(&b[188..197], b"track-11\0");
        assert_eq!(i32::from_le_bytes(b[449..453].try_into().unwrap()), 5, "the gears");
        assert_eq!((f32_at(&b, 481), f32_at(&b, 518)), (200.0, 75.0), "the brake and the tread left");
        assert_eq!(b[513..518], [0xff; 5], "no wipers and no lights");
        assert_eq!(&b[550..559], b"track-11\0");
        assert_eq!((f64_at(686), f64_at(694)), (30.0, 40.0), "the sectors");
        assert!((f32_at(&b, 730) - 2.0).abs() < 1e-6, "the last tyre's pressure");
    }

    #[test]
    fn known_turns_give_simhub_s_signs() {
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let near = |q, want: [f32; 3]| {
            let got = attitude(q);
            assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-3), "{got:?}, not {want:?}");
        };
        // The car's back is its +y: unturned it faces the world's -y, south.
        near([0.0, 0.0, 0.0, 1.0], [180.0, 0.0, 0.0]);
        // A quarter turn left from south faces east; right, west.
        near([0.0, 0.0, half, half], [90.0, 0.0, 0.0]);
        near([0.0, 0.0, -half, half], [270.0, 0.0, 0.0]);
        let (s, c) = 5f32.to_radians().sin_cos();
        // About the left axis the nose goes down; about the back axis the left side does.
        near([s, 0.0, 0.0, c], [180.0, 10.0, 0.0]);
        near([0.0, s, 0.0, c], [180.0, 0.0, -10.0]);
    }

    #[test]
    fn gears_read_as_text_and_a_long_name_ends_in_a_nul() {
        for (gear, text) in [(0, b"R\0"), (1, b"N\0"), (2, b"1\0"), (u32::MAX, b"N\0")] {
            let stage = Stage { name: "é".repeat(200), ..Stage::default() };
            let b = encode(&car(gear, [0.0, 0.0, 0.0, 1.0]), &Packet::default(), &stage, &Session::default());
            assert_eq!(&b[71..73], text);
            assert_eq!(b[188 + 255], 0);
            assert!(std::str::from_utf8(&b[188..188 + 254]).is_ok());
        }
    }

    /// SimHub reads the packet by the definition's fields, in their order.
    #[test]
    fn the_definition_we_ship_describes_the_packet() {
        let text = include_str!("../../../../data/simhub/ReRBR.simdef");
        let definition: serde_json::Value = serde_json::from_str(text).unwrap();
        let telemetry = &definition["TelemetryDefinition"];
        assert_eq!(definition["GameSignature"], GAME_SIGNATURE);
        assert_eq!(definition["TelemetrySignature"], TELEMETRY_SIGNATURE);
        assert_eq!([&telemetry["LayoutMajorVersion"], &telemetry["LayoutMinorVersion"]], [LAYOUT[0], LAYOUT[1]]);
        let mut at = 55;
        let mut offsets = std::collections::HashMap::new();
        for field in telemetry["Fields"].as_array().unwrap() {
            let name = field["FieldType"].as_str().unwrap();
            offsets.insert(name, at);
            at += match name {
                "Gear" => 8,
                "EnvironmentName" => 256,
                "EnvironmentId" => 128,
                "EngineStarted" | "EngineIgnitionOn" | "HeadlightsActive" | "HighBeamActive" | "LowBeamActive" => 1,
                "WiperLevel" => 2,
                "CurrentLapTime" | "TrackLength" | "DeltaToAllTimeBest" | "AllTimeBestLapTimeSeconds" => 8,
                "Sector1Time" | "Sector2Time" => 8,
                _ => 4,
            };
        }
        assert_eq!(at, PACKET_BYTES);
        // The offsets the packet's test reads.
        let known = [("Gear", 71), ("CurrentLapTime", 128), ("YawRateDegreesPerSecond", 160), ("MaxGears", 449)];
        for (name, at) in known.into_iter().chain([("WiperLevel", 513), ("Sector1Time", 686)]) {
            assert_eq!(offsets[name], at, "{name}");
        }
    }
}
