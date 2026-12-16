use crate::car_body::store::CarStore;
use crate::engine_driveline::store::EngineTables;

use super::{picture_steering_force, state};
use crate::step::runner::{Runner, CAR_PTR};

/// An interactive object's pose: its animation handle with its position and orientation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InteractivePose {
    pub handle: u32,
    pub position: [f32; 3],
    pub orientation: [f32; 4],
}

/// The doors' hinge angles for DOR1, in the image's units: each attached door (the hinged bodies in the car's slots
/// 0 and 1) with its hinge angle (the held own word while held, else the image's).
pub fn door_angles(runner: &Runner) -> Vec<rbr_recording::detach::DoorAngle> {
    use crate::entities::layout::Hinged;
    use crate::rigid_body::layout::SolidWords;
    state(runner, |s| {
        let held = s.held;
        s.car(|view, car| {
            (0..2)
                .filter_map(|part| {
                    let body = view.hinged_body(car, part);
                    (body != 0).then(|| {
                        let angle = held
                            .and_then(|t| {
                                t.entities
                                    .id(body)
                                    .and_then(|id| t.entities.solid(id))
                                    .map(|solid| solid.own(Hinged::angle))
                            })
                            .unwrap_or_else(|| f32::from_bits(view.word(body + Hinged::angle.at)));
                        rbr_recording::detach::DoorAngle { part, angle }
                    })
                })
                .collect()
        })
    })
}

/// A body's position and orientation as the records carry them.
fn pose_of(body: &crate::rigid_body::layout::Body) -> ([f32; 3], [f32; 4]) {
    let (p, q) = (body.position, body.orientation);
    ([p.x, p.y, p.z], [q.x, q.y, q.z, q.w])
}

/// The already-stepped awake solids: the held entity table's bodies list where held (its words are retired
/// from the image), else the image's walk (an unheld runner's).
fn awake(runner: &Runner) -> Vec<crate::physics_core::layout::AwakeBody> {
    use crate::physics_core::layout::{awake_bodies, awake_bodies_held};
    runner.with_held(|held| match held {
        Some(t) => {
            let mut mem = runner.unheld_image().clone();
            awake_bodies_held(&mut mem, &t.entities, Some(&t.car.own))
        }
        None => awake_bodies(runner.unheld_image()),
    })
}

/// The awake interactive objects' poses (SCN1): the awake bodies whose animation handle is interactive
/// (`INTERACTIVE_HANDLE_BASE` to `handle_end`, the stage's object count).
pub fn interactive_poses(runner: &Runner, handle_end: u32) -> Vec<InteractivePose> {
    use crate::physics_core::layout::INTERACTIVE_HANDLE_BASE;
    awake(runner)
        .into_iter()
        .filter(|awake| awake.body.is_active != 0)
        .filter(|awake| (INTERACTIVE_HANDLE_BASE..handle_end).contains(&awake.body.state_owner))
        .map(|awake| {
            let (position, orientation) = pose_of(&awake.body);
            InteractivePose { handle: awake.body.state_owner, position, orientation }
        })
        .collect()
}

/// The detached car parts that are awake (DET1): the awake bodies whose animation handle is a detachable part's
/// (`detach`, the boot's handle to part map) and whose parent is cleared.
pub fn detached_poses(runner: &Runner, detach: &[(u32, u32)]) -> Vec<rbr_recording::detach::PartPose> {
    awake(runner)
        .into_iter()
        .filter(|awake| awake.body.is_active != 0 && awake.parent_cleared)
        .filter_map(|awake| {
            let &(_, part) = detach.iter().find(|(handle, _)| *handle == awake.body.state_owner)?;
            let (position, orientation) = pose_of(&awake.body);
            Some(rbr_recording::detach::PartPose { part, position, orientation })
        })
        .collect()
}

/// Whether the car can still drive (`CCarDamageHandler::Test3B20`): the
/// engine runs and two wheels are on.
pub fn drivable(runner: &Runner) -> bool {
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    let handler = runner.with_held(|held| {
        held.and_then(|t| t.car.own.read(car, crate::car_body::layout::slot::damage_handler))
            .expect("the car's damage handler is held")
    });
    runner.with_held(|held| {
        crate::car_body::damage::drivable_with(handler, |at| {
            held.and_then(|t| t.damage_options.borrow().word(at)).unwrap_or_else(|| mem.u32(at))
        })
    })
}

/// The damage the car carries out of the stage. The tyres' wear tables sit in the handler's carried words and
/// are no longer lowered, so their words come from the held tyres where the runner holds them.
pub fn carried_damage(runner: &Runner) -> rbr_gameplay::car_damage::CarriedDamage {
    state(runner, |s| {
        let handler = s.car(|view, car| view.damage_handler(car));
        rbr_gameplay::car_damage::CarriedDamage::read(|at| {
            s.held
                .and_then(|t| {
                    t.car
                        .tyres
                        .borrow()
                        .wear_word(handler + at)
                        .or_else(|| t.car.struts.borrow().fade_word(handler + at))
                        .or_else(|| t.damage_options.borrow().word(handler + at))
                        .or_else(|| t.link_target_word(handler + at))
                        .or_else(|| t.damage_handler.as_ref().and_then(|h| h.word(handler + at)))
                })
                .unwrap_or_else(|| s.mem.u32(handler + at))
        })
    })
}

/// The damage record's zones after the step.
pub fn damage_zones(runner: &Runner) -> [f32; rbr_recording::damage::ZONES] {
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    let handler = runner.with_held(|held| {
        held.and_then(|t| t.car.own.read(car, crate::car_body::layout::slot::damage_handler))
            .expect("the car's damage handler is held")
    });
    runner.with_held(|held| {
        std::array::from_fn(|zone| {
            let at = handler + rbr_recording::damage::HANDLER_ZONES + 4 * zone as u32;
            let word =
                held.and_then(|t| t.damage_handler.as_ref().and_then(|h| h.word(at))).unwrap_or_else(|| mem.u32(at));
            f32::from_bits(word)
        })
    })
}

/// The body record (car and wheel bytes) after the step: the boot's spans ([`Typed::frame_boot`]) with the words
/// of every typed home laid over (`CarTyped::image_words`, then the car and wheel entities' words from
/// `Entities::image_words_at`). A runner holding no typed state (a boot's construct frames) has the image's.
pub fn frame_bytes(runner: &Runner) -> Vec<u8> {
    use crate::car_body::layout::wheel_list_at;
    runner.with_held(|held| {
        let Some(t) = held else { return crate::step::runner::frame_bytes(runner.unheld_image()) };
        let mut bytes = t.frame_boot.to_vec();
        let car = t.car.own.at;
        let car_len = bytes.len() - rbr_recording::WHEELS * rbr_recording::WHEEL_BYTES;
        let wheels: [u32; rbr_recording::WHEELS] = std::array::from_fn(|k| {
            t.entities.read(wheel_list_at(car, k as u32)).expect("the car's wheel slots are held entity words")
        });
        let lay = |bytes: &mut [u8], at: u32, word: u32| {
            let index = if at >= car && (at - car) as usize + 4 <= car_len {
                Some((at - car) as usize)
            } else {
                wheels.iter().enumerate().find_map(|(k, &wheel)| {
                    (wheel != 0 && at >= wheel && (at - wheel) as usize + 4 <= rbr_recording::WHEEL_BYTES)
                        .then(|| car_len + k * rbr_recording::WHEEL_BYTES + (at - wheel) as usize)
                })
            };
            if let Some(at) = index {
                bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
            }
        };
        for (at, word) in t.car.image_words(car) {
            lay(&mut bytes, at, word);
        }
        // The car and wheel entities' words lie in the spans (their solids, links, flags, bounds and, for the
        // car, its body slots): laid over last.
        for base in [car].into_iter().chain(wheels.iter().copied()) {
            if base != 0 {
                for (at, word) in t.entities.image_words_at(base) {
                    lay(&mut bytes, at, word);
                }
            }
        }
        #[cfg(feature = "poison")]
        t.assert_frame_unwritten(runner.frame_record_image(), &bytes, car, &wheels);
        bytes
    })
}

/// The body record's words (`frame_bytes` as 4-byte words, -0.0 as 0.0 as in a recording frame).
pub fn frame_words(runner: &Runner) -> Vec<u32> {
    crate::step::runner::to_words(&frame_bytes(runner))
}

/// The body record's digest (`replay_trace` and `live::realtime`).
pub fn frame_bytes_digest(runner: &Runner) -> u64 {
    rbr_recording::realtime::digest(&frame_bytes(runner))
}

/// The steering record's surface index after the step.
pub fn surface_index(runner: &Runner) -> u32 {
    let mem = runner.unheld_image();
    let car = mem.u32(CAR_PTR);
    runner.with_held(|held| match held {
        Some(t) => crate::ngp::layout::car_init::surface_held(mem, t, car),
        None => crate::ngp::layout::car_init::surface(mem, car),
    })
}

/// The FMB1 record after the step.
pub fn fmod_block(runner: &Runner) -> rbr_recording::sound::FmodBlock {
    use crate::car_body::layout::scratch_at;
    use crate::vcu::layout::ScratchObj;
    use crate::wheel::layout::{slot as wheel_slot, WheelStore};
    state(runner, |s| {
        let drive = s.drive();
        let scratch = scratch_at(s.car);
        let brake = match s.held.filter(|t| t.car.vcu.is(scratch)) {
            Some(t) => t.car.vcu.unit.get().scratch.pedals.brake,
            None => ScratchObj::brake.load(&s.mem, scratch),
        };
        let eff_wheel_radius = s.car(|view, car| view.eff_wheel_radius(car));
        let wheels = s.wheels();
        let view = s.wheel_view();
        let wheel_speeds = wheels.map(|wheel| {
            if wheel == 0 {
                0.0
            } else {
                view.get(wheel, wheel_slot::speed_scale) * view.get(wheel, wheel_slot::spin_rate)
            }
        });
        rbr_recording::sound::FmodBlock {
            gear: drive.gear,
            brake,
            transmission_speed: drive.drive_speed_key * eff_wheel_radius,
            wheel_speeds,
        }
    })
}

/// The NSD1 record under NGP after the step.
pub fn ngp_sound_record(runner: &Runner) -> Vec<u8> {
    use crate::ngp::layout::car_init::Data;
    use rbr_recording::sound::{self, NgpSound};
    let mem = runner.unheld_image();
    let ngp = Data {
        base: match crate::ngp::layout::address::base_in(mem) {
            0 => crate::ngp::layout::runtime::BASE,
            base => base,
        },
    };
    let word = |file: u32| mem.f32(ngp.at(file));
    let ngp = NgpSound {
        gear_load_cap: word(sound::NGP_GEAR_LOAD_CAP),
        diff_load_cap: word(sound::NGP_DIFF_LOAD_CAP),
        min_rpm: word(sound::NGP_MIN_RPM),
        idle_rpm: runner.with_held(|held| {
            let options = &held.expect("the setup options are read from the held state").setup_options;
            options.word(mem.u32(sound::SETUP_OPTIONS) + sound::OPTIONS_IDLE_RPM) as i32 as f32
        }),
    };
    let mut out = Vec::new();
    rbr_recording::live::write_record(&mut out, sound::NSD1, &ngp.to_bytes());
    out
}

/// The SND1 record after the step, before the model's turbo words and the
/// frame's emits (both pure, in the standalone). `dampers` is the frame's
/// plain payload.
pub fn sound_record(
    runner: &Runner,
    dampers: ([[u32; rbr_recording::sound::DAMPER_WORDS]; 4], [f32; 4]),
) -> rbr_recording::sound::Sound {
    use crate::car_body::layout::{drive_at, sensor_brakes_and_battery};
    use crate::engine_driveline::layout::{coolant_temperature, DriveTyped};
    use rbr_recording::sound::{BATTERY_SCALE, DRIVETRAIN_WORDS, ENGINE_WORDS, STATE_NOISE, TYRE_WORDS};
    let word = |mem: &crate::mem::Mem, at: u32| {
        mem.try_read(at, 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    state(runner, |s| {
        let water = s.engine(coolant_temperature, coolant_temperature) as f32;
        let speed = s.car(|view, car| view.speed(car));
        // The engine state words from the held engine's store where held (the noise words are typed
        // state, retired from the image), else the image's.
        let engine = s.engine(
            |view, engine| {
                use crate::engine_driveline::layout::EngineObjects;
                use crate::store::Raw;
                let state = EngineObjects::at(view, engine).state;
                std::array::from_fn::<u32, ENGINE_WORDS, _>(|i| view.u32(state + STATE_NOISE + 4 * i as u32))
            },
            |mem, engine| {
                use crate::engine_driveline::layout::EngineObjects;
                let state = EngineObjects::at(mem, engine).state;
                std::array::from_fn::<u32, ENGINE_WORDS, _>(|i| word(mem, state + STATE_NOISE + 4 * i as u32))
            },
        );
        let drive_addr = drive_at(s.car);
        let objects = s.drive_objects();
        let mut drivetrain = [0u32; DRIVETRAIN_WORDS];
        // The drive's damage block is the held damage options' (retired from the image), else the image's.
        let damage =
            |at: u32| s.held.and_then(|t| t.damage_options.borrow().word(at)).unwrap_or_else(|| word(&s.mem, at));
        // The drive definition's words (the gear's ratio word and the `+0x9d4` word) from the held
        // definitions' blocks, where held; the image's otherwise.
        let def_word = |at: u32| match s.held {
            Some(t) => t.defs.blocks.word(at),
            None => word(&s.mem, at),
        };
        let mut read_drive = |d: &DriveTyped| {
            let gear = d.state.gear;
            // Every word but the wheels' speeds is the typed drive's or its definition's: the image words
            // between the drive's fields that a plain read of the drive would give (indices 1..=3) are
            // overwritten below, so they are not read from the (unlowered) image at all.
            drivetrain[0] = d.own.speed_copy;
            drivetrain[4] = d.own.shift_speed.to_bits();
            drivetrain[5] = d.own.shift_trim;
            drivetrain[6] = d.own.clutch_magnitude.to_bits();
            drivetrain[8] = d.own.gear_level.to_bits();
            drivetrain[9] = d.own.speed_factor.to_bits();
            drivetrain[1] = def_word(objects.def.wrapping_add(gear.wrapping_mul(0x50)).wrapping_add(0x6a4));
            drivetrain[2] = d.state.drive_speed_key.to_bits();
            drivetrain[3] = def_word(objects.def + 0x9d4);
            drivetrain[7] = d.state.drive_gain.to_bits() & 0x7fff_ffff;
            for k in 0..4 {
                if damage(objects.damage.wrapping_add(0x18 + 0xc * k as u32)) == 0 {
                    drivetrain[10 + k] = d.wheels[k].force.value.to_bits();
                } else {
                    // The word stays as it was: the image's, past the drive object's fields (`+0x1cc` on).
                    drivetrain[10 + k] = word(&s.mem, drive_addr + 0x1cc + 4 * k as u32);
                }
            }
        };
        let held = s.held.filter(|t| t.car.drive.is(drive_addr)).expect("the car's drive is read from the held state");
        read_drive(&held.car.drive.typed.borrow());
        let tyres = s.wheels().map(|wheel| {
            if wheel == 0 {
                [0u32; TYRE_WORDS]
            } else if s.tyre_built(wheel) {
                s.tyre(wheel).scratch.signal
            } else {
                std::array::from_fn(|i| word(&s.mem, wheel + rbr_recording::sound::WHEEL_TYRE_NOISE + 4 * i as u32))
            }
        });
        let (brakes, battery_scale) = sensor_brakes_and_battery(held.damage_options.borrow().drive_base(), damage);
        let (dampers, strut_velocity) = dampers;
        rbr_recording::sound::Sound {
            engine,
            drivetrain,
            speed,
            tyres,
            speech: 0,
            battery: battery_scale * BATTERY_SCALE,
            brakes,
            water,
            dampers,
            strut_velocity,
            fires: 0,
        }
    })
}

/// The particle events in the image's units: the runner's queued emits plus
/// the engine's noise and exhaust and the lamps, each with its payload.
pub fn particle_state(runner: &Runner) -> Vec<(u32, [u8; crate::step::runner::PARTICLE_EVENT_BYTES])> {
    use crate::car_body::layout::{engine_at, lamp_words};
    use crate::engine_driveline::layout::{engine_noise, ENGINE_SPEED_AT, NOISE_BYTES, STATE_FLOW_AT, STATE_NOISE_AT};
    use crate::store::Raw;
    let mut events = runner.take_particle_events();
    state(runner, |s| {
        let engine = engine_at(s.car);
        let state = s.engine_objects().state;
        if state != 0 {
            // The noise words are the held engine state's (retired from the image), else the image's.
            let noise = s.engine(
                |e, _| {
                    let mut bytes = [0u8; NOISE_BYTES];
                    for (i, chunk) in bytes.chunks_exact_mut(4).enumerate() {
                        chunk.copy_from_slice(&e.u32(state + STATE_NOISE_AT + 4 * i as u32).to_le_bytes());
                    }
                    Some(bytes)
                },
                |m, _| engine_noise(m, state),
            );
            if let Some(noise) = noise {
                let mut payload = [0; crate::step::runner::PARTICLE_EVENT_BYTES];
                payload[..48].copy_from_slice(&noise);
                events.push((rbr_recording::particles::ENGINE_NOISE, payload));
            }
            // The flow word is a held engine lane (`solved`'s value): the held engine's word where held
            // (its state object is mapped wherever the engine was lifted or built), else the image's where
            // mapped. Reading it back through the image would read the stale word (and panic under `poison`).
            let flow: Option<[u8; 4]> = s.engine(
                |e, _| Some(e.u32(state + STATE_FLOW_AT).to_le_bytes()),
                |m, _| m.try_read(state + STATE_FLOW_AT, 4).map(|b| b.try_into().unwrap()),
            );
            let broken: Option<[u8; 4]> = s.mem.try_read(engine + ENGINE_SPEED_AT, 4).map(|b| b.try_into().unwrap());
            if let (Some(flow), Some(broken)) = (flow, broken) {
                let mut payload = [0; crate::step::runner::PARTICLE_EVENT_BYTES];
                payload[..4].copy_from_slice(&flow);
                payload[4..8].copy_from_slice(&broken);
                events.push((rbr_recording::particles::EXHAUST, payload));
            }
        }
        if let Some(words) = lamp_words(&s.mem, s.car, |at| {
            s.held.and_then(|t| {
                let own = &t.car.own;
                t.damage_handler
                    .as_ref()
                    .and_then(|h| h.word(at))
                    .or_else(|| own.address_word(at))
                    .or_else(|| own.lights.word(own.at, at))
            })
        }) {
            let mut payload = [0; crate::step::runner::PARTICLE_EVENT_BYTES];
            for (k, w) in words.iter().enumerate() {
                payload[4 * k..4 * k + 4].copy_from_slice(&w.to_le_bytes());
            }
            events.push((rbr_recording::particles::LIGHTS, payload));
        }
    });
    events
}

/// The dash's inputs (DSH1) after the step: the driveline parameter, the
/// car's motion for the wrong-way test, the water, brake, engine, battery,
/// boost and running words.
pub struct DashState {
    pub parameter: f32,
    pub motion: crate::rigid_body::layout::CarMotion,
    pub water: f32,
    pub brakes: u32,
    pub engine: f32,
    pub battery: f32,
    pub boost: f32,
    pub engine_runs: bool,
}

/// The dash's engine words: the water temperature, the options' first gate, the boost and whether it runs.
fn dash_engine<S: EngineTables>(e: &S, engine: u32) -> (f32, f32, f32, bool) {
    use crate::engine_driveline::layout::{boost_pressure, coolant_temperature, engine_running, options_first_gate};
    (
        coolant_temperature(e, engine) as f32,
        options_first_gate(e, engine),
        boost_pressure(e, engine),
        engine_running(e, engine) != 0,
    )
}

/// The dash's inputs (DSH1) after the step.
pub fn dash_state(runner: &Runner) -> DashState {
    use crate::car_body::layout::{drive_line_position_at, sensor_brakes_and_battery};
    state(runner, |s| {
        let car = s.car;
        let held = s.held.expect("the dash reads the held state");
        let options = held.damage_options.borrow();
        let (brakes, battery) =
            sensor_brakes_and_battery(options.drive_base(), |at| options.word(at).unwrap_or_else(|| s.mem.u32(at)));
        let (water, engine, boost, engine_runs) = s.engine(dash_engine, dash_engine);
        DashState {
            parameter: s.solid_f32(drive_line_position_at(car)),
            motion: s.car(crate::rigid_body::layout::car_motion),
            water,
            brakes,
            engine,
            battery,
            boost,
            engine_runs,
        }
    })
}

/// The trace's inputs for `--trace-out`: the sound's first engine word, the
/// Fmod gear, the steering force and sensitivity, with the recorded torque
/// and muted words from the frame's car bytes. Plain values, no addresses.
pub struct TraceState {
    pub sound_engine0: u32,
    pub gear: u32,
    pub force: f32,
    pub max_torque: f32,
    pub recorded_torque: f32,
    pub recorded_muted: bool,
    pub tyre_slips: [u32; 4],
}

/// The trace's inputs for `--trace-out`. `car_bytes` is the frame's car block (for the recorded NGP curve inputs).
pub fn trace_state(runner: &Runner, car_bytes: &[u8]) -> TraceState {
    use crate::car_body::layout::{slot, FFB_MUTED_AT};
    let sound = sound_record(runner, ([[0; rbr_recording::sound::DAMPER_WORDS]; 4], [0.0; 4]));
    let u32_at = |at: usize| car_bytes.get(at..at + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
    TraceState {
        sound_engine0: sound.engine[0],
        gear: fmod_block(runner).gear as u32,
        force: picture_steering_force(runner),
        max_torque: state(runner, |s| s.car(|view, car| view.max_ff_torque(car))),
        recorded_torque: f32::from_bits(u32_at(slot::ffb_torque.at as usize)),
        recorded_muted: u32_at(FFB_MUTED_AT as usize) != 0,
        tyre_slips: sound.tyres.map(|t| t[8]),
    }
}
