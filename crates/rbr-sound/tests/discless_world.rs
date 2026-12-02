//! The disc-less bank (`CarBank::without_audio_dat`, phase 4c): every filled voice
//! plays, the out-of-scope and unfound ones stay silent. Needs no install: the
//! `Data` sits on an empty dir, so `audio.dat` is missing.

use rbr_formats::data::Data;
use rbr_sound::data::{CarBank, Wave};

fn empty_data() -> Data {
    let dir = std::env::temp_dir().join("rbr-sound-discless-world-test");
    std::fs::create_dir_all(&dir).unwrap();
    Data::new(dir, None)
}

fn sounding(w: &Wave) -> bool {
    w.rate == 44100 && w.samples.iter().any(|s| *s != 0.0)
}

/// dBFS RMS of a wave.
fn dbfs(w: &Wave) -> f32 {
    20.0 * (w.samples.iter().map(|s| s * s).sum::<f32>() / w.samples.len().max(1) as f32).sqrt().max(1e-9).log10()
        - 20.0 * 32768.0f32.log10()
}

#[test]
fn the_discless_bank_plays_the_world_and_effects() {
    let bank = CarBank::load(&empty_data(), 0).expect("disc-less bank");
    // World and ambience: wind, birds, siren, helicopter, bird hit.
    assert!(sounding(&bank.wind));
    assert_eq!(bank.birds.len(), 7);
    assert!(bank.birds.iter().all(sounding));
    assert!(sounding(&bank.siren));
    assert!(sounding(&bank.helicopter));
    assert!(sounding(&bank.bird_hit));
    // Effects: go, ignition, gear changes, transmission, turbo, blow-off.
    assert!(sounding(&bank.go));
    assert!(sounding(&bank.ignition));
    assert_eq!(bank.gear_changes.len(), 3);
    assert!(bank.gear_changes.iter().all(sounding));
    assert!(sounding(&bank.transmission));
    assert!(sounding(&bank.turbo));
    assert!(sounding(&bank.blow_off));
    // Damage and wear: driveshafts, dog rings, pops, bangs, fire, cooler, grus, squeaks.
    assert_eq!(bank.drive_shafts.len(), 13);
    assert!(bank.drive_shafts.iter().all(sounding));
    assert_eq!(bank.dog_rings.len(), 8);
    assert!(bank.dog_rings.iter().all(sounding));
    for set in [&bank.exhaust_pops, &bank.pops] {
        assert_eq!(set.len(), 11);
        assert!(set.iter().all(sounding));
    }
    assert_eq!(bank.bangs.len(), 6);
    assert!(bank.bangs.iter().all(sounding));
    assert!(sounding(&bank.fire));
    assert!(sounding(&bank.cooler));
    assert_eq!(bank.grus.len(), 20);
    assert!(bank.grus.iter().all(sounding));
    assert_eq!(bank.squeaks.len(), 18);
    assert!(bank.squeaks.iter().all(sounding));
    // The 1.02 wiper timer path reads the bank's array (the glass path has its own).
    assert!(bank.wiper.iter().all(sounding));
    // Screams grunt; the ranged crashes stay silent (no clean source, size budget).
    assert_eq!(bank.screams.len(), 2);
    assert!(bank.screams.iter().all(sounding));
    assert!(bank.ranged.is_empty());
    // Every filled voice sits in a sane level band (retail voices measure -24 to -6 dBFS).
    let filled: Vec<&Wave> = [&bank.wind, &bank.siren, &bank.helicopter, &bank.bird_hit, &bank.go]
        .into_iter()
        .chain(&bank.birds)
        .chain(&bank.gear_changes)
        .chain([&bank.transmission, &bank.turbo, &bank.blow_off])
        .chain(&bank.drive_shafts)
        .chain(&bank.dog_rings)
        .chain(&bank.exhaust_pops)
        .chain(&bank.pops)
        .chain(&bank.bangs)
        .chain([&bank.fire, &bank.ignition, &bank.cooler])
        .chain(&bank.grus)
        .chain(&bank.squeaks)
        .chain(&bank.screams)
        .chain(&bank.wiper)
        .collect();
    assert_eq!(filled.len(), 5 + 7 + 3 + 3 + 13 + 8 + 11 + 11 + 6 + 3 + 20 + 18 + 2 + 3);
    for w in filled {
        let level = dbfs(w);
        assert!((-30.0..-3.0).contains(&level), "level {level:.1} dBFS");
    }
    // Out of scope (engine synth, 4a; contact sound, 4b) and the co-driver stay silent.
    assert!(bank.engine.banks.is_empty());
    // Only tarmac's skid loop is embedded (since the squeal trial); the rest is 4b.
    for (m, s) in [0, 1, 2].iter().flat_map(|&m| [0, 1].iter().map(move |&s| (m, s))) {
        assert_eq!(sounding(&bank.surfaces[m][s]), m == 1 && s == 1, "surface {m} skid {s}");
    }
    assert!(bank.offroad.is_empty() && !sounding(&bank.rumble) && !sounding(&bank.wetness));
    assert!(bank.codriver.words.is_empty());
}
