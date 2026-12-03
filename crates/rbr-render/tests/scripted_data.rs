//! The scripted events on retail data (`RBR_DATA`) and a recording (`RBR_RECORDINGS`): the car-flip spectators at
//! `drive-rcv-help-corolla-34`'s recovery, and on `drive-v6-gravel-206-64` our rescue helicopter (`rbr_render::rescue`)
//! and forced bird strikes. The helicopter needs the longer drive: it lands 19.5 s after the call.

use glam::Vec3;
use rbr_formats::data::Data;
use rbr_render::characters::load::Options;
use rbr_render::characters::scripted::Event;
use rbr_render::characters::Characters;
use rbr_render::playback::Drive;
use rbr_render::stage;
use std::path::PathBuf;

/// The stage's collision mesh, for the characters' load.
fn probe(data: &Data, name: &str) -> Option<std::sync::Arc<rbr_render::stage_probe::StageProbe>> {
    rbr_render::stage_probe::StageProbe::load(data, name).map(std::sync::Arc::new)
}

fn setup(name: &str, drive: &str, options: Options) -> Option<(Characters, Drive)> {
    let data = Data::from_env()?;
    let recordings = PathBuf::from(std::env::var_os("RBR_RECORDINGS")?);
    let maps = data.install().join("Maps");
    let mut stage = stage::load(&maps, name, Default::default()).expect("stage");
    let characters = Characters::load_with(&data, name, &mut stage, options, probe(&data, name)).expect("characters");
    let bytes = std::fs::read(recordings.join(format!("{drive}.bin"))).expect("the recording");
    Some((characters, Drive::parse(&bytes).expect("drive")))
}

/// The events of a drive's frames.
fn events(characters: &mut Characters, drive: &Drive) -> Vec<(u32, Event)> {
    let mut events = Vec::new();
    for (end, sample) in drive.frames() {
        let car = characters.on_line(sample);
        characters.step(end, car);
        events.extend(characters.take_events().into_iter().map(|e| (sample.step, e)));
    }
    events
}

#[test]
fn the_flip_spectators_follow_the_recovery() {
    let Some((mut characters, drive)) = setup("track-34_E", "drive-rcv-help-corolla-34", Options::default()) else {
        return;
    };
    let events = events(&mut characters, &drive);
    let flips: Vec<_> =
        events.iter().filter(|(_, e)| matches!(e, Event::FlipStart(_) | Event::FlipEnd)).copied().collect();
    // The emit is on the frame that ends at post 1957; the HUD time is the drive's (7 ms a step): 1 s later, 3.5 s on.
    assert_eq!(flips, [(2099, Event::FlipStart(1)), (2599, Event::FlipEnd)], "{events:?}");
}

#[test]
fn the_flip_helpers_push_through_the_flip() {
    let Some((mut characters, drive)) = setup("track-34_E", "drive-rcv-help-corolla-34", Options::default()) else {
        return;
    };
    // Our three helpers of the flip's group (of five) push from its start to its end, the push clip looping.
    let flip_clips = |c: &Characters| -> Vec<_> {
        c.states()
            .into_iter()
            .filter(|s| s.load == "ours:flip" && s.clip.is_some())
            .map(|s| (s.clip, s.started))
            .collect()
    };
    let mut at_start = None;
    for (end, sample) in drive.frames() {
        let car = characters.on_line(sample);
        characters.step(end, car);
        let started = characters.take_events().contains(&Event::FlipStart(1));
        match (sample.step, &at_start) {
            (2099, _) if started => at_start = Some(flip_clips(&characters)),
            (2099..2599, Some(clips)) => assert_eq!(&flip_clips(&characters), clips, "step {}", sample.step),
            _ => {}
        }
    }
    assert_eq!(at_start.map(|c| c.len()), Some(3), "three helpers started");
}

/// Our rescue helicopter (`rbr_render::rescue`) called at step 700 of `drive-v6-gravel-206-64`: planned on clear
/// ground off the road near the car, the same on a second run; the helicam runs for the flow's 24 s; landed on its
/// site by 20 s after the call.
#[test]
fn the_rescue_helicopter_lands_on_clear_ground_near_the_car() {
    use rbr_render::rescue::{site, Helicopter, HELICOPTER_TIME};
    let (Some(data), Some(recordings)) = (Data::from_env(), std::env::var_os("RBR_RECORDINGS")) else { return };
    let bytes = std::fs::read(PathBuf::from(recordings).join("drive-v6-gravel-206-64.bin")).expect("the recording");
    let drive = Drive::parse(&bytes).expect("drive");
    let frames: Vec<_> = drive.frames().collect();
    let run = || {
        let mut stage = stage::load(&data.install().join("Maps"), "track-64_E", Default::default()).expect("stage");
        let mut rescue = Helicopter::load(&data, "track-64_E", &mut stage, 1).expect("the helicopter");
        rescue.locate(&stage);
        let probe = rbr_render::stage_probe::StageProbe::load(&data, "track-64_E").map(std::sync::Arc::new);
        let posts = rbr_render::roadside::Roadside::load(&data, "track-64_E", probe.clone()).posts().to_vec();
        rescue.set_ground(probe, posts);
        rescue.set_rescue_step(Some(700));
        let mut seen = Vec::new();
        for (k, &(end, sample)) in frames.iter().enumerate() {
            rescue.follow(frames.iter().copied(), k, &stage, Vec::new);
            let called = rescue.take_events().into_iter().find_map(|e| match e {
                Event::RescueCalled(at) => Some(at),
                _ => None,
            });
            seen.push((end, sample.step, called, rescue.position(), rescue.active()));
        }
        (seen, rescue.plan().cloned())
    };
    let (seen, plan) = run();
    let plan = plan.expect("called");
    assert_eq!(plan.tier, site::Tier::Clear, "{plan:?}");
    let call = seen.iter().position(|s| s.2.is_some()).expect("called");
    assert_eq!(seen[call].1, 700);
    let at = seen[call].2.unwrap();
    let car = frames[call].1.car.position;
    let near = Vec3::new(at.x - car[0], 0.0, at.z - car[1]).length();
    assert!((15.0..=95.0).contains(&near), "{near}");
    for &(end, step, _, position, active) in &seen[call..] {
        let t = (end - seen[call].0) as f32;
        assert_eq!(active, t < HELICOPTER_TIME, "step {step}");
        if t > 20.0 {
            assert!(position.unwrap().distance(at) < 2.0, "step {step}");
        }
    }
    assert_eq!(run().1.unwrap(), plan, "the same plan again");
}

#[test]
fn every_bird_strike_of_track_64_strikes_once_at_the_car() {
    let options = Options { birdstrike: true, ..Options::default() };
    let Some((mut characters, drive)) = setup("track-64_E", "drive-v6-gravel-206-64", options) else { return };
    let mut strikes = Vec::new();
    for (end, sample) in drive.frames() {
        let car = characters.on_line(sample);
        let [x, y, z] = sample.car.position;
        let at = Vec3::new(x, z, y);
        // A camera behind the car, looking along its way: the visibility cells in view run their scripts.
        let ahead = car.map_or(Vec3::Z, |c| c.direction);
        let eye = at - ahead * 6.0 + Vec3::Y * 2.0;
        characters
            .look(&[rbr_render::coords::projection(1.0, 16.0 / 9.0) * rbr_render::coords::view_matrix(eye, ahead)]);
        characters.step(end, car);
        for event in characters.take_events() {
            if let Event::Birdstrike(p) = event {
                strikes.push((sample.step, p.distance(at)));
            }
        }
    }
    // The six items' plain trigger keys (no animation channel names them); each strikes once, next to the car. The
    // step within a key's few hundred depends on where the bird's idle clip is when it fires (the clips run while
    // the bird's cell is in view).
    let steps: Vec<u32> = strikes.iter().map(|s| s.0).collect();
    assert_eq!(steps, [4492, 9479, 21620, 22931, 29782, 44061], "{strikes:?}");
    assert!(strikes.iter().all(|s| s.1 < 5.0), "{strikes:?}");
}
