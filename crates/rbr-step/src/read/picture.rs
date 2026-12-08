use crate::runner::{Runner, CAR_PTR};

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
