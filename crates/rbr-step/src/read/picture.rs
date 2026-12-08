use crate::runner::{Runner, CAR_PTR};

/// A scenery pose in the image's units: its key with its position and orientation.
#[derive(Clone, Debug, PartialEq)]
pub struct InteractivePose {
    pub handle: u32,
    pub position: [f32; 3],
    pub orientation: [f32; 4],
}

/// The doors' hinge angles for DOR1, in the image's units: each attached door
/// (the hinged bodies in the car's slots 0 and 1) with its hinge angle.
/// Lowers once, as the picture did (`Runner::image`).
pub fn door_angles(runner: &Runner) -> Vec<rbr_recording::detach::DoorAngle> {
    use rbr_physics::car_body::store::CarStore;
    use rbr_physics::entities::store::HingeStore;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    (0..2)
        .filter_map(|i| {
            let body = mem.hinged_body(car, i);
            (body != 0).then(|| rbr_recording::detach::DoorAngle { part: i, angle: mem.hinge_angle(body) })
        })
        .collect()
}

/// The awake interactive poses in the image's units, filtered: the awake
/// bodies whose animation handle is interactive (from
/// `INTERACTIVE_HANDLE_BASE` to `handle_end`, the stage's object count).
/// Lowers once.
pub fn interactive_poses(runner: &Runner, handle_end: u32) -> Vec<InteractivePose> {
    use rbr_physics::physics_core::layout::{INTERACTIVE_HANDLE_BASE, awake_bodies};
    let mem = runner.image();
    awake_bodies(mem)
        .into_iter()
        .filter(|awake| awake.body.is_active != 0)
        .filter_map(|awake| {
            ((INTERACTIVE_HANDLE_BASE..handle_end).contains(&awake.body.state_owner)).then(|| InteractivePose {
                handle: awake.body.state_owner,
                position: [awake.body.position.x, awake.body.position.y, awake.body.position.z],
                orientation: [
                    awake.body.orientation.x,
                    awake.body.orientation.y,
                    awake.body.orientation.z,
                    awake.body.orientation.w,
                ],
            })
        })
        .collect()
}

/// The detached parts in the image's units: the awake bodies whose animation
/// handle is in `detach` (the boot's handle to body-part map), that are
/// awake and have no parent. Lowers once.
pub fn detached_poses(runner: &Runner, detach: &[(u32, u32)]) -> Vec<rbr_recording::detach::PartPose> {
    use rbr_physics::physics_core::layout::awake_bodies;
    let mem = runner.image();
    awake_bodies(mem)
        .into_iter()
        .filter_map(|awake| {
            detach
                .iter()
                .find(|(handle, _)| *handle == awake.body.state_owner)
                .map(|&(_, part)| rbr_recording::detach::PartPose {
                    part,
                    position: [awake.body.position.x, awake.body.position.y, awake.body.position.z],
                    orientation: [
                        awake.body.orientation.x,
                        awake.body.orientation.y,
                        awake.body.orientation.z,
                        awake.body.orientation.w,
                    ],
                })
                .filter(|_| awake.body.is_active != 0 && awake.parent_cleared)
        })
        .collect()
}

/// The car's damage handler address, via the layout helper (no new offset).
fn damage_handler(mem: &rbr_physics::mem::Mem, car: u32) -> u32 {
    use rbr_physics::car_body::layout::DAMAGE_HANDLER;
    mem.u32(car + DAMAGE_HANDLER)
}

/// Whether the car can still drive (`CCarDamageHandler::Test3B20`): the
/// engine runs and two wheels are on. Reads the lowered image, as the
/// previous callers passed `Runner::image()`.
pub fn drivable(runner: &Runner) -> bool {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let handler = damage_handler(mem, car);
    rbr_physics::car_body::damage::drivable(mem, handler)
}

/// The damage the car carries out of the stage, from the lowered image.
pub fn carried_damage(runner: &Runner) -> rbr_gameplay::car_damage::CarriedDamage {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let handler = damage_handler(mem, car);
    rbr_gameplay::car_damage::CarriedDamage::read(|at| mem.u32(handler + at))
}

/// The damage record's zones after the step. Lowers once.
pub fn damage_zones(runner: &Runner) -> [f32; rbr_recording::damage::ZONES] {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let handler = damage_handler(mem, car);
    std::array::from_fn(|zone| {
        f32::from_bits(mem.u32(handler + rbr_recording::damage::HANDLER_ZONES + 4 * zone as u32))
    })
}

/// The body record (car and wheel bytes) after the step. Lowers once.
pub fn frame_bytes(runner: &Runner) -> Vec<u8> {
    crate::runner::frame_bytes(runner.image())
}

/// The steering record's surface index after the step. Lowers once.
pub fn surface_index(runner: &Runner) -> u32 {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    rbr_physics::ngp::layout::car_init::surface(mem, car) as u32
}

/// The FMB1 record after the step. Lowers once.
pub fn fmod_block(runner: &Runner) -> rbr_recording::sound::FmodBlock {
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    rbr_recording::sound::FmodBlock::read_from(car, |at| {
        mem.try_read(at, 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    })
}

/// The NSD1 record under NGP after the step. Lowers once.
pub fn ngp_sound_record(runner: &Runner) -> Vec<u8> {
    use rbr_physics::ngp::layout::car_init::Data;
    use rbr_recording::sound::{self, NgpSound};
    let mem = runner.image();
    let ngp = Data {
        base: match crate::ngp::base_in(mem) {
            0 => rbr_physics::ngp::layout::runtime::BASE,
            base => base,
        },
    };
    let word = |file: u32| mem.f32(ngp.at(file));
    let ngp = NgpSound {
        gear_load_cap: word(sound::NGP_GEAR_LOAD_CAP),
        diff_load_cap: word(sound::NGP_DIFF_LOAD_CAP),
        min_rpm: word(sound::NGP_MIN_RPM),
        idle_rpm: mem.u32(mem.u32(sound::SETUP_OPTIONS) + sound::OPTIONS_IDLE_RPM) as i32 as f32,
    };
    let mut out = Vec::new();
    rbr_recording::live::write_record(&mut out, sound::NSD1, &ngp.to_bytes());
    out
}

/// The SND1 record after the step, before the model's turbo words and the
/// frame's emits (both pure, in the standalone). Lowers once. `dampers` is
/// the frame's plain payload.
pub fn sound_record(
    runner: &Runner,
    dampers: ([[u32; rbr_recording::sound::DAMPER_WORDS]; 4], [f32; 4]),
) -> rbr_recording::sound::Sound {
    use rbr_physics::car_body::layout::engine_at;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let mut sound = rbr_recording::sound::Sound {
        water: rbr_physics::engine_driveline::layout::coolant_temperature(mem, engine_at(car)) as f32,
        ..rbr_recording::sound::Sound::read_from(car, |at| {
            mem.try_read(at, 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        })
    };
    let (dampers, velocity) = dampers;
    sound.dampers = dampers;
    sound.strut_velocity = velocity;
    sound
}

/// The particle events in the image's units: the runner's queued emits plus
/// the engine's noise and exhaust and the lamps, each with its payload.
/// Lowers once, as the picture did (`Runner::image`).
pub fn particle_state(runner: &Runner) -> Vec<(u32, [u8; crate::runner::PARTICLE_EVENT_BYTES])> {
    use rbr_physics::car_body::layout::{engine_at, lamp_words};
    use rbr_physics::engine_driveline::layout::{engine_noise, exhaust_words, EngineObjects};
    let mut events = runner.take_particle_events();
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let engine = engine_at(car);
    let state = EngineObjects::at(mem, engine).state;
    if state != 0 {
        if let Some(noise) = engine_noise(mem, state) {
            let mut payload = [0; crate::runner::PARTICLE_EVENT_BYTES];
            payload[..48].copy_from_slice(&noise);
            events.push((rbr_recording::particles::ENGINE_NOISE, payload));
        }
        if let Some((flow, broken)) = exhaust_words(mem, state, engine) {
            let mut payload = [0; crate::runner::PARTICLE_EVENT_BYTES];
            payload[..4].copy_from_slice(&flow);
            payload[4..8].copy_from_slice(&broken);
            events.push((rbr_recording::particles::EXHAUST, payload));
        }
    }
    if let Some(words) = lamp_words(mem, car) {
        let mut payload = [0; crate::runner::PARTICLE_EVENT_BYTES];
        for (k, w) in words.iter().enumerate() {
            payload[4 * k..4 * k + 4].copy_from_slice(&w.to_le_bytes());
        }
        events.push((rbr_recording::particles::LIGHTS, payload));
    }
    events
}

/// The dash's image inputs, in the image's units: the driveline parameter,
/// the car's motion for the wrong-way test, the water, brake, engine,
/// battery, boost and running words. Lowers once.
pub struct DashState {
    pub parameter: f32,
    pub motion: rbr_physics::rigid_body::layout::CarMotion,
    pub water: f32,
    pub brakes: u32,
    pub engine: f32,
    pub battery: f32,
    pub boost: f32,
    pub engine_runs: bool,
}

/// The dash's image inputs for DSH1. Lowers once, as the picture did.
pub fn dash_state(runner: &Runner) -> DashState {
    use rbr_physics::car_body::layout::{drive_line_position_at, engine_at, sensor_battery, sensor_block_at, sensor_brakes};
    use rbr_physics::engine_driveline::layout::{
        EngineObjects, EngineOptions, boost_pressure, coolant_temperature, engine_running,
    };
    use rbr_physics::rigid_body::layout::car_motion;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    let engine = engine_at(car);
    let block = sensor_block_at(car);
    let options = EngineObjects::at(mem, engine).options;
    DashState {
        parameter: mem.f32(drive_line_position_at(car)),
        motion: car_motion(mem, car),
        water: coolant_temperature(mem, engine) as f32,
        brakes: sensor_brakes(mem, block),
        engine: if options != 0 { EngineOptions::load(mem, options).first_gate } else { 0.0 },
        battery: sensor_battery(mem, block),
        boost: boost_pressure(mem, engine),
        engine_runs: engine_running(mem, engine) != 0,
    }
}

/// The trace's image inputs: the sound's first engine word, the Fmod gear,
/// the steering force and sensitivity, with the recorded torque and muted
/// words from the frame's car bytes. Plain values, no addresses. Lowers
/// once, as the trace did (`Runner::image`).
pub struct TraceState {
    pub sound_engine0: u32,
    pub gear: u32,
    pub force: f32,
    pub max_torque: f32,
    pub recorded_torque: f32,
    pub recorded_muted: bool,
    pub tyre_slips: [u32; 4],
}

/// The trace's image inputs for `--trace-out`. `car_bytes` is the frame's
/// car block (for the recorded NGP curve inputs); the rest lowers once.
pub fn trace_state(runner: &Runner, car_bytes: &[u8]) -> TraceState {
    use rbr_physics::car_body::layout::{FFB_MUTED_AT, slot};
    use rbr_physics::car_body::store::CarStore;
    let mem = runner.image();
    let car = mem.u32(CAR_PTR);
    use crate::read::picture_steering_force;
    let sound = sound_record(runner, ([[0; rbr_recording::sound::DAMPER_WORDS]; 4], [0.0; 4]));
    let gear = fmod_block(runner).gear as u32;
    let u32_at = |at: usize| {
        car_bytes
            .get(at..at + 4)
            .map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
    };
    let f32_at = |at: usize| f32::from_bits(u32_at(at));
    TraceState {
        sound_engine0: sound.engine[0],
        gear,
        force: picture_steering_force(runner),
        max_torque: mem.max_ff_torque(car),
        recorded_torque: f32_at(slot::ffb_torque.at as usize),
        recorded_muted: u32_at(FFB_MUTED_AT as usize) != 0,
        tyre_slips: sound.tyres.map(|t| t[8]),
    }
}
