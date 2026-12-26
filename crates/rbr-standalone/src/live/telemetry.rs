//! `--telemetry-udp ADDR:PORT`: NGP's UDP telemetry packet (`udpTelemetry`, `udpTelemetryEndpoints`, default
//! 127.0.0.1:6776), so SimHub, motion rigs, dashboards and bass shakers read ReRBR as they read NGP. The packet is
//! NGP's 664-byte packed little-endian record (its SDK's `TelemetryData`), written field by field here.
//!
//! Each field's source is the memory NGP reads (`FUN_100cce60` in NGP.dll 7.4.778, traced in Ghidra; `notes/ngp.md`,
//! "UDP telemetry"); every one is exe memory the step, the input filter or the HUD keeps, none is NGP's own. Ours:
//! one packet per live frame after its last step (NGP sends one per driving substep, before its step), and none while
//! a replay plays, in the countdown, the pause or past the race's end, as NGP. The step count is ours (driving steps
//! since the stage's start), and the controls are the car control the frame's last step took, which is the filter's
//! output NGP reads unless a recorded payload drives. Reads the physics memory and the game; writes neither.

use std::net::{SocketAddr, UdpSocket};

use rbr_gameplay::driveline;
use rbr_gameplay::game::Game;
use rbr_physics::step::read::TelemetryState;
use rbr_recording::CONTROL_BYTES;

/// The packet's length, bytes.
pub const PACKET_BYTES: usize = 664;

/// NGP's radians to degrees (`0x404ca5dc0d03cf26`), applied in doubles.
const DEGREES: f64 = 57.29577791868205;
/// The HUD's engine speed to rpm (`0x573ced`).
pub(super) const RPM: f32 = 9.549_296;
/// The HUD's m/s to km/h (`0x573cc0`; the game's unit option gives mph, 2.2369363, which ReRBR does not have).
pub(super) const KMH: f32 = 3.6;
/// The g NGP divides the linear accelerations by.
pub(super) const G: f32 = 9.81;
/// NGP scales the pad's wear counter by `0x338f2a63`.
const BRAKE_WEAR_SCALE: f32 = 6.666_666_5e-8;
/// The drive state's gear in use is -1 for a word NGP's HUD copy shows as 7 (`0x573cfd`).
const GEAR_UNSET: u32 = u32::MAX;
const GEAR_UNSET_SHOWN: i32 = 7;

/// NGP's telemetry packet, in its fields' order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Packet {
    pub total_steps: u32,
    pub stage: Stage,
    pub control: Control,
    pub car: Car,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stage {
    /// The map number.
    pub index: i32,
    /// The car's driveline parameter (`CCar` +0x17c, an index into the driveline's points).
    pub progress: f32,
    /// The race clock, s, penalties in.
    pub race_time: f32,
    /// The driveline distance, m; 0 off the driveline.
    pub drive_line_location: f32,
    /// The finish key's distance less the driveline distance, m; 0 off the driveline.
    pub distance_to_end: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Control {
    pub steering: f32,
    pub throttle: f32,
    pub brake: f32,
    pub handbrake: f32,
    pub clutch: f32,
    /// The gear in use: 0 reverse, 1 neutral, 2 first.
    pub gear: i32,
    pub footbrake_pressure: f32,
    pub handbrake_pressure: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Car {
    /// The car's slot (`Cars.ini`'s index).
    pub index: i32,
    /// The driven wheels' speed, km/h.
    pub speed: f32,
    /// World position, m (z up).
    pub position: [f32; 3],
    /// Roll, pitch and yaw, degrees.
    pub roll: f32,
    pub pitch: f32,
    pub yaw: f32,
    /// In the car's axes: m/s and degrees/s, then g and degrees/s².
    pub velocities: Motion,
    pub accelerations: Motion,
    pub engine: Engine,
    /// Left front, right front, left rear, right rear: the car's wheels 0 to 3.
    pub suspension: [Suspension; 4],
}

/// Surge (forward), sway (right) and heave (up), then roll, pitch and yaw.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    pub surge: f32,
    pub sway: f32,
    pub heave: f32,
    pub roll: f32,
    pub pitch: f32,
    pub yaw: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Engine {
    pub rpm: f32,
    /// K.
    pub radiator_coolant_temperature: f32,
    pub engine_coolant_temperature: f32,
    pub engine_temperature: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Suspension {
    /// The strut's travel, m.
    pub spring_deflection: f32,
    pub rollbar_force: f32,
    pub spring_force: f32,
    pub damper_force: f32,
    pub strut_force: f32,
    pub helper_spring_active: i32,
    /// The damper's fade, 0 to 1.
    pub damper_damage: f32,
    pub piston_velocity: f32,
    /// K; the wear 0 to 1.
    pub brake_layer_temperature: f32,
    pub brake_temperature: f32,
    pub brake_wear: f32,
    pub tyre: Tyre,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tyre {
    /// Pa.
    pub pressure: f32,
    /// K: the inner air's, the carcass's and the tread's.
    pub temperature: f32,
    pub carcass_temperature: f32,
    pub tread_temperature: f32,
    /// The sector in contact.
    pub current_segment: u32,
    /// Each tread sector's surface temperature, K, and wear, 0 to 1.
    pub segments: [(f32, f32); 8],
}

impl Packet {
    pub fn to_bytes(self) -> [u8; PACKET_BYTES] {
        fn bits<const N: usize>(v: [f32; N]) -> [u32; N] {
            v.map(f32::to_bits)
        }
        let (s, c, car, e) = (&self.stage, &self.control, &self.car, &self.car.engine);
        let mut words = vec![self.total_steps, s.index as u32];
        words.extend(bits([s.progress, s.race_time, s.drive_line_location, s.distance_to_end]));
        words.extend(bits([c.steering, c.throttle, c.brake, c.handbrake, c.clutch]));
        words.push(c.gear as u32);
        words.extend(bits([c.footbrake_pressure, c.handbrake_pressure]));
        words.push(car.index as u32);
        words.extend(bits([
            car.speed,
            car.position[0],
            car.position[1],
            car.position[2],
            car.roll,
            car.pitch,
            car.yaw,
        ]));
        for m in [car.velocities, car.accelerations] {
            words.extend(bits([m.surge, m.sway, m.heave, m.roll, m.pitch, m.yaw]));
        }
        words.extend(bits([e.rpm, e.radiator_coolant_temperature, e.engine_coolant_temperature, e.engine_temperature]));
        for w in &car.suspension {
            words.extend(bits([w.spring_deflection, w.rollbar_force, w.spring_force, w.damper_force, w.strut_force]));
            words.push(w.helper_spring_active as u32);
            words.extend(bits([w.damper_damage, w.piston_velocity]));
            words.extend(bits([w.brake_layer_temperature, w.brake_temperature, w.brake_wear]));
            let t = &w.tyre;
            words.extend(bits([t.pressure, t.temperature, t.carcass_temperature, t.tread_temperature]));
            words.push(t.current_segment);
            words.extend(t.segments.iter().flat_map(|&(temperature, wear)| bits([temperature, wear])));
        }
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        bytes.try_into().expect("the packet's fields make 664 bytes")
    }
}

/// What a packet takes besides the memory and the game: ours or the stage's.
pub struct Frame<'a> {
    pub map: u32,
    pub car: u32,
    /// The driveline's arc lengths (`StageData::track_values`).
    pub track: &'a [f32],
    /// The CTL1 words of the car control the frame's last step took.
    pub control: &'a [u8; CONTROL_BYTES],
}

/// The packet after a frame's step, the `total_steps`th driving step: `state` is
/// [`rbr_physics::step::read::telemetry_state`] for the frame, filled in one call.
pub fn packet(state: &TelemetryState, game: &Game, frame: &Frame, total_steps: u32) -> Packet {
    let word = |k| control_word(frame, k);
    let gear = match state.gear {
        GEAR_UNSET => GEAR_UNSET_SHOWN,
        gear => gear as i32,
    };
    let q = state.motion.orientation;
    let to_car = |v: [f32; 3]| to_car(q, v);
    let (roll, pitch, yaw) = angles(q);
    let (v, w) = (to_car(state.motion.linear_velocity), to_car(state.motion.angular_velocity));
    let (a, b) = (to_car(state.motion.linear_acceleration), to_car(state.motion.angular_acceleration));
    Packet {
        total_steps,
        stage: stage(state.parameter, game, frame),
        control: Control {
            throttle: word(0),
            brake: word(1),
            handbrake: word(2),
            clutch: word(3),
            steering: word(4),
            gear,
            footbrake_pressure: state.pressures.foot,
            handbrake_pressure: state.pressures.hand,
        },
        car: Car {
            index: frame.car as i32,
            speed: state.drive_speed_key * state.eff_wheel_radius * KMH,
            position: state.motion.position,
            roll: degrees(roll),
            pitch: degrees(pitch),
            yaw: degrees(yaw),
            velocities: motion(v, w.map(degrees), 1.0),
            accelerations: motion(a, b.map(degrees), G),
            engine: Engine {
                rpm: state.engine.speed * RPM,
                radiator_coolant_temperature: state.engine.radiator_coolant,
                engine_coolant_temperature: state.engine.engine_coolant,
                engine_temperature: state.engine.engine_temperature,
            },
            suspension: std::array::from_fn(|i| suspension(&state.wheels[i])),
        },
    }
}

/// Word `k` of the frame's CTL1 car control: throttle, brake, handbrake, clutch, steering.
pub(super) fn control_word(frame: &Frame, k: usize) -> f32 {
    f32::from_le_bytes(frame.control[4 * k..4 * k + 4].try_into().unwrap())
}

/// The stage block at the car's driveline parameter `parameter`.
pub(super) fn stage(parameter: f32, game: &Game, frame: &Frame) -> Stage {
    let distance = driveline::sample_x(frame.track, parameter);
    let keys = game.markers().keys();
    let key = |tag| keys.iter().find(|k| k.tag == tag).map(|k| k.distance);
    let to_end = distance.zip(key(rbr_formats::markers::TAG_FINISH)).map(|(x, finish)| finish - x);
    Stage {
        index: frame.map as i32,
        progress: parameter,
        race_time: game.race_clock().time as f32,
        drive_line_location: distance.unwrap_or(0.0),
        distance_to_end: to_end.unwrap_or(0.0),
    }
}

/// Wheel `i`'s block from its [`TelemetryState`] inputs: the strut, the brake
/// disc words and the tyre.
fn suspension(wheel: &rbr_physics::step::read::TelemetryWheel) -> Suspension {
    let mut out = Suspension {
        brake_layer_temperature: wheel.brake.layer as f64 as f32 / 1.0e6,
        brake_temperature: wheel.brake.temperature as f64 as f32 / 1.0e6,
        brake_wear: wheel.brake.wear as f64 as f32 * BRAKE_WEAR_SCALE,
        ..Suspension::default()
    };
    let Some(strut) = wheel.strut.as_ref() else {
        return out;
    };
    out = Suspension {
        spring_deflection: strut.deflection,
        rollbar_force: strut.rollbar,
        spring_force: strut.spring,
        damper_force: strut.damper,
        strut_force: strut.strut,
        helper_spring_active: wheel.helper_spring_active,
        damper_damage: wheel.damper_damage,
        piston_velocity: strut.piston_velocity,
        ..out
    };
    if let Some(tyre) = wheel.tyre.as_ref() {
        let state = &tyre.frame.state;
        out.tyre = Tyre {
            pressure: state.air_pressure,
            temperature: tyre.inner_air_temperature,
            carcass_temperature: state.carcass_temperature,
            tread_temperature: state.tread_temperature,
            current_segment: state.sector,
            segments: std::array::from_fn(|k| (state.surface_temperature[k], tyre.frame.scratch.wear[k])),
        };
    }
    out
}

/// NGP's motion block from car-axis vectors (`x` left, `y` back, `z` up): forward, right and up, the linear ones
/// over `scale`.
pub(super) fn motion(linear: [f32; 3], angular: [f32; 3], scale: f32) -> Motion {
    Motion {
        surge: -linear[1] / scale,
        sway: -linear[0] / scale,
        heave: linear[2] / scale,
        roll: -angular[1],
        pitch: -angular[0],
        yaw: angular[2],
    }
}

pub(super) fn degrees(radians: f32) -> f32 {
    (f64::from(radians) * DEGREES) as f32
}

/// The rotation matrix of the quaternion `[x, y, z, w]` (`rbr_recording::pose::CarPose::rotate`'s): car to world.
fn matrix([x, y, z, w]: [f32; 4]) -> [[f32; 3]; 3] {
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

/// A world vector in the car's axes.
pub(super) fn to_car(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let m = matrix(q);
    std::array::from_fn(|j| m[0][j] * v[0] + m[1][j] * v[1] + m[2][j] * v[2])
}

/// A car-axis vector in the world's.
pub(super) fn to_world(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    matrix(q).map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
}

/// The angle from `u` to `a`, signed by the side of `n` their cross product is on (NGP's `FUN_1002e4e0`, x87).
fn signed_angle(u: [f32; 3], a: [f32; 3], n: [f32; 3]) -> f32 {
    let (u, a, n) = (u.map(f64::from), a.map(f64::from), n.map(f64::from));
    let cross = [u[1] * a[2] - u[2] * a[1], u[2] * a[0] - u[0] * a[2], u[0] * a[1] - u[1] * a[0]];
    let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let angle = libm::atan2(dot(cross, cross).sqrt(), dot(u, a));
    (if dot(cross, n) < 0.0 { -angle } else { angle }) as f32
}

/// Roll, pitch and yaw, rad (NGP's `FUN_100b6b30`): roll and pitch from the world's down and up in the car's axes,
/// yaw from the car's `+y` (its back) in the world's.
pub(super) fn angles(q: [f32; 4]) -> (f32, f32, f32) {
    const QUARTER: f32 = std::f32::consts::FRAC_PI_2;
    let roll = signed_angle([1.0, 0.0, 0.0], to_car(q, [0.0, 0.0, -1.0]), [0.0, 1.0, 0.0]) - QUARTER;
    let pitch = signed_angle([0.0, 1.0, 0.0], to_car(q, [0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]) - QUARTER;
    let yaw = signed_angle(to_world(q, [0.0, 1.0, 0.0]), [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    (roll, pitch, yaw)
}

/// A non-blocking UDP socket to one address, for the argument `flag`.
pub(super) struct Udp {
    socket: UdpSocket,
    to: SocketAddr,
    flag: &'static str,
    /// The last send failed: the next failure prints nothing.
    failing: bool,
}

impl Udp {
    pub fn open(to: SocketAddr, flag: &'static str) -> std::io::Result<Self> {
        let any: SocketAddr = if to.is_ipv4() { ([0, 0, 0, 0], 0).into() } else { ([0u16; 8], 0).into() };
        let socket = UdpSocket::bind(any)?;
        socket.set_nonblocking(true)?;
        Ok(Self { socket, to, flag, failing: false })
    }

    pub fn send(&mut self, bytes: &[u8]) {
        match self.socket.send_to(bytes, self.to) {
            Ok(_) => self.failing = false,
            Err(e) if !self.failing => {
                self.failing = true;
                eprintln!("rbr-standalone: {} {}: {e}; the drive goes on", self.flag, self.to);
            }
            Err(_) => {}
        }
    }
}

/// The sender, and the driving steps since the stage's start.
pub struct Telemetry {
    udp: Udp,
    steps: u32,
}

impl Telemetry {
    pub fn open(to: SocketAddr) -> std::io::Result<Self> {
        Ok(Self { udp: Udp::open(to, "--telemetry-udp")?, steps: 0 })
    }

    /// The stage starts over.
    pub fn restart(&mut self) {
        self.steps = 0;
    }

    /// After a frame of `driving` driving steps: its packet, which `packet` makes of the driving steps since the
    /// stage's start (NGP's: [`packet`] on [`rbr_physics::step::read::telemetry_state`]; ours: `physical_packet`).
    pub fn send(&mut self, driving: u32, packet: impl FnOnce(u32) -> Packet) {
        self.steps += driving;
        self.udp.send(&packet(self.steps).to_bytes());
    }
}

/// `--telemetry-out FILE` (a headless run, research tooling): our packet after each driving step as a `TLM1` record,
/// the file `harness/telemetry_udp.py` captures the original's packets into, for a field-by-field compare.
pub struct Capture {
    file: std::io::BufWriter<std::fs::File>,
    steps: u32,
}

impl Capture {
    pub fn create(path: &std::path::Path) -> Result<Self, String> {
        use std::io::Write;
        let mut file =
            std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?);
        file.write_all(b"TLM1").map_err(|e| e.to_string())?;
        Ok(Self { file, steps: 0 })
    }

    /// The packet after a driving step, stamped with the driving time in place of an arrival's.
    pub fn write(
        &mut self,
        runner: &rbr_physics::step::runner::Runner,
        game: &Game,
        frame: &Frame,
    ) -> Result<(), String> {
        use std::io::Write;
        self.steps += 1;
        let at = f64::from(self.steps) * f64::from(rbr_recording::STEP_SECONDS);
        let state = rbr_physics::step::read::telemetry_state(runner);
        let bytes = packet(&state, game, frame, self.steps).to_bytes();
        self.file.write_all(&at.to_le_bytes()).and_then(|()| self.file.write_all(&bytes)).map_err(|e| e.to_string())
    }

    pub fn finish(mut self) -> Result<(), String> {
        use std::io::Write;
        self.file.flush().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f32_at(bytes: &[u8], at: usize) -> f32 {
        f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }

    fn u32_at(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn the_packet_has_ngp_s_offsets_and_length() {
        let wheel = |k: u32| Suspension {
            spring_deflection: 100.0 + k as f32,
            helper_spring_active: k as i32 + 1,
            piston_velocity: 110.0 + k as f32,
            brake_wear: 120.0 + k as f32,
            tyre: Tyre {
                pressure: 130.0 + k as f32,
                current_segment: k + 4,
                segments: std::array::from_fn(|s| {
                    (200.0 + 10.0 * k as f32 + s as f32, 300.0 + 10.0 * k as f32 + s as f32)
                }),
                ..Tyre::default()
            },
            ..Suspension::default()
        };
        let packet = Packet {
            total_steps: 1234,
            stage: Stage { index: 41, progress: 1.5, race_time: 2.5, drive_line_location: 3.5, distance_to_end: 4.5 },
            control: Control {
                steering: -0.25,
                throttle: 0.75,
                clutch: 0.5,
                gear: 3,
                footbrake_pressure: 5.0,
                handbrake_pressure: 6.0,
                ..Control::default()
            },
            car: Car {
                index: 5,
                speed: 88.0,
                position: [10.0, 20.0, 30.0],
                yaw: 45.0,
                velocities: Motion { surge: 7.0, yaw: 8.0, ..Motion::default() },
                accelerations: Motion { surge: 9.0, yaw: 11.0, ..Motion::default() },
                engine: Engine { rpm: 6500.0, engine_temperature: 360.0, ..Engine::default() },
                suspension: std::array::from_fn(|k| wheel(k as u32)),
                ..Car::default()
            },
        };
        let b = packet.to_bytes();
        assert_eq!(b.len(), 664);
        assert_eq!(u32_at(&b, 0), 1234);
        assert_eq!(u32_at(&b, 4), 41);
        for (at, v) in [(8, 1.5), (12, 2.5), (16, 3.5), (20, 4.5), (24, -0.25), (28, 0.75), (40, 0.5), (48, 5.0)] {
            assert_eq!(f32_at(&b, at), v, "offset {at}");
        }
        assert_eq!(u32_at(&b, 44), 3);
        assert_eq!(f32_at(&b, 52), 6.0);
        assert_eq!(u32_at(&b, 56), 5);
        for (at, v) in [(60, 88.0), (64, 10.0), (68, 20.0), (72, 30.0), (84, 45.0), (88, 7.0), (108, 8.0)] {
            assert_eq!(f32_at(&b, at), v, "offset {at}");
        }
        for (at, v) in [(112, 9.0), (132, 11.0), (136, 6500.0), (148, 360.0)] {
            assert_eq!(f32_at(&b, at), v, "offset {at}");
        }
        // The wheel blocks: left front at 152, right front 280, left rear 408, right rear 536.
        for (k, base) in [152, 280, 408, 536].into_iter().enumerate() {
            let k32 = k as u32;
            assert_eq!(f32_at(&b, base), 100.0 + k as f32);
            assert_eq!(u32_at(&b, base + 20), k32 + 1);
            assert_eq!(f32_at(&b, base + 28), 110.0 + k as f32);
            assert_eq!(f32_at(&b, base + 40), 120.0 + k as f32);
            assert_eq!(f32_at(&b, base + 44), 130.0 + k as f32);
            assert_eq!(u32_at(&b, base + 60), k32 + 4);
            assert_eq!(f32_at(&b, base + 64), 200.0 + 10.0 * k as f32);
            assert_eq!(f32_at(&b, base + 124), 307.0 + 10.0 * k as f32);
        }
        // The last field, the right rear tyre's eighth sector's wear.
        assert_eq!(f32_at(&b, 660), 337.0);
    }

    #[test]
    fn a_level_car_heading_along_x_has_no_roll_or_pitch() {
        let degrees = |(r, p, y): (f32, f32, f32)| (degrees(r), degrees(p), degrees(y));
        // The identity: the car's nose (-y) points along world -y, its back (+y) along +y, 90 degrees from +x.
        let (roll, pitch, yaw) = degrees(angles([0.0, 0.0, 0.0, 1.0]));
        assert!(roll.abs() < 1e-4 && pitch.abs() < 1e-4, "{roll} {pitch}");
        assert!((yaw.abs() - 90.0).abs() < 1e-4, "{yaw}");
        // A quarter turn about z turns the back from +y to -x: yaw 180.
        let h = std::f32::consts::FRAC_1_SQRT_2;
        let (roll, pitch, yaw) = degrees(angles([0.0, 0.0, h, h]));
        assert!(roll.abs() < 1e-4 && pitch.abs() < 1e-4 && (yaw.abs() - 180.0).abs() < 1e-3, "{roll} {pitch} {yaw}");
    }

    #[test]
    fn the_car_axes_give_surge_forward_and_sway_right() {
        // The car drives along its -y and its +x is left.
        let m = motion([-1.0, -2.0, 3.0], [0.1, 0.2, 0.3], 1.0);
        assert_eq!((m.surge, m.sway, m.heave), (2.0, 1.0, 3.0));
        assert_eq!((m.roll, m.pitch, m.yaw), (-0.2, -0.1, 0.3));
    }
}
