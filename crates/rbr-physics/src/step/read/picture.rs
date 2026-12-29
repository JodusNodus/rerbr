pub use rbr_recording::dash::DashState;
pub use rbr_recording::pose::InteractivePose;

use rbr_recording::sound::{Contact, Driveline, Engine, Gears, Sound, Wheel, BATTERY_SCALE};

use crate::car_body::store::CarStore;
use crate::engine_driveline::store::EngineTables;
use crate::spring_damper::DamperSignal;

use super::state;
use crate::step::runner::Runner;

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
        Some(t) => awake_bodies_held(&t.entities, Some(&t.car.own)),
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
    let car = runner.car();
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
                .unwrap_or_else(|| s.consts.u32(handler + at))
        })
    })
}

/// The damage record's zones after the step.
pub fn damage_zones(runner: &Runner) -> [f32; rbr_recording::damage::ZONES] {
    let mem = runner.unheld_image();
    let car = runner.car();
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
    let car = runner.car();
    runner.with_held(|held| match held {
        Some(t) => crate::ngp::layout::car_init::surface_held(mem, t, car),
        None => crate::ngp::layout::car_init::surface(mem, car),
    })
}

/// The engine state's `+0x2c` on, the 1.02 `EngineNoise` payload: 0 the speed (rad/s), 1 the throttle, 2 the turbo's
/// speed, 3 its boost, 4 the misfire, 5 the cooler's flow, 6 the blow-off valve's flow, 7 its lift, 8 to 11 the
/// cylinders' flags.
const STATE_NOISE: u32 = 0x2c;
const ENGINE_WORDS: usize = 12;

/// The car as the sound hears it after the step, but for the frame's emits (`Sound::fires`, `Sound::speech`,
/// [`TyreMax`](rbr_recording::sound::TyreMax)): where NGP's words become [`Sound`]'s values. `dampers` is the frame's
/// plain payload.
///
/// The words are those of 1.02's payloads (`EngineNoise`, `DrivetrainState` as `CDrive::M8480` 0x508480 builds it,
/// `CSigTyreNoise`, `CDamperSignal`), those NGP's sound patches read from NGP.dll (the whine's load caps of
/// `CCarSound::Me510` 0x4ae510, the engine voice's low rpm of `CCarSound::M6a0` 0x4b06a0) and those `NGP.dll`'s
/// `FUN_100b3470` copies into its FMOD daemon's block (the brake, the gear, the transmission's and the wheels' speeds).
pub fn sound_record(runner: &Runner, dampers: [(f32, DamperSignal); 4]) -> Sound {
    use crate::car_body::layout::{drive_at, scratch_at, sensor_brakes_and_battery};
    use crate::engine_driveline::layout::{coolant_temperature, DriveTyped};
    use crate::tyre::layout::sig;
    use crate::vcu::layout::ScratchObj;
    use crate::wheel::layout::{slot as wheel_slot, WheelStore};
    // Every word here exists after the handover (a held block or a constant block): a miss panics.
    let word = |mem: &crate::mem::Mem, at: u32| mem.u32(at);
    state(runner, |s| {
        let water = s.engine(coolant_temperature, coolant_temperature) as f32;
        let speed = s.car(|view, car| view.speed(car));
        let eff_wheel_radius = s.car(|view, car| view.eff_wheel_radius(car));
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
        let engine = engine.map(f32::from_bits);
        let drive_addr = drive_at(s.car);
        let objects = s.drive_objects();
        let held = s.held.filter(|t| t.car.drive.is(drive_addr)).expect("the car's drive is read from the held state");
        let [gear_load_cap, diff_load_cap, min_rpm] = held.defs.ngp().sound;
        // The drive's damage block is the held damage options' (retired from the image), else the image's.
        let damage = |at: u32| held.damage_options.borrow().word(at).unwrap_or_else(|| word(&s.consts, at));
        let read_drive = |d: &DriveTyped| {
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
            };
            // M8480 copies a wheel's speed only while its driveshaft is broken.
            let broken = |k: usize| damage(objects.damage.wrapping_add(0x18 + 0xc * k as u32)) == 0;
            let shafts = std::array::from_fn::<f32, 4, _>(|k| if broken(k) { d.wheels[k].force.value } else { 0.0 });
            (driveline, d.own.speed_factor, shafts)
        };
        let (driveline, starter, shafts) = read_drive(&held.car.drive.typed.borrow());
        let engine = Engine {
            speed: engine[0],
            throttle: engine[1],
            idle_rpm: held.setup_options.engine.idle_rpm as i32 as f32,
            min_rpm,
            starter,
            misfire: engine[4],
            cylinders: std::array::from_fn(|k| engine[8 + k] != 0.0),
            turbo_speed: engine[2],
            boost: engine[3],
            blow_off: engine[6],
            anti_lag: false,
            steam: engine[5],
        };
        let (brakes, battery_scale) = sensor_brakes_and_battery(held.damage_options.borrow().drive_base(), damage);
        let slots = s.wheels();
        let wheels = std::array::from_fn(|k| {
            let (strut_velocity, damper) = dampers[k];
            let wheel = slots[k];
            if wheel == 0 || !s.tyre_built(wheel) {
                return Wheel { strut_velocity, ..Wheel::default() };
            }
            let tyre = s.tyre(wheel).scratch;
            let f = |i: usize| f32::from_bits(tyre.signal[i]);
            // The larger slip phase, as the signal's scaled one takes it.
            let [across, along] = [tyre.lateral_phase, tyre.longitudinal_phase];
            let slide = if across > along { across } else { along };
            let contact = (tyre.signal[sig::FLAG] != 0).then(|| Contact {
                surfaces: [tyre.signal[sig::DEBUG_WORDS], tyre.signal[sig::DEBUG_WORDS + 1]],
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
                rim_speed: view.get(wheel, wheel_slot::speed_scale) * view.get(wheel, wheel_slot::spin_rate),
                strut_velocity,
                bump: damper.bump_velocity,
                damper_broken: damper.valid == 0,
                broken_shaft: shafts[k],
                // NGP cuts no tyre.
                air_lost: 0.0,
                rim_load: 0.0,
            }
        });
        let scratch = scratch_at(s.car);
        let [brake, handbrake] = match s.held.filter(|t| t.car.vcu.is(scratch)) {
            Some(t) => {
                let pedals = &t.car.vcu.unit.get().scratch.pedals;
                [pedals.brake, pedals.handbrake]
            }
            None => [ScratchObj::brake, ScratchObj::handbrake].map(|word| word.load(&s.consts, scratch)),
        };
        Sound {
            speed,
            engine,
            driveline,
            wheels,
            brake,
            handbrake,
            battery: battery_scale * BATTERY_SCALE,
            brakes_gone: brakes == 0,
            water,
            ..Sound::default()
        }
    })
}

/// The particle events in the image's units: the runner's queued emits plus
/// the engine's noise and exhaust and the lamps, each with its payload.
pub fn particle_state(runner: &Runner) -> Vec<(u32, [u8; crate::step::runner::PARTICLE_EVENT_BYTES])> {
    use crate::car_body::layout::lamp_words;
    use crate::engine_driveline::layout::{engine_noise, ENGINE_SPEED_AT, NOISE_BYTES, STATE_FLOW_AT, STATE_NOISE_AT};
    use crate::store::Raw;
    let mut events = runner.take_particle_events();
    state(runner, |s| {
        let state = s.engine_objects().state;
        if state != 0 {
            // The noise words are the held engine state's (retired from the image), else the image's.
            let noise = s.engine(
                |e, _| {
                    let mut bytes = [0u8; NOISE_BYTES];
                    for (i, chunk) in bytes.chunks_exact_mut(4).enumerate() {
                        chunk.copy_from_slice(&e.u32(state + STATE_NOISE_AT + 4 * i as u32).to_le_bytes());
                    }
                    bytes
                },
                |m, _| engine_noise(m, state),
            );
            let mut payload = [0; crate::step::runner::PARTICLE_EVENT_BYTES];
            payload[..48].copy_from_slice(&noise);
            events.push((rbr_recording::particles::ENGINE_NOISE, payload));
            // The flow word is a held engine lane (`solved`'s value): the held engine's word where held, else
            // the image's (a run with no held state). Both exist wherever the engine has a state object.
            let flow = s.engine(
                |e, _| e.u32(state + STATE_FLOW_AT).to_le_bytes(),
                |m, _| m.u32(state + STATE_FLOW_AT).to_le_bytes(),
            );
            // The engine's speed word: the held engine's where held, else the image's.
            let broken = s.engine(
                |e, engine| e.u32(engine + ENGINE_SPEED_AT).to_le_bytes(),
                |m, engine| m.u32(engine + ENGINE_SPEED_AT).to_le_bytes(),
            );
            let mut payload = [0; crate::step::runner::PARTICLE_EVENT_BYTES];
            payload[..4].copy_from_slice(&flow);
            payload[4..8].copy_from_slice(&broken);
            events.push((rbr_recording::particles::EXHAUST, payload));
        }
        if let Some(words) = lamp_words(&s.consts, s.car, |at| {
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
            sensor_brakes_and_battery(options.drive_base(), |at| options.word(at).unwrap_or_else(|| s.consts.u32(at)));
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
            oil: None,
        }
    })
}
