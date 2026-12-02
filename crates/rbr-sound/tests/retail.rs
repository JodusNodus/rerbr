//! The retail sound data every model plays (`RBR_DATA`, and `RBR_PATCH` for the 1.02 `audio.ini`): each car's bank
//! loads, with the tyre, rumble, wetness, gravel-hit, off-road, impact, suspension, exhaust, fire and countdown samples and the co-driver's English words, numbers and damage
//! calls decoded; the scripted events' samples; the service park's banks.

use rbr_formats::data::Data;
use rbr_sound::data::CarBank;
use rbr_sound::menu::{MenuBank, MenuMixer};

#[test]
fn every_car_bank_loads_with_the_codriver() {
    let Some(data) = Data::from_env() else {
        eprintln!("RBR_DATA is not set; skipped");
        return;
    };
    for car in 0..8 {
        let bank = CarBank::load(&data, car).unwrap_or_else(|e| panic!("car {car}: {e}"));
        assert!(bank.surfaces.iter().flatten().all(|w| !w.samples.is_empty()), "car {car}: a surface loop is empty");
        assert_eq!((bank.offroad.len(), bank.ranged.len(), bank.screams.len()), (7, 20, 2));
        assert!(!bank.go.samples.is_empty());
        let counts =
            [&bank.grus, &bank.squeaks, &bank.bottomings, &bank.exhaust_pops, &bank.pops, &bank.bangs].map(Vec::len);
        assert_eq!(counts, [20, 18, 8, 11, 11, 6], "car {car}: effect banks");
        assert!([&bank.rumble, &bank.wetness, &bank.fire].iter().all(|w| !w.samples.is_empty()));
        let words = &bank.codriver.words;
        // Every word id but PLUS and MINUS (no takes in the archive) has at least one take.
        let silent: Vec<u32> = words.iter().filter(|(_, takes)| takes.is_empty()).map(|(&id, _)| id).collect();
        assert_eq!(silent.len(), 2, "car {car}: silent words {silent:x?}");
        assert!(words.len() >= 54);
        // The built-in co-driver's countdown (one to three), install or not.
        assert_eq!(bank.codriver.numbers.len(), 3);
        assert!(bank.codriver.damage[1..].iter().all(|w| w.rate > 0 && !w.samples.is_empty()));
        assert!(!bank.helicopter.samples.is_empty() && !bank.bird_hit.samples.is_empty());
    }
}

#[test]
fn the_service_park_plays() {
    let Some(data) = Data::from_env() else {
        eprintln!("RBR_DATA is not set; skipped");
        return;
    };
    let bank = MenuBank::load(&data).expect("menu bank");
    assert_eq!(bank.park.iter().map(Vec::len).collect::<Vec<_>>(), [1; 6]);
    let mut mixer = MenuMixer::new(bank, 44100, 1.0);
    mixer.set_park(true);
    let mut out = vec![[0.0; 2]; 44100 * 2];
    mixer.render(&mut out);
    let rms = (out[44100..].iter().map(|f| f[0] * f[0]).sum::<f32>() / 44100.0).sqrt();
    assert!(rms > 0.01, "rms {rms}");
}

#[test]
fn one_shots_are_refused_at_the_sound_limit_and_ranged_impacts_steal() {
    use rbr_sound::mixer::{Mixer, SOUND_LIMIT};
    use rbr_sound::voice::{Command, Shot};
    let Some(data) = Data::from_env() else {
        eprintln!("RBR_DATA is not set; skipped");
        return;
    };
    let bank = CarBank::load(&data, 0).expect("car 0");
    let mut mixer = Mixer::new(&bank, 44100, 1.0);
    let squeak = |i| Command::Shot { shot: Shot::Squeak(i), gain: 1.0 };
    // The requests until a frame all see its count: 9 sounds always count, so the squeaks filling the rest are made.
    let room = (SOUND_LIMIT - 9) as u32;
    mixer.apply(&(0..room as usize).map(squeak).collect::<Vec<_>>());
    mixer.render(&mut [[0.0; 2]; 64]);
    mixer.apply(&[Command::Frame]);
    mixer.apply(&[squeak(0), Command::Shot { shot: Shot::Ranged(0), gain: 1.0 }]);
    assert_eq!(mixer.tally()["Squeak"], [room, 1]);
    assert_eq!(mixer.tally()["Ranged"], [1, 0]);
}

#[test]
fn the_speech_queue_drops_nothing_past_ten_entries() {
    use rbr_sound::mixer::Mixer;
    use rbr_sound::voice::{Command, Speech};
    let Some(data) = Data::from_env() else {
        eprintln!("RBR_DATA is not set; skipped");
        return;
    };
    let bank = CarBank::load(&data, 0).expect("car 0");
    let mut mixer = Mixer::new(&bank, 44100, 1.0);
    let one = &bank.codriver.numbers[0];
    let seconds = one.samples.len() as f32 / one.rate as f32;
    mixer.apply(&[Command::Speech(Speech::Number(1)); 12]);
    // A little longer than the word: a word resampled to the output rate can end a few frames into the next block,
    // and the next word starts only at a block after the last ended.
    let mut block = vec![[0.0f32; 2]; (seconds * 44100.0) as usize + 64];
    // The 12th word plays after eleven others (the original's queue of 10 would be silent here).
    for _ in 0..11 {
        mixer.render(&mut block);
    }
    mixer.render(&mut block);
    assert!(block.iter().flatten().any(|s| s.abs() > 1e-4), "the twelfth queued word was dropped");
}

/// The school voice plays the briefing and a trigger id (`RBR_DATA`): the frame's stop, the pending-only flush
/// and the two priorities through the player, as the viewer feeds them.
#[test]
fn the_school_voice_plays_the_briefing_and_a_trigger() {
    use rbr_sound::voice::{Command, Speech};
    use rbr_sound::{Player, Sky, Volumes};
    let Some(data) = Data::from_env() else {
        eprintln!("RBR_DATA is not set; skipped");
        return;
    };
    let mut player = Player::offline(&data, 0, 44100, 1.0, Sky::default(), true, Volumes::default()).expect("player");
    player.load_school(&data).expect("school bank");
    // The briefing at priority 0, then a frame's stop and a trigger id at priority 1 after a flush.
    player.apply(&[Command::Speech(Speech::School { id: 294, priority: 0 })]);
    player.apply(&[Command::StopSpeech]);
    player.apply(&[Command::FlushSpeech, Command::Speech(Speech::School { id: 499, priority: 1 })]);
    let mut out = vec![[0.0f32; 2]; 44100 * 3];
    player.render(&mut out);
    let rms = (out.iter().map(|f| f[0] * f[0]).sum::<f32>() / out.len() as f32).sqrt();
    assert!(rms > 0.01, "rms {rms}");
}

/// The engine's firing period in samples at `rpm`, from the autocorrelation of its render about the expected lag.
fn firing_period(mixer: &mut rbr_sound::mixer::Mixer, rpm: u32) -> usize {
    use rbr_sound::engine::EngineNoise;
    use rbr_sound::voice::Command;
    let noise = EngineNoise { target_rpm: rpm, stopped: false, load: 50, cylinders: [true; 4], boost: 1.0 };
    // The slew moves 500 rpm per input.
    for _ in 0..40 {
        mixer.apply(&[Command::Engine(noise)]);
        mixer.render(&mut [[0.0; 2]; 2048]);
    }
    assert_eq!(mixer.rpm(), rpm);
    let mut out = vec![[0.0f32; 2]; 16384];
    mixer.apply(&[Command::Engine(noise)]);
    mixer.render(&mut out);
    let x: Vec<f32> = out.iter().map(|s| s[0] + s[1]).collect();
    let expected = (44100.0 / (rpm as f32 * 0.033_333_335)) as usize;
    let score = |lag: usize| x.iter().zip(&x[lag..]).map(|(a, b)| a * b).sum::<f32>();
    (expected * 4 / 5..expected * 6 / 5).max_by(|&a, &b| score(a).total_cmp(&score(b))).unwrap()
}

#[test]
fn the_engine_pitch_keeps_rising_past_9000_rpm() {
    use rbr_sound::mixer::Mixer;
    let Some(data) = Data::from_env() else {
        eprintln!("RBR_DATA is not set; skipped");
        return;
    };
    let bank = CarBank::load(&data, 0).expect("car 0");
    let mut mixer = Mixer::new(&bank, 44100, 1.0);
    let (at_9000, at_12000) = (firing_period(&mut mixer, 9000), firing_period(&mut mixer, 12000));
    eprintln!("firing period: {at_9000} samples at 9000 rpm, {at_12000} at 12000");
    assert!(at_12000 * 5 < at_9000 * 4, "the pitch stopped rising: {at_9000} then {at_12000}");
}

#[test]
fn the_wind_comes_through_the_cabin_low_pass_in_the_car() {
    use rbr_sound::mixer::{Mixer, LAYERS};
    use rbr_sound::voice::{Command, Loop};
    let Some(data) = Data::from_env() else {
        eprintln!("RBR_DATA is not set; skipped");
        return;
    };
    let bank = CarBank::load(&data, 0).expect("car 0");
    // The high band's share of the wind alone: the first difference's RMS over the signal's. The wind sample is dark
    // already (an RMS frequency near 320 Hz), so the 1 kHz low-pass takes only a few per cent off.
    let brightness = |inside: bool| {
        let mut mixer = Mixer::new(&bank, 44100, 1.0);
        mixer.solo = LAYERS.iter().position(|&l| l == "loops");
        mixer.apply(&[Command::Inside(inside), Command::Loop { voice: Loop::Wind, gain: 1.0, pitch: 1.0 }]);
        let mut out = vec![[0.0; 2]; 44100];
        mixer.render(&mut out);
        let s: Vec<f32> = out[4410..].iter().map(|f| f[0]).collect();
        let rms = |x: &mut dyn Iterator<Item = f32>| x.map(|v| v * v).sum::<f32>().sqrt();
        rms(&mut s.windows(2).map(|w| w[1] - w[0])) / rms(&mut s.iter().copied())
    };
    let (inside, outside) = (brightness(true), brightness(false));
    assert!(inside > 0.0 && inside < outside * 0.95, "inside {inside}, outside {outside}");
}
