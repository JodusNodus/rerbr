//! What the physical car writes in the 1.02/NGP record formats: the frame's car block words, the HUD, gearbox, shift
//! points, FMOD block, sound words, dash and poll reads, made from the contract's reads. Nothing is written into
//! NGP's image.

use rbr_recording::gearbox::{self, Gearbox};
use rbr_recording::particles::{CarDamage, RimGrind};
use rbr_recording::shift::{self, ShiftPoints};
use rbr_recording::sound::{FmodBlock, Sound};
use rbr_recording::CAR_BYTES;
use rbr_recording::{pose, WHEELS, WHEEL_BYTES};
use rerbr_car_contract::{CarPhysics, WheelRead};

use super::car::Physical;
use super::damage::Strike;
use super::rest::{self, CYLINDER_FIRES, SENSOR_BRAKES};
use crate::physics::contacts::StepContacts;

/// `CCar` +0x17c, the drive-line parameter the viewer reads from the frame's car block (`playback/drive.rs`).
const CAR_TRACK: usize = 0x17c;
/// `CCar` +0x4b0 +0x3c, the drive's brake the viewer's brake lamps follow (`playback/drive.rs`).
const CAR_DRIVE_BRAKE: usize = 0x4b0 + 0x3c;
/// `CCar` +0x15e4, +0x9f0 and +0x1670: the countdown to the outside assistance's placement, its partial-contact flag
/// and the held control's time, the words the viewer's flip spectators read to see an assistance
/// (`rbr_render::characters::scripted::Assist`).
const CAR_ASSIST_COUNTDOWN: usize = 0x15e4;
const CAR_ASSIST_FLIPPED: usize = 0x9f0;
const CAR_ASSIST_OVERRIDE: usize = 0x1670;

/// `CCar` +0x1450, the driver's seat spring's host: its torso's and its head's offsets, which the crew leans by and the
/// in-car views shake by (`playback/drive.rs`).
const CAR_SEAT_TORSO: usize = 0x1450 + 0x90;
pub(super) const CAR_SEAT_HEAD: usize = 0x1450 + 0x70;
/// The gear-change word while a gear goes in: between the click's threshold (0.001) and the one a bank with its own gear
/// sound sets (1, `rbr_sound::fmod`), as NGP's 0.45 to 1.
const GEAR_WORD: f32 = 0.5;

/// The spec's gearing the reads need beside the contract: the total ratios (gear × final drive) of the forward
/// gears and of reverse, the driven wheels and the wheels' radii (the engine speed the gear gives, the gearbox
/// record).
#[derive(Clone, Debug)]
pub struct Gearing {
    forward: Vec<f32>,
    reverse: f32,
    driven: Vec<usize>,
    radii: [f32; 4],
    /// The sound's tooth counts: each forward gear's and reverse's input pinion ([`rest::pinion_teeth`]).
    pinions: Vec<u32>,
    reverse_pinion: u32,
}

impl Gearing {
    /// `radii`: the radii the wheels roll on, m.
    pub fn of(spec: &rbr_car_spec::car::Car, radii: [f32; 4]) -> Gearing {
        let final_drive = spec.driveline.final_drive.unwrap_or(1.0) as f32;
        let forward = spec.driveline.gear_ratios.iter().map(|r| *r as f32 * final_drive).collect();
        let reverse = spec.driveline.reverse_ratio.unwrap_or(0.0).abs() as f32 * final_drive;
        let driven = match spec.driveline.layout.unwrap_or(rbr_car_spec::Layout::Awd) {
            rbr_car_spec::Layout::Fwd => vec![0, 1],
            rbr_car_spec::Layout::Rwd => vec![2, 3],
            rbr_car_spec::Layout::Awd => vec![0, 1, 2, 3],
        };
        let pinions = spec.driveline.gear_ratios.iter().map(|r| rest::pinion_teeth(*r)).collect();
        let reverse_pinion = spec.driveline.reverse_ratio.map_or(0, rest::pinion_teeth);
        Gearing { forward, reverse, driven, radii, pinions, reverse_pinion }
    }

    /// The total ratio (gear × final drive) of `gear` (the drive's numbers: -1 reverse, 0 neutral), 0 out of gear.
    fn total(&self, gear: i32) -> f32 {
        match gear {
            -1 => self.reverse,
            _ => usize::try_from(gear - 1).ok().and_then(|g| self.forward.get(g)).copied().unwrap_or(0.0),
        }
    }

    /// The input pinion's tooth count in `gear` (the drive's numbers), 0 in neutral.
    fn pinion(&self, gear: i32) -> u32 {
        match gear {
            -1 => self.reverse_pinion,
            _ => usize::try_from(gear - 1).ok().and_then(|g| self.pinions.get(g)).copied().unwrap_or(0),
        }
    }

    /// The driven wheels' mean spin, rad/s (their rim speeds over their radii).
    pub fn drive_speed(&self, wheels: &[WheelRead; 4]) -> f32 {
        let spin: f32 = self.driven.iter().map(|&i| wheels[i].rim_speed / self.radii[i]).sum();
        spin / self.driven.len().max(1) as f32
    }

    /// The engine speed forward gear `gear` gives the wheels' drive speed, rad/s (0 out of a forward gear).
    pub fn geared(&self, gear: i32, wheels: &[WheelRead; 4]) -> f32 {
        match usize::try_from(gear - 1).ok().and_then(|g| self.forward.get(g)) {
            Some(ratio) => ratio * self.drive_speed(wheels),
            None => 0.0,
        }
    }

    /// The GBX1 record: the drive speed and the ratios in the HUD's gear numbers (0 reverse, 1 neutral, 2 first).
    pub fn gearbox(&self, wheels: &[WheelRead; 4]) -> Gearbox {
        let mut ratios = [0.0; gearbox::GEARS];
        ratios[0] = self.reverse;
        for (slot, ratio) in ratios[2..].iter_mut().zip(&self.forward) {
            *slot = *ratio;
        }
        let count = (2 + self.forward.len()).min(gearbox::GEARS) as u32;
        Gearbox { drive_speed: self.drive_speed(wheels), count, ratios }
    }
}

/// The TYR1 record's tyres from the tread reports (the HUD, `rbr_render::hud::telemetry::tyre_view`), in NGP's own terms.
/// What NGP's HUD value means is the temperature its grip follows (0.6 of the contact sector's surface and 0.4 of the
/// tread, its tyre step's weights); ours follows the tread's temperature alone (the makers' windows are probe readings in
/// the tread, `tread::Tread::grip_temperature`), so `surface` and `tread` both carry the tread's temperature (K): the
/// HUD shows what the grip reads, not our 0.5 mm skin's slide spikes and cooling (30 to 150 °C over a stage, not what
/// NGP's sector surface does, which stays within a few kelvin of its tread). `grip` is our factor of that temperature
/// (NGP's is its `RubMyFct`), `optimum` the middle of the compound's window (NGP's is the temperature of its best
/// `RubMyFct` entry). `wear` is the share of the tread's depth worn off (NGP's is the mean of its eight sectors' 0 to 1);
/// `grip` leaves its effect out, as NGP's does. The carcass is not in the record, as NGP's is not. A tyre without a temperature is zeros, as NGP's wheel
/// not built.
pub(super) fn tyre_views(reports: &[Option<rerbr_tyre_model::tread::Report>; 4]) -> [rbr_recording::tyre::Tyre; 4] {
    let kelvin = |celsius: f64| (celsius + 273.15) as f32;
    reports.map(|r| {
        r.map_or_else(rbr_recording::tyre::Tyre::default, |r| rbr_recording::tyre::Tyre {
            surface: kelvin(r.tread),
            tread: kelvin(r.tread),
            grip: r.grip as f32,
            optimum: kelvin(r.optimum),
            wear: r.worn as f32,
        })
    })
}

impl Physical {
    /// The frame's car and wheel blocks (FRM1's body after the header and control): the pose, the drive-line
    /// parameter, the brake and the driver in the seat at the offsets the viewer reads, the rest zero.
    pub fn frame_bytes(&self) -> Vec<u8> {
        let mut body = vec![0; CAR_BYTES + WHEELS * WHEEL_BYTES];
        pose::put_car_pose(&mut body[..CAR_BYTES], &self.pose());
        body[CAR_TRACK..CAR_TRACK + 4].copy_from_slice(&self.hint.to_le_bytes());
        body[CAR_DRIVE_BRAKE..CAR_DRIVE_BRAKE + 4].copy_from_slice(&self.control.brake.to_le_bytes());
        let (countdown, flipped, held) = self.rescue.car_words();
        body[CAR_ASSIST_COUNTDOWN..CAR_ASSIST_COUNTDOWN + 4].copy_from_slice(&countdown.to_le_bytes());
        body[CAR_ASSIST_FLIPPED..CAR_ASSIST_FLIPPED + 4].copy_from_slice(&u32::from(flipped).to_le_bytes());
        body[CAR_ASSIST_OVERRIDE..CAR_ASSIST_OVERRIDE + 4].copy_from_slice(&held.to_le_bytes());
        for (at, offset) in [(CAR_SEAT_TORSO, self.seat.torso()), (CAR_SEAT_HEAD, self.seat.head())] {
            for (word, v) in body[at..at + 12].chunks_exact_mut(4).zip(offset) {
                word.copy_from_slice(&v.to_le_bytes());
            }
        }
        for (k, wheel) in self.wheels().iter().enumerate() {
            let at = CAR_BYTES + k * WHEEL_BYTES;
            pose::put_wheel_pose(&mut body[at..at + WHEEL_BYTES], &wheel.pose);
        }
        body
    }

    /// The digest a drive's log and a replay compare ([`rbr_recording::realtime::digest`]): the frame's blocks and the
    /// engine's speed and gear after a frame.
    pub fn digest(&self) -> u64 {
        let drive = self.car.drive();
        let mut bytes = self.frame_bytes();
        bytes.extend(drive.engine_speed.to_le_bytes());
        bytes.extend(drive.gear.to_le_bytes());
        rbr_recording::realtime::digest(&bytes)
    }

    /// The TYR1 record's tyres (the HUD's temperatures and tread worn): see [`tyre_views`].
    pub fn tyres(&self) -> [rbr_recording::tyre::Tyre; 4] {
        tyre_views(&self.car.tread_reports())
    }

    /// The GBX1 record ([`Gearing::gearbox`] at the wheels now).
    pub fn gearbox(&self) -> Gearbox {
        self.gearing.gearbox(&self.car.wheels())
    }

    /// The SHF1 record: each forward gear's race shift point (rpm, HUD gear numbers), no downshift points, the rev
    /// limit (rpm).
    pub fn shift_points(&self) -> ShiftPoints {
        let rpm = |rad_s: f32| rad_s * 30.0 / std::f32::consts::PI;
        let top = self.car.top_gear();
        let mut up = [0.0; shift::GEARS];
        for gear in 1..top {
            if let Some(slot) = up.get_mut(gear as usize + 1) {
                *slot = rpm(self.car.shift_rpm(gear));
            }
        }
        ShiftPoints { up, down: [0.0; shift::GEARS], limit: rpm(self.car.drive().rev_limit) }
    }

    /// The FMB1 record: the gear in NGP's numbers, the brake, the transmission's speed (the driven wheels' mean
    /// rim speed, m/s) and each wheel's rim speed.
    pub fn fmod_block(&self) -> FmodBlock {
        let wheels = self.car.wheels();
        let driven = &self.gearing.driven;
        FmodBlock {
            gear: self.car.drive().gear + 1,
            brake: self.control.brake,
            transmission_speed: driven.iter().map(|&i| wheels[i].rim_speed).sum::<f32>() / driven.len().max(1) as f32,
            wheel_speeds: wheels.map(|w| w.rim_speed),
        }
    }

    /// The SND1 record: the engine speed (rad/s) and its load (the effective throttle), the speed, the
    /// water ([`Physical::water`]) and the gear and diff whine's words as NGP's drive fills them (`rbr_recording::sound`; a
    /// Fiesta Rally2 drive under NGP: `p[0]` the engine speed, `p[2]` the driven wheels' spin, `p[6]` the clutch's
    /// torque, `p[7]` that times the total ratio): the gearbox input speed, the gear's pinion teeth, the driven
    /// wheels' mean spin and the loads, the clutch's torque at the crank and at the diff. The diff's tooth word
    /// `p[3]` is the final drive's crown wheel's teeth, from its ratio ([`rest::crown_teeth`]), and `p[8]` the
    /// gear change's, up for a moment as the gear goes in (the click). The engine's other words are a healthy engine's (no misfire, every cylinder firing, the turbo's are the
    /// engine model's, set by the picture), the battery [`Physical::volts`], the brakes a healthy car's. The tyre
    /// blocks, the dampers and the strut velocities are ours too ([`tyre_block`], [`damper_words`]), each wheel's slot and owner id its number.
    pub fn sound(&self) -> Sound {
        let drive = self.car.drive();
        let mut sound = Sound {
            speed: self.pose().speed(),
            water: self.water(),
            battery: self.volts(),
            brakes: SENSOR_BRAKES,
            ..Sound::default()
        };
        sound.engine[8..].fill(CYLINDER_FIRES);
        sound.drivetrain[3] = self.rest.diff_teeth;
        sound.engine[0] = drive.engine_speed.to_bits();
        sound.engine[1] = drive.throttle.to_bits();
        let clutch = self.car.clutch_torque();
        sound.drivetrain[0] = drive.engine_speed.to_bits();
        sound.drivetrain[1] = self.gearing.pinion(drive.gear);
        sound.drivetrain[2] = self.gearing.drive_speed(&self.car.wheels()).to_bits();
        sound.drivetrain[6] = clutch.abs().to_bits();
        sound.drivetrain[7] = (clutch * self.gearing.total(drive.gear)).abs().to_bits();
        sound.drivetrain[8] = if self.gear_word > 0.0 { GEAR_WORD } else { 0.0 }.to_bits();
        // The starter word NGP's drive writes (`speed_factor`, 1 as a crank begins on a full battery, falling as it drains):
        // ours has no battery, so 1 while the starter turns the engine and a moment after ([`STARTER_WORD_HOLD`]); the
        // ignition sound reads its rise from 0.
        sound.drivetrain[9] = if self.starter_word > 0.0 { 1.0f32 } else { 0.0 }.to_bits();
        // The wheels from the centre of gravity, as the pose is.
        let (wheels, heard, pose) = (self.wheels(), self.car.wheel_sounds(), self.pose());
        for k in 0..4 {
            // Where it meets the road, as NGP's block has it: the hub is half a wheel over that.
            let [x, y, hub] = wheels[k].pose.anchor;
            let at = pose.to_world([x, y, hub - self.car.rolling_radius(k)]);
            sound.tyres[k] = tyre_block(k as u32, &wheels[k], &heard[k], at);
            sound.dampers[k] = damper_words(k as u32, &heard[k]);
            sound.strut_velocity[k] = heard[k].strut_velocity;
        }
        sound
    }

    /// The rims on the ground this step, for the sparks (PEV1's kind 7, [`rim_grinds`]).
    pub fn rim_grinds(&self) -> Vec<RimGrind> {
        rim_grinds(&self.car.rim_reads(), &self.car.wheel_sounds())
    }

    /// The water temperature the dash and the sound read, °C: the engine heat model's coolant
    /// ([`rerbr_car_physics::driveline::heat`]), so the gauge rises with an overheat and the co-driver's call over 120 °C
    /// (`rbr_sound::codriver`) comes from it.
    pub fn water(&self) -> f32 {
        self.car.engine_heat().coolant() - 273.15
    }

    /// The electrical system's voltage the dash and the sound read ([`rest::volts`]), cranking as the sound's starter
    /// word has it.
    pub fn volts(&self) -> f32 {
        rest::volts(self.car.drive().engine_speed, self.starter_word > 0.0)
    }

    /// The oil's temperature and pressure the dash reads, from the engine heat model.
    pub fn oil(&self) -> rbr_recording::dash::Oil {
        let heat = self.car.engine_heat();
        rbr_recording::dash::Oil {
            temperature: heat.oil() - 273.15,
            pressure: heat.oil_pressure(self.car.drive().engine_speed),
        }
    }

    /// The dash's inputs: the drive-line parameter, the motion, whether the engine runs, the water
    /// ([`Physical::water`]), the oil, the voltage and the boost are ours; the brakes and the engine gate a healthy
    /// car's. The boost is the engine model's
    /// charge pressure (Pa) on a turbo car, 0 on another, as NGP's gauge reads; the `curve` model has none (0).
    pub fn dash_state(&self) -> rbr_recording::dash::DashState {
        let pose = self.pose();
        let (engine, turbo) = self.car.engine_telemetry();
        rbr_recording::dash::DashState {
            parameter: self.hint,
            motion: rbr_recording::pose::CarMotion {
                position: pose.position,
                orientation: pose.orientation,
                linear_velocity: pose.velocity,
                angular_velocity: [0.0; 3],
                linear_acceleration: [0.0; 3],
                angular_acceleration: [0.0; 3],
            },
            water: self.water(),
            brakes: SENSOR_BRAKES,
            engine: 1.0,
            battery: self.volts() / rbr_recording::sound::BATTERY_SCALE,
            boost: if turbo { engine.boost_pressure } else { 0.0 },
            engine_runs: self.car.drive().engine_speed > 0.0,
            oil: Some(self.oil()),
        }
    }

    /// The NSD1 record's payload ([`Rest`]: the whine caps, the engine voice's low rpm and the idle).
    pub fn ngp_sound(&self) -> Vec<u8> {
        let mut out = Vec::new();
        rbr_recording::live::write_record(&mut out, rbr_recording::sound::NSD1, &self.rest.sound.to_bytes());
        out
    }

    /// The FFB1 record: the wheel force and the race's surface index.
    pub fn steering(&self) -> Vec<u8> {
        rbr_recording::ffb::Steering { force: self.wheel_force(), surface: Some(self.rest.surface) }.to_bytes()
    }

    /// The input poll's car words: the gear in use in NGP's numbers (2 first); the automatic gearbox the player's
    /// settings turned on (which, as NGP's, takes the direct gear actions out of the poll).
    pub fn poll_state(&self) -> rbr_recording::input::PollState {
        rbr_recording::input::PollState {
            car_missing: false,
            vcu_enabled: u32::from(self.aids.settings().auto_gears),
            gear_in_use: (self.car.drive().gear + 1).max(0) as u32,
        }
    }
}

/// The emit's force per m/s of speed the hit takes off the car (G). NGP's emit is the penalty force of a contact point
/// times 0.08 (`car_body::damage::impact_scale` in `rbr-physics`), which grows with the car's speed loss in the step: the
/// Corolla's live emits in drive-tanner-damage ran 1030 to 1400 per m/s of speed lost in a step
/// (`rbr_render::particles::car::FORCE_PER_SPEED_DROP`, 1400), and the scream (8000, `rbr_sound::impact`) comes at a
/// loss of about 6 m/s (21 km/h) in one step. Ours resolves a hit as an impulse in a step or two, so the same
/// measure is the strongest contact's impulse over the mass: independent of the step (the impulse over the step,
/// times 0.08, was 5 times higher at the live 1/720 s than at 7 ms, and 100 to 1000 times NGP's: any hit screamed, and a
/// body resting on its side emitted every step).
const EMIT_PER_SPEED_DROP: f32 = 1400.0;
/// The damage handler's emit threshold (1.02's 500; NGP scales it per car): a lighter hit (under 0.36 m/s of speed
/// lost) emits nothing, as NGP's.
const EMIT_IMPACT: f32 = 500.0;
/// `CSigCarDamage`'s state word at an emit (`apply_impact` stores 2), which the sound plays as a ranged impact.
const IMPACT_STATE: u32 = 2;

/// The step's strongest body contact as the damage emit NGP's would make of it (ours, a conversion): the speed the
/// contact's impulse takes off a car of `mass` kg, times [`EMIT_PER_SPEED_DROP`]. `None` below [`EMIT_IMPACT`]. The
/// window code and index are the damage rules' best part and its tag where `strike` (the step's impacts on the damage
/// state) hit one, which the viewer's glass cracks read; a hit that cracked or chipped a window emits whatever its force,
/// as NGP's emit follows the raised zone.
pub(super) fn car_damage(hit: &StepContacts, mass: f32, strike: Option<&Strike>) -> Option<CarDamage> {
    let force = hit.strongest / mass.max(1.0) * EMIT_PER_SPEED_DROP;
    let (code, index) = strike.map_or((0, 0), |s| (s.part, s.tag));
    match strike {
        Some(s) if s.part != 0 && force <= EMIT_IMPACT => {
            Some(CarDamage { code, kind: IMPACT_STATE, index, force: s.value, at: s.at })
        }
        _ => {
            (force > EMIT_IMPACT).then_some(CarDamage { code, kind: IMPACT_STATE, index, force, at: hit.strongest_at })
        }
    }
}

/// Ours: NGP's soil flow sum times 1000 (m³/s x 1000, `tyre::noise_signal`) from our patch's drag speeds, m/s, which
/// it follows closely: NGP's Fiesta Rally2 pack on gravel (RSF stage 101 Autiovaara II, the autopilot, 12000 steps at 0
/// to 30 m/s, front left wheel under load) gave a least-squares fit `2.92 |R w + v_long| + 4.87 |v_lat|` (corr 0.988,
/// the long slip velocity alone 0.95, the tyre's force magnitude 0.35: it sits at the friction limit whenever
/// sliding). Median 2.5 and 90th percentile 12.3 there, so the gravel hits' period `50 / (sum + 0.01)` frames runs from
/// 4 to 20 frames; a freely rolling wheel (sum 0.3) one every 3 s or so, as NGP's.
const SOIL_SLIP: f32 = 2.92;
const SOIL_LATERAL: f32 = 4.87;

/// One wheel's `CSigTyreNoise` block (`rbr_recording::sound`, `tyres`) from our wheel: `slot` is the parked car's word
/// 0, `at` where it meets the road, in the world. The words `rbr-sound` reads, with NGP's meaning and ours:
/// `[4]` the scaled grip maximum `0.75 * phase + 0.5`, NGP's slip phase 1 at the friction peak and 2 sliding; ours the
/// brush's combined slip psi (1 where the patch slides whole, the force's peak for a pure slip), so the skid fades in
/// from psi 0.5 and is full at 1; `[5]` the tyre factor, the normal force (N); `[8]` the spin slip, rad/s;
/// `[9]` the contact point's speed over the ground; `[0xc..0xf]` the position; `[0x14..0x16]` the two surface ids
/// and the blend (NGP's `last_tags`); `[0x17]` the contact flag. Left 0 (the no-contact path's clear, and ours):
/// `[2]` the soil flow sum times 1000 that sets the gravel hits' rate: ours, a proxy ([`SOIL_SLIP`]). Left 0: `[1]` the
/// frame's tyre-compression term (the rumble adds 1 to it: it only matters below -1 m/s), `[0x10..]` the contact
/// velocity (unread).
fn tyre_block(slot: u32, wheel: &WheelRead, heard: &rerbr_car_physics::WheelSound, at: [f32; 3]) -> [u32; 24] {
    let mut block = [0u32; 24];
    block[0] = slot;
    for (word, v) in block[0xc..].iter_mut().zip(at) {
        *word = v.to_bits();
    }
    if wheel.on_ground {
        block[4] = (0.75 * heard.slide + 0.5).to_bits();
        block[2] = (SOIL_SLIP * heard.slip_speed + SOIL_LATERAL * heard.lateral_speed).to_bits();
        block[5] = wheel.load.to_bits();
        block[8] = heard.spin_slip.to_bits();
        block[9] = heard.ground_speed.to_bits();
        block[0x14] = heard.tags[0];
        block[0x15] = heard.tags[1];
        block[0x16] = heard.blend.to_bits();
        block[0x17] = 1;
    }
    block
}

/// The wheels whose rim carries load now, as PEV1's rim events ([`RimGrind`]): the rim's load, its contact point and
/// velocity from the car's step ([`rerbr_car_physics::Car::rim_reads`]), the surface the sound's pick of the two tags
/// under the wheel (the first below a blend of 0.5, as the tyre particles' `surface`). A whole tyre, a wheel in the air
/// and a rim that carries nothing make none.
pub(super) fn rim_grinds(
    rims: &[rerbr_car_physics::RimRead; 4],
    heard: &[rerbr_car_physics::WheelSound; 4],
) -> Vec<RimGrind> {
    (0..4)
        .filter(|&k| rims[k].load > 0.0)
        .map(|k| RimGrind {
            wheel: k as u32,
            surface: heard[k].tags[usize::from(heard[k].blend >= 0.5)],
            load: rims[k].load,
            at: rims[k].point,
            velocity: rims[k].velocity,
        })
        .collect()
}

/// One strut's damper signal words: `owner` the parked car's id, the peak (the strut's velocity, which `rbr-sound`
/// takes its frame maximum of from `strut_velocity`), the bump (the compression speed while the strut rides its
/// bump rubber, as NGP's `bump_velocity`), no droop velocity (unread), valid.
fn damper_words(owner: u32, heard: &rerbr_car_physics::WheelSound) -> [u32; 5] {
    [owner, heard.strut_velocity.to_bits(), heard.bump.to_bits(), 0, 1]
}

#[cfg(test)]
mod tests {
    use rbr_sound::voice::Material;
    use rerbr_car_contract::{WheelPose, WheelRead};
    use rerbr_car_physics::WheelSound;

    #[test]
    fn the_hud_reads_our_tyres_temperatures_and_wear() {
        use rerbr_tyre_model::tread::Report;
        let report = |surface: f64, tread: f64, worn: f64| Report {
            budget: Default::default(),
            surface,
            tread,
            carcass: 60.0,
            grip: 0.97,
            worn,
            optimum: 70.0,
        };
        let views = super::tyre_views(&[Some(report(95.0, 65.0, 0.02)), None, Some(report(30.0, 31.0, 0.0)), None]);
        // K, as NGP's record, both the tread's (what the grip reads), the tread's wear, a wheel with no temperature
        // zeros.
        assert!((views[0].surface - 338.15).abs() < 1e-3 && (views[0].tread - 338.15).abs() < 1e-3);
        assert_eq!((views[0].grip, views[0].wear, views[0].optimum), (0.97, 0.02, 343.15));
        assert_eq!(views[1], rbr_recording::tyre::Tyre::default());
        // Warmer reads differently: it follows the tyre.
        assert!(views[0].tread > views[2].tread && views[2].wear == 0.0);
    }

    #[test]
    fn only_a_rim_that_carries_load_makes_a_grind() {
        use rerbr_car_physics::{RimRead, WheelSound};
        let rim = RimRead { load: 5200.0, point: [1.0, 2.0, 3.0], velocity: [-12.0, 0.5, 0.0] };
        let rims = [RimRead::default(), rim, RimRead::default(), RimRead::default()];
        let sound = WheelSound { tags: [37, 17], blend: 0.2, ..WheelSound::default() };
        let heard = [sound, sound, sound, sound];
        let grinds = super::rim_grinds(&rims, &heard);
        assert_eq!(grinds.len(), 1, "a whole tyre's rim reads 0: no grind");
        assert_eq!((grinds[0].wheel, grinds[0].surface, grinds[0].load), (1, 37, 5200.0));
        assert_eq!((grinds[0].at, grinds[0].velocity), (rim.point, rim.velocity));
        // The second tag from a blend of 0.5.
        let late = [WheelSound { blend: 0.5, ..sound }; 4];
        assert_eq!(super::rim_grinds(&rims, &late)[0].surface, 17);
        assert!(super::rim_grinds(&[RimRead::default(); 4], &heard).is_empty());
    }

    fn read(load: f32, on_ground: bool) -> WheelRead {
        WheelRead {
            pose: WheelPose {
                anchor: [0.0; 3],
                orientation: [0.0, 0.0, 0.0, 1.0],
                axle: [1.0, 0.0, 0.0],
                hub_offset: 0.0,
                roll: 0.0,
                strut_travel: 0.0,
            },
            spin: 0.0,
            rim_speed: 0.0,
            load,
            longitudinal_slip: 0.0,
            lateral_slip: 0.0,
            surface: None,
            on_ground,
            lateral_force: 0.0,
            longitudinal_force: 0.0,
            aligning_moment: 0.0,
            contact_forward_speed: 0.0,
        }
    }

    /// The first surface id whose first material is `material`, a road surface of one material.
    fn surface(material: Material) -> u32 {
        let probe = |id: u32| {
            let block = super::tyre_block(
                0,
                &read(4000.0, true),
                &WheelSound { tags: [id; 2], ..Default::default() },
                [0.0; 3],
            );
            rbr_sound::tyre::wheel(&block).filter(|w| w.materials[0].0 == material && w.materials[1].1 == 0.0)
        };
        (1..256).find(|&id| probe(id).is_some()).unwrap()
    }

    fn heard(tag: u32, slide: f32, spin_slip: f32) -> WheelSound {
        WheelSound { tags: [tag; 2], slide, spin_slip, ground_speed: 25.0, ..Default::default() }
    }

    #[test]
    fn a_rolling_wheel_rolls_and_a_sliding_one_screeches_by_its_surface() {
        let play = |tag: u32, slide: f32, spin_slip: f32| {
            let block = super::tyre_block(7, &read(4000.0, true), &heard(tag, slide, spin_slip), [1.0, 2.0, 3.0]);
            assert_eq!((block[0], block[0x17], f32::from_bits(block[0xd])), (7, 1, 2.0));
            rbr_sound::tyre::wheel(&block).unwrap()
        };
        for material in [Material::Tarmac, Material::Gravel] {
            let tag = surface(material);
            let rolling = play(tag, 0.0, 0.0);
            assert_eq!(rolling.materials[0].0, material);
            assert!(rolling.materials[0].1 > 0.0, "{material:?} rolls");
            assert_eq!(rolling.skid, 0.0, "{material:?} rolling: no skid");
            let sliding = play(tag, 1.2, 40.0);
            assert_eq!(sliding.skid, 1.0, "{material:?} sliding: the skid loops are on");
            if material == Material::Tarmac {
                assert!(sliding.squeal[0] > 0.1, "{material:?} squeals {:?}", sliding.squeal);
            } else {
                assert!(sliding.skid_level[0] > 0.5, "{material:?} skids {:?}", sliding.skid_level);
            }
        }
        // Each wheel plays the surface it stands on: tarmac and gravel differ in material.
        assert_ne!(
            play(surface(Material::Tarmac), 0.0, 0.0).materials[0].0,
            play(surface(Material::Gravel), 0.0, 0.0).materials[0].0
        );
    }

    fn contacts(strongest: f32) -> super::StepContacts {
        super::StepContacts { strongest, strongest_at: [1.0, 2.0, 3.0], ..Default::default() }
    }

    #[test]
    fn a_body_hit_is_heard_and_a_harder_one_is_stronger() {
        use rbr_recording::particles::{read_events, Event};
        use rbr_sound::impact::Impacts;
        use rbr_sound::voice::{Command, Crash, Shot};
        // A 1200 kg body stopped at 3 m/s: 3600 N s, an emit of 4200; at 8 m/s 9600 N s, 11200 (a scream).
        let soft = super::car_damage(&contacts(3600.0), 1200.0, None).unwrap();
        let hard = super::car_damage(&contacts(9600.0), 1200.0, None).unwrap();
        assert!((soft.force - 4200.0).abs() < 1.0 && (hard.force - 11200.0).abs() < 1.0, "{soft:?} {hard:?}");
        assert_eq!((soft.kind, soft.at), (2, [1.0, 2.0, 3.0]));
        // A body resting on a face (the weight over one 1/720 s step, 16 N s) and a graze make none; no contact none.
        assert!(super::car_damage(&contacts(16.0), 1200.0, None).is_none());
        assert!(super::car_damage(&contacts(300.0), 1200.0, None).is_none());
        assert!(super::car_damage(&Default::default(), 1200.0, None).is_none());
        // The record round-trips through PEV1 into the impact model, which plays a blow.
        let record = rbr_recording::particles::events_record(&[(rbr_recording::particles::CAR_DAMAGE, soft.payload())]);
        let [Event::CarDamage(read)] = read_events(&record[8..]).unwrap()[..] else { panic!() };
        assert_eq!(read, soft);
        let play = |hit, speed| {
            let mut impacts = Impacts::new(1.0, 0.5, 20, 2).with_crash([1; 4]);
            impacts.step(&[hit], speed, true, None, |_| 0.0, || 0)
        };
        let out = play(read, 3.0);
        assert!(out.iter().any(|c| matches!(c, Command::Crash { layer: Crash::Blow, .. })), "{out:?}");
        // Only the hard one screams.
        assert!(!out.iter().any(|c| matches!(c, Command::Shot { shot: Shot::Scream(_), .. })), "{out:?}");
        let out = play(hard, 8.0);
        assert!(out.iter().any(|c| matches!(c, Command::Shot { shot: Shot::Scream(_), .. })), "{out:?}");
    }

    #[test]
    fn gravel_hits_come_faster_with_the_slip_and_tarmac_has_none() {
        let period = |tag: u32, slip: f32| {
            let h = WheelSound { tags: [tag; 2], slip_speed: slip, ground_speed: 20.0, ..Default::default() };
            let block = super::tyre_block(0, &read(4000.0, true), &h, [0.0; 3]);
            rbr_sound::tyre::wheel(&block).unwrap().grus_frames
        };
        let gravel = surface(Material::Gravel);
        let (rolling, spinning, sliding) = (period(gravel, 0.1), period(gravel, 3.0), period(gravel, 10.0));
        assert!(rolling > spinning && spinning > sliding && sliding >= 1, "{rolling} {spinning} {sliding}");
        assert_eq!(period(surface(Material::Tarmac), 10.0), 0);
    }

    #[test]
    fn a_wheel_in_the_air_has_no_contact_and_keeps_its_place() {
        let block = super::tyre_block(3, &read(0.0, false), &heard(1, 2.0, 50.0), [1.0, 2.0, 3.0]);
        assert!(rbr_sound::tyre::wheel(&block).is_none());
        assert_eq!((block[0], f32::from_bits(block[0xc])), (3, 1.0));
    }

    #[test]
    fn a_strut_riding_its_bump_rubber_knocks() {
        use rbr_recording::sound::Sound;
        let frame = 1.0 / 60.0;
        let mut s = rbr_sound::suspension::Suspension::new([1.0; 3], [18, 8, 20]);
        let sound = |bump: f32| {
            let mut sound = Sound::default();
            for k in 0..4 {
                let h = WheelSound { strut_velocity: -bump, bump, ..Default::default() };
                sound.dampers[k] = super::damper_words(k as u32, &h);
                sound.strut_velocity[k] = h.strut_velocity;
            }
            sound
        };
        assert!(s.step(&sound(0.0), true, [0.0; 4], frame, || 0).0.is_empty());
        let (out, calls) = s.step(&sound(0.3), true, [0.0; 4], frame, || 0);
        assert!(!out.is_empty() && calls.is_empty(), "{out:?} {calls:?}");
    }
}
