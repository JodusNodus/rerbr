use std::path::PathBuf;

use rbr_formats::{car_pack, rsf};
use rbr_gameplay::weather::{self, Draws, Preset, Season};
use rbr_recording::damage::DMG1_BYTES;
use rbr_recording::hud::{Hud, HUD2_BYTES};
use rbr_recording::{CONTROL_BYTES, HEADER_BYTES, WHEELS, WHEEL_BYTES};

use super::*;
use crate::physics::{on_big_stack, payload};
use crate::stage::stage_data;
use rbr_recording::pose;
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use rbr_recording::particles::PAYLOAD_BYTES;

mod launch;
mod reverse;
mod world_tables;

/// One answer without its HUD and damage records: the header, the payload and the car and wheels.
const FRAME_BYTES: usize = HEADER_BYTES + CONTROL_BYTES + CAR_BYTES + WHEELS * WHEEL_BYTES;

/// The boot most live tests drive: track-11_O, car 5, good weather. Runs `check` on the big stack with the data,
/// the stage and the quick race, which the test adjusts (`.in_championship`, the aids, the sensitivities) and boots.
fn quick_race(check: impl FnOnce(&Data, &StageData, boot::Race) + Send) {
    let (Some(install), Some(patch), Some(ngp)) = (
        std::env::var_os("RBR_DATA").map(PathBuf::from),
        std::env::var_os("RBR_PATCH").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    on_big_stack(move || {
        let data = Data::new(install, Some(patch));
        let stage = stage_data(&data, "track-11_O", 5).unwrap();
        let season = Season::load();
        let weather = weather::quick_race(&season, 11, Preset::Good, Draws::default()).unwrap();
        check(&data, &stage, boot::Race::quick_race(11, 5, 3, weather, ngp))
    })
    .unwrap();
}

#[test]
fn the_boot_world_has_every_owned_word_before_and_after_setup() {
    use rbr_physics::collision::layout::{cell_links::CellLinks, CarCollision, CellTable};
    use rbr_physics::entities::layout::Entities;
    use rbr_physics::mem::Mem;

    fn check(mem: &Mem, car: u32, entities: &Entities, collision: &CarCollision) {
        let lifted_cells = CellTable::lift(mem);
        lifted_cells.finish_boot(mem);
        assert!(collision.cells == lifted_cells, "the boot cell table differs from the constructed image");
        let lifted_links = CellLinks::lift(mem, &lifted_cells);
        let lifted = Entities::lift(mem, car, &lifted_links.bodies(mem));
        assert!(entities == &lifted, "the boot entity table differs from the constructed image");
        let owned: Vec<_> = collision.links.owned().into_iter().map(|(range, _)| range).collect();
        let lifted_owned: Vec<_> = lifted_links.owned().into_iter().map(|(range, _)| range).collect();
        assert!(owned == lifted_owned, "every filed link is held");
        // The held words are the only copy once the boot is done (retired): the image is read before only.
        for (range, name) in collision.links.owned() {
            for k in 0..3 {
                assert_eq!(
                    collision.links.word(mem, range.start, k),
                    mem.u32(range.start + 4 * k),
                    "{name} at {:#x}, word {k}",
                    range.start,
                );
            }
        }
    }

    quick_race(|data, _, race| {
        let season = Season::load();
        for (map, preset) in [(11, Preset::Good), (54, Preset::Bad), (41, Preset::Bad)] {
            let weather = weather::quick_race(&season, map, preset, Draws::default()).unwrap();
            let name = weather.stage();
            let race = boot::Race::quick_race(
                map,
                5,
                boot::default_tyre(boot::surface(map)),
                weather,
                race.ngp_physics.clone(),
            );
            let stage = stage_data(data, &name, race.car).unwrap();
            let state = rbr_gameplay::stage::Stage::quick_race(stage.number, stage.car).load_ready().state();
            let image = boot::build(data, &name, state.value(), &race).unwrap();
            check(&image.mem, image.car, &image.entities, &image.collision);
            // After setup the held tables are the only copy (`UpdateMrr` runs on them; the stage world's build blocks
            // retire with the boot store): the same entities, owned words, cells and filed links as the boot's.
            let (playback, _) = crate::physics::boot_playback(data, &stage, &name, &race, true).unwrap();
            playback.runner.with_held(|held| {
                let typed = held.expect("boot installs the typed world");
                assert!(typed.entities.owned() == image.entities.owned(), "setup changed the boot's entities");
                let collision = &typed.car.collision;
                assert!(collision.cells == image.collision.cells, "setup changed the boot's cell table");
                assert!(collision.links.owned() == image.collision.links.owned(), "setup changed the filed links");
            });
        }
    });
}

#[test]
fn the_tyre_probe_reads_held_frames_and_preserves_its_capture_bytes() {
    quick_race(|data, stage, race| {
        let race = boot::Race { keep_tyre_image: true, ..race };
        let (playback, _) = crate::physics::boot_playback(data, stage, "track-11_O", &race, true).unwrap();
        let dir = std::env::temp_dir().join(format!("rbr-tyre-probe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let probe_path = dir.join("held.probe");
        let mut probe = crate::tyre_probe::TyreProbe::create(&probe_path, Some(7)).unwrap();
        // A step leaves the typed state held and the image stale. Under poison, a raw frame read here panics.
        playback.step(None, 1);
        probe.step(&playback.runner, 6, false).unwrap();
        probe.frame(&playback.runner, 6, 1).unwrap();
        assert!(std::fs::read(&probe_path).unwrap().is_empty());
        probe.step(&playback.runner, 7, false).unwrap();
        probe.frame(&playback.runner, 8, 2).unwrap();
        probe.step(&playback.runner, 9, true).unwrap();
        drop(probe);

        let image_path = dir.join("held.image");
        crate::tyre_probe::write_image(&playback.runner, 9, &image_path).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    });
}

#[test]
fn a_frame_of_several_steps_sends_each_wheel_s_last_tyre_payload() {
    let payload = |wheel: u8, tag: u8| {
        let mut p = [0; PAYLOAD_BYTES];
        (p[0], p[8]) = (wheel, tag);
        p
    };
    let tags = |ps: Vec<[u8; PAYLOAD_BYTES]>| ps.iter().map(|p| (p[0], p[8])).collect::<Vec<_>>();
    let steps = vec![payload(0, 1), payload(1, 1), payload(0, 2), payload(3, 2), payload(1, 3)];
    assert_eq!(tags(last_per_wheel(steps)), [(0, 2), (3, 2), (1, 3)]);
    assert_eq!(tags(last_per_wheel(vec![payload(2, 1)])), [(2, 1)]);
}

/// `--live --boot --ngp-physics` paced as the viewer paces it (`RBR_NGP_PHYSICS`: NGP 7.4.778's `physics.rbz`):
/// the go after the same 376 countdown frames as 1.02's, then frames of 5 or 6 steps of 1/720 s whose clocks tick
/// 7 ms of race time a frame, and the CLK1 record saying so.
#[test]
fn a_paced_ngp_live_boot_runs_frames_of_several_steps_at_real_speed() {
    quick_race(|data, stage, race| {
        let mut live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), true).unwrap();
        live.pace(f64::from(rbr_recording::STEP_SECONDS));
        let ngp = StepClock { step: f32::from_bits(0x3ab6_0b61), settle: 1520 };
        assert_eq!(live.clock, ngp);
        let substeps = |answer: &[u8]| u32::from_le_bytes(answer[12..16].try_into().unwrap());
        for _ in 0..376 {
            assert_eq!(substeps(&live.answer(&[0; CONTROL_BYTES]).unwrap()), 0, "a countdown frame");
        }
        let (frames, mut steps) = (60, 0);
        for _ in 0..frames {
            let answer = live.answer(&[0; CONTROL_BYTES]).unwrap();
            assert!(!live.stopped, "the NGP live boot stopped");
            let n = substeps(&answer);
            assert!(n == 5 || n == 6, "{n} steps in a frame");
            steps += n;
            let (_, rest) = answer.split_at(FRAME_BYTES + HUD2_BYTES + DMG1_BYTES);
            let records = records::read_records(&mut &rest[..]).unwrap();
            let clock = records.iter().find(|(tag, _)| *tag == rbr_recording::clock::CLK1).unwrap();
            assert_eq!(StepClock::read_body(&clock.1).unwrap(), ngp);
        }
        assert_eq!(live.next_step(), 1520 + steps);
        // The race clock's 7 s start countdown.
        let ticked = 7.0 - live.game.race_clock().countdown;
        let real = frames as f32 * rbr_recording::STEP_SECONDS;
        assert!((steps as f32 * ngp.step - real).abs() <= ngp.step, "{steps} steps in {real} s of frames");
        // The clock also ticks on the go's frame, before the first step, as under 1.02.
        assert!((ticked - real - rbr_recording::STEP_SECONDS).abs() <= ngp.step, "{ticked} s in {real} s");
        // `--pilot autopilot` holds the car until the race clock's go, then launches it (it revs to a share of
        // the car's rev limit in neutral first, so it needs the limit) and drives off within 5 s.
        let mut pilot = crate::autopilot::Pilot::new("autopilot", stage, &live).unwrap();
        let mut last = None;
        let mut driving = 0;
        while driving < 700 {
            let payload = pilot.payload(&live, last.as_deref()).unwrap();
            last = Some(live.answer(&payload).unwrap());
            driving += u32::from(!live.game.race_clock().counting_down());
        }
        let sense = crate::autopilot::NgpSense::of(&live);
        let speed = sense.pose.speed();
        assert!(speed > 3.0, "the pilot did not drive off: {speed:.1} m/s in gear {}", sense.gear);
    });
}

/// NGP's force-feedback sensitivity (`Race::ffb_sensitivity`, `--ffb-sensitivity`) at 50 % halves the car's `S`:
/// the same drive, frame for frame, with each steering force `1 - (1 - f)^2` of the force `f` at 100 %. Only the snow
/// percentage is set: map 11 is snow, which FFB1 says.
#[test]
fn ngp_ffb_sensitivity_reshapes_the_force_and_nothing_else() {
    quick_race(|data, stage, race| {
        let drive = |race: &boot::Race| {
            let mut live = Live::boot(data, "track-11_O", race, stage, MarkerSettings::default(), true).unwrap();
            live.pace(f64::from(rbr_recording::STEP_SECONDS));
            let mut pilot = crate::autopilot::Pilot::new("autopilot", stage, &live).unwrap();
            let mut last: Option<Vec<u8>> = None;
            let mut out = vec![];
            // 3000 frames of 7 ms, the countdown included.
            while out.len() < 3000 || live.game.race_clock().counting_down() {
                let payload = pilot.payload(&live, last.as_deref()).unwrap();
                let answer = live.answer(&payload).unwrap();
                let (_, rest) = answer.split_at(FRAME_BYTES + HUD2_BYTES + DMG1_BYTES);
                let records = records::read_records(&mut &rest[..]).unwrap();
                let (_, force) = records.iter().find(|(tag, _)| *tag == rbr_recording::ffb::FFB1).unwrap();
                let steering = rbr_recording::ffb::Steering::from_payload(force).unwrap();
                assert_eq!(steering.surface, Some(2), "snow");
                let force = steering.force;
                out.push((answer[..FRAME_BYTES].to_vec(), force));
                last = Some(answer);
            }
            out
        };
        let base = drive(&race);
        let half = drive(&boot::Race { ffb_sensitivity: [100, 100, 50], ..race.clone() });
        let mut felt = 0;
        for (k, ((frame, f), (half_frame, h))) in base.iter().zip(&half).enumerate() {
            assert!(frame == half_frame, "frame {k}: the physics differs");
            let expected = f.signum() * (1.0 - (1.0 - f.abs()).powi(2));
            assert!((h - expected).abs() < 1e-4, "frame {k}: {h} at 50 %, {f} at 100 %");
            felt += usize::from(f.abs() > 0.05);
        }
        let peak = base.iter().map(|(_, f)| f.abs()).fold(0.0, f32::max);
        assert!(felt > 100, "only {felt} frames with a force to compare (peak {peak})");
    });
}

/// The viewer's Ignition action (its payload's aux bit, `CDrive+0x50`): an NGP engine stalled in first gear at idle
/// stays stalled with the clutch in, and NGP's starter (`rbr_physics::engine_driveline::starter`) restarts it while the ignition
/// is held with the clutch in.
#[test]
fn an_ngp_engine_stalled_in_gear_restarts_on_the_held_ignition() {
    quick_race(|data, stage, mut race| {
        // Without the clutch help and the automatic gears, as a player who stalls drives.
        (race.options.aids.clutch_help, race.options.aids.auto_gears) = (false, false);
        let mut live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), true).unwrap();
        live.pace(f64::from(rbr_recording::STEP_SECONDS));
        let mut engine = |input: Input| {
            let answer = live.answer(&input.to_bytes()).unwrap();
            assert!(!live.stopped, "the NGP live boot stopped");
            Hud::read(&mut &answer[FRAME_BYTES..]).unwrap().engine_speed
        };
        let idle = Input::default();
        for _ in 0..376 + 300 {
            engine(idle);
        }
        // A shift up into first at idle with the clutch out stalls it.
        engine(Input { flags: 0x01, ..idle });
        let mut stalled = 0.0;
        for _ in 0..400 {
            stalled = engine(idle);
        }
        assert!(stalled.abs() < 1.0, "not stalled: {stalled} rad/s");
        let clutch = Input { clutch: 1.0, ..idle };
        for _ in 0..300 {
            let speed = engine(clutch);
            assert!(speed.abs() < 1.0, "it started without the ignition: {speed} rad/s");
        }
        let (mut started, mut at) = (0.0f32, None);
        for k in 0..700 {
            let speed = engine(Input { aux: true, ..clutch });
            if speed > 50.0 && at.is_none() {
                at = Some(k);
            }
            started = started.max(speed);
        }
        let at = at.unwrap_or_else(|| panic!("no start in 4.9 s of ignition: at most {started} rad/s"));
        eprintln!("started after {:.2} s of ignition, {started:.0} rad/s at most", at as f32 * 0.007);
    });
}

/// The pause menu's record and retire (`rbr_gameplay::pause_menu`): a quick race offers the call for help from 2 s
/// of race time, and a payload with `RETIRE` ends the race retired on its frame, with no step, on page 0x12.
#[test]
fn the_pause_menu_s_retire_ends_the_race_without_a_step() {
    quick_race(|data, stage, race| {
        let mut live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), true).unwrap();
        live.pace(f64::from(rbr_recording::STEP_SECONDS));
        let menu = |answer: &[u8]| {
            let (_, rest) = answer.split_at(FRAME_BYTES + HUD2_BYTES + DMG1_BYTES);
            let records = records::read_records(&mut &rest[..]).unwrap();
            let (_, body) = records.iter().find(|(tag, _)| *tag == rbr_recording::menu::MNU1).unwrap();
            Menu::read_body(body).unwrap()
        };
        let input = |flags| Input { flags, ..Input::default() }.to_bytes();
        let first = menu(&live.answer(&input(0)).unwrap());
        assert_eq!(first, Menu { mode: 1, driving: false, help: false, over: false }, "the start orbit");
        let mut answer = live.answer(&input(0)).unwrap();
        while live.game.race_clock().time < 2.0 {
            assert!(!menu(&answer).help, "no call for help before 2 s");
            answer = live.answer(&input(0)).unwrap();
        }
        assert_eq!(menu(&answer), Menu { mode: 1, driving: true, help: true, over: false });
        let (step, time) = (live.next_step(), live.game.race_clock().time);
        let answer = live.answer(&input(RETIRE)).unwrap();
        assert_eq!(live.next_step(), step, "the retire's frame steps nothing");
        assert_eq!(menu(&answer), Menu { mode: 1, driving: false, help: false, over: true });
        let end = live.game.flow().end().expect("the race ended");
        assert_eq!(
            (end.cause, end.finished(), end.end_race.time),
            (rbr_gameplay::flow::EndCause::Retired, false, time)
        );
        assert_eq!(live.end_page(&end), EndPage::QuickRetired);
    });
}

/// A championship stage's start (`rbr_gameplay::flow::FlowMode::confirm_arms`): the start orbit gives no go, and the
/// countdown waits for the player's confirm, an input payload's `ACCEPT_MESSAGE`; the driving starts 2 s after it.
#[test]
fn a_championship_start_waits_for_the_confirm() {
    quick_race(|data, stage, race| {
        let race = race.in_championship(Default::default());
        let mut live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), true).unwrap();
        live.pace(f64::from(rbr_recording::STEP_SECONDS));
        let input = |flags| Input { flags, ..Input::default() }.to_bytes();
        let start = live.next_step();
        for _ in 0..1000 {
            live.answer(&input(0)).unwrap();
        }
        assert_eq!((live.next_step(), live.game.stage().state()), (start, State::Countdown), "no go without it");
        live.answer(&input(ACCEPT_MESSAGE)).unwrap();
        let mut frames = 1;
        while live.next_step() == start {
            live.answer(&input(0)).unwrap();
            frames += 1;
        }
        assert_eq!(frames, 287, "the confirm's frame and 285 more of the 2 s countdown, then the first step");
    });
}

/// The drive line point the rally school's lessons 0 and 10 measure the car from (`PhysicsStep::drive_line_point`,
/// `CDriveLine::Sample` on the object 0x1659184 points to) is the stage's own driveline: its first record at
/// distance 0. Read at the global's address as the table, it was the origin, and the free lessons never ended.
#[test]
fn the_drive_line_point_is_the_stage_s_driveline() {
    use rbr_gameplay::game::PhysicsStep;
    quick_race(|data, stage, race| {
        let mut live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), true).unwrap();
        live.answer(&Input::default().to_bytes()).unwrap();
        let physics = Runner {
            playback: &live.playback,
            track: &live.stage.track,
            own_step: false,
            word6: 0,
            substeps: 1,
            tyre_max: live.pending.tyre_max,
        };
        let first = stage.track[0].vectors[0];
        assert_eq!(physics.drive_line_point(0.0), Some([first.x, first.y, first.z]));
    });
}

/// The school record (SCH1): a lesson's drive sends one after MNU1, with the lesson, the brief while the
/// countdown waits for the confirm, the drive after it, and the kept verdict at the end; a restart clears it.
/// A quick race sends none.
#[test]
fn the_school_record_stands_where_the_lesson_does() {
    use rbr_school::Lesson;
    let (Some(install), Some(patch), Some(ngp)) = (
        std::env::var_os("RBR_DATA").map(PathBuf::from),
        std::env::var_os("RBR_PATCH").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    on_big_stack(move || {
        let data = Data::new(install, Some(patch));
        let lesson = Lesson::new(2).unwrap();
        let stage = stage_data(&data, "track-83_M", 5).unwrap();
        let season = Season::load();
        let weather = weather::quick_race(&season, lesson.map(), Preset::Good, Draws::default()).unwrap();
        let race = boot::Race::quick_race(lesson.map(), 5, 3, weather, ngp.clone()).in_school(lesson);
        let mut live = Live::boot(&data, "track-83_M", &race, &stage, MarkerSettings::default(), true).unwrap();
        live.pace(f64::from(rbr_recording::STEP_SECONDS));
        let school_of = |answer: &[u8]| {
            let (_, rest) = answer.split_at(FRAME_BYTES + HUD2_BYTES + DMG1_BYTES);
            let records = records::read_records(&mut &rest[..]).unwrap();
            let (_, body) = records.iter().find(|(tag, _)| *tag == school::SCH1).expect("SCH1");
            School::read_body(body).unwrap()
        };
        let has_school = |answer: &[u8]| {
            let (_, rest) = answer.split_at(FRAME_BYTES + HUD2_BYTES + DMG1_BYTES);
            let records = records::read_records(&mut &rest[..]).unwrap();
            records.iter().any(|(tag, _)| *tag == school::SCH1)
        };
        let input = |flags| Input { flags, ..Input::default() }.to_bytes();
        let brief = school_of(&live.answer(&input(0)).unwrap());
        assert_eq!((brief.lesson, brief.state), (2, school::STATE_BRIEF));
        assert_eq!(brief.verdict, school::NO_VERDICT, "no verdict before the end");
        assert_eq!(brief.incident, 0);
        assert_eq!((brief.perfect, brief.pass), (9.0, 10.0), "lesson 2's times");
        assert!(brief.stop, "the first answer's flow step stops the speech");
        assert!(brief.speech.is_empty(), "nothing tripped yet");
        assert!(brief.reasons.is_empty(), "no reasons before the failed end");
        // Still the brief: no stop again.
        let still = school_of(&live.answer(&input(0)).unwrap());
        assert_eq!((still.lesson, still.state), (2, school::STATE_BRIEF));
        assert!(!still.stop);
        // The confirm starts the lesson's drive at once.
        let driving = school_of(&live.answer(&input(ACCEPT_MESSAGE)).unwrap());
        assert_eq!((driving.lesson, driving.state), (2, school::STATE_DRIVING));
        assert!(driving.stop, "brief -> driving stops the speech");
        assert!(driving.reasons.is_empty(), "no reasons before the failed end");
        // The pause menu's retire ends it, keeping its verdict; a restart clears the kept one.
        let end = school_of(&live.answer(&input(RETIRE)).unwrap());
        assert_eq!((end.lesson, end.state), (2, school::STATE_ENDED));
        assert_eq!(end.verdict, 0, "a retire fails");
        assert!(end.stop, "driving -> ended stops the speech");
        let expected: Vec<school::Reason> = live
            .school
            .as_ref()
            .expect("school")
            .failure_reasons(end.time)
            .into_iter()
            .map(|reason| school::Reason { lesson: reason.lesson, key: reason.key })
            .collect();
        assert_eq!(end.reasons, expected, "the failed end carries the bank's reasons");
        live.restart();
        let again = school_of(&live.answer(&input(0)).unwrap());
        assert_eq!((again.lesson, again.state), (2, school::STATE_BRIEF));
        assert_eq!(again.verdict, school::NO_VERDICT, "restart clears it");
        assert!(again.stop, "a restart stops the speech");
        // A quick race sends no school record.
        let stage = stage_data(&data, "track-11_O", 5).unwrap();
        let weather = weather::quick_race(&season, 11, Preset::Good, Draws::default()).unwrap();
        let race = boot::Race::quick_race(11, 5, 3, weather, ngp);
        let mut live = Live::boot(&data, "track-11_O", &race, &stage, MarkerSettings::default(), true).unwrap();
        assert!(!has_school(&live.answer(&input(0)).unwrap()));
    })
    .unwrap();
}

/// The ride (lesson 5): the brief's confirm starts the drive and ends it on its first driving frame, with no
/// judging (the award already gives 4); the record keeps a verdict and the viewer plays `rse5.arp` as the ride.
#[test]
fn the_ride_ends_on_the_brief_s_confirm() {
    use rbr_school::Lesson;
    let (Some(install), Some(patch), Some(ngp)) = (
        std::env::var_os("RBR_DATA").map(PathBuf::from),
        std::env::var_os("RBR_PATCH").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    on_big_stack(move || {
        let data = Data::new(install, Some(patch));
        let lesson = Lesson::new(5).unwrap();
        let stage = stage_data(&data, "track-79_M", 5).unwrap();
        let season = Season::load();
        let weather = weather::quick_race(&season, lesson.map(), Preset::Good, Draws::default()).unwrap();
        let race = boot::Race::quick_race(lesson.map(), 5, 3, weather, ngp.clone()).in_school(lesson);
        let mut live = Live::boot(&data, "track-79_M", &race, &stage, MarkerSettings::default(), true).unwrap();
        live.pace(f64::from(rbr_recording::STEP_SECONDS));
        let school_of = |answer: &[u8]| {
            let (_, rest) = answer.split_at(FRAME_BYTES + HUD2_BYTES + DMG1_BYTES);
            let records = records::read_records(&mut &rest[..]).unwrap();
            let (_, body) = records.iter().find(|(tag, _)| *tag == school::SCH1).expect("SCH1");
            School::read_body(body).unwrap()
        };
        let input = |flags| Input { flags, ..Input::default() }.to_bytes();
        let brief = school_of(&live.answer(&input(0)).unwrap());
        assert_eq!((brief.lesson, brief.state), (5, school::STATE_BRIEF));
        // The confirm ends the ride at once, keeping a verdict; the award gives 4.
        let end = school_of(&live.answer(&input(ACCEPT_MESSAGE)).unwrap());
        assert_eq!((end.lesson, end.state), (5, school::STATE_ENDED));
        assert_ne!(end.verdict, school::NO_VERDICT, "the kept verdict");
    })
    .unwrap();
}

/// Lessons driven headless to their end by the autopilot (`--autopilot --boot --school --saves`, as
/// `scripts/school-sweep.sh` drives them): lesson 0 ends standing in its box on the driveline, lessons 1 and 2 in
/// their finish and stop box with passing verdicts, and each pass reaches the profile's school results. Lesson 8
/// reaches the finish too, but the test pilot cannot pass it (15 s needs Richard's pace through its 85-115 km/h
/// check band) and a fail writes no profile, so it only asserts the end reached.
#[test]
fn the_autopilot_drives_lessons_to_their_saved_verdicts() {
    use rbr_school::Lesson;
    let (Some(install), Some(patch), Some(ngp)) = (
        std::env::var_os("RBR_DATA").map(PathBuf::from),
        std::env::var_os("RBR_PATCH").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    on_big_stack(move || {
        let data = Data::new(install, Some(patch));
        let season = Season::load();
        for index in [0, 1, 2, 8] {
            let lesson = Lesson::new(index).unwrap();
            let track = format!("track-{}_M", lesson.map());
            let stage = stage_data(&data, &track, 5).unwrap();
            let weather = weather::quick_race(&season, lesson.map(), Preset::Good, Draws::default()).unwrap();
            let race = boot::Race::quick_race(lesson.map(), 5, 3, weather, ngp.clone()).in_school(lesson);
            let mut live = Live::boot(&data, &track, &race, &stage, MarkerSettings::default(), false).unwrap();
            let dir = std::env::temp_dir().join(format!("rbr-school-autopilot-{}-{index}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            live.set_saves(stage.saves(&dir, crate::profile::Profile::NGP, Some("school")).unwrap());
            let neutral = payload(&QuantizedControl::default().car_control(), 0);
            let drove = crate::autopilot::drive(
                live,
                &[],
                neutral,
                &stage,
                150_000,
                None,
                None,
                &Default::default(),
                &dir.join("drive.bin"),
            )
            .unwrap();
            assert_eq!(drove.end, "the race's end", "lesson {index}");
            // A fail writes no profile; lesson 8 only asserts the end reached.
            if index != 8 {
                let file = rbr_formats::saves::SaveDir { path: dir.clone() }.load_profile("school").unwrap();
                let grades = file.current().or(file.profiles.list.first()).unwrap().school;
                assert!(grades[index as usize] > 0, "lesson {index}'s pass saved: {grades:?}");
            }
            std::fs::remove_dir_all(&dir).unwrap();
        }
    })
    .unwrap();
}

/// A payload of several periods (`Input::frames`, a viewer behind real time) is one game frame of their wall
/// time: the same answers as a process paced at that time a payload, frames of 15 to 18 steps once driving.
#[test]
fn a_payload_of_three_periods_is_one_frame_of_three_steps() {
    quick_race(|data, stage, race| {
        let step = f64::from(rbr_recording::STEP_SECONDS);
        let boot = || Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), true).unwrap();
        let (mut periods, mut frame) = (boot(), boot());
        periods.pace(step);
        frame.pace(3.0 * step);
        let throttle = |frames| Input { throttle: 1.0, frames, ..Input::default() }.to_bytes();
        let substeps = |answer: &[u8]| u32::from_le_bytes(answer[12..16].try_into().unwrap());
        let mut long = 0;
        for k in 0..200 {
            let (a, b) = (periods.answer(&throttle(3)).unwrap(), frame.answer(&throttle(1)).unwrap());
            assert!(!periods.stopped && !frame.stopped, "frame {k}: stopped");
            assert_eq!(a[..HEADER_BYTES], b[..HEADER_BYTES], "frame {k}: the header");
            assert!(a[HEADER_BYTES + CONTROL_BYTES..] == b[HEADER_BYTES + CONTROL_BYTES..], "frame {k}");
            long += usize::from((15..=18).contains(&substeps(&a)));
        }
        assert_eq!(periods.game.race_clock(), frame.game.race_clock());
        assert!(long > 50, "{long} frames of 15 to 18 steps");
        // The autopilot's recorded control in such a frame (`--pilot autopilot`, `Live::answer_over`) too.
        let (mut periods, mut frame) = (boot(), boot());
        periods.pace(step);
        frame.pace(3.0 * step);
        let control = QuantizedControl { throttle: 255, ..QuantizedControl::default() };
        let recorded = payload(&control.car_control(), 0);
        for k in 0..200 {
            let (a, b) = (periods.answer_over(&recorded, 3).unwrap(), frame.answer(&recorded).unwrap());
            assert!(a == b, "frame {k}: the recorded control's answers");
        }
    });
}

/// The live picture resets the damper words once a frame and SND1 carries each frame's emitted payloads: after an
/// answer with steps the memory words read reset while SND1 carries the frame's peaks.
#[test]
fn live_damper_words_reset_each_frame() {
    quick_race(|data, stage, race| {
        let mut live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), true).unwrap();
        live.pace(f64::from(rbr_recording::STEP_SECONDS));
        let mut pilot = crate::autopilot::Pilot::new("autopilot", stage, &live).unwrap();
        let mut last: Option<Vec<u8>> = None;
        let mut waited = 0;
        while live.game.race_clock().counting_down() {
            let payload = pilot.payload(&live, last.as_deref()).unwrap();
            last = Some(live.answer(&payload).unwrap());
            waited += 1;
            assert!(waited < 2000, "the countdown never ended");
        }
        let mut max_peak = 0.0f32;
        let mut stepped = 0;
        for _ in 0..3000 {
            if stepped == 600 {
                break;
            }
            let payload = pilot.payload(&live, last.as_deref()).unwrap();
            let answer = live.answer(&payload).unwrap();
            assert!(!live.stopped, "the NGP live boot stopped");
            last = Some(answer.clone());
            let substeps = u32::from_le_bytes(answer[12..16].try_into().unwrap());
            if substeps == 0 {
                continue;
            }
            stepped += 1;
            // The picture reset the words it just emitted.
            for (k, peak) in rbr_physics::step::read::damper_peaks(&live.playback.runner).into_iter().enumerate() {
                assert_eq!(peak, 0.0, "wheel {k}: the damper peak was not reset");
            }
            let (_, rest) = answer.split_at(FRAME_BYTES + HUD2_BYTES + DMG1_BYTES);
            let records = records::read_records(&mut &rest[..]).unwrap();
            let (_, snd) = records.iter().find(|(tag, _)| *tag == rbr_recording::sound::SND1).unwrap();
            let sound = rbr_recording::sound::Sound::from_bytes(snd).unwrap();
            max_peak = max_peak.max(sound.dampers.iter().map(|w| f32::from_bits(w[1]).abs()).fold(0.0, f32::max));
        }
        assert!(stepped == 600, "only {stepped} stepped frames");
        assert!(max_peak > 0.05, "SND1 carries no damper peaks (max {max_peak})");
    });
}

/// Restarting the stage in process answers every frame as the fresh boot did: after driving with the autopilot,
/// `restart` runs the countdown and the drive again byte for byte.
#[test]
fn live_restart_answers_each_frame_again() {
    quick_race(|data, stage, race| {
        let mut live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), true).unwrap();
        live.pace(f64::from(rbr_recording::STEP_SECONDS));
        let drive = |live: &mut Live| {
            let mut pilot = crate::autopilot::Pilot::new("autopilot", stage, live).unwrap();
            let mut last: Option<Vec<u8>> = None;
            let mut out = Vec::new();
            for _ in 0..500 {
                let payload = pilot.payload(live, last.as_deref()).unwrap();
                let answer = live.answer(&payload).unwrap();
                assert!(!live.stopped, "the NGP live boot stopped");
                last = Some(answer.clone());
                out.push(answer);
            }
            out
        };
        let first = drive(&mut live);
        // The run reaches the driving, past the countdown: some frame steps the car.
        let stepped = |run: &[Vec<u8>]| run.iter().any(|a| u32::from_le_bytes(a[12..16].try_into().unwrap()) > 0);
        assert!(stepped(&first), "the restart test never left the countdown");
        live.restart();
        let second = drive(&mut live);
        assert_eq!(first.len(), second.len());
        for (k, (a, b)) in first.iter().zip(&second).enumerate() {
            let diff = a.iter().zip(b.iter()).position(|(x, y)| x != y);
            let words =
                |v: &Vec<u8>| v.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect::<Vec<_>>();
            // Name the first differing words: past the 5-word header and the 8-word payload, the car and wheel words.
            let names = words(a)
                .iter()
                .zip(words(b).iter())
                .enumerate()
                .filter(|(_, (x, y))| x != y)
                .take(8)
                .map(|(i, _)| if i < 13 { format!("answer+{i}") } else { runner::word_name(i - 13) })
                .collect::<Vec<_>>();
            assert!(diff.is_none(), "frame {k} differs after restart at byte {diff:?}: {names:?}");
        }
        // A restart re-arms the saves and the start clock: a finish writes, and after another restart the next
        // finish writes again, against the record as it now stands, with the clock back at its start.
        let dir = std::env::temp_dir().join(format!("rbr-restart-saves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        live.set_saves(stage.saves(&dir, crate::profile::Profile::NGP, Some("Ann")).unwrap());
        live.set_start_clock(3600.0);
        for _ in 0..10 {
            live.answer(&[0; CONTROL_BYTES]).unwrap();
        }
        assert!(live.time_of_day.unwrap() > 3600.0, "the start clock did not advance");
        live.saves.as_mut().unwrap().finish([10.0, 20.0, 30.0]).unwrap();
        assert!(live.saves.as_ref().unwrap().written());
        let record = live.saves.as_ref().unwrap().standing().record.time;
        live.restart();
        assert_eq!(live.time_of_day, Some(3600.0));
        assert!(!live.saves.as_ref().unwrap().written());
        assert_eq!(live.saves.as_ref().unwrap().standing().record.time, record);
        live.saves.as_mut().unwrap().finish([11.0, 21.0, 31.0]).unwrap();
        assert!(live.saves.as_ref().unwrap().written());
        std::fs::remove_dir_all(&dir).unwrap();
    });
}

/// An `--autopilot --boot` playback (no `--saves`) waits for the race clock's go: it does not take the jump start,
/// and the car drives off.
#[test]
fn an_autopilot_playback_starts_on_the_green() {
    quick_race(|data, stage, race| {
        let live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), false).unwrap();
        let out = std::env::temp_dir().join(format!("rbr-autopilot-green-{}.bin", std::process::id()));
        let neutral = payload(&QuantizedControl::default().car_control(), 0);
        let drove =
            crate::autopilot::drive(live, &[], neutral, stage, 9000, None, None, &Default::default(), &out).unwrap();
        std::fs::remove_file(&out).unwrap();
        assert!(!drove.out.unwrap().result.false_start, "the autopilot jumped the start");
    });
}

/// An RSF car (`RBR_RSF`: the Evo IX if it is there, else the first car with a pack) boots under NGP
/// (`RBR_NGP_PHYSICS`, a `physics.rbz`) on track-54_E from its pack and model, and its body stays finite through the
/// start hold and 2,000 steps at full throttle in first, in which it moves.
#[test]
fn an_rsf_car_boots_and_drives_under_ngp() {
    let (Some(data), Some(root), Some(ngp)) = (
        Data::from_env().filter(|d| d.patch().is_some()),
        std::env::var_os("RBR_RSF").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH, RBR_RSF or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    let install = rsf::Install::open(&root).unwrap();
    let key = match install.find("24") {
        Some(car) if install.pack(car).is_ok() => "24".to_owned(),
        _ => install.cars.iter().find(|c| install.pack(c).is_ok()).expect("a car with a pack").id.to_string(),
    };
    on_big_stack(move || {
        let selected = rsf::select(data, &key, Some(&root)).unwrap();
        let data = selected.data;
        let stage = stage_data(&data, "track-54_E", car_pack::SLOT).unwrap();
        let season = Season::load();
        let weather = weather::quick_race(&season, 54, Preset::Good, Draws::default()).unwrap();
        let race = boot::Race {
            car_source: Some(crate::race::pack_source(selected.pack, selected.tyre_brand).unwrap()),
            ..boot::Race::quick_race(54, car_pack::SLOT, 4, weather, ngp)
        };
        let mut live = Live::boot(&data, "track-54_E", &race, &stage, MarkerSettings::default(), false).unwrap();
        // The autopilot's way off the line: full throttle in neutral, a shift-up pulse into first, then full
        // throttle (shifting at idle stalls NGP's engines).
        let go = QuantizedControl { throttle: 255, ..QuantizedControl::default() };
        let first = QuantizedControl { flags: 0x01, ..go };
        let mut held = [0.0; 3];
        for k in 0..4500 {
            let control = match k {
                0..2000 => [0; CONTROL_BYTES],
                2500 => payload(&first.car_control(), 0),
                _ => payload(&go.car_control(), 0),
            };
            let answer = live.answer(&control).unwrap();
            let pose = pose::car_pose(&answer[HEADER_BYTES + CONTROL_BYTES..]).unwrap();
            let words = pose.position.iter().chain(&pose.orientation).chain(&pose.velocity);
            assert!(words.clone().all(|w| w.is_finite()), "step {k}: {pose:?}");
            match k {
                1999 => held = pose.position,
                4499 => {
                    let moved = (0..3).map(|i| (pose.position[i] - held[i]).powi(2)).sum::<f32>().sqrt();
                    assert!(moved > 3.0, "the car moved {moved} m under throttle");
                }
                _ => {}
            }
        }
    })
    .unwrap();
}

#[test]
fn ngp_control_input_emit_adds_the_direct_gears_with_the_automatic_gearbox_off() {
    // The VCU enable and gear in use come from `read::poll_state` (layout readers, covered elsewhere); the poll's
    // direct-gear rule over them is pure.
    use rbr_physics::step::read::PollState;
    // Third gear (gear word 4) held, all eight bound, VCU off, in second.
    let input = Input { gears_held: 1 << 4, gears_bound: 0xff, ..Input::default() };
    let state = PollState { car_missing: false, vcu_enabled: 0, gear_in_use: 2 };
    let raw = poll(&input, &state);
    assert_eq!((raw.flags, raw.gear), (0x04, 5));
    let state = PollState { car_missing: false, vcu_enabled: 1, gear_in_use: 2 };
    assert_eq!(poll(&input, &state).flags, 0);
}

/// A writer that counts the step records written to it and keeps the newest input seq they carry.
struct StepCounter<'a> {
    out: &'a mut Vec<u8>,
    progress: Arc<(AtomicU32, AtomicU32)>,
}

impl Write for StepCounter<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        use rbr_recording::realtime::{Step, STEP_BYTES, STP1};
        if bytes.len() >= 4 + STEP_BYTES && bytes[..4] == STP1 {
            let step = Step::from_body(bytes[4..4 + STEP_BYTES].try_into().unwrap());
            self.progress.1.store(step.seq, Ordering::Relaxed);
            self.progress.0.fetch_add(1, Ordering::Relaxed);
        }
        self.out.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// `--live`: an NGP boot on the process's clock runs a frame per 1/720 s step with the newest input, sends a step
/// record after each and an answer per 7 ms, and its logged frames replay bit for bit through `--frames`.
#[test]
fn a_realtime_ngp_drive_steps_once_a_frame_and_replays_through_frames() {
    use rbr_recording::realtime::{Message, Step, INPUT, RESUME, STEP_BYTES, STP1};
    quick_race(|data, stage, race| {
        let boot = || Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), false).unwrap();
        let live = boot();
        let (reader, mut writer) = std::io::pipe().unwrap();
        // What the loop has answered with so far: its step records, and the newest input's seq they carry.
        let progress = Arc::new((AtomicU32::new(0), AtomicU32::new(0)));
        let seen = Arc::clone(&progress);
        // The first input, the start, then the steering swept for 0.6 s with a gear up and the throttle on.
        let feeder = std::thread::spawn(move || {
            let send = |w: &mut std::io::PipeWriter, tag, seq, input: Input| {
                w.write_all(&Message { tag, seq, payload: input.to_bytes() }.to_bytes()).unwrap()
            };
            send(&mut writer, INPUT, 0, Input::default());
            send(&mut writer, RESUME, 0, Input::default());
            for seq in 1..=60 {
                let input = Input {
                    throttle: 1.0,
                    steering: (seq as f32 / 10.0).sin(),
                    flags: if seq == 5 { 1 } else { 0 },
                    ..Input::default()
                };
                send(&mut writer, INPUT, seq, input);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            // Close the pipe once the loop has stepped on seq 60 and a few frames besides, however loaded the machine.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
            while (seen.1.load(Ordering::Relaxed) < 60 || seen.0.load(Ordering::Relaxed) < 25)
                && std::time::Instant::now() < deadline
            {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        });
        let log = std::env::temp_dir().join(format!("rbr-realtime-frames-{}.bin", std::process::id()));
        let file = Box::new(std::fs::File::create(&log).unwrap());
        let mut out = Vec::new();
        let sink = StepCounter { out: &mut out, progress: Arc::clone(&progress) };
        let (live, long) = serve_realtime(live, reader, sink, None, Some(file)).unwrap();
        feeder.join().unwrap();
        // The first answer, then step records and answers.
        let (mut rest, mut steps, mut answers, mut answered) = (&out[..], Vec::new(), 0, 0);
        while !rest.is_empty() {
            if rest[..4] == STP1 {
                steps.push(Step::from_body(rest[4..4 + STEP_BYTES].try_into().unwrap()));
                rest = &rest[4 + STEP_BYTES..];
                continue;
            }
            answered += u32::from_le_bytes(rest[12..16].try_into().unwrap());
            rest = &rest[FRAME_BYTES + HUD2_BYTES + DMG1_BYTES..];
            records::read_records(&mut rest).unwrap();
            let poses = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
            rest = &rest[4 + 32 * poses..];
            answers += 1;
        }
        // 432 frames in 0.6 s, fewer on a loaded machine: a frame that wakes late takes the steps it missed, and
        // only such a frame takes more than one.
        assert!(steps.len() > 20, "{} step records in 0.6 s", steps.len());
        assert!(steps.windows(2).all(|w| w[1].step > w[0].step));
        let many = steps.windows(2).filter(|w| w[1].step > w[0].step + 1).count() as u64;
        assert!(many <= long, "{many} frames of more than one step, {long} woke late");
        assert_eq!(steps.last().unwrap().seq, 60);
        // An answer per 7 ms of game time, about one per five steps, and they count every step. A frame answers
        // once however late it woke, so the answers fall short of that where many frames woke late.
        let ran = live.next_step() - live.start;
        assert!(answers * 5 <= ran + 12, "{answers} answers of {ran} steps");
        assert!(answers * 6 >= ran || long * 20 > steps.len() as u64, "{answers} answers of {ran} steps");
        assert!(answered <= ran && ran - answered < 6, "the answers count {answered} of {ran} steps");
        let mut answers = Vec::new();
        let line = serve_frames(boot(), &std::fs::read(&log).unwrap()[..], &mut answers, None).unwrap().1;
        std::fs::remove_file(&log).unwrap();
        assert!(line.ends_with("compared, all equal") && !answers.is_empty(), "{line}");
        eprintln!("{line}");
    });
}

/// A call for help while moving (`CCar::UpdateSeed`'s motion probe: faster than 1.5 m/s) gets `CSigCarProblem`'s kind
/// 4 (MSG_CARSTOP) on the HUD instead of the assist, and the drive goes on.
#[test]
fn a_call_for_help_while_moving_asks_to_stop_and_the_drive_goes_on() {
    quick_race(|data, stage, race| {
        let mut live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), true).unwrap();
        live.pace(f64::from(rbr_recording::STEP_SECONDS));
        let mut pilot = crate::autopilot::Pilot::new("autopilot", stage, &live).unwrap();
        let mut last = None;
        let mut driving = 0;
        while driving < 1000 {
            let payload = pilot.payload(&live, last.as_deref()).unwrap();
            last = Some(live.answer(&payload).unwrap());
            driving += u32::from(!live.game.race_clock().counting_down());
        }
        let speed = crate::autopilot::NgpSense::of(&live).pose.speed();
        assert!(speed > 1.5 && live.menu().help, "{speed:.1} m/s, the call for help offered: {}", live.menu().help);
        let problem = |answer: &[u8]| {
            let (_, rest) = answer.split_at(FRAME_BYTES + HUD2_BYTES + DMG1_BYTES);
            let records = records::read_records(&mut &rest[..]).unwrap();
            let (_, body) = records.iter().find(|(tag, _)| *tag == DSH1).unwrap();
            rbr_recording::dash::Dash::from_bytes(body).unwrap().problem
        };
        last = Some(live.answer(&Input { flags: CALL_FOR_HELP, ..Input::default() }.to_bytes()).unwrap());
        assert_eq!(problem(last.as_ref().unwrap()), Some(4), "MSG_CARSTOP");
        for _ in 0..100 {
            let payload = pilot.payload(&live, last.as_deref()).unwrap();
            last = Some(live.answer(&payload).unwrap());
        }
        assert!(!live.stopped, "the run stopped");
    });
}

/// Ours: the fall rescue's assist (`Playback::assist`, the call for help's without its motion probe) on a moving car:
/// the race clock takes its outside assistance, and the respawn half a second later sets the car down at rest.
#[test]
fn the_fall_rescue_s_assist_puts_a_moving_car_back() {
    quick_race(|data, stage, race| {
        let mut live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), true).unwrap();
        live.pace(f64::from(rbr_recording::STEP_SECONDS));
        let mut pilot = crate::autopilot::Pilot::new("autopilot", stage, &live).unwrap();
        let mut last = None;
        let mut driving = 0;
        while driving < 1000 {
            let payload = pilot.payload(&live, last.as_deref()).unwrap();
            last = Some(live.answer(&payload).unwrap());
            driving += u32::from(!live.game.race_clock().counting_down());
        }
        let speed = |_last: &Option<Vec<u8>>, live: &Live| crate::autopilot::NgpSense::of(live).pose.speed();
        let before = speed(&last, &live);
        assert!(before > 10.0 && live.menu().help, "{before:.1} m/s");
        live.playback.assist();
        let idle = Input::default().to_bytes();
        for _ in 0..100 {
            last = Some(live.answer(&idle).unwrap());
        }
        assert!(!live.menu().help, "the outside assistance's window is open");
        // Set down at rest 0.5 s in, settling on its springs since.
        let after = speed(&last, &live);
        assert!(after < 3.0, "{before:.1} m/s, {after:.1} m/s after the respawn");
        assert!(!live.stopped, "the run stopped");
    });
}

/// What a test puts in the stage's script character boxes (the boot's are `live.characters`).
type Boxes = fn(&Live) -> Vec<[f32; 3]>;

/// `--live --physics physical` with the Fiesta Rally2 pack on RSF 504, or on the retail stage `retail` (`track-11_O`),
/// `f` run on the booted live (the car placed and settled at the start, the player's aids off); skipped without the
/// data.
fn with_physical_live(retail: Option<&'static str>, boxes: Option<Boxes>, f: impl FnOnce(&mut Live) + Send + 'static) {
    with_physical_lives(retail, boxes, (1, false), |mut lives| f(&mut lives[0]));
}

/// [`with_physical_live`] with `count` lives booted one after the other from the same race, the player's automatic
/// gears on when `auto_gears`.
fn with_physical_lives(
    retail: Option<&'static str>,
    boxes: Option<Boxes>,
    (count, auto_gears): (usize, bool),
    f: impl FnOnce(Vec<Live>) + Send + 'static,
) {
    let fiesta = Fiesta { aids: auto_gears, ..Fiesta::default() };
    with_fiesta_lives(fiesta, count, retail, boxes, f);
}

/// What [`with_fiesta_lives`] sets up: our physical car (else NGP's, the booted one), the damage level it races at (with
/// our car: its damage rules on the model's zones, the hull fitted), and the player's automatic gears.
#[derive(Default)]
struct Fiesta {
    ngp: bool,
    damage: Option<rbr_gameplay::race_options::DamageLevel>,
    aids: bool,
    /// A rally school lesson (`--school N`, on its map's stage, `retail` ignored).
    school: Option<u32>,
    /// A circuit session (`--laps N|open`) on a ring made of the tarmac pad (`circuit_stage`), `retail` ignored.
    laps: Option<&'static str>,
    /// A championship stage (`--championship rookie`, flow mode 3, Realistic damage) with the damage the stage before
    /// carried (`--damage-in`, a file).
    championship: Option<Option<PathBuf>>,
    /// The damage the car starts with (`--damage-in`'s words).
    carried: Option<rbr_gameplay::car_damage::CarriedDamage>,
    /// Our Golf II GTI Group A spec car (`golf_car`) in place of the Fiesta Rally2 pack.
    golf: bool,
}

/// The installed Golf spec car folder (the built-in car as the launcher installs it in the player's `vehicles/`, else
/// `RBR_GOLF_CAR`): its `car.json` and model.
fn golf_car() -> Option<(PathBuf, PathBuf)> {
    let dir = std::env::var_os("RBR_GOLF_CAR").map(PathBuf::from).or_else(|| {
        std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join(".local/share/rerbr/vehicles/vw-golf-ii-gti-16v-gra"))
    })?;
    // The folder's one model, `Cars/<name>/<name>.sgc`.
    let name = std::fs::read_dir(dir.join("Cars")).ok()?.next()?.ok()?.file_name().into_string().ok()?;
    let (spec, model) = (dir.join("car.json"), dir.join(format!("Cars/{name}/{name}.sgc")));
    (spec.is_file() && model.is_file()).then_some((spec, model))
}

/// [`with_physical_live`] with `fiesta`'s choices.
fn with_fiesta_live(
    fiesta: Fiesta,
    retail: Option<&'static str>,
    boxes: Option<Boxes>,
    f: impl FnOnce(&mut Live) + Send + 'static,
) {
    with_fiesta_lives(fiesta, 1, retail, boxes, |mut lives| f(&mut lives[0]));
}

/// `count` lives of the Fiesta Rally2 on RSF 504 (or `retail`) with `fiesta`'s choices.
fn with_fiesta_lives(
    fiesta: Fiesta,
    count: usize,
    retail: Option<&'static str>,
    boxes: Option<Boxes>,
    f: impl FnOnce(Vec<Live>) + Send + 'static,
) {
    let (Some(_), Some(root), Some(ngp)) = (
        Data::from_env().filter(|d| d.patch().is_some()),
        std::env::var_os("RBR_RSF").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH, RBR_RSF or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    let car = "Ford_Fiesta_Rally2_ngp7";
    let cars = root.join("rsfdata/cars");
    let golf = if fiesta.golf { golf_car() } else { None };
    if fiesta.golf && golf.is_none() {
        eprintln!("the Golf spec car is not installed; skipped");
        return;
    }
    if golf.is_none() && !cars.join(car).is_dir() && !cars.join(format!("{car}.zip")).is_file() {
        eprintln!("{car} not installed; skipped");
        return;
    }
    let car_args = match &golf {
        Some((spec, model)) => format!("--car-spec {} --car-model {}", spec.display(), model.display()),
        None => format!("--rsf-car {car}"),
    };
    let ring = fiesta
        .laps
        .map(|laps| (laps, circuit_stage(&std::env::temp_dir().join(format!("phys-circuit-{}", std::process::id())))));
    let stage_args = match (fiesta.school, &ring, retail) {
        (Some(lesson), ..) => format!("--school {lesson}"),
        (None, Some((laps, name)), _) => {
            format!("--stage {name} --btb {} --surface tarmac --laps {laps}", rbr_btb::stage::SKY_MAP)
        }
        (None, None, retail) => retail.map_or("--rsf-stage 504".to_owned(), |name| format!("--stage {name}")),
    };
    let rally = match &fiesta.championship {
        None => String::new(),
        Some(None) => " --championship rookie --rally-next service".to_owned(),
        Some(Some(path)) => format!(" --championship rookie --rally-next service --damage-in {}", path.display()),
    };
    let argv =
        format!("--live --boot {stage_args} {car_args} --physics physical --ngp-physics {}{rally}", ngp.display());
    let env = |name| std::env::var_os(name).map(PathBuf::from);
    let mut args = crate::args::parse(argv.split(' ').map(str::to_owned), env("RBR_DATA"), Some(root)).unwrap();
    on_big_stack(move || {
        let data = Data::new(args.data.clone(), env("RBR_PATCH"));
        match args.rsf.clone().filter(|_| args.lesson.is_none() && args.laps.is_none()) {
            Some(rsf) => {
                let (_, weather) = crate::race::race_weather(&args, rsf.id).unwrap();
                args.stage = rsf.stage(weather.letter_char());
            }
            None => {
                let (map, _) = rbr_formats::stage_files::parts(&args.stage).expect("a track-NN_L stage");
                crate::race::race_weather(&args, args.btb.unwrap_or(map)).unwrap();
            }
        }
        let stage = StageData { btb: args.btb.is_some(), ..stage_data(&data, &args.stage, car_pack::SLOT).unwrap() };
        let (data, mut race) = crate::race::race(&args, data, &stage, car_pack::SLOT).unwrap();
        (race.options.aids.clutch_help, race.options.aids.auto_gears) = (false, fiesta.aids);
        if let Some(level) = fiesta.damage {
            race.options.damage = level;
        }
        if fiesta.carried.is_some() {
            race.damage = fiesta.carried.clone();
        }
        let chosen = crate::physics::physical::race_car(&race, None).unwrap();
        let lives: Vec<Live> = (0..count)
            .map(|_| {
                // A championship stage waits for the player's confirm: the camera's start orbit, as `--live` boots it.
                let camera_go = fiesta.championship.is_some();
                let mut live =
                    Live::boot(&data, &args.stage, &race, &stage, MarkerSettings::default(), camera_go).unwrap();
                if let Some(boxes) = boxes {
                    live.characters = boxes(&live);
                }
                if !fiesta.ngp {
                    let engine = crate::profile::Profile::PHYSICAL.engine;
                    let mut built = crate::physics::physical::build(&race, &chosen, engine).unwrap();
                    let damage = fiesta.damage.map(|_| {
                        let fit = crate::physics::physical::use_body_hull(&mut built, &data, &race, live.runner());
                        crate::physics::physical::race_damage(&data, &race, &built, fit)
                    });
                    live.set_physical_car(
                        built,
                        &chosen.spec,
                        None,
                        crate::physics::physical::aids(&race),
                        crate::physics::physical::Rest::of(&chosen.spec, race.surface, race.ffb_sensitivity),
                    );
                    if let Some(damage) = damage {
                        live.set_physical_damage(damage);
                    }
                }
                live
            })
            .collect();
        f(lives);
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("phys-circuit-{}", std::process::id())));
    })
    .unwrap();
}

/// The physical car's call for help raises what the viewer's car-flip spectators watch, as NGP's does: the race clock
/// takes the outside assistance (its timer restarts, which the spectators' 1 s start and 4.5 s end follow, and its
/// penalty), and the frame's car block carries `Assist8DF0`'s words (the countdown +0x15e4 armed with 0.5 s and
/// falling to the placement, the held control +0x1670 at 4 s, the partial-contact flag +0x9f0 for code 1), which
/// `rbr_render::characters::scripted::Assist::emitted` turns into the assistance's code.
/// The first of a retail stage's script character boxes ahead of the start, as (metres ahead, metres to the left of the
/// start's heading): track-11_O's start marshal stands 3.7 m on and 1.7 m to the left of the car (`colliders`).
fn marshal_at_the_start(live: &Live) -> (usize, f32, f32) {
    let start = rbr_physics::step::read::car_pose(live.runner());
    let f = start.forward();
    let ahead = |c: &[f32; 3]| (c[0] - start.position[0]) * f[0] + (c[1] - start.position[1]) * f[1];
    let left = |c: &[f32; 3]| -(c[0] - start.position[0]) * f[1] + (c[1] - start.position[1]) * f[0];
    let (k, c) = live
        .characters
        .iter()
        .enumerate()
        .filter(|(_, c)| ahead(c) > 0.0)
        .min_by(|a, b| ahead(a.1).total_cmp(&ahead(b.1)))
        .expect("a box ahead of the start");
    (k, ahead(c), left(c))
}

/// Drives the physical car straight on from rest for `steps` answers; the count of times the race clock's assistance
/// restarted, and the closest the car's origin came to the box `k` (xy, m).
fn drive_straight(live: &mut Live, k: usize, steps: u32) -> (u32, f32) {
    let go = QuantizedControl { throttle: 255, ..QuantizedControl::default() };
    let (mut restarts, mut closest, mut timer) = (0, f32::MAX, live.game.race_clock().assist_timer);
    for n in 0..steps {
        let q = match n {
            0..700 => QuantizedControl::default(),
            700 => QuantizedControl { flags: 0x01, ..go },
            _ => go,
        };
        let q = QuantizedControl { aux: u8::from(n >= 701 && (n - 701) % 1800 < 1700), ..q };
        live.answer(&payload(&q.car_control(), 0)).unwrap();
        let (p, c) = (live.physical().unwrap().pose().position, live.characters[k]);
        closest = closest.min(((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sqrt());
        let now = live.game.race_clock().assist_timer;
        restarts += u32::from(now < timer);
        timer = now;
    }
    (restarts, closest)
}

/// A script character's collision box (`CreateCollisionMesh() == 1`, `E02FireStuff`) retires and assists the car that
/// reaches it, as `E34_RetireA` does (`notes/gameplay.md` "Scripted events"). Passing beside track-11_O's start
/// marshal, 1.7 m to the side of the car's line, the car is not assisted.
#[test]
fn the_physical_car_passing_beside_a_script_character_s_box_is_not_assisted() {
    with_physical_live(Some("track-11_O"), None, |live| {
        let (k, ahead, left) = marshal_at_the_start(live);
        eprintln!("the box: {ahead:.1} m ahead, {left:.1} m to the left");
        assert!(ahead > 2.0 && ahead < 6.0 && left.abs() > 1.0 && left.abs() < 3.0, "the start's marshal moved");
        let (restarts, closest) = drive_straight(live, k, 3000);
        eprintln!("beside: closest {closest:.2} m, assistance {restarts} times");
        assert!(closest < 2.5 && restarts == 0 && live.penalties == 0.0, "{closest} m, {restarts}, {}", live.penalties);
        assert!(!live.game.race_clock().assistance_window());
    });
}

/// The same marshal standing in the car's line (the item moved sideways onto it): the car driven straight into it is
/// assisted once, however long its body stays in contact: the race clock takes the outside assistance (and the
/// spectators' car words rise, `the_physical_car_s_call_for_help_raises_the_flip_spectators_words`).
#[test]
fn the_physical_car_driven_into_a_script_character_s_box_is_assisted_once() {
    fn onto_the_line(live: &Live) -> Vec<[f32; 3]> {
        let start = rbr_physics::step::read::car_pose(live.runner());
        let (k, ahead, _) = marshal_at_the_start(live);
        let (f, c) = (start.forward(), live.characters[k]);
        let mut boxes = live.characters.clone();
        boxes[k] = [start.position[0] + ahead * f[0], start.position[1] + ahead * f[1], c[2]];
        boxes
    }
    with_physical_live(Some("track-11_O"), Some(onto_the_line), |live| {
        let (k, ..) = marshal_at_the_start(live);
        let (restarts, _) = drive_straight(live, k, 4500);
        let clock = live.game.race_clock();
        assert_eq!(restarts, 1, "the assistance restarts once for the one hit");
        // (No penalty: the marshal stands at the start line, and the clock is not running before the car crosses it.)
        assert!(matches!(clock.code, 2 | 3) && clock.assistance_window(), "{clock:?}");
    });
}

#[test]
fn the_physical_car_s_call_for_help_raises_the_flip_spectators_words() {
    with_physical_live(None, None, |live| {
        let car_words = |answer: &[u8]| {
            let car = &answer[HEADER_BYTES + CONTROL_BYTES..];
            let word = |at| rbr_recording::read_f32(car, at).unwrap();
            (word(0x15e4), rbr_recording::read_u32(car, 0x9f0).unwrap(), word(0x1670))
        };
        let idle = [0; CONTROL_BYTES];
        let mut last = live.answer(&idle).unwrap();
        while live.game.race_clock().time < 2.0 {
            last = live.answer(&idle).unwrap();
        }
        assert_eq!(car_words(&last), (0.0, 0, 0.0), "no assistance before the call");
        assert!(live.game.race_clock().assist_timer > 8.5, "the clock's assistance timer is idle");
        let help = rbr_gameplay::control::CarControl {
            flags: crate::physics::rescue::FLAG_CALL_FOR_HELP,
            ..rbr_gameplay::control::CarControl::default()
        };
        let call = live.answer(&payload(&help, 0)).unwrap();
        let (countdown, flipped, held) = car_words(&call);
        // The viewer's test of an emit: the countdown armed (over the 0 before) with at most 0.5 s.
        assert!(countdown > 0.0 && countdown <= 0.5, "the countdown is {countdown}");
        assert_eq!(flipped, 0, "on its wheels");
        assert!(held > 3.9 && held <= 4.0, "the held control is {held}");
        let clock = live.game.race_clock();
        assert!(clock.assistance_window() && clock.assist_timer < 0.1, "the race clock's assistance: {clock:?}");
        assert!(matches!(clock.code, 2 | 3), "code {}", clock.code);
        // The countdown falls with the steps and is 0 once the car is placed, half a second on.
        let mut previous = countdown;
        for _ in 0..1080 {
            last = live.answer(&idle).unwrap();
            let now = car_words(&last).0;
            assert!(now <= previous, "the countdown rose from {previous} to {now}");
            previous = now;
        }
        assert_eq!(car_words(&last).0, 0.0, "placed");
        assert!(live.penalties > 0.0, "no penalty");
    });
}

/// The value after `key` in an `.lsp` file's tree, first occurrence.
fn lsp_value(nodes: &[rbr_formats::lsp::Node], key: &str) -> Option<f32> {
    use rbr_formats::lsp::Node;
    nodes.iter().enumerate().find_map(|(k, node)| match (node, nodes.get(k + 1)) {
        (Node::Atom(atom), Some(Node::Atom(value))) if atom == key => value.parse().ok(),
        (Node::List(list), _) => lsp_value(list, key),
        _ => None,
    })
}

/// What a test engine model saw and answered at each step.
type Seen = std::sync::Arc<std::sync::Mutex<Vec<(rbr_engine::Inputs, f32)>>>;

/// A test engine model: a governor at the idle speed with the throttle closed and at `top` with it open, logging its
/// inputs and torques.
struct Governor {
    idle: f32,
    top: f32,
    seen: Seen,
}

impl rbr_engine::Model for Governor {
    fn torque(&mut self, input: &rbr_engine::Inputs) -> f32 {
        let target = self.idle + input.throttle * (self.top - self.idle);
        let torque = if input.speed < target { 60.0 } else { -40.0 };
        self.seen.lock().unwrap().push((*input, torque));
        torque
    }

    fn restart(&mut self) {}
}

/// `n` steps of the boot's car with no throttle for 2000, then full throttle in neutral: each answer is one step.
fn idle_then_revs(live: &mut Live, n: usize) -> Vec<Vec<u8>> {
    let throttle = QuantizedControl { throttle: 255, ..QuantizedControl::default() };
    (0..n)
        .map(|k| {
            let control = if k < 2000 { [0; CONTROL_BYTES] } else { payload(&throttle.car_control(), 0) };
            let answer = live.answer(&control).unwrap();
            assert!(!live.stopped, "the NGP live boot stopped at step {k}");
            answer
        })
        .collect()
}

fn engine_speed(answer: &[u8]) -> f32 {
    Hud::read(&mut &answer[FRAME_BYTES..]).unwrap().engine_speed
}

/// The engine model's hook (ours, experimental) on the boot's car (slot 5 of `RBR_NGP_PHYSICS`): its params are its
/// files' values; `--physics ngp` drives as no model, bit for bit; a model is asked once a step while the engine
/// runs, with the step's inputs (its speed the HUD's within 2 %: the drive's, before the step), and its torque is the wrapper's answer.
#[test]
fn the_engine_model_reads_the_car_s_engine_and_its_torque_drives() {
    quick_race(|data, stage, race| {
        let dir = rbr_gameplay::setup::CAR_FOLDERS[race.car as usize];
        let file = |name: &str| {
            let mut zip = rbr_formats::rbz::open(&race.ngp_physics).unwrap();
            let mut text = String::new();
            std::io::Read::read_to_string(&mut rbr_formats::rbz::by_name(&mut zip, name).unwrap(), &mut text).unwrap();
            rbr_formats::lsp::parse(&text).unwrap()
        };
        let (common, options) = (file(&format!("{dir}common.lsp")), file(&format!("{dir}r_{}.lsp", race.surface)));
        let value =
            |nodes: &[rbr_formats::lsp::Node], key: &str| lsp_value(nodes, key).unwrap_or_else(|| panic!("{key}"));
        let rad_s = |rpm: f32| rpm * std::f32::consts::PI / 30.0;
        let close = |a: f32, b: f32| (a - b).abs() <= 1e-5 * b.abs().max(1.0);

        let boot = || Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), false).unwrap();
        let car = crate::race::engine_car(&crate::args::Args::default(), Some(&race), race.car);
        assert_eq!(car, rbr_engine::Car { folder: "s_i2003".into(), ..rbr_engine::Car::default() });
        let params = crate::physics::engine_params(&boot().playback, car.clone());
        let torque_knots: Vec<(f32, f32)> = (0..16)
            .map(|k| (rad_s(value(&common, &format!("Tq_{k:02}_RPM_NGP"))), value(&common, &format!("Tq_{k:02}_NGP"))))
            .enumerate()
            .filter(|&(k, (_, y))| k == 0 || y > 0.0)
            .map(|(_, knot)| knot)
            .collect();
        eprintln!("{dir}: {params:?}");
        assert_eq!(params.torque_knots.len(), torque_knots.len(), "{params:?}");
        for (got, want) in params.torque_knots.iter().zip(&torque_knots) {
            assert!(close(got.0, want.0) && got.1 == want.1, "knot {got:?}, want {want:?}");
        }
        for (what, got, want) in [
            ("max_torque", params.max_torque, value(&options, "MaxTorque_NGP")),
            ("rev_limit", params.rev_limit, rad_s(value(&common, "RPMLimit"))),
            ("idle_speed", params.idle_speed, rad_s(value(&options, "IdleRPM_NGP"))),
            ("brake_coefficient", params.brake_coefficient, value(&options, "BrakeCoefficient_NGP") / 100.0),
            ("cylinder_volume", params.cylinder_volume, value(&common, "CylinderVolume_NGP")),
            ("inlet_area", params.inlet_area, value(&common, "InletPipeArea_NGP")),
            ("torque_cut", params.torque_cut, value(&common, "TorqueCut_NGP")),
            ("inertia", params.inertia, value(&common, "EngineInertia") + value(&common, "GearBoxInertiaIn")),
        ] {
            assert!(close(got, want), "{what}: {got}, want {want}");
        }
        assert_eq!(params.turbo, value(&common, "EngineType_NGP") as u32 & 1 != 0);

        // No model and `ngp` drive alike; a model set and taken off again leaves NGP's formula.
        let n = 2600;
        let ngp = idle_then_revs(&mut boot(), n);
        let mut live = boot();
        live.set_physics(crate::profile::Profile::NGP, car.clone()).unwrap();
        assert!(idle_then_revs(&mut live, n) == ngp, "--physics ngp differs from no model");
        let hash = ngp
            .iter()
            .flatten()
            .fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        eprintln!("NGP's drive: {n} answers, FNV-1a {hash:016x}");

        // The governor: each running step asks it once, with the step's inputs, and the drive takes its torque.
        let seen = Seen::default();
        let mut live = boot();
        let governor = Governor { idle: params.idle_speed, top: 0.6 * params.rev_limit, seen: seen.clone() };
        live.playback.runner.models.set_engine(Some(Box::new(governor)));
        let throttle = QuantizedControl { throttle: 255, ..QuantizedControl::default() };
        let mut answers = Vec::new();
        for k in 0..n {
            let control = if k < 2000 { [0; CONTROL_BYTES] } else { payload(&throttle.car_control(), 0) };
            answers.push(live.answer(&control).unwrap());
            assert!(!live.stopped, "the governed boot stopped at step {k}");
            let seen = seen.lock().unwrap();
            assert_eq!(seen.len(), k + 1, "the model's calls by step {k}");
            let torque = seen[k].1;
            let taken = crate::physics::ratio_ring_newest(&live.playback);
            let want = rbr_physics::engine_driveline::drive_step::ratio_input(f64::from(torque));
            assert_eq!(taken.to_bits(), want.to_bits(), "step {k}: the drive took {taken} for {torque} N·m");
        }
        live.playback.runner.models.set_engine(None);
        let seen = seen.lock().unwrap();
        let temperatures: std::collections::BTreeSet<u32> =
            seen.iter().map(|(i, _)| i.engine_temperature.to_bits()).collect();
        for (k, (input, _)) in seen.iter().enumerate() {
            assert!(close(input.dt, 1.0 / 720.0), "step {k}: dt {}", input.dt);
            assert!((90_000.0..110_000.0).contains(&input.pressure), "step {k}: {input:?}");
            assert!((270.0..310.0).contains(&input.temperature), "step {k}: {input:?}");
            assert!((270.0..450.0).contains(&input.engine_temperature), "step {k}: {input:?}");
            assert!(input.damage == 1.0 && !input.stalled && !input.shift_cut, "step {k}: {input:?}");
            assert!(input.friction.is_finite() && input.friction >= 0.0, "step {k}: {input:?}");
            let pedal = if k < 2000 { input.throttle < 0.2 } else { k < 2100 || input.throttle > 0.9 };
            assert!(pedal, "step {k}: throttle {}", input.throttle);
            if k > 0 {
                let hud = engine_speed(&answers[k - 1]);
                let near = (input.speed - hud).abs() < 0.02 * hud.abs().max(10.0);
                assert!(near, "step {k}: the model's speed {}, the HUD's {hud}", input.speed);
            }
        }
        let (first, last) = (seen[0].0, seen[n - 1].0);
        eprintln!(
            "first {first:?}\nlast {last:?}\n{} engine temperatures; idle {} rad/s, top {} rad/s",
            temperatures.len(),
            engine_speed(&answers[1999]),
            engine_speed(&answers[n - 1])
        );
        assert!(temperatures.len() > 1, "the engine temperature never moved");
        let idle = engine_speed(&answers[1999]);
        assert!((idle - params.idle_speed).abs() < 0.1 * params.idle_speed, "governed idle at {idle} rad/s");
        let top = engine_speed(&answers[n - 1]);
        assert!((top - 0.6 * params.rev_limit).abs() < 0.1 * params.rev_limit, "governed top at {top} rad/s");
    });
}

/// A model of fixed telemetry, for the sound's turbo words: the governor's torque, its turbo in anti-lag.
struct Turbo(Governor);

impl rbr_engine::Model for Turbo {
    fn torque(&mut self, input: &rbr_engine::Inputs) -> f32 {
        self.0.torque(input)
    }

    fn restart(&mut self) {}

    fn telemetry(&self) -> rbr_engine::Telemetry {
        rbr_engine::Telemetry {
            boost_pressure: 2.2e5,
            air_pressure: 1e5,
            turbo_speed: 12_000.0,
            blow_off: 0.25,
            cut: 1.0,
            anti_lag: true,
            ..rbr_engine::Telemetry::default()
        }
    }
}

/// SND1's engine words: with no model (NGP's physics) every one is the engine state's own, as before the model's
/// hook; with a model set, the turbo words are its telemetry (`picture::model_turbo`) and the rest still the state's.
#[test]
fn snd1_s_turbo_words_follow_a_model_and_are_the_engine_s_without_one() {
    use rbr_recording::sound::Sound;
    quick_race(|data, stage, race| {
        let boot = || Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), false).unwrap();
        let throttle = QuantizedControl { throttle: 255, ..QuantizedControl::default() };
        let drive = |live: &mut Live, check: &dyn Fn(Sound, Sound)| {
            for k in 0..2600 {
                let control = if k < 2000 { [0; CONTROL_BYTES] } else { payload(&throttle.car_control(), 0) };
                let answer = live.answer(&control).unwrap();
                assert!(!live.stopped, "the boot stopped at step {k}");
                if u32::from_le_bytes(answer[12..16].try_into().unwrap()) == 0 {
                    continue;
                }
                let (_, rest) = answer.split_at(FRAME_BYTES + HUD2_BYTES + DMG1_BYTES);
                let records = records::read_records(&mut &rest[..]).unwrap();
                let (_, snd) = records.iter().find(|(tag, _)| *tag == rbr_recording::sound::SND1).unwrap();
                let state = rbr_physics::step::read::sound_record(
                    &live.playback.runner,
                    ([[0; rbr_recording::sound::DAMPER_WORDS]; 4], [0.0; 4]),
                );
                check(Sound::from_bytes(snd).unwrap(), state);
            }
        };
        let mut live = boot();
        drive(&mut live, &|sent, state| assert_eq!(sent.engine, state.engine));
        let car = crate::race::engine_car(&crate::args::Args::default(), Some(&race), race.car);
        let mut live = boot();
        live.set_physics(crate::profile::Profile::NGP, car.clone()).unwrap();
        drive(&mut live, &|sent, state| assert_eq!(sent.engine, state.engine));

        let params = crate::physics::engine_params(&boot().playback, car);
        let governor = Governor { idle: params.idle_speed, top: 0.6 * params.rev_limit, seen: Seen::default() };
        let model = rbr_engine::Model::telemetry(&Turbo(Governor { seen: Seen::default(), ..governor }));
        let mut live = boot();
        live.playback.runner.models.set_engine(Some(Box::new(Turbo(governor))));
        drive(&mut live, &|sent, mut state| {
            super::picture::model_turbo(&mut state, &model);
            assert_eq!(sent.engine, state.engine);
        });
        live.playback.runner.models.set_engine(None);
    });
}

/// ReRBR experimental physics' engine (`--physics experimental-engine`, its realistic engine model) on the boot's car: it idles
/// near `IdleRPM_NGP` in neutral, revs to the limiter on full throttle in neutral, and launches the car in first.
#[test]
fn the_experimental_physics_idles_revs_to_the_limiter_and_launches() {
    quick_race(|data, stage, race| {
        let boot = || Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), false).unwrap();
        let car = crate::race::engine_car(&crate::args::Args::default(), Some(&race), race.car);
        let params = crate::physics::engine_params(&boot().playback, car.clone());
        let mut live = boot();
        live.set_physics(crate::profile::Profile::EXPERIMENTAL_ENGINE, car).unwrap();
        let speeds: Vec<f32> = idle_then_revs(&mut live, 3500).iter().map(|a| engine_speed(a)).collect();
        let idle = speeds[1999];
        let top = speeds[2000..].iter().copied().fold(0.0, f32::max);
        eprintln!(
            "realistic: idle {idle} rad/s (IdleRPM {}), top {top} rad/s (limit {})",
            params.idle_speed, params.rev_limit
        );
        assert!((idle - params.idle_speed).abs() < 0.15 * params.idle_speed, "idle at {idle} rad/s");
        assert!(top > 0.9 * params.rev_limit && top < 1.05 * params.rev_limit, "full throttle up to {top} rad/s");

        // The autopilot's way off the line: full throttle in neutral, a shift-up pulse into first, then full
        // throttle (shifting at idle stalls NGP's engines).
        live.restart();
        let go = QuantizedControl { throttle: 255, ..QuantizedControl::default() };
        let first = QuantizedControl { flags: 0x01, ..go };
        let mut held = [0.0; 3];
        for k in 0..4500 {
            let control = match k {
                0..2000 => [0; CONTROL_BYTES],
                2500 => payload(&first.car_control(), 0),
                _ => payload(&go.car_control(), 0),
            };
            let answer = live.answer(&control).unwrap();
            assert!(!live.stopped, "the realistic boot stopped at step {k}");
            let pose = pose::car_pose(&answer[HEADER_BYTES + CONTROL_BYTES..]).unwrap();
            match k {
                1999 => held = pose.position,
                4499 => {
                    let moved = (0..3).map(|i| (pose.position[i] - held[i]).powi(2)).sum::<f32>().sqrt();
                    eprintln!("realistic: the car moved {moved} m in 2.8 s from the shift into first");
                    assert!(moved > 3.0, "the car moved {moved} m under throttle");
                }
                _ => {}
            }
        }
    });
}

/// Each ReRBR profile's version is pinned to a drive: the same fixed inputs (idle, throttle in neutral, first gear,
/// full throttle, steering, braking) on the boot's stage and car, every step's car pose, wheel poses and HUD speeds hashed (the raw records hold pointers and stale stack) (FNV-1a 64). A change
/// that moves the car differently under a profile changes its hash, and this fails until the profile's version is
/// raised in `crates/rbr-recording/src/physics.rs` and the new hash is pinned in `PINNED`. NGP is the physics gate's.
/// The models' f32/f64 transcendentals may differ between platforms, so the hashes are pinned for x86_64 only: on
/// other targets the drive runs twice (determinism) and prints its hash without asserting it.
#[test]
fn each_rerbr_profile_s_version_is_pinned_to_its_drive() {
    /// `(profile, version, hash of the drive's answers)`.
    const PINNED: [(&str, &str, u64); 6] = [
        ("experimental", "0.3.3", 0x0b0ac80d70144c3a),
        ("experimental-engine", "0.2.1", 0x73ee70d7ea83e8ce),
        ("ngp-brush", "0.1.2", 0x48050103100dc2fa),
        ("ngp-path", "0.2.0", 0xf942aefa6cff7a5f),
        ("experimental-path-full", "0.1.3", 0x360a3f417f8155c0),
        ("ngp-path-full", "0.1.0", 0x57ec43255e1448d9),
    ];
    fn fnv1a(hash: u64, bytes: &[u8]) -> u64 {
        bytes.iter().fold(hash, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
    }
    quick_race(|data, stage, race| {
        let drive_on_this_thread = |profile: crate::profile::Profile| {
            let mut live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), false).unwrap();
            let car = crate::race::engine_car(&crate::args::Args::default(), Some(&race), race.car);
            live.set_physics(profile, car).unwrap();
            let go = QuantizedControl { throttle: 255, ..QuantizedControl::default() };
            let first = QuantizedControl { flags: 0x01, ..go };
            let mut hash = 0xcbf2_9ce4_8422_2325;
            for k in 0..4500 {
                let control = match k {
                    0..1000 => [0; CONTROL_BYTES],
                    1000..1500 => payload(&go.car_control(), 0),
                    1500 => payload(&first.car_control(), 0),
                    1501..2500 => payload(&go.car_control(), 0),
                    2500..3200 => payload(&QuantizedControl { steering: 60, ..go }.car_control(), 0),
                    3200..3800 => payload(&QuantizedControl { steering: -60, ..go }.car_control(), 0),
                    _ => payload(&QuantizedControl { brake: 255, ..QuantizedControl::default() }.car_control(), 0),
                };
                let answer = live.answer(&control).unwrap();
                let frame = &answer[HEADER_BYTES + CONTROL_BYTES..];
                let car = pose::car_pose(frame).unwrap();
                let wheels = (0..WHEELS).map(|w| pose::wheel_pose(&frame[CAR_BYTES + w * WHEEL_BYTES..]).unwrap());
                let hud = Hud::read(&mut &answer[FRAME_BYTES..]).unwrap();
                let words = car
                    .position
                    .into_iter()
                    .chain(car.orientation)
                    .chain(car.velocity)
                    .chain(wheels.flat_map(|w| w.orientation.into_iter().chain([w.roll, w.strut_travel])))
                    .chain([hud.speed, hud.gear as f32]);
                hash = words.fold(hash, |h, word| fnv1a(h, &word.to_bits().to_le_bytes()));
                assert!(!live.stopped, "{}: the drive stopped at step {k}", profile.name);
            }
            hash
        };
        // Each drive has a thread of its own: the models and caches live in thread-locals that carry a drive's end into
        // the next one's start.
        let drive = |profile| on_big_stack(|| drive_on_this_thread(profile)).unwrap();
        // `physical` steps no NGP car to pin: its drive is the stage closeness test's (`--ct-tests stage`).
        for profile in crate::profile::Profile::ALL.into_iter().filter(|p| !p.is_ngp() && !p.is_physical()) {
            let hash = drive(profile);
            assert_eq!(hash, drive(profile), "{}: the drive is not deterministic", profile.name);
            let version = rbr_recording::physics::PhysicsId::current(profile.name).unwrap().version;
            eprintln!("{} {version}: {hash:#018x}", profile.name);
            if cfg!(target_arch = "x86_64") {
                let (_, pinned_version, pinned) = *PINNED.iter().find(|(name, ..)| *name == profile.name).unwrap();
                assert_eq!(
                    version, pinned_version,
                    "{} is version {version}, pinned at {pinned_version}: pin the drive's hash {hash:#018x} for the new version",
                    profile.name
                );
                assert_eq!(
                    hash, pinned,
                    "{} moves the car differently: raise its version in crates/rbr-recording/src/physics.rs and pin \
                     the new hash {hash:#018x} here",
                    profile.name
                );
            }
        }
    });
}

/// The stage's water map (`notes/water.md`) reaches NGP's wheels under our tyre and nothing under NGP's: on track-21_O
/// (gravel; map 11's has no road) damp, whose wetness the map makes patchy, the ngp-brush drive with the map moves the
/// car differently from the one without, NGP's drive with the map as it does without, and each drive is deterministic.
#[test]
fn the_water_map_moves_the_car_under_our_tyre_alone() {
    let (Some(install), Some(patch), Some(ngp)) = (
        std::env::var_os("RBR_DATA").map(PathBuf::from),
        std::env::var_os("RBR_PATCH").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    let data = Data::new(install, Some(patch));
    let stage = stage_data(&data, "track-21_O", 5).unwrap();
    let weather = weather::quick_race(&Season::load(), 21, Preset::Good, Draws::default()).unwrap();
    let wet = boot::Race::quick_race(21, 5, 3, weather::Weather { wetness: 1, ..weather }, ngp);
    let drive_on_this_thread = |water_map: bool, profile: Option<crate::profile::Profile>| {
        let race = boot::Race { water_map, ..wet.clone() };
        let mut live = Live::boot(&data, "track-21_O", &race, &stage, MarkerSettings::default(), false).unwrap();
        if let Some(profile) = profile {
            let car = crate::race::engine_car(&crate::args::Args::default(), Some(&race), race.car);
            live.set_physics(profile, car).unwrap();
        }
        let go = QuantizedControl { throttle: 255, ..QuantizedControl::default() };
        let first = QuantizedControl { flags: 0x01, ..go };
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for k in 0..3500 {
            let control = match k {
                0..1000 => [0; CONTROL_BYTES],
                1000..1500 => payload(&go.car_control(), 0),
                1500 => payload(&first.car_control(), 0),
                _ => payload(&go.car_control(), 0),
            };
            let answer = live.answer(&control).unwrap();
            let car = pose::car_pose(&answer[HEADER_BYTES + CONTROL_BYTES..]).unwrap();
            let bytes = car.position.into_iter().chain(car.velocity).flat_map(|w| w.to_bits().to_le_bytes());
            hash = bytes.fold(hash, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        }
        hash
    };
    let drive = |water_map, profile| on_big_stack(|| drive_on_this_thread(water_map, profile)).unwrap();
    let brush = Some(crate::profile::Profile::NGP_BRUSH);
    let with = drive(true, brush);
    assert_eq!(with, drive(true, brush), "the drive on the map is not deterministic");
    assert_ne!(with, drive(false, brush), "the map changed nothing under our tyre");
    assert_eq!(drive(true, None), drive(false, None), "the map changed NGP's drive");
}

/// `--telemetry-udp`: an autopilot drive's packets on a local socket, one per driving frame, carry the frame records'
/// gear, engine speed, race clock and car position, and count the driving steps. The speed is the driven wheels', in
/// km/h: with the autopilot's wheelspin it runs above the car's, and at the median near it.
#[test]
fn telemetry_packets_follow_the_frames_they_are_sent_after() {
    use rbr_recording::hud::Hud;
    quick_race(|data, stage, race| {
        let mut live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), false).unwrap();
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        live.set_telemetry(Telemetry::open(socket.local_addr().unwrap()).unwrap());
        let mut pilot = crate::autopilot::Pilot::new("autopilot", stage, &live).unwrap();
        let neutral = payload(&QuantizedControl::default().car_control(), 0);
        let (mut last, mut bytes, mut ratios) = (None::<Vec<u8>>, [0; 1024], Vec::new());
        let f32_at = |b: &[u8], at: usize| f32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        let u32_at = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        for frame in 0..12_000 {
            let control = pilot.payload(&live, last.as_deref()).unwrap_or(neutral);
            let answer = live.answer(&control).unwrap();
            assert!(!live.stopped(), "the drive stopped");
            let n = socket.recv(&mut bytes).unwrap();
            assert_eq!(n, 664, "frame {frame}: the packet's length");
            let packet = &bytes[..n];
            assert_eq!(u32_at(packet, 0), frame + 1, "frame {frame}: the step count");
            let car = pose::car_pose(&answer[HEADER_BYTES + CONTROL_BYTES..][..CAR_BYTES]).unwrap();
            let hud = Hud::read(&mut &answer[FRAME_BYTES..]).unwrap();
            assert_eq!([64, 68, 72].map(|at| f32_at(packet, at)), car.position, "frame {frame}: the position");
            assert_eq!(u32_at(packet, 44), hud.gear, "frame {frame}: the gear");
            assert_eq!(f32_at(packet, 136), hud.engine_speed * telemetry::RPM, "frame {frame}: the rpm");
            assert_eq!(f32_at(packet, 12), hud.race.unwrap().time, "frame {frame}: the race time");
            let kmh = hud.speed * 3.6;
            if kmh > 30.0 {
                ratios.push(f32_at(packet, 60) / kmh);
            }
            last = Some(answer);
        }
        ratios.sort_by(f32::total_cmp);
        let median = ratios.get(ratios.len() / 2).copied().unwrap_or(0.0);
        eprintln!("{} frames above 30 km/h, the wheels' speed over the car's {median:.3} at the median", ratios.len());
        assert!(ratios.len() > 1000 && (0.95..1.3).contains(&median), "{} frames, median {median}", ratios.len());
        // A restart counts from the stage's start again.
        live.restart();
        live.answer(&neutral).unwrap();
        socket.recv(&mut bytes).unwrap();
        assert_eq!(u32_at(&bytes, 0), 1, "the step count after a restart");
    });
}

/// Contract item 1: the typed pose reads equal the frame-bytes parse at every frame of a booted drive (the
/// autopilot's own Sense reads them now). Bit for bit, in the bits.
#[test]
fn typed_pose_reads_match_the_frame_bytes_parse_at_every_frame() {
    quick_race(|data, stage, race| {
        let mut live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), false).unwrap();
        let mut pilot = crate::autopilot::Pilot::new("autopilot", stage, &live).unwrap();
        let neutral = payload(&QuantizedControl::default().car_control(), 0);
        let mut last = None;
        let mut frames = 0;
        for _ in 0..1500 {
            let control = pilot.payload(&live, last.as_deref()).unwrap_or(neutral);
            let answer = live.answer(&control).unwrap();
            assert!(!live.stopped(), "the drive stopped");
            let runner = live.runner();
            let body = &answer[HEADER_BYTES + CONTROL_BYTES..FRAME_BYTES];
            let parsed = pose::car_pose(&body[..CAR_BYTES]).unwrap();
            let typed = rbr_physics::step::read::car_pose(runner);
            let bits = |p: &rbr_recording::pose::CarPose| {
                p.position.iter().chain(&p.orientation).chain(&p.velocity).map(|v| v.to_bits()).collect::<Vec<_>>()
            };
            assert_eq!(bits(&typed), bits(&parsed), "car pose at frame {frames}");
            let parsed_wheels: Vec<_> =
                (0..WHEELS).map(|w| pose::wheel_pose(&body[CAR_BYTES + w * WHEEL_BYTES..]).unwrap()).collect();
            let typed_wheels = rbr_physics::step::read::wheel_poses(runner);
            for k in 0..WHEELS {
                let (a, b) = (&typed_wheels[k], &parsed_wheels[k]);
                assert_eq!(
                    a.anchor.map(f32::to_bits),
                    b.anchor.map(f32::to_bits),
                    "wheel {k} anchor at frame {frames}"
                );
                assert_eq!(
                    a.orientation.map(f32::to_bits),
                    b.orientation.map(f32::to_bits),
                    "wheel {k} orientation at frame {frames}"
                );
                assert_eq!(a.axle.map(f32::to_bits), b.axle.map(f32::to_bits), "wheel {k} axle at frame {frames}");
                assert_eq!(a.roll.to_bits(), b.roll.to_bits(), "wheel {k} roll at frame {frames}");
                assert_eq!(a.strut_travel.to_bits(), b.strut_travel.to_bits(), "wheel {k} travel at frame {frames}");
            }
            frames += 1;
            last = Some(answer);
        }
        assert_eq!(frames, 1500);
    });
}

/// The SND1/FMB1 records and the particle payloads answer from the held state (the drive, engine and tyres
/// are no longer lowered): at every frame they equal what they read after an explicit lower of the
/// not-yet-retired subsystems, taken here after `runner.image()`.
#[test]
fn presentation_records_match_the_lowered_image_at_every_frame() {
    quick_race(|data, stage, race| {
        let mut live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), false).unwrap();
        let mut pilot = crate::autopilot::Pilot::new("autopilot", stage, &live).unwrap();
        let neutral = payload(&QuantizedControl::default().car_control(), 0);
        let dampers = ([[0; rbr_recording::sound::DAMPER_WORDS]; 4], [0.0; 4]);
        let (mut exhaust_frames, mut noise_frames) = (0, 0);
        let mut last = None;
        for frame in 0..800 {
            let control = pilot.payload(&live, last.as_deref()).unwrap_or(neutral);
            let answer = live.answer(&control).unwrap();
            assert!(!live.stopped(), "the drive stopped at frame {frame}");
            let runner = live.runner();
            let sound = rbr_physics::step::read::sound_record(runner, dampers);
            let fmod = rbr_physics::step::read::fmod_block(runner);
            let parts = rbr_physics::step::read::particle_state(runner);
            exhaust_frames += usize::from(parts.iter().any(|(kind, _)| *kind == rbr_recording::particles::EXHAUST));
            noise_frames += usize::from(parts.iter().any(|(kind, _)| *kind == rbr_recording::particles::ENGINE_NOISE));
            runner.image();
            assert_eq!(sound, rbr_physics::step::read::sound_record(runner, dampers), "sound at frame {frame}");
            assert_eq!(fmod, rbr_physics::step::read::fmod_block(runner), "fmod at frame {frame}");
            assert_eq!(parts, rbr_physics::step::read::particle_state(runner), "particles at frame {frame}");
            last = Some(answer);
        }
        assert!(exhaust_frames > 0 && noise_frames > 0, "exhaust {exhaust_frames}, noise {noise_frames}");
    });
}

/// Contract item 2: the ground query hits where the wheel probe's centre ray hit, over a booted drive's wheel
/// probes. The probe's centre block (wheel `+0xc20`, its record at `+0x10`) is compared where it holds a hit;
/// the centre ray's start and end are its held copies (`+0xdb0`/`+0xdc0`). On this drive the query agrees at
/// every probe hit (point, tags and blend).
#[test]
fn the_ground_query_hits_where_the_wheel_probe_hit() {
    use rerbr_car_contract::WorldQuery;
    quick_race(|data, stage, race| {
        let mut live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), false).unwrap();
        let mut pilot = crate::autopilot::Pilot::new("autopilot", stage, &live).unwrap();
        let neutral = payload(&QuantizedControl::default().car_control(), 0);
        let mut last = None;
        let (mut probe_hits, mut agreed, mut disagreed) = (0usize, 0usize, 0usize);
        for _ in 0..800 {
            let control = pilot.payload(&live, last.as_deref()).unwrap_or(neutral);
            let answer = live.answer(&control).unwrap();
            assert!(!live.stopped(), "the drive stopped");
            let runner = live.runner();
            let car = runner.car();
            let world = rbr_physics::step::read::StageWorld::new(runner);
            for k in 0..4u32 {
                // The wheel slots are the entities' words (retired): the held table's.
                let wheel = runner
                    .with_held(|held| {
                        held.and_then(|t| t.entities.read(rbr_physics::car_body::layout::wheel_list_at(car, k)))
                    })
                    .expect("the car's wheel slots are held");
                // The centre block is a typed wheel word (a step no longer lowers it).
                let block = runner.with_held(|held| {
                    use rbr_physics::wheel::layout::slot;
                    held.and_then(|t| t.car.wheels.read(wheel, slot::ray_centre))
                });
                let Some(block) = block.filter(|block| wheel != 0 && block[0] != 0) else { continue };
                probe_hits += 1;
                // The probe's ray copies are typed wheel words (a step no longer lowers them).
                let copies = runner.with_held(|held| {
                    use rbr_physics::wheel::layout::slot;
                    held.and_then(|t| {
                        Some((
                            t.car.wheels.read(wheel, slot::centre_ray_start)?,
                            t.car.wheels.read(wheel, slot::centre_ray_end)?,
                        ))
                    })
                });
                let Some((from_v, to_v)) = copies else { continue };
                let from = [from_v.x, from_v.y, from_v.z];
                let to = [to_v.x, to_v.y, to_v.z];
                let delta = std::array::from_fn(|i| to[i] - from[i]);
                let len = delta.iter().map(|v| v * v).sum::<f32>().sqrt();
                if len.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
                    continue;
                }
                let dir = delta.map(|v| v / len);
                let hit = world.ground(from, dir, len);
                let point = [4, 5, 6].map(|i| f32::from_bits(block[i]));
                let tags = [block[14], block[15]];
                let weight = f32::from_bits(block[13]);
                let remapped = [tags[0], if tags[1] == 254 { tags[0] } else { tags[1] }];
                let same = hit.is_some_and(|h| {
                    h.point.iter().zip(point).all(|(a, b)| (a - b).abs() < 1e-3)
                        && h.surface_tags == remapped
                        && (h.surface_blend - weight).abs() < 1e-6
                });
                if same {
                    agreed += 1;
                } else {
                    disagreed += 1;
                }
            }
            last = Some(answer);
        }
        eprintln!(
            "ground vs probe centre hits: {agree} agreed, {disagree} disagreed of {hits} probe hits",
            agree = agreed,
            disagree = disagreed,
            hits = probe_hits
        );
        assert!(probe_hits > 1000, "too few probe hits: {probe_hits}");
        assert_eq!(agreed, probe_hits, "{disagreed} of {probe_hits} probe hits differ from the ground query");
    });
}

/// The brake-wall query (`WorldQuery::brake_wall`) finds the stage's wall: walking out from the start along eight
/// headings, each reaches a segment of the wall, whose normal is a unit vector pointing back toward the start, and the
/// query writes nothing (asking again gives the same hit; the start itself is inside the stage, no wall there).
#[test]
fn the_brake_wall_query_finds_the_stage_s_wall() {
    use rerbr_car_contract::WorldQuery;
    quick_race(|data, stage, race| {
        let live = Live::boot(data, "track-11_O", &race, stage, MarkerSettings::default(), false).unwrap();
        let world = rbr_physics::step::read::StageWorld::new(live.runner());
        let boot = rbr_physics::step::read::car_pose(live.runner());
        let start = [boot.position[0], boot.position[1]];
        assert_eq!(world.brake_wall(start), None, "the start is inside the stage");
        let mut found = 0;
        for k in 0..8 {
            let angle = k as f32 * std::f32::consts::FRAC_PI_4;
            let dir = [angle.cos(), angle.sin()];
            let hit = (1..4000).map(|i| i as f32 * 2.0).find_map(|d| {
                let at = [start[0] + dir[0] * d, start[1] + dir[1] * d];
                world.brake_wall(at).map(|hit| (at, hit))
            });
            let Some((at, hit)) = hit else { continue };
            found += 1;
            let length = (hit.normal[0] * hit.normal[0] + hit.normal[1] * hit.normal[1]).sqrt();
            assert!((length - 1.0).abs() < 1e-3, "heading {k}: normal {:?}", hit.normal);
            assert_eq!(world.brake_wall(at), Some(hit), "heading {k}: the query writes nothing");
            assert!(hit.clamp_limit.is_finite() && hit.clamp_scale.is_finite());
            eprintln!("heading {k}: wall at {at:?}: {hit:?}");
        }
        assert!(found >= 6, "the wall found along {found} of 8 headings");
    });
}

/// One ground ray (`from`, unit `dir`, `len`) for the queries below.
type GroundRay = ([f32; 3], [f32; 3], f32);

/// Boots `map` (untracked allocator, as `Live::boot` runs it), drives the start straight on a fixed schedule and
/// collects the wheel probes' centre rays and a column of rays around the car (down at offsets, sideways, up, far
/// and short), so the queries below run over hits and misses on a real stage. The boot and drive are the same
/// schedule the NGP-car test below steps, so the rays are fixed for a stage.
fn ground_drive(
    data: &Data,
    ngp: &std::path::Path,
    map: u32,
    preset: Preset,
) -> (rbr_physics::step::runner::Playback, Vec<GroundRay>) {
    let season = Season::load();
    let weather = weather::quick_race(&season, map, preset, Draws::default()).unwrap();
    let name = weather.stage();
    let race = boot::Race::quick_race(map, 5, boot::default_tyre(boot::surface(map)), weather, ngp.to_path_buf());
    let stage = stage_data(data, &name, race.car).unwrap();
    let (playback, _) = crate::physics::boot_playback(data, &stage, &name, &race, false).unwrap();
    let mut rays = Vec::new();
    for step in 0..1600u32 {
        let q = QuantizedControl {
            throttle: 255,
            handbrake: if step < 100 { 255 } else { 0 },
            ..QuantizedControl::default()
        };
        let mut control = q.car_control();
        if step == 100 {
            // Select first gear, as the NGP-car test does.
            control.flags = 0x04;
            control.gear = Some(1);
        }
        let bytes = payload(&control, 0);
        playback.step(Some(&bytes), 1);
        if step < 200 || step % 10 != 0 {
            continue;
        }
        let car = playback.runner.car();
        // The car's position and wheel slots are the entities' words (retired): the held table's.
        let pos = rbr_physics::step::read::car_pose(&playback.runner).position;
        for k in 0..4u32 {
            let wheel = playback
                .runner
                .with_held(|held| {
                    held.and_then(|t| t.entities.read(rbr_physics::car_body::layout::wheel_list_at(car, k)))
                })
                .expect("the car's wheel slots are held");
            // The centre ray block is a typed wheel word (a step no longer lowers it): its hit word gates the ray.
            let centre_hit = playback.runner.with_held(|held| {
                use rbr_physics::wheel::layout::slot;
                held.and_then(|t| t.car.wheels.read(wheel, slot::ray_centre)).map(|block| block[0])
            });
            if wheel == 0 || centre_hit.unwrap_or(0) == 0 {
                continue;
            }
            // The probe's ray copies are typed wheel words (a step no longer lowers them).
            let copies = playback.runner.with_held(|held| {
                use rbr_physics::wheel::layout::slot;
                held.and_then(|t| {
                    Some((
                        t.car.wheels.read(wheel, slot::centre_ray_start)?,
                        t.car.wheels.read(wheel, slot::centre_ray_end)?,
                    ))
                })
            });
            let (from_v, to_v) = match copies {
                Some((from, to)) => (from, to),
                None => continue,
            };
            let from = [from_v.x, from_v.y, from_v.z];
            let to = [to_v.x, to_v.y, to_v.z];
            let delta = std::array::from_fn(|i| to[i] - from[i]);
            let len = delta.iter().map(|v| v * v).sum::<f32>().sqrt();
            if len > 0.0 && delta.iter().all(|v| v.is_finite()) {
                rays.push((from, delta.map(|v| v / len), len));
            }
        }
        let at = |o: [f32; 3]| std::array::from_fn(|i| pos[i] + o[i]);
        for off in
            [[0.0, 0.0, 3.0], [5.0, 0.0, 3.0], [-5.0, 0.0, 3.0], [0.0, 5.0, 3.0], [0.0, -5.0, 3.0], [5.0, 5.0, 3.0]]
        {
            rays.push((at(off), [0.0, 0.0, -1.0], 8.0));
        }
        rays.push((at([0.0, 0.0, 1.0]), [1.0, 0.0, 0.0], 20.0));
        rays.push((at([0.0, 0.0, 1.0]), [0.0, -1.0, 0.0], 20.0));
        rays.push((at([0.0, 0.0, 0.0]), [0.0, 0.0, 1.0], 5.0));
        rays.push((at([0.0, 0.0, 50.0]), [0.0, 0.0, -1.0], 2.0));
        rays.push((at([0.0, 0.0, 100.0]), [0.0, 0.0, -1.0], 500.0));
        rays.push((at([0.0, 0.0, 3.0]), [0.0, 0.0, -1.0], 0.001));
    }
    (playback, rays)
}

/// FNV-1a over the bits of one ground result and the surface reads below.
fn ground_hash(
    world: &rbr_physics::step::read::StageWorld,
    rays: &[GroundRay],
    dump: Option<&std::path::Path>,
) -> (u64, usize, usize, Vec<String>) {
    use rerbr_car_contract::WorldQuery;
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |v: u64| h = (h ^ v).wrapping_mul(0x0000_0100_0000_01b3);
    let (mut hits, mut misses) = (0usize, 0usize);
    let mut lines = Vec::new();
    for (from, dir, len) in rays {
        match world.ground(*from, *dir, *len) {
            Some(hit) => {
                hits += 1;
                mix(1);
                for v in hit
                    .point
                    .iter()
                    .chain(hit.normal.iter())
                    .chain([hit.surface_blend, hit.wetness, hit.soil_depth].iter())
                {
                    mix(u64::from(v.to_bits()));
                }
                for t in hit.surface_tags {
                    mix(u64::from(t));
                }
                lines.push(format!(
                    "hit p={:08x?} n={:08x?} tags={:?} blend={:08x} wet={:08x} soil={:08x}",
                    hit.point.map(f32::to_bits),
                    hit.normal.map(f32::to_bits),
                    hit.surface_tags,
                    hit.surface_blend.to_bits(),
                    hit.wetness.to_bits(),
                    hit.soil_depth.to_bits()
                ));
            }
            None => {
                misses += 1;
                mix(0);
                lines.push("miss".to_string());
            }
        }
    }
    for tag in (0..256u32).chain([256, 300, 1000]) {
        let s = world.surface(tag);
        mix(u64::from(tag));
        mix(u64::from(s.class));
        mix(u64::from(s.friction_static.to_bits()));
        mix(u64::from(s.friction_kinetic.to_bits()));
        mix(u64::from(s.wetness.to_bits()));
        lines.push(format!(
            "surface {tag} class={} static={:08x} kinetic={:08x} wet={:08x}",
            s.class,
            s.friction_static.to_bits(),
            s.friction_kinetic.to_bits(),
            s.wetness.to_bits()
        ));
    }
    if let Some(path) = dump {
        std::fs::write(path, lines.join("\n")).unwrap();
    }
    (h, hits, misses, lines)
}

/// The stage queries behind `WorldQuery` (`StageWorld::ground`/`surface`), bit-identical on a tarmac stage
/// (track-11) and a gravel stage (track-54): the FNV hashes of every result's bits over the rays `ground_drive`
/// collects (wheel probes and a column around the car: hits off the road and over the stage's meshes, upward and
/// short misses) and of the surface read of every tag. The hashes are the values the pre-optimisation
/// implementation (a fresh image clone and a re-zeroed scratch per call) gave; the query context must not change
/// one bit. Skipped when the data env is unset. `RBR_GROUND_DUMP=<path>` writes one line per result under it.
#[test]
fn ground_and_surface_queries_are_bit_identical() {
    let (Some(install), Some(patch), Some(ngp)) = (
        std::env::var_os("RBR_DATA").map(PathBuf::from),
        std::env::var_os("RBR_PATCH").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    on_big_stack(move || {
        let data = Data::new(install, Some(patch));
        let dump = std::env::var_os("RBR_GROUND_DUMP").map(PathBuf::from);
        for (map, preset, expected) in
            [(11u32, Preset::Good, 0xec38_3694_e77f_7795u64), (54u32, Preset::Bad, 0xf263_cfa2_a0e9_929du64)]
        {
            let (playback, rays) = ground_drive(&data, &ngp, map, preset);
            let world = rbr_physics::step::read::StageWorld::new(&playback.runner);
            let path = dump.as_ref().map(|p| p.with_extension(format!("track-{map}.txt")));
            let (hash, hits, misses, _) = ground_hash(&world, &rays, path.as_deref());
            eprintln!("track-{map}: {} rays, {hits} hits, {misses} misses, hash {hash:#018x}", rays.len());
            assert!(rays.len() > 500, "too few rays on track-{map}: {}", rays.len());
            assert!(hits > 200 && misses > 50, "track-{map}: {hits} hits, {misses} misses");
            assert_eq!(hash, expected, "track-{map} ground/surface results changed");
        }
    })
    .unwrap();
}

/// The per-call cost of `StageWorld`'s ground and surface queries on a booted stage (tarmac track-11, gravel
/// track-54), with the image clone's cost beside it: the same rays `ground_drive` collects, queried again and
/// again on the resting drive. Prints µs per call and the cost per simulated second at four wheels and 720 steps
/// a second. Ignored: a timing, run with `--ignored --nocapture`.
#[test]
#[ignore = "timing: boots a stage and queries it repeatedly"]
fn ground_query_cost() {
    let (Some(install), Some(patch), Some(ngp)) = (
        std::env::var_os("RBR_DATA").map(PathBuf::from),
        std::env::var_os("RBR_PATCH").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    on_big_stack(move || {
        use rerbr_car_contract::WorldQuery;
        use std::time::Instant;
        let data = Data::new(install, Some(patch));
        for (map, preset) in [(11u32, Preset::Good), (54u32, Preset::Bad)] {
            let (playback, rays) = ground_drive(&data, &ngp, map, preset);
            let world = rbr_physics::step::read::StageWorld::new(&playback.runner);
            let mut sink = 0.0f32;
            fn timed(map: u32, label: &str, per_pass: usize, passes: usize, mut f: impl FnMut()) {
                f();
                let t = Instant::now();
                for _ in 0..passes {
                    f();
                }
                let us = t.elapsed().as_secs_f64() * 1e6 / (per_pass * passes) as f64;
                eprintln!(
                    "track-{map} {label}: {us:.3} us/call, {:.2} ms per simulated second (4 wheels x 720 Hz)",
                    us * 4.0 * 720.0 / 1000.0
                );
            }
            timed(map, "ground", rays.len(), 20, || {
                for (from, dir, len) in &rays {
                    if let Some(h) = world.ground(*from, *dir, *len) {
                        sink += h.point[0] + h.wetness;
                    }
                }
            });
            timed(map, "surface", 256, 20, || {
                for tag in 0..256u32 {
                    sink += world.surface(tag).friction_static;
                }
            });
            timed(map, "image clone", 1, 100_000, || {
                std::hint::black_box(playback.runner.unheld_image().clone());
            });
            timed(map, "world context", 1, 100_000, || {
                std::hint::black_box(rbr_physics::step::read::StageWorld::new(&playback.runner));
            });
            eprintln!("track-{map}: {} rays, sink {sink}", rays.len());
        }
    })
    .unwrap();
}

/// A world that answers nothing: NGP's car ignores its world, which is the point.
struct NoWorld;
impl rerbr_car_contract::WorldQuery for NoWorld {
    fn ground(&self, _from: [f32; 3], _dir: [f32; 3], _len: f32) -> Option<rerbr_car_contract::GroundHit> {
        None
    }
    fn surface(&self, _tag: u32) -> rerbr_car_contract::SurfaceRead {
        rerbr_car_contract::SurfaceRead { class: 0, friction_static: 0.0, friction_kinetic: 0.0, wetness: 0.0 }
    }
}

/// A prior pad manoeuvre must leave neither engine nor contact patch state in the next one.
#[test]
fn the_ngp_car_reset_repeats_a_fresh_experimental_drive() {
    use rerbr_car_contract::CarPhysics;
    quick_race(|data, stage, race| {
        let engine = crate::race::engine_car(&crate::args::Args::default(), Some(&race), race.car);
        for name in ["ngp-brush", "experimental"] {
            let (playback, _) = crate::physics::boot_playback(data, stage, "track-11_O", &race, false).unwrap();
            crate::physics::fit_physics(&playback, crate::profile::Profile::named(name).unwrap(), &engine).unwrap();
            let mut car = crate::physics::ngp_car::NgpCar::new(playback, 0);
            let start = car.snapshot();
            let drive = |car: &mut crate::physics::ngp_car::NgpCar| {
                let mut world = NoWorld;
                for i in 0..1600 {
                    let mut control = QuantizedControl {
                        throttle: 255,
                        steering: if i >= 1100 { 65 } else { 0 },
                        ..Default::default()
                    }
                    .car_control();
                    if i == 100 {
                        control.flags = 0x04;
                        control.gear = Some(1);
                    }
                    car.step(car.dt(), &control, &mut world);
                }
                rbr_physics::step::read::frame_bytes(car.runner())
            };
            let first = drive(&mut car);
            assert!(car.wheels().iter().any(|w| w.on_ground));
            car.reset(&start);
            assert!(first == drive(&mut car), "{name} changed after reset");
        }
    });
}

/// Contract item 4: NGP's car behind `CarPhysics` steps bit-identically to the direct `Playback` path (identical
/// frame bytes every step), refuses a foreign `dt` and an unimplemented `place`.
#[test]
fn the_ngp_car_wrapper_steps_identically_to_the_direct_path() {
    use rerbr_car_contract::CarPhysics;
    quick_race(|data, stage, race| {
        let control_at = |step: u32| {
            let q = match step {
                0..100 => QuantizedControl { throttle: 255, handbrake: 255, ..QuantizedControl::default() },
                100..900 => QuantizedControl { throttle: 255, ..QuantizedControl::default() },
                900 => QuantizedControl { flags: 0x01, throttle: 255, ..QuantizedControl::default() },
                901..1300 => QuantizedControl { throttle: 255, ..QuantizedControl::default() },
                1300..1500 => QuantizedControl { throttle: 255, steering: 80, ..QuantizedControl::default() },
                _ => QuantizedControl { brake: 255, ..QuantizedControl::default() },
            };
            let mut control = q.car_control();
            if step == 100 {
                // Select first gear: a raw payload alone leaves the box in neutral.
                control.flags = 0x04;
                control.gear = Some(1);
            }
            control
        };
        let (direct, _) = crate::physics::boot_playback(data, stage, "track-11_O", &race, true).unwrap();
        let (wrapped, _) = crate::physics::boot_playback(data, stage, "track-11_O", &race, true).unwrap();
        let mut car = crate::physics::ngp_car::NgpCar::new(wrapped, 0);
        let dt = car.dt();
        let mut world = NoWorld;
        let (mut saw_engine, mut saw_ground) = (false, false);
        for step in 0..1700u32 {
            let control = control_at(step);
            let bytes = payload(&control, 0);
            direct.step(Some(&bytes), 1);
            car.step(dt, &control, &mut world);
            assert_eq!(
                rbr_physics::step::read::frame_bytes(&direct.runner),
                rbr_physics::step::read::frame_bytes(car.runner()),
                "frame bytes differ at step {step}"
            );
            saw_engine |= car.drive().engine_speed > 50.0;
            saw_ground |= car.wheels().iter().any(|w| w.on_ground);
        }
        // Raw Playback from the boot is the pre-Game state (the car at rest, engine idling): the identity over
        // 1700 full steps is the assertion, with the engine running and the wheels loaded throughout.
        assert!(saw_engine && saw_ground, "engine {saw_engine}, wheels on ground {saw_ground}");
        assert!(car.body().mass > 0.0, "mass: {}", car.body().mass);
        // A foreign dt is refused, and place reports itself unimplemented.
        let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            car.step(dt * 2.0, &control_at(0), &mut world);
        }));
        let msg = refused.unwrap_err().downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(msg.contains("not the game's step"), "dt refusal: {msg}");
        let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| car.place(car.pose())));
        let msg = refused.unwrap_err().downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(msg.contains("unimplemented"), "place refusal: {msg}");
    });
}

/// The wheel settings reach the physical car's force as NGP's: the player's strength, inverse and off scale the force
/// the step record carries (`rbr_gameplay::ffb::magnitude`; the sensitivity and linearity reshape it in
/// `rbr_input::ffb`), and the pause menu's FORCE turns the road's texture on and off (`--ffb-surface`), on gravel
/// (RSF 101).
#[test]
fn the_physical_car_s_force_takes_the_wheel_settings_and_the_road_texture() {
    let (Some(_), Some(root), Some(ngp)) = (
        Data::from_env().filter(|d| d.patch().is_some()),
        std::env::var_os("RBR_RSF").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH, RBR_RSF or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    let car = "Ford_Fiesta_Rally2_ngp7";
    let cars = root.join("rsfdata/cars");
    if !cars.join(car).is_dir() && !cars.join(format!("{car}.zip")).is_file() {
        eprintln!("{car} not installed; skipped");
        return;
    }
    let argv =
        format!("--live --boot --rsf-stage 101 --rsf-car {car} --physics physical --ngp-physics {}", ngp.display());
    let env = |name| std::env::var_os(name).map(PathBuf::from);
    let mut args = crate::args::parse(argv.split(' ').map(str::to_owned), env("RBR_DATA"), Some(root)).unwrap();
    on_big_stack(move || {
        let data = Data::new(args.data.clone(), env("RBR_PATCH"));
        let rsf = args.rsf.clone().unwrap();
        let (_, weather) = crate::race::race_weather(&args, rsf.id).unwrap();
        args.stage = rsf.stage(weather.letter_char());
        let stage = stage_data(&data, &args.stage, car_pack::SLOT).unwrap();
        let (data, mut race) = crate::race::race(&args, data, &stage, car_pack::SLOT).unwrap();
        (race.options.aids.clutch_help, race.options.aids.auto_gears) = (true, false);
        let mut live = Live::boot(&data, &args.stage, &race, &stage, MarkerSettings::default(), false).unwrap();
        let chosen = crate::physics::physical::race_car(&race, None).unwrap();
        let built = crate::physics::physical::build(&race, &chosen, crate::profile::Profile::PHYSICAL.engine).unwrap();
        live.set_physical_car(
            built,
            &chosen.spec,
            None,
            crate::physics::physical::aids(&race),
            crate::physics::physical::Rest::of(&chosen.spec, race.surface, race.ffb_sensitivity),
        );
        let go = QuantizedControl { throttle: 255, ..QuantizedControl::default() };
        let left = QuantizedControl { throttle: 140, steering: -40, ..QuantizedControl::default() };
        let first_gear = QuantizedControl { flags: 0x01, ..go };
        // Drives `steps` of `q`, returning the force's peak and the texture torque's peak.
        let drive = |live: &mut Live, q: &QuantizedControl, steps: usize| {
            let (mut force, mut texture) = (0.0f32, 0.0f32);
            for _ in 0..steps {
                live.answer(&payload(&q.car_control(), 0)).unwrap();
                force = force.max(live.wheel_force().abs());
                texture = texture.max(live.physical().unwrap().texture_torque().abs());
            }
            (force, texture)
        };
        for _ in 0..700 {
            live.answer(&payload(&QuantizedControl::default().car_control(), 0)).unwrap();
        }
        // The force record keeps NGP's surface: the viewer's sensitivity (its pause menu page) is per surface.
        let answer = live.answer(&payload(&QuantizedControl::default().car_control(), 0)).unwrap();
        let (_, rest) = answer.split_at(FRAME_BYTES + HUD2_BYTES + DMG1_BYTES);
        let records = records::read_records(&mut &rest[..]).unwrap();
        let (_, force) = records.iter().find(|(tag, _)| *tag == rbr_recording::ffb::FFB1).unwrap();
        assert!(rbr_recording::ffb::Steering::from_payload(force).unwrap().surface.is_some());
        live.answer(&payload(&first_gear.car_control(), 0)).unwrap();
        drive(&mut live, &go, 2200);
        // The menu's FORCE: the texture follows its surface bit, the tyres' force stays either way.
        live.set_ffb_model(rbr_recording::realtime::FORCE_TYRES);
        let (_, none) = drive(&mut live, &go, 720);
        assert_eq!(none, 0.0, "no texture without the surface bit");
        live.set_ffb_model(rbr_recording::realtime::FORCE_TYRES | rbr_recording::realtime::FORCE_SURFACE);
        let (_, textured) = drive(&mut live, &go, 720);
        eprintln!("texture: peak torque {textured:.2}");
        assert!(textured > 0.1, "the road's texture gave no force: {textured}");
        live.set_ffb_model(0);
        assert_eq!(drive(&mut live, &go, 10).1, 0.0, "the surface bit off drops it");
        // A turn's force, then the player's settings on it.
        let (force, _) = drive(&mut live, &left, 360);
        assert!(force > 0.05, "a turn gives the wheel a force: {force}");
        let turned = live.wheel_force();
        use rbr_gameplay::ffb::{magnitude, Settings};
        let at = |settings: Settings| magnitude(turned, &settings);
        let full = at(Settings::default());
        let half = at(Settings { strength: 0.5, ..Settings::default() });
        assert!(full != 0 && (full - 2 * half).abs() <= 2, "strength: {full} against {half}");
        assert!((at(Settings { inverse: true, ..Settings::default() }) + full).abs() <= 1, "inverse");
        assert_eq!(at(Settings { enabled: false, ..Settings::default() }), 0);
    })
    .unwrap();
}

/// `--telemetry-udp` with `--physics physical`: the packets carry our car's own state in NGP's units. A drive off the
/// start on RSF 504 (the Fiesta Rally2) and a left turn, one packet per frame: the speed (km/h) is the driven
/// wheels' rim speed, the rpm and the gear the HUD's, the yaw rate the body's in degrees a second, and in the turn the
/// sway is leftward (negative: NGP's sway is to the right) at the car's own lateral acceleration
/// in g. The wheel blocks are ours: struts with lengths and loads, discs and tyres above freezing in K.
#[test]
fn physical_telemetry_packets_carry_the_cars_own_state() {
    use rerbr_car_contract::CarPhysics;
    let (Some(_), Some(root), Some(ngp)) = (
        Data::from_env().filter(|d| d.patch().is_some()),
        std::env::var_os("RBR_RSF").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH, RBR_RSF or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    let car = "Ford_Fiesta_Rally2_ngp7";
    let cars = root.join("rsfdata/cars");
    if !cars.join(car).is_dir() && !cars.join(format!("{car}.zip")).is_file() {
        eprintln!("{car} not installed; skipped");
        return;
    }
    let argv =
        format!("--live --boot --rsf-stage 504 --rsf-car {car} --physics physical --ngp-physics {}", ngp.display());
    let env = |name| std::env::var_os(name).map(PathBuf::from);
    let mut args = crate::args::parse(argv.split(' ').map(str::to_owned), env("RBR_DATA"), Some(root)).unwrap();
    on_big_stack(move || {
        let data = Data::new(args.data.clone(), env("RBR_PATCH"));
        let rsf = args.rsf.clone().unwrap();
        let (_, weather) = crate::race::race_weather(&args, rsf.id).unwrap();
        args.stage = rsf.stage(weather.letter_char());
        let stage = stage_data(&data, &args.stage, car_pack::SLOT).unwrap();
        let (data, mut race) = crate::race::race(&args, data, &stage, car_pack::SLOT).unwrap();
        (race.options.aids.clutch_help, race.options.aids.auto_gears) = (false, false);
        let mut live = Live::boot(&data, &args.stage, &race, &stage, MarkerSettings::default(), false).unwrap();
        let chosen = crate::physics::physical::race_car(&race, None).unwrap();
        let built = crate::physics::physical::build(&race, &chosen, crate::profile::Profile::PHYSICAL.engine).unwrap();
        live.set_physical_car(
            built,
            &chosen.spec,
            None,
            crate::physics::physical::aids(&race),
            crate::physics::physical::Rest::of(&chosen.spec, race.surface, race.ffb_sensitivity),
        );
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        live.set_telemetry(Telemetry::open(socket.local_addr().unwrap()).unwrap());
        let f32_at = |b: &[u8], at: usize| f32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        let u32_at = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        let go = QuantizedControl { throttle: 255, ..QuantizedControl::default() };
        let first_gear = QuantizedControl { flags: 0x01, ..go };
        let left = QuantizedControl { throttle: 140, steering: -40, ..QuantizedControl::default() };
        let mut bytes = [0; 1024];
        let (mut sway, mut peak_speed) = (Vec::new(), 0.0f32);
        const STEPS: usize = 4900;
        for k in 0..STEPS {
            let q = match k {
                0..700 => QuantizedControl::default(),
                700 => first_gear,
                701..4000 => go,
                _ => left,
            };
            // As the physical live test: the driver holds the ignition until the engine runs.
            let q = QuantizedControl { aux: u8::from(k >= 701 && (k - 701) % 1800 < 1700), ..q };
            live.answer(&payload(&q.car_control(), 0)).unwrap();
            let n = socket.recv(&mut bytes).unwrap();
            assert_eq!(n, 664, "step {k}: the packet's length");
            let packet = &bytes[..n];
            let car = live.physical().unwrap();
            let hud = Hud::read(&mut &live.last.hud[..]).unwrap();
            assert_eq!(u32_at(packet, 0), k as u32 + 1, "step {k}: the step count");
            assert_eq!(u32_at(packet, 44), hud.gear, "step {k}: the gear");
            assert_eq!(f32_at(packet, 136), hud.engine_speed * telemetry::RPM, "step {k}: the rpm");
            assert_eq!(f32_at(packet, 60), car.fmod_block().transmission_speed * 3.6, "step {k}: the speed, km/h");
            let pose = car.pose();
            assert_eq!([64, 68, 72].map(|at| f32_at(packet, at)), pose.position, "step {k}: the position");
            let yaw_rate = car.car.body().angular_velocity[2];
            assert_eq!(f32_at(packet, 108), telemetry::degrees(yaw_rate), "step {k}: the yaw rate, degrees a second");
            peak_speed = peak_speed.max(f32_at(packet, 60));
            for at in (60..664).step_by(4).filter(|at| ![44, 56].contains(at)) {
                assert!(f32::from_bits(u32_at(packet, at)).is_finite(), "step {k}: word at {at}");
            }
            // Project the world acceleration onto the car's right axis. Speed times
            // yaw rate alone misses changes in sideslip and impulses on the stage.
            let right = pose.rotate([-1.0, 0.0, 0.0]);
            let (acceleration, _) = car.car.body_acceleration();
            let lateral = right.into_iter().zip(acceleration).map(|(r, a)| r * a).sum::<f32>() / 9.81;
            assert_eq!(f32_at(packet, 116), lateral, "step {k}: sway in g");
            if k >= STEPS - 720 {
                sway.push(lateral);
            }
            // The strut transmits a signed force. Rebound damping or the bar can pull
            // an inside wheel up in the turn. Check the actual force on every frame
            // and require all four struts to support the car before the launch.
            let struts = car.car.struts();
            for (w, base) in [152, 280, 408, 536].into_iter().enumerate() {
                let force = f32_at(packet, base + 16);
                assert_eq!(force, struts[w].total, "step {k}, wheel {w}: the strut's force");
                if k == 699 {
                    assert!(force > 0.0, "wheel {w}: strut force at rest {force}");
                }
            }
            if k == STEPS - 1 {
                // The engine heat model's temperatures: the coolant in both coolant words, the oil in the engine's, at a
                // warm start's temperatures after a few seconds' drive.
                let heat = car.car.engine_heat();
                assert_eq!([140, 144, 148].map(|at| f32_at(packet, at)), [heat.coolant(), heat.coolant(), heat.oil()]);
                assert!((350.0..380.0).contains(&heat.coolant()) && (350.0..385.0).contains(&heat.oil()), "{heat:?}");
                // Our wheel blocks: the strut's length, discs and tyres in K.
                for (w, base) in [152, 280, 408, 536].into_iter().enumerate() {
                    assert!(f32_at(packet, base) > 0.1, "wheel {w}: the strut's length {}", f32_at(packet, base));
                    assert!(f32_at(packet, base + 36) > 250.0, "wheel {w}: the disc's temperature");
                    let built = car.car.tyre_pressures()[w];
                    assert!(built > 100_000.0 && built < 400_000.0, "wheel {w}: the built pressure {built} Pa");
                    assert_eq!(f32_at(packet, base + 44), built, "wheel {w}: the tyre's pressure, Pa");
                    assert!(f32_at(packet, base + 48) > 250.0, "wheel {w}: the tyre's temperature");
                    assert!(f32_at(packet, base + 64) > 250.0, "wheel {w}: a tread sector's temperature");
                }
            }
        }
        let sway = sway.iter().sum::<f32>() / sway.len() as f32;
        eprintln!("peak {peak_speed:.0} km/h; in the left turn the sway {sway:.3} g");
        assert!(peak_speed > 30.0, "the car did not drive off: {peak_speed} km/h");
        assert!(sway < -0.1, "the left turn should give negative sway, got {sway} g");
    })
    .unwrap();
}

/// `--live --physics physical` (`notes/physical-live-plan.md`): our physical car steps in place of NGP's on RSF 504
/// (tarmac), placed and settled at the start where the boot put NGP's car; the frame's car and wheels are its pose,
/// the HUD its drive; it drives off under the payloads, and its wheel force centres the wheel in a steady left turn
/// (a positive torque, steering right; the viewer negates it as it does NGP's). Prints the wheel centres against the
/// parked NGP car's and the step's cost.
#[test]
fn the_physical_car_drives_live_in_place_of_ngp_s() {
    use rerbr_car_contract::CarPhysics;
    let (Some(_), Some(root), Some(ngp)) = (
        Data::from_env().filter(|d| d.patch().is_some()),
        std::env::var_os("RBR_RSF").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH, RBR_RSF or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    let car = "Ford_Fiesta_Rally2_ngp7";
    let cars = root.join("rsfdata/cars");
    if !cars.join(car).is_dir() && !cars.join(format!("{car}.zip")).is_file() {
        eprintln!("{car} not installed; skipped");
        return;
    }
    let argv =
        format!("--live --boot --rsf-stage 504 --rsf-car {car} --physics physical --ngp-physics {}", ngp.display());
    let env = |name| std::env::var_os(name).map(PathBuf::from);
    let mut args = crate::args::parse(argv.split(' ').map(str::to_owned), env("RBR_DATA"), Some(root)).unwrap();
    on_big_stack(move || {
        let data = Data::new(args.data.clone(), env("RBR_PATCH"));
        let rsf = args.rsf.clone().unwrap();
        let (_, weather) = crate::race::race_weather(&args, rsf.id).unwrap();
        args.stage = rsf.stage(weather.letter_char());
        let stage = stage_data(&data, &args.stage, car_pack::SLOT).unwrap();
        let (data, mut race) = crate::race::race(&args, data, &stage, car_pack::SLOT).unwrap();
        assert_eq!(race.surface, "tarmac");
        // The bare car's drive (a clutch dump stalls it at the end): the aids have their own test
        // (`launch::the_players_aids_reach_the_physical_car_live`).
        (race.options.aids.clutch_help, race.options.aids.auto_gears) = (false, false);
        let mut live = Live::boot(&data, &args.stage, &race, &stage, MarkerSettings::default(), false).unwrap();
        let ngp_wheels = rbr_physics::step::read::wheel_poses(live.runner());
        let hubs = rbr_physics::step::read::hub_offsets(live.runner());
        // The adapter can read the fitted offsets even though the recorded wheel poses omit them.
        let reference = crate::physics::ngp_car::NgpRef::new(live.runner()).wheels();
        assert!(hubs.iter().any(|offset| offset.abs() > 0.01));
        for k in 0..4 {
            assert_eq!(reference[k].pose.anchor, ngp_wheels[k].anchor);
            assert_eq!(reference[k].pose.hub_offset, hubs[k]);
        }
        let ngp_pose = rbr_physics::step::read::car_pose(live.runner());
        let chosen = crate::physics::physical::race_car(&race, None).unwrap();
        let built =
            crate::physics::physical::build(&race, &chosen, crate::profile::Profile::PHYSICAL.engine).unwrap();
        live.set_physical_car(built, &chosen.spec, None, crate::physics::physical::aids(&race), crate::physics::physical::Rest::of(&chosen.spec, race.surface, race.ffb_sensitivity));
        // The frame's car is at its centre of gravity, as NGP's is: the start puts it where NGP's stood, and the
        // wheels where NGP's tyre centres are (within 7 mm since the hub offset and the strut's kinematics).
        let ours = live.physical().unwrap().wheels();
        let ours_pose = live.physical().unwrap().pose();
        for k in 0..4 {
            let ngp_centre = rbr_recording::pose::WheelPose { hub_offset: hubs[k], ..ngp_wheels[k] }.centre();
            let ours_centre = ours[k].pose.centre();
            eprintln!(
                "wheel {k}: NGP anchor {:?} hub offset {:.4} centre {:?}; ours {:?}",
                ngp_wheels[k].anchor, hubs[k], ngp_centre, ours_centre
            );
            assert!((ngp_centre[0].abs() - ours_centre[0].abs()).abs() < 0.06, "wheel {k} across");
            for i in 1..3 {
                assert!((ngp_centre[i] - ours_centre[i]).abs() < 0.02, "wheel {k} axis {i}");
            }
        }
        eprintln!("car: NGP {:?}, ours {:?}", ngp_pose.position, ours_pose.position);
        let off = (0..3).map(|i| (ngp_pose.position[i] - ours_pose.position[i]).powi(2)).sum::<f32>().sqrt();
        assert!(off < 0.05, "our settled car stands {off} m from NGP's");
        // The countdown's frame and the settled start: the frame carries our pose.
        let car_of = |answer: &[u8]| pose::car_pose(&answer[HEADER_BYTES + CONTROL_BYTES..]).unwrap();
        let first = live.answer(&[0; CONTROL_BYTES]).unwrap();
        let start = car_of(&first);
        // The drive: idle, first gear, full throttle along the start, then a steady left turn on part throttle.
        // Returns the distance, the speed, the mean force and the mean lateral acceleration (speed times yaw rate)
        // over the turn's last second. The straight throws a 100 kg prop standing on the road 20 m on (handle 40677,
        // `notes/physical-car.md` "Props"); the turn ends after 1.25 s: held longer (from
        // about 1.5 s) it leaves the road and meets the stage's scenery (the body's contacts, "Body contacts"), where it
        // slows under the speed the call for help needs.
        const STEPS: usize = 4900;
        fn drive(live: &mut Live, start: [f32; 3], yaw_rate: impl Fn(&Live) -> f32) -> (f32, f32, f32, f32) {
            let go = QuantizedControl { throttle: 255, ..QuantizedControl::default() };
            let first_gear = QuantizedControl { flags: 0x01, ..go };
            let left = QuantizedControl { throttle: 140, steering: -40, ..QuantizedControl::default() };
            let (mut forces, mut lateral) = (Vec::new(), Vec::new());
            let mut end = rbr_recording::pose::CarPose { position: start, orientation: [0.0; 4], velocity: [0.0; 3] };
            for k in 0..STEPS {
                let q = match k {
                    0..700 => QuantizedControl::default(),
                    700 => first_gear,
                    701..4000 => go,
                    _ => left,
                };
                // The first gear put in during the countdown (the start hold brakes the wheels with the clutch up)
                // stalls the bare car; the driver holds the ignition until it runs, letting go for 0.1 s of each 2.5 s
                // (NGP's starter cranks once per hold, 0.5 s to 2.5 s into it). A running engine ignores it.
                let q = QuantizedControl { aux: u8::from(k >= 701 && (k - 701) % 1800 < 1700), ..q };
                let answer = live.answer(&payload(&q.car_control(), 0)).unwrap();
                end = pose::car_pose(&answer[HEADER_BYTES + CONTROL_BYTES..]).unwrap();
                let words = end.position.iter().chain(&end.orientation).chain(&end.velocity);
                assert!(words.clone().all(|w| w.is_finite()), "step {k}: {end:?}");
                if k >= STEPS - 720 {
                    forces.push(live.wheel_force());
                    lateral.push(end.speed() * yaw_rate(live));
                }
            }
            let moved = (0..2).map(|i| (end.position[i] - start[i]).powi(2)).sum::<f32>().sqrt();
            let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
            (moved, end.speed(), mean(&forces), mean(&lateral))
        }
        let begun = std::time::Instant::now();
        let ours = drive(&mut live, start.position, |live| live.physical().unwrap().car.body().angular_velocity[2]);
        let per_step = begun.elapsed().as_secs_f64() / STEPS as f64 * 1e6;
        let hud = Hud::read(&mut &live.last.hud[..]).unwrap();
        eprintln!(
            "ours: moved {:.1} m, {:.1} m/s, HUD gear {} speed {:.1} engine {:.0}; left turn: force {:.3} at {:.2} m/s2; {per_step:.1} us/answer",
            ours.0, ours.1, hud.gear, hud.speed, hud.engine_speed, ours.2, ours.3
        );
        assert!(ours.0 > 20.0, "the car moved {} m", ours.0);
        assert!(hud.gear >= 2 && hud.speed > 1.0, "{hud:?}");
        // Left (positive yaw rate) and a positive torque, steering right: the wheel is pulled back to the centre.
        // NGP's force in left turns has the same sign (the autopilot's traces on RSF 504, `notes/physical-car.md`).
        assert!(ours.3 > 0.0 && ours.2 > 0.0, "a left turn's force centres the wheel: {ours:?}");
        // The straight's prop (handle 40677, 100 kg) and the picture's scenery.
        let thrown = live.physical().unwrap().prop_poses();
        // (Not asserted: the straight runs by it on this stage data without moving it, which the test never saw as
        // it was skipped for the zipped car.)
        eprintln!("moved props on the straight: {:?}", thrown.iter().map(|p| p.handle).collect::<Vec<_>>());
        // The sound's gear whine words are ours: in gear under load the gearbox's load (the clutch's torque over
        // NGP's cap) is over the sound's quiet level, and the dash's water is the placeholder.
        let sound = rbr_recording::sound::Sound::from_bytes(&live.last.sound).unwrap();
        let caps = rbr_recording::sound::NgpSound::from_bytes(&live.last.ngp_sound[8..]).unwrap();
        let dash = rbr_recording::dash::Dash::from_bytes(&live.last.dash).unwrap();
        let word = |i: usize| sound.drivetrain_f32(i);
        eprintln!(
            "whine: input {:.1} rad/s, pinion {}, drive {:.1} rad/s, ring {}, loads {:.1}/{:.1} N m (caps {}/{}); water {} boost {}",
            word(0), sound.drivetrain[1], word(2), sound.drivetrain[3], word(6), word(7), caps.gear_load_cap,
            caps.diff_load_cap, dash.water, dash.boost
        );
        assert!(word(6).min(caps.gear_load_cap) / caps.gear_load_cap > 0.001, "no gearbox load: {sound:?}");
        assert!(word(0) > 0.0 && word(2) > 0.0 && sound.drivetrain[1] > 0 && sound.drivetrain[3] > 0);
        // The water is the heat model's coolant, °C: a warm engine near its thermostat (88 °C at the start).
        let water = live.physical().unwrap().water();
        assert!((80.0..110.0).contains(&water), "water {water} °C");
        assert_eq!((dash.water, sound.water), (water, water));
        // A call for help while moving asks to stop first (the dash's car problem 4) and changes nothing.
        let help = rbr_gameplay::control::CarControl {
            flags: crate::physics::rescue::FLAG_CALL_FOR_HELP,
            ..rbr_gameplay::control::CarControl::default()
        };
        let moving = live.physical().unwrap().pose().speed();
        live.answer(&payload(&help, 0)).unwrap();
        let dash = rbr_recording::dash::Dash::from_bytes(&live.last.dash).unwrap();
        assert!(moving > 1.5 && dash.problem == Some(4), "{moving} m/s: problem {:?}", dash.problem);
        // The crash: the left turn held on off the road into the stage's scenery.
        let left = QuantizedControl { throttle: 200, steering: -60, ..QuantizedControl::default() };
        let mut hardest = 0.0f32;
        for _ in 0..2880 {
            live.answer(&payload(&left.car_control(), 0)).unwrap();
            hardest = hardest.max(live.physical().unwrap().contacts().impulse);
        }
        eprintln!("crash: hardest contact {hardest:.0} N s in a step");
        assert!(hardest > 50.0, "the turn met nothing: {hardest} N s");
        // Braked to a stop in gear with the clutch released: the engine stalls (0 rpm) and the car stands (0 km/h).
        let brake = QuantizedControl { brake: 255, ..QuantizedControl::default() };
        for _ in 0..2880 {
            live.answer(&payload(&brake.car_control(), 0)).unwrap();
        }
        let hud = Hud::read(&mut &live.last.hud[..]).unwrap();
        let rpm = hud.engine_speed * 30.0 / std::f32::consts::PI;
        eprintln!("braked: gear {} engine {rpm:.3} rpm, speed {:.4} km/h", hud.gear, hud.speed * 3.6);
        // The dead engine stands at the creep of its wheels times the ratio, far from the idle it would hold. The car
        // stands: where the crash ended it may lean on scenery past the solver's slop, and the contact works that depth
        // off in the pose (`rerbr_contacts::Push`), not in its velocity, so it reads the creep of the wheels alone,
        // under 0.05 km/h, with the push active (it was up to 1.25 x `push_speed` when the bias was a velocity:
        // 0.0545 km/h at 5.8 mm), and its position holds to the millimetre over the next second (the tyres hold it, 7.7
        // deg of slope).
        let before = live.physical().unwrap().pose().position;
        let push = live.physical().unwrap().found().iter().map(|c| rerbr_contacts::push_speed(c.depth)).fold(0.0, f32::max);
        for _ in 0..720 {
            live.answer(&payload(&brake.car_control(), 0)).unwrap();
        }
        let after = live.physical().unwrap().pose().position;
        let drift = (0..3).map(|i| (after[i] - before[i]).powi(2)).sum::<f32>().sqrt();
        eprintln!("held: push {:.1} mm/s, drift {:.2} mm in 1 s", push * 1000.0, drift * 1000.0);
        assert!(hud.gear >= 2 && rpm < 10.0 && hud.speed * 3.6 < 0.05, "{hud:?}");
        assert!(drift < 0.005, "the braked car drifts {drift} m in a second");
        // The dead engine restarts only on the ignition (the payload's aux bit), held as NGP's starter takes it: the
        // clutch pressed alone does nothing, the ignition held with it cranks the engine to idle, and the car drives
        // off from there. The brakes stay on until it runs.
        let engine_rpm = |live: &Live| live.physical().unwrap().car.drive().engine_speed * 30.0 / std::f32::consts::PI;
        let pressed = QuantizedControl { brake: 255, clutch: 255, ..QuantizedControl::default() };
        for _ in 0..1440 {
            live.answer(&payload(&pressed.car_control(), 0)).unwrap();
        }
        assert!(engine_rpm(&live) < 10.0, "it started without the ignition: {:.0} rpm", engine_rpm(&live));
        let cranking = QuantizedControl { aux: 1, ..pressed };
        // The sound hears the starter: SND1's starter word (drivetrain `p[9]`) rises while the engine is dead, and the
        // ignition one-shot (`rbr_sound::effects`, the starter cranking) plays once, as under NGP.
        let mut effects = rbr_sound::effects::Effects::new(Default::default(), 0);
        let mut ignitions = 0;
        for _ in 0..1440 {
            live.answer(&payload(&cranking.car_control(), 0)).unwrap();
            let sound = rbr_recording::sound::Sound::from_bytes(&live.last.sound).unwrap();
            let min_rpm = rbr_recording::sound::NgpSound::from_bytes(&live.last.ngp_sound[8..]).unwrap().min_rpm;
            let stopped = rbr_sound::engine::EngineNoise::from_payload(&sound.engine, min_rpm).stopped;
            let out = effects.step(&sound, stopped, true, 0.0, 0.007, || 0);
            ignitions += out
                .iter()
                .filter(|c| matches!(c, rbr_sound::voice::Command::Effect { shot: rbr_sound::voice::Shot::Ignition, .. }))
                .count();
        }
        assert_eq!(ignitions, 1, "the ignition sound plays once as the starter turns the engine");
        let idle = live.physical().unwrap().car.idle_speed() * 30.0 / std::f32::consts::PI;
        eprintln!("ignition: {:.0} rpm, idle {idle:.0}", engine_rpm(&live));
        assert!((engine_rpm(&live) - idle).abs() < 0.15 * idle, "the ignition did not start it: {:.0} rpm", engine_rpm(&live));
        // It drives off, slipping the clutch out over 0.7 s (the bare car stalls again under a clutch dump at idle). The
        // crash left the car against the scenery, so what is checked is the drive: the wheels turn at once under it.
        let mut spin = 0.0f32;
        for k in 0..720u32 {
            let go = QuantizedControl {
                throttle: 200,
                clutch: 255u32.saturating_sub(k * 255 / 500) as u8,
                ..Default::default()
            };
            live.answer(&payload(&go.car_control(), 0)).unwrap();
            spin = live.physical().unwrap().wheels().iter().fold(spin, |m, w| m.max(w.spin.abs()));
        }
        eprintln!("restarted: {:.0} rpm, a wheel at {spin:.1} rad/s", engine_rpm(&live));
        assert!(spin > 5.0 && engine_rpm(&live) > 0.5 * idle, "the restarted engine drove nothing: {spin} rad/s");
        // Braked to a stop again (it stalls again, as above) for the call for help at rest.
        for _ in 0..2880 {
            live.answer(&payload(&brake.car_control(), 0)).unwrap();
        }
        assert!(live.physical().unwrap().pose().speed() < 0.05, "the car did not stop");
        // The call for help at rest: the outside assistance (its penalty after 1 s), the car on the drive line at its
        // progress half a second on, upright, settled, at rest with its engine running, then free to drive after
        // the 4 s hold.
        let (penalties, crashed) = (live.penalties, live.physical().unwrap().pose());
        live.answer(&payload(&help, 0)).unwrap();
        for _ in 0..1080 {
            live.answer(&[0; CONTROL_BYTES]).unwrap();
        }
        let car = live.physical().unwrap();
        let (placed, road) = (car.pose(), car.road_point());
        let off_line = ((placed.position[0] - road[0]).powi(2) + (placed.position[1] - road[1]).powi(2)).sqrt();
        let up = placed.rotate([0.0, 0.0, 1.0])[2];
        let down = car.wheels().iter().filter(|w| w.on_ground).count();
        let rpm = car.car.drive().engine_speed * 30.0 / std::f32::consts::PI;
        eprintln!(
            "rescue: from {:?} to {:?}, {off_line:.2} m off the line, up {up:.3}, {down} wheels down, {:.3} m/s, {rpm:.0} rpm, penalty {} s",
            crashed.position, placed.position, placed.speed(), live.penalties - penalties
        );
        assert!(live.penalties > penalties, "no penalty");
        assert!(off_line < 0.5 && up > 0.95 && down == 4 && placed.speed() < 0.05 && rpm > 500.0, "not placed: {placed:?}");
        for _ in 0..2160 {
            live.answer(&[0; CONTROL_BYTES]).unwrap();
        }
        let away = live.physical().unwrap().pose();
        // First gear, the clutch slipped out over 0.7 s (the bare car stalls under a clutch dump at idle).
        let go = |k: u32| QuantizedControl {
            throttle: 200,
            clutch: 255u32.saturating_sub(k * 255 / 500) as u8,
            ..QuantizedControl::default()
        };
        live.answer(&payload(&QuantizedControl { flags: 0x01, ..go(0) }.car_control(), 0)).unwrap();
        for k in 0..2160 {
            live.answer(&payload(&go(k).car_control(), 0)).unwrap();
        }
        let gone = (0..2).map(|i| (live.physical().unwrap().pose().position[i] - away.position[i]).powi(2)).sum::<f32>();
        eprintln!("after the rescue: drove {:.1} m", gone.sqrt());
        assert!(gone.sqrt() > 5.0, "the rescued car drove {} m", gone.sqrt());
        // A restart puts the car back where it settled at the boot, the props at their placements, and the first
        // frames hold it there: no jump or drop.
        live.restart();
        assert!(live.physical().unwrap().prop_poses().is_empty(), "a restart leaves props moved");
        let again = car_of(&live.answer(&[0; CONTROL_BYTES]).unwrap());
        for _ in 0..720 {
            live.answer(&[0; CONTROL_BYTES]).unwrap();
        }
        let held = live.physical().unwrap().pose();
        let gap = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt();
        eprintln!("restart: {:.4} m from the start, {:.4} m moved over 1 s", gap(again.position, start.position), gap(held.position, again.position));
        assert!(gap(again.position, start.position) < 0.002, "the restart stands {again:?} against {start:?}");
        assert!(gap(held.position, again.position) < 0.005, "the restarted car moves to {held:?}");
        // The pause menu's retire ends the race retired, as under NGP.
        let input = |flags| Input { flags, ..Input::default() }.to_bytes();
        while live.game.race_clock().time < 2.0 {
            live.answer(&input(0)).unwrap();
        }
        live.answer(&input(RETIRE)).unwrap();
        let end = live.game.flow().end().expect("the race ended");
        assert_eq!((end.cause, end.finished()), (rbr_gameplay::flow::EndCause::Retired, false));
    })
    .unwrap();
}

/// The car straight on at full throttle (the aids shift its gears) for the answers `from..to` of a drive (700 answers
/// of the countdown first), stopping at the first answer in which `done` is true; the answer it stopped at.
fn drive_on(live: &mut Live, from: u32, to: u32, mut done: impl FnMut(&Live) -> bool) -> u32 {
    let go = QuantizedControl { throttle: 255, ..QuantizedControl::default() };
    for n in from..to {
        let q = match n {
            0..700 => QuantizedControl::default(),
            700 => QuantizedControl { flags: 0x01, ..go },
            _ => go,
        };
        live.answer(&payload(&q.car_control(), 0)).unwrap();
        if n > 701 && done(live) {
            return n;
        }
    }
    to
}

/// The dents the answer's DMG1 record carries and the carried words of its CDM1 record.
fn damage_records(live: &Live) -> ([f32; 64], rbr_gameplay::car_damage::CarriedDamage) {
    let dents = rbr_recording::damage::Damage::read(&mut live.last.damage.as_slice()).unwrap().zones;
    let body = &live.last.carried[8..];
    (dents, rbr_gameplay::car_damage::CarriedDamage::from_bytes(body).expect("the CDM1 record's words"))
}

/// The physical car driven straight on from the start of RSF 504 leaves the road and hits the roadside: its damage state
/// (not the parked NGP car's) is what the answer's DMG1 and CDM1 records carry, the HUD's repair parts and the stage's
/// end read it, and a restart gives the car back whole.
#[test]
fn the_physical_car_s_crash_is_in_the_damage_records() {
    let fiesta =
        Fiesta { damage: Some(rbr_gameplay::race_options::DamageLevel::Realistic), aids: true, ..Fiesta::default() };
    with_fiesta_live(fiesta, None, None, |live| {
        let (dents, carried) = damage_records(live);
        assert!(dents.iter().all(|&d| d == 0.0), "dented before anything drove");
        assert!(live.drivable() && carried == live.carried_damage());
        let stopped = drive_on(live, 0, 7000, |live| damage_records(live).0.iter().any(|&d| d > 0.0));
        let (dents, carried) = damage_records(live);
        eprintln!(
            "first dent at step {stopped}: {:?}",
            dents.iter().enumerate().filter(|(_, d)| **d > 0.0).collect::<Vec<_>>()
        );
        assert!(dents.iter().any(|&d| d > 0.0), "no damage after {stopped} steps straight on");
        assert_eq!(carried, live.carried_damage(), "the CDM1 record is the car's carried damage");
        let out = live.stage_out(live.game().end_now(), false);
        assert_eq!(out.damage, carried);
        // `--damage-out`'s file, and `--damage-in`'s read of it, give the damage back.
        let file = std::env::temp_dir().join(format!("phys-damage-{}.dmg", std::process::id()));
        crate::rally::write(&out, Some(&file), None).unwrap();
        let back = crate::rally::read_damage(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert_eq!(back, carried);
        live.restart();
        let (dents, _) = damage_records(live);
        assert!(dents.iter().all(|&d| d == 0.0), "a restart keeps the dents");
        assert!(live.carried_damage().to_bytes() == live.physical().unwrap().damage().unwrap().carried().to_bytes());
    });
}

/// The repair part ids the HUD's car status and the service park read (`rbr_gameplay::car_damage::severity`).
const PART_IDS: [u32; 38] = [
    10, 11, 12, 13, 21, 22, 23, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 40, 41, 42, 43, 44, 45, 46, 47, 50, 51, 52, 90,
    91, 92, 101, 102, 103, 109, 110, 121, 122,
];

/// A crash's zone and part levels as a line each: the zones above 0 (the zone's level, its dent) and the parts' severities
/// above 0 (NGP's rules for the wheels), for `notes/physical-damage.md`'s comparison.
fn crash_table(label: &str, d: &rbr_gameplay::car_damage::CarriedDamage) {
    use rbr_gameplay::car_damage::{level, Rules, ZONES};
    let zones: Vec<String> = (0..ZONES)
        .filter(|&z| d.zones[z] != 0 && f32::from_bits(d.zones[z]) > 0.0)
        .map(|z| format!("{z}:{:.2}", f32::from_bits(d.zones[z])))
        .collect();
    let parts: Vec<String> = (10..=171u32)
        .filter(|id| PART_IDS.contains(id) || (101..=171).contains(id) && (id - 101) % 20 <= 10)
        .map(|id| (id, level(d, id, Rules::Ngp)))
        .filter(|&(_, s)| s > 0)
        .map(|(id, s)| format!("{id}:{s}"))
        .collect();
    eprintln!("{label}: zones [{}] parts [{}]", zones.join(" "), parts.join(" "));
}

/// `--ignored`: the Fiesta Rally2 driven straight on from the start of RSF 504 at full throttle, under NGP's car and under
/// ours, to the first damage and 3 s on; the zone and part levels of each (the check of `notes/physical-damage.md` phase 1).
#[test]
#[ignore]
fn the_crash_table_of_both_cars() {
    for ngp in [true, false] {
        {
            let level = rbr_gameplay::race_options::DamageLevel::Realistic;
            let fiesta = Fiesta { ngp, damage: Some(level), aids: true, ..Fiesta::default() };
            with_fiesta_live(fiesta, None, None, move |live| {
                let dented = |live: &Live| live.carried_damage().floats.iter().any(|&f| f32::from_bits(f) > 0.0);
                // NGP's strongest impact is its strongest `CSigCarDamage` emit's (+0x10); ours the rules' peak.
                let mut peak = 0.0f32;
                let mut watch = |live: &Live| {
                    let events = rbr_recording::particles::read_events(&live.last.events[8..]).unwrap();
                    for e in events {
                        if let rbr_recording::particles::Event::CarDamage(d) = e {
                            peak = peak.max(d.force);
                        }
                    }
                    dented(live)
                };
                let first = drive_on(live, 0, 9000, &mut watch);
                let speed = match live.physical() {
                    Some(p) => p.pose().speed(),
                    None => rbr_physics::step::read::car_pose(live.runner()).speed(),
                };
                let more = drive_on(live, first + 1, first + 401, |live| {
                    watch(live);
                    false
                }) - first;
                if let Some(d) = live.physical().and_then(|p| p.damage()) {
                    peak = d.peak();
                }
                let label = format!(
                    "{} {level:?} first damage at step {first} ({speed:.1} m/s), +{more} steps, strongest impact {peak:.0}",
                    if ngp { "NGP" } else { "physical" }
                );
                crash_table(&label, &live.carried_damage());
            });
        }
    }
}

/// NGP's car straight on into the roadside at each damage level, 400 steps after the first emitted `CSigCarDamage`: the
/// emits, the raised zones and the changed words (what the original does at level Off).
#[test]
#[ignore]
fn ngp_s_damage_at_each_level() {
    use rbr_gameplay::race_options::DamageLevel::{Off, Realistic, Reduced, Safe};
    for level in [Off, Safe, Reduced, Realistic] {
        let fiesta = Fiesta { ngp: true, damage: Some(level), aids: true, ..Fiesta::default() };
        with_fiesta_live(fiesta, None, None, move |live| {
            let start = live.carried_damage();
            let mut emits = 0;
            let mut first = None;
            for n in 0..9000 {
                drive_on(live, n, n + 1, |_| false);
                let events = rbr_recording::particles::read_events(&live.last.events[8..]).unwrap();
                emits += events.iter().filter(|e| matches!(e, rbr_recording::particles::Event::CarDamage(_))).count();
                if emits > 0 && first.is_none() {
                    first = Some(n);
                }
                if first.is_some_and(|f| n > f + 400) {
                    break;
                }
            }
            let d = live.carried_damage();
            let zones = d.zones.iter().filter(|&&z| f32::from_bits(z) > 0.0).count();
            let words = d.to_bytes().iter().zip(start.to_bytes()).filter(|(a, b)| *a != b).count();
            eprintln!(
                "NGP {level:?}: first emit {first:?}, emits {emits}, zones raised {zones}, bytes changed {words}"
            );
            crash_table(&format!("NGP {level:?}"), &d);
        });
    }
}

/// NGP's car with the radiator's damage word at each of 0, 0.3 and 0.9 (`--damage-in`'s 0x3B00; the game's cap is 0.9),
/// revving in neutral at 60 % throttle on the brakes (the drive `a_hit_radiator_overheats_the_engine_over_a_drive` runs on
/// ours): the engine's, the engine coolant's and the radiator's temperatures (K) every 20 s, for the comparison of
/// `notes/physical-damage.md`.
#[test]
#[ignore]
fn ngp_s_radiator_overheat() {
    for word in [0.0f32, 0.3, 0.9] {
        let mut state = rerbr_car_damage::DamageState::new(rerbr_car_damage::Level::Realistic, 1);
        state.set_f32(rerbr_car_damage::state::at::RADIATOR, word);
        let fiesta = Fiesta {
            ngp: true,
            damage: Some(rbr_gameplay::race_options::DamageLevel::Realistic),
            carried: Some(state.to_carried()),
            ..Fiesta::default()
        };
        with_fiesta_live(fiesta, None, None, move |live| {
            let rev = QuantizedControl { throttle: 153, brake: 255, clutch: 255, ..QuantizedControl::default() };
            let mut line = format!("NGP radiator {word}:");
            for n in 0..700 + 720 * 300 {
                let q = if n < 700 { QuantizedControl::default() } else { rev };
                live.answer(&payload(&q.car_control(), 0)).unwrap();
                if n >= 700 && (n - 700) % (720 * 20) == 0 {
                    let e = rbr_physics::step::read::telemetry_state(live.runner()).engine;
                    line += &format!(
                        " {}s: {:.0}/{:.0}/{:.0}",
                        (n - 700) / 720,
                        e.engine_temperature,
                        e.engine_coolant,
                        e.radiator_coolant
                    );
                }
            }
            eprintln!("{line}");
        });
    }
}

/// A physical car's drive replays bit for bit: the frames of a drive on the clock (the viewer's inputs, 5 or 6 steps a
/// frame and a late frame of ten now and then, the digest of the car and wheels after each), run again on a
/// fresh boot (`--replay`'s and `--frames`' [`serve_frames`]) or on the same one after a restart, give every frame's
/// substeps and digest again; a changed input is caught. The digest is the physical car's own (`Physical::digest`).
#[test]
fn a_physical_drive_replays_bit_for_bit_on_a_fresh_boot_and_after_a_restart() {
    use rbr_recording::realtime::{Logged, LOG_MAGIC};
    with_physical_lives(None, None, (3, true), |lives| {
        let [mut first, fresh, tampered]: [Live; 3] = lives.try_into().unwrap_or_else(|_| unreachable!("three lives"));
        let ahead = |throttle: f32, steering: f32, brake: f32| Input { throttle, steering, brake, ..Input::default() };
        let start = first.physical().unwrap().pose().position;
        // The start's frame (the first input), the countdown, then a launch, a swerve, a lift and the brakes.
        let mut frames = vec![];
        let mut log = |live: &mut Live, input: Input, start: bool| {
            let periods = u32::from(input.frames.max(1));
            let payload = input.to_bytes();
            let substeps = if start {
                live.answer(&payload).unwrap();
                live.next_step() - live.start
            } else {
                live.run(&payload, periods, false).unwrap().1
            };
            frames.push(Logged { payload, periods, substeps, digest: super::realtime::digest(live) });
        };
        log(&mut first, ahead(0.0, 0.0, 0.0), true);
        for n in 0..376 + 1500u32 {
            let driving = n.saturating_sub(376);
            let input = match driving {
                0..60 => ahead(0.0, 0.0, 0.0),
                60..700 => ahead(1.0, 0.0, 0.0),
                700..1000 => ahead(0.6, if (driving / 100) % 2 == 0 { 0.4 } else { -0.4 }, 0.0),
                1000..1100 => ahead(0.0, 0.0, 0.0),
                _ => ahead(0.0, 0.1, 0.7),
            };
            // A frame is 5 or 6 steps of the clock's 1/720 s (the viewer's 7 ms); a late wake now and then, ten.
            let frames = if n % 97 == 96 { 10 } else { 5 + u8::from(n % 3 == 0) };
            log(&mut first, Input { frames, ..input }, false);
        }
        assert!(!first.stopped, "the drive stopped");
        let ended = first.physical().unwrap().pose();
        let end = ended.position;
        let moved = ((end[0] - start[0]).powi(2) + (end[1] - start[1]).powi(2)).sqrt();
        assert!(moved > 50.0, "the car drove {moved:.1} m");
        assert!(frames.iter().all(Logged::checked));
        let stream = |frames: &[Logged]| {
            let mut bytes = LOG_MAGIC.to_vec();
            frames.iter().for_each(|f| bytes.extend(f.to_bytes()));
            bytes
        };
        // A fresh boot runs the same frames and finds each frame's substep count and digest equal.
        let (fresh, line) = serve_frames(fresh, &stream(&frames)[..], std::io::sink(), None).unwrap();
        assert_eq!(line, format!("{0} frames ({1} steps), {0} compared, all equal", frames.len(), steps(&frames)));
        // ... and ends on the same pose, to the bit.
        assert_eq!(format!("{:?}", fresh.physical().unwrap().pose()), format!("{ended:?}"));
        // The same boot, restarted as the viewer's restart does, runs them again equal.
        let restarted =
            [LOG_MAGIC.to_vec(), Logged::RESTART.to_bytes().to_vec(), stream(&frames)[4..].to_vec()].concat();
        let (_, line) = serve_frames(first, &restarted[..], std::io::sink(), None).unwrap();
        assert!(line.ends_with("all equal"), "{line}");
        // The digest sees the car: one input changed 1000 frames in is found at the first frame it moves the car.
        let mut changed = frames.clone();
        changed[1100].payload = ahead(1.0, -0.3, 0.0).to_bytes();
        let e = serve_frames(tampered, &stream(&changed)[..], std::io::sink(), None).err().expect("a changed input");
        assert!(e.starts_with("frame 11"), "{e}");
    });
}

/// The steps a drive's frames ran.
fn steps(frames: &[rbr_recording::realtime::Logged]) -> u32 {
    frames.iter().map(|f| f.substeps).sum()
}

/// A rally school lesson on the physical car (`--school N --physics physical`, the player's pack car with its own
/// setup: the lesson's car-5 setup is NGP's): the lesson's judging reads the physical car's velocity, position and wall
/// emits (the step's sample) and the player's control, never NGP's parked car, so the pilot drives it to the lesson's
/// end and the verdict is read from the physical car's damage (with the automatic gears and the clutch help, as the
/// pilot has no restart for a stalled engine and a lesson has no countdown to rev in). Lessons 0 (stand in the box) and 2 (the stop box); lesson 1 ends on its lane latch (`a_lesson_s_lane_walls_latch_on_the_physical_car`).
#[test]
fn a_school_lesson_runs_on_the_physical_car_to_its_verdict() {
    for lesson in [0, 2] {
        let fiesta = Fiesta { school: Some(lesson), aids: true, ..Fiesta::default() };
        with_fiesta_live(fiesta, None, None, move |live| {
            let end = drive_lesson(live, lesson, 60_000);
            eprintln!("lesson {lesson}: {}", end.line());
            assert_eq!(end.state, State::Ended, "lesson {lesson} ended in {} steps", end.steps);
            assert!(
                (1..=4).contains(&end.verdict.expect("the lesson's verdict")),
                "lesson {lesson} passes: {}",
                end.line()
            );
        });
    }
}

/// How a lesson's drive ended: the stage's state, the school's verdict, the end's cause, the steps driven and the car's
/// position.
#[derive(Debug)]
struct LessonEnd {
    state: State,
    verdict: Option<u32>,
    cause: String,
    steps: u32,
    at: [f32; 3],
    /// The bank's two latches: a trip (a no-go check) and a retire (the car's own retire, a wall or a character).
    latches: (bool, bool),
    stopped: bool,
}

impl LessonEnd {
    /// One line: the state, the verdict, the end's cause, the steps and where the car stood.
    fn line(&self) -> String {
        let [x, y, z] = self.at;
        format!(
            "{:?}, verdict {:?}, ended by {}, {} steps, car at ({x:.1}, {y:.1}, {z:.1}), latches {:?}{}",
            self.state,
            self.verdict,
            self.cause,
            self.steps,
            self.latches,
            if self.stopped { ", THE DRIVE STOPPED" } else { "" }
        )
    }
}

/// Lesson `lesson` booted on `live`: the brief and its confirm, then the pilot (the autopilot, no lesson driver) drives
/// up to `max_steps` steps or to the lesson's end.
fn drive_lesson(live: &mut Live, lesson: u32, max_steps: u32) -> LessonEnd {
    live.pace(f64::from(rbr_recording::STEP_SECONDS));
    assert!(live.school().is_some_and(|s| s.lesson().index() == lesson), "lesson {lesson} boots");
    let input = |flags| Input { flags, ..Input::default() }.to_bytes();
    // The brief waits for the confirm; the pilot drives after it.
    live.answer(&input(0)).unwrap();
    let mut last = Some(live.answer(&input(ACCEPT_MESSAGE)).unwrap());
    let mut pilot = crate::autopilot::Pilot::new("autopilot", live.stage, live).unwrap();
    let start = live.next_step();
    while live.game().stage().state() != State::Ended && live.next_step() - start < max_steps && !live.stopped {
        let payload = pilot.payload(live, last.as_deref()).unwrap();
        last = Some(live.answer(&payload).unwrap());
    }
    LessonEnd {
        state: live.game().stage().state(),
        verdict: live.school_verdict,
        cause: live.game.flow().end().map_or("no end".to_owned(), |e| format!("{:?}", e.cause)),
        steps: live.next_step() - start,
        at: live
            .physical()
            .map_or_else(|| rbr_physics::step::read::car_pose(live.runner()).position, |p| p.pose().position),
        latches: live.school().map_or((false, false), |s| (s.bank().latched_a, s.bank().latched_b)),
        stopped: live.stopped,
    }
}

/// A lesson's speed check fires on the physical car: lesson 3 judges the speed in bands (233.9 m to 234.9 m under
/// 100 km/h and two more), the school reads the step's velocity and the drive-line distance (`SchoolIncident`), so a
/// pilot that holds its speed through the first band trips the check (its state), which fails the verdict at the end.
#[test]
fn a_lesson_s_speed_band_trips_on_the_physical_car() {
    let fiesta = Fiesta { school: Some(3), aids: true, ..Fiesta::default() };
    with_fiesta_live(fiesta, None, None, |live| {
        live.pace(f64::from(rbr_recording::STEP_SECONDS));
        let input = |flags| Input { flags, ..Input::default() }.to_bytes();
        live.answer(&input(0)).unwrap();
        let mut last = Some(live.answer(&input(ACCEPT_MESSAGE)).unwrap());
        let mut pilot = crate::autopilot::Pilot::new("autopilot", live.stage, live).unwrap();
        let mut flat = false;
        let tripped = |live: &Live| {
            live.school().unwrap().bank().checks.iter().any(|c| c.hi != 0.0 && c.lo != 0.0 && c.state != 0)
        };
        let start = live.next_step();
        while !tripped(live) && live.next_step() - start < 20_000 {
            // Flat out from past the start's gate (a quad 2.3 m wide along the road, x 214 to 221): a body straddling its
            // long edge fails the lesson by the lane latch, as on NGP, before the first band.
            if !flat && live.physical().is_some_and(|car| car.pose().position[0] > 225.0) {
                if let crate::autopilot::Pilot::Autopilot { driver, .. } = &mut pilot {
                    driver.flat_through_the_bands();
                }
                flat = true;
            }
            let payload = pilot.payload(live, last.as_deref()).unwrap();
            last = Some(live.answer(&payload).unwrap());
            assert!(!live.stopped, "the physical drive stopped");
        }
        let car = live.physical().unwrap();
        assert!(
            tripped(live),
            "no band tripped in {} steps; the car at {:?}, {:?}, latches {:?}",
            live.next_step() - start,
            car.pose().position,
            live.game().stage().state(),
            live.school().map(|s| (s.bank().latched_a, s.bank().latched_b))
        );
        let speed = car.pose().speed();
        assert!(speed > 100.0 / 3.6, "tripped at {speed} m/s");
    });
}

/// Lessons the pilot does not pass end by the school's rules too, on the pack car and on the Golf spec car: 5 (the ride,
/// at once), 11 in its box. The full sweep (`every_school_lesson_runs_on_the_physical_car`) runs all seventeen.
#[test]
fn lessons_the_pilot_cannot_pass_end_by_the_school_on_the_physical_car() {
    for (golf, lesson, cause, passes) in
        [(false, 5, "Format", true), (false, 11, "Format", true), (true, 11, "Format", true)]
    {
        let fiesta = Fiesta { school: Some(lesson), aids: true, golf, ..Fiesta::default() };
        with_fiesta_live(fiesta, None, None, move |live| {
            let end = drive_lesson(live, lesson, 60_000);
            let (car, line) = (if golf { "Golf" } else { "Fiesta" }, end.line());
            assert!(!end.stopped && end.state == State::Ended, "lesson {lesson}, {car}: {line}");
            assert_eq!(end.cause, cause, "lesson {lesson}, {car}: {line}");
            assert_eq!(end.verdict.is_some_and(|v| v > 0), passes, "lesson {lesson}, {car}: {line}");
        });
    }
}

/// The pilot leaves the lane near NGP's crossing in lessons 1 and 6. With wheel spin reacting on the body it
/// clips an earlier edge in lesson 3. Check each position against its reference and independently verify that
/// the actual collision box straddles a crossing edge while the centre is inside an emitting wall.
#[test]
fn a_lesson_s_lane_walls_latch_on_the_physical_car() {
    use rerbr_car_contract::{CarPhysics, WorldQuery};
    for (lesson, crossing, steps_over) in
        [(1, [201.2, 936.8], 20_000), (3, [337.6, 646.8], 8_000), (6, [-248.9, 72.6], 8_000)]
    {
        let fiesta = Fiesta { school: Some(lesson), aids: true, ..Fiesta::default() };
        with_fiesta_live(fiesta, None, None, move |live| {
            let end = drive_lesson(live, lesson, 60_000);
            let line = end.line();
            assert!(!end.stopped && end.state == State::Ended, "lesson {lesson}: {line}");
            assert_eq!(
                (end.cause.as_str(), end.latches.0, end.verdict),
                ("Format", true, Some(0)),
                "lesson {lesson}: {line}"
            );
            let gap = (end.at[0] - crossing[0]).hypot(end.at[1] - crossing[1]);
            assert!(gap < 8.0, "lesson {lesson} latched {gap:.1} m from the reference crossing: {line}");
            let world = rbr_physics::step::read::StageWorld::new(live.runner());
            assert!(world.brake_wall([end.at[0], end.at[1]]).is_some_and(|hit| hit.emits));
            let car = &live.physical().unwrap().car;
            let origin = car.pose();
            let shape = car.body().shape;
            let centre = origin.to_world(shape.centre);
            let crossed = (0..8).any(|i| {
                let corner = std::array::from_fn(|j| {
                    let extent = if i & (1 << j) == 0 { -shape.half[j] } else { shape.half[j] };
                    shape.centre[j] + extent
                });
                world.brake_wall_crossed(centre, &[origin.to_world(corner)])
            });
            assert!(crossed, "lesson {lesson} latched without a crossing: {line}");
            assert!(end.steps > steps_over, "lesson {lesson} latched at its start: {line}");
        });
    }
}

/// NGP's car drives through the water of lessons 4 and 16's long stage (a puddle at about 250 m, east 34, north 285): the
/// ground probe's hit on a water mesh reads its tag words (+0xb0, the level words), which the held mesh keeps, where it
/// read them from the retired image and stopped the step (`read of unmapped address` in `StepForward`).
#[test]
fn ngp_s_car_drives_through_the_water_of_the_long_school_stage() {
    let fiesta = Fiesta { school: Some(4), aids: true, ngp: true, ..Fiesta::default() };
    with_fiesta_live(fiesta, None, None, |live| {
        let end = drive_lesson(live, 4, 22_000);
        assert!(!end.stopped, "lesson 4 on NGP's car: {}", end.line());
        let at = live.next_step();
        assert!(at > 20_000, "drove {at} steps");
    });
}

/// Every lesson (0-16) on the physical car, on the Fiesta Rally2 pack and on the Golf spec car: one line each of how
/// the drive ended (`notes/physical-car.md` "School sweep"). The pilot is no lesson driver, so a lesson may fail on its
/// time or line; what must hold is that it ends by the school's own rules, never by the physical drive stopping.
/// `RBR_SWEEP_LESSONS` (comma-separated) narrows it, `RBR_SWEEP_NGP=1` runs the same pilot on NGP's car in the same
/// harness (the Fiesta pack), `RBR_SWEEP_STEPS` sets the step cap (default 150 000, as `scripts/school-sweep.sh`).
#[test]
#[ignore]
fn every_school_lesson_runs_on_the_physical_car() {
    let lessons: Vec<u32> = std::env::var("RBR_SWEEP_LESSONS")
        .map(|l| l.split(',').map(|n| n.trim().parse().unwrap()).collect())
        .unwrap_or_else(|_| (0..=16).collect());
    let ngp = std::env::var_os("RBR_SWEEP_NGP").is_some();
    let steps: u32 = std::env::var("RBR_SWEEP_STEPS").map_or(150_000, |s| s.parse().unwrap());
    for golf in [false, true] {
        if ngp && golf {
            continue;
        }
        let car = if golf { "golf" } else { "fiesta" };
        for &lesson in &lessons {
            let fiesta = Fiesta { school: Some(lesson), aids: true, golf, ngp, ..Fiesta::default() };
            with_fiesta_live(fiesta, None, None, move |live| {
                let end = drive_lesson(live, lesson, steps);
                let physics = if ngp { "ngp" } else { "physical" };
                eprintln!("SWEEP lesson {lesson:2} {car:6} {physics:8} {}", end.line());
                assert!(!end.stopped, "lesson {lesson} on the {car}: the drive stopped");
            });
        }
    }
}

/// A circuit for the session tests: the tarmac pad's 2 km square with a ring of 100 m radius (a lap of 628 m, turning
/// left) as its drive line, the spawn at the ring's start facing along it, played as a circuit
/// (`Track::into_auto_circuit`: the ring closed over its gap, the start, finish and end keys far past the lap).
/// Prepared under `base` (removed first); returns the stage's name for `--stage`.
fn circuit_stage(base: &std::path::Path) -> String {
    use rbr_btb::{pad, stage, track::Track};
    let data = Data::from_env().expect("RBR_DATA");
    let _ = std::fs::remove_dir_all(base);
    pad::prepare_in(base, 37, &data).unwrap();
    let folder = base.join(format!("{}-b{}", pad::dir_name(37), pad::BUILD)).join("track");
    // The drive line: x, y (forward), z (up), the tangent and the distance; the pad's start is x 0, y -500.
    const RADIUS: f32 = 100.0;
    let points = 62;
    let mut line = format!("[DRIVELINE]\ncount={points}\n");
    for k in 0..points {
        let angle = k as f32 * std::f32::consts::TAU / 63.0;
        let (sin, cos) = angle.sin_cos();
        let d = k as f32 * RADIUS * std::f32::consts::TAU / 63.0;
        line += &format!(
            "K{k}={:.2}, {:.2}, 0, {:.4}, {:.4}, 0, {d:.2}, 0\n",
            -RADIUS + RADIUS * cos,
            -500.0 + RADIUS * sin,
            -sin,
            cos
        );
    }
    std::fs::write(folder.join("driveline.ini"), line).unwrap();
    let track = Track::open(&folder).unwrap().into_auto_circuit();
    stage::prepare(&track, pad::number(37), &data, &base.join("circuit")).unwrap()
}

/// A circuit session on the physical car (`--laps 2 --physics physical`): the session's lap line, sectors and end rule
/// read the step's position, the drive-line distance and the clock (the physical car's own, wrapping at the seam as
/// NGP's closed-line search does), so the pilot completes two laps with lap times, the session ends on the second and
/// the lap record (LAP1) reports them; free practice (`open`) never ends.
#[test]
fn a_circuit_session_completes_laps_on_the_physical_car() {
    let fiesta = Fiesta { laps: Some("2"), ..Fiesta::default() };
    with_fiesta_live(fiesta, None, None, |live| {
        live.pace(f64::from(rbr_recording::STEP_SECONDS));
        assert!(live.laps().is_some(), "the circuit session boots");
        let mut pilot = crate::autopilot::Pilot::new("autopilot", live.stage, live).unwrap();
        let mut last = None;
        let mut events = Vec::new();
        let start = live.next_step();
        while live.game().stage().state() != State::Ended && live.next_step() - start < 90_000 {
            let payload = pilot.payload(live, last.as_deref()).unwrap();
            last = Some(live.answer(&payload).unwrap());
            assert!(!live.stopped, "the physical drive stopped");
            events.extend(live.take_lap_events());
        }
        eprintln!("{} steps, events {events:?}", live.next_step() - start);
        let laps: Vec<f32> = events
            .iter()
            .filter_map(|e| match e {
                rbr_session::TimingEvent::Lap { time, .. } => Some(*time),
                _ => None,
            })
            .collect();
        assert_eq!(laps.len(), 2, "two laps: {events:?}");
        assert!(laps.iter().all(|t| (15.0..120.0).contains(t)), "lap times {laps:?}");
        assert_eq!(live.game().stage().state(), State::Ended, "the session ends after its second lap");
    });
}

/// A championship stage's answers: the confirm that arms the countdown, then the car straight on at full throttle (the
/// aids shift) until `done` in an answer after the go, at most `to` answers.
fn drive_stage_on(live: &mut Live, to: u32, mut done: impl FnMut(&Live) -> bool) -> u32 {
    let input = |flags, throttle| Input { flags, throttle, ..Input::default() }.to_bytes();
    live.answer(&input(ACCEPT_MESSAGE, 0.0)).unwrap();
    for n in 0..to {
        live.answer(&input(0, 1.0)).unwrap();
        if live.game().stage().state() == State::Driving && done(live) {
            return n;
        }
    }
    to
}

/// A championship stage on the physical car, the rally's files in and out (milestone step 6): the stage runs in flow mode 3
/// (the start waits for the confirm), a crash puts parts in its damage state, the stage's end writes the result
/// (`--result-out`) and the carried words (`--damage-out`), the next stage starts from them (`--damage-in`: the
/// damaged part's effect acts, the carried words are the car's own at the start), a service park's repairs of those
/// parts edit the words, and the stage after that starts whole.
#[test]
fn a_championship_stage_on_the_physical_car_carries_its_damage_through_a_service() {
    use rbr_gameplay::car_damage::{self, Rules};
    let (Some(rsf), Some(ngp)) = (std::env::var_os("RBR_RSF").map(PathBuf::from), std::env::var_os("RBR_NGP_PHYSICS"))
    else {
        eprintln!("RBR_RSF or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    let dir = std::env::temp_dir().join(format!("phys-championship-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (damage_file, result_file) = (dir.join("out.dmg"), dir.join("result.txt"));
    let realistic = rbr_gameplay::race_options::DamageLevel::Realistic;
    let rally = |damage_in: Option<PathBuf>| Fiesta {
        damage: Some(realistic),
        aids: true,
        championship: Some(damage_in),
        ..Fiesta::default()
    };

    // SS1: the start waits for the confirm, a crash, the retire; the files go out.
    let (out, result) = (damage_file.clone(), result_file.clone());
    with_fiesta_live(rally(None), None, None, move |live| {
        assert_eq!(live.game().flow().mode(), rbr_gameplay::flow::FlowMode::CHAMPIONSHIP);
        live.pace(f64::from(rbr_recording::STEP_SECONDS));
        // The countdown holds for the confirm.
        for _ in 0..1000 {
            live.answer(&Input::default().to_bytes()).unwrap();
        }
        let start = live.next_step();
        for _ in 0..300 {
            live.answer(&Input::default().to_bytes()).unwrap();
        }
        assert_eq!(
            (live.next_step(), live.game().stage().state()),
            (start, State::Countdown),
            "no go without the confirm"
        );
        let stopped = drive_stage_on(live, 9000, |live| damage_records(live).0.iter().any(|&d| d > 0.0));
        assert!(stopped < 9000, "no damage after {stopped} answers straight on");
        // A bit longer: the crash's parts settle.
        drive_stage_on(live, 200, |_| false);
        live.answer(&Input { flags: RETIRE, ..Input::default() }.to_bytes()).unwrap();
        let end = live.game().end_now();
        assert!(!end.finished(), "retired: {end:?}");
        crate::rally::write(&live.stage_out(end, false), Some(&out), Some(&result)).unwrap();
    });
    let report = rbr_season::rally::StageReport::parse(&std::fs::read_to_string(&result_file).unwrap());
    assert!(!report.end.finished() && report.end.end_race.time > 0.0, "{report:?}");
    let carried = crate::rally::read_damage(&damage_file).unwrap();
    let worn: Vec<u32> = (10..=171u32)
        .filter(|&id| car_damage::level(&carried, id, Rules::Ngp) > 0 && (id < 101 || (id - 101) % 20 <= 10))
        .collect();
    eprintln!("SS1 left the parts {worn:?}, drivable {}", report.drivable);
    assert!(!worn.is_empty(), "the crash wore no part");

    // SS2: the same words in, the car stands on them.
    let effects = {
        let (file, out) = (damage_file.clone(), carried.clone());
        let seen = std::sync::Arc::new(std::sync::Mutex::new(None));
        let sink = seen.clone();
        with_fiesta_live(rally(Some(file)), None, None, move |live| {
            let damage = live.physical().unwrap().damage().unwrap();
            // The zones, the floats and every part's level are the words that came in (a status word of the tail, the
            // stage's end, is not).
            let (now, ids) = (damage.carried(), (10..=171u32));
            assert_eq!((now.zones, now.floats), (out.zones, out.floats), "the zones are the car's at the start");
            assert!(ids
                .into_iter()
                .all(|id| car_damage::level(&now, id, Rules::Ngp) == car_damage::level(&out, id, Rules::Ngp)));
            *sink.lock().unwrap() = Some((live.physical().unwrap().damaged_parts(), damage.effects()));
        });
        let seen = seen.lock().unwrap().take();
        seen.expect("SS2 booted")
    };
    eprintln!("SS2 starts with effects {:?}", effects.1);

    // The service park: every worn part ordered, repaired, the words saved.
    let pack = ["Ford_Fiesta_Rally2_ngp7", "Ford_Fiesta_Rally2_ngp7.zip"]
        .iter()
        .map(|n| rsf.join("rsfdata/cars").join(n))
        .find(|p| p.exists())
        .unwrap();
    let parts = rbr_season::service::repair_parts_of(&rbr_formats::car_pack::Pack::open(&pack).unwrap())
        .unwrap_or_else(|| rbr_season::service::repair_parts_in(std::path::Path::new(&ngp), 5))
        .unwrap();
    let mut rand = rbr_gameplay::crt::CrtRand::srand(7);
    let mut park = rbr_season::service::ServicePark::open(
        rbr_season::service::ServiceKind::Long,
        &parts,
        Default::default(),
        Rules::Physical,
        &mut rand,
        carried.clone(),
    );
    // Selecting a row toggles it: a part under an ordered one is covered already, and selecting it would take the
    // order off its ancestor.
    for row in park.rows() {
        if park.covering(row).is_none() {
            park.toggle(row);
        }
    }
    assert!(park.start(), "the park has orders");
    for _ in 0..200_000 {
        park.tick(0.5);
        if matches!(park.state, rbr_season::service::ParkState::Closed { .. }) {
            break;
        }
    }
    assert!(matches!(park.state, rbr_season::service::ParkState::Closed { .. }), "the park closes");
    let repaired = park.damage.clone();
    let left: Vec<u32> =
        worn.iter().copied().filter(|&id| car_damage::level(&repaired, id, Rules::Physical) > 0).collect();
    eprintln!("the service left {left:?} of {worn:?}");
    assert!(left.is_empty(), "the service left worn parts: {left:?}");
    // The exe's gearbox repair (`CGearboxDamage::Vf04`, 0x5005f0) leaves the factor (+0x3aa0): ours mends it whole.
    assert_eq!(repaired.get(0x3AA0), Some(1.0f32.to_bits()), "the gearbox's factor is whole again");
    let repaired_file = dir.join("repaired.dmg");
    std::fs::write(&repaired_file, repaired.to_bytes()).unwrap();

    // SS3: the repaired words in: no effect from a mended part.
    let seen = std::sync::Arc::new(std::sync::Mutex::new(None));
    let sink = seen.clone();
    with_fiesta_live(rally(Some(repaired_file)), None, None, move |live| {
        let damage = live.physical().unwrap().damage().unwrap();
        *sink.lock().unwrap() = Some((live.physical().unwrap().damaged_parts(), damage.effects()));
    });
    let after = seen.lock().unwrap().take().expect("SS3 booted");
    eprintln!("SS3 starts with effects {:?}", after.1);
    assert!(effects.0 && effects.1.starter_gone, "the crash's starter acts at SS2: {:?}", effects.1);
    // Every part mended, the gearbox's factor too: no effect acts.
    assert_eq!(after.1, rerbr_car_physics::damage::Effects::NONE, "the mended parts still act");
    let _ = std::fs::remove_dir_all(&dir);
}
