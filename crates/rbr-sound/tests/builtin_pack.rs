//! The built-in co-driver pack (`base/Plugins/Pacenote`): it loads, its preview
//! ladder and distances are complete, and it fires on a retail stage and a
//! BTB stage's notes. Needs no game data for the load; the drives run only
//! with `RBR_DATA` (retail Tanner) and `RBR_RSF` (BTB Bareyo) set.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use rbr_formats::pacenote::notes::Note;
use rbr_sound::custom_codriver::{Choice, CustomCoDriver};
use rbr_sound::voice::{Command, Speech};

/// The shipped pack's folder (the repo's `base/`, two up from this crate).
fn pack_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../base/Plugins/Pacenote")
}

fn choice(notes: Option<PathBuf>) -> Choice {
    Choice {
        plugin: pack_dir(),
        voice: "sentient-mattress".into(),
        style: "Rbr.ini".into(),
        ranges: "Rbr.ini".into(),
        notes,
    }
}

/// Drive `notes` at 20 m/s to past the end and count the samples said (first
/// takes only, so the firing is deterministic).
fn drive(notes: Vec<Note>) -> (BTreeMap<String, usize>, usize) {
    let mut custom = CustomCoDriver::load(&choice(None), notes, 4.0).unwrap();
    let end = custom.notes().iter().map(|n| n.distance).fold(0.0f32, f32::max);
    let (mut said, mut fired) = (BTreeMap::new(), 0);
    let mut x = 0.0;
    while x < end + 200.0 {
        for command in custom.step(x, 20.0, || 0) {
            if let Command::Speech(Speech::Sample(k)) = command {
                *said.entry(custom.sample_name(k).unwrap_or("?").to_owned()).or_default() += 1;
                fired += 1;
            }
        }
        x += 10.0;
    }
    (said, fired)
}

#[test]
fn builtin_pack_loads_with_ladder_and_distances() {
    let dir = pack_dir();
    assert!(dir.is_dir(), "no {}", dir.display());
    let calls = rbr_formats::pacenote::codriver::load(&dir, "Rbr.ini", "Rbr.ini").unwrap();
    for id in rbr_sound::preview::LADDER {
        assert!(calls.notes.contains_key(&id), "ladder id {id} has no call");
    }
    for metres in (40..=200).step_by(10) {
        let call = calls.ranges.get(&metres).unwrap_or_else(|| panic!("no {metres} m distance call"));
        assert_eq!(call.sounds.len(), 1, "{metres} m");
    }
    // The mapping's load-bearing fallbacks share the more cautious takes.
    let file = |id: u32| calls.notes.get(&id).unwrap().sounds.first().cloned().unwrap();
    assert_eq!(file(5), "five_left.ogg", "grade 6 says 5");
    assert_eq!(file(26), "five_left.ogg", "flat says 5");
    assert_eq!(file(298), "opens.ogg");
    assert_eq!(file(22), "to_finish.ogg");
    assert_eq!(file(0xff8), "tightens.ogg");
    assert_eq!(file(0xffa), "dont_cut.ogg", "cut is forbidden: don't cut");
    assert!(!calls.notes.contains_key(&0xffc), "long stays silent");
    assert_eq!(calls.notes.get(&1).unwrap().sounds.first().unwrap(), "two_left.ogg");
}

#[test]
fn builtin_pack_fires_on_retail_and_btb_notes() {
    let Some(data) = std::env::var_os("RBR_DATA").map(PathBuf::from) else {
        eprintln!("RBR_DATA is not set; skipped");
        return;
    };
    // Retail Tanner's own keys.
    let bytes = std::fs::read(data.join("Maps/track-54_E.dls")).expect("Tanner .dls");
    let markers = rbr_formats::markers::parse(&bytes).expect("Tanner markers");
    let notes: Vec<Note> = markers.keys.into_iter().map(Note::from).collect();
    let (said, fired) = drive(notes);
    let distinct: BTreeSet<_> = said.keys().collect();
    println!("Tanner: {fired} spoken calls, {} distinct takes: {distinct:?}", distinct.len());
    assert_eq!(said.get("to_finish.ogg"), Some(&1), "the finish says to finish once");
    assert!(fired >= 40, "Tanner says its corners, crests and distances");
    assert!(said.keys().any(|s| s.starts_with("five_")), "a fast grade falls back to 5");

    // BTB Bareyo's own note file.
    let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else {
        eprintln!("RBR_RSF is not set; BTB drive skipped");
        return;
    };
    let file = rsf.join("RX_CONTENT/Tracks/Bareyo/pacenotes.ini");
    let notes = rbr_formats::pacenote::notes::read(&file).expect("Bareyo notes");
    // Bareyo's file plays through the pack's choice, not the stage keys.
    let mut custom = CustomCoDriver::load(&choice(Some(file)), Vec::new(), 4.0).unwrap();
    let end = notes.iter().map(|n| n.distance).fold(0.0f32, f32::max);
    let (mut said, mut fired) = (BTreeMap::<String, usize>::new(), 0usize);
    let mut x = 0.0;
    while x < end + 200.0 {
        for command in custom.step(x, 20.0, || 0) {
            if let Command::Speech(Speech::Sample(k)) = command {
                *said.entry(custom.sample_name(k).unwrap_or("?").to_owned()).or_default() += 1;
                fired += 1;
            }
        }
        x += 10.0;
    }
    let distinct: BTreeSet<_> = said.keys().collect();
    println!("Bareyo: {fired} spoken calls, {} distinct takes: {distinct:?}", distinct.len());
    assert!(fired >= 20, "Bareyo says its corners and crests");
}
