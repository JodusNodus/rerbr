//! Sound playback checks. Only the school's speech needs installed data.

use rbr_formats::data::Data;
use rbr_sound::data::CarBank;

#[test]
fn one_shots_are_refused_at_the_sound_limit_and_ranged_impacts_steal() {
    use rbr_sound::mixer::{Mixer, SOUND_LIMIT};
    use rbr_sound::voice::{Command, Shot};
    let bank = CarBank::embedded().unwrap();
    let mut mixer = Mixer::new(&bank, 44100, rbr_sound::Volumes::default());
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
    let bank = CarBank::embedded().unwrap();
    let mut mixer = Mixer::new(&bank, 44100, rbr_sound::Volumes::default());
    let one = &bank.codriver.numbers[1];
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
    let mut player = Player::offline(
        rbr_sound::default_bank::for_car(&Default::default(), 5).unwrap(),
        44100,
        Sky::default(),
        true,
        Volumes::default(),
    )
    .expect("player");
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

#[test]
fn the_wind_comes_through_the_cabin_low_pass_in_the_car() {
    use rbr_sound::mixer::{Mixer, LAYERS};
    use rbr_sound::voice::{Command, Loop};
    let bank = CarBank::embedded().unwrap();
    // The high band's share of the wind alone: the first difference's RMS over the signal's. The wind sample is dark
    // already (an RMS frequency near 320 Hz), so the 1 kHz low-pass takes only a few per cent off.
    let brightness = |inside: bool| {
        let mut mixer = Mixer::new(&bank, 44100, rbr_sound::Volumes::default());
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
