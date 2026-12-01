//! The built-in co-driver pack's embedded sources: they load exactly like the same files on disk
//! (`sounds/codriver/`), and they fire on a retail and a BTB stage's notes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use rbr_formats::pacenote::codriver;
use rbr_formats::pacenote::notes::Note;
use rbr_sound::custom_codriver::CustomCoDriver;
use rbr_sound::preview;
use rbr_sound::voice::{Command, Speech};

fn disk_root() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/sounds/codriver"))
}

#[test]
fn embedded_pack_matches_its_sources_on_disk() {
    let root = disk_root();
    let (embedded, disk) = (rbr_sound::builtin::files(), codriver::Disk::new(&root));
    assert_eq!(codriver::voices_in(&embedded), codriver::voices(&root));
    assert_eq!(codriver::styles_in(&embedded), codriver::styles(&root));
    assert_eq!(codriver::range_sets_in(&embedded), codriver::range_sets(&root));
    assert_eq!(codriver::settings_in(&embedded), codriver::settings(&root));
    assert_eq!(codriver::strings_in(&embedded), codriver::strings(&root));
    let (a, b) = (
        codriver::load_in(&embedded, rbr_sound::builtin::STYLE, rbr_sound::builtin::RANGES).unwrap(),
        codriver::load(&root, rbr_sound::builtin::STYLE, rbr_sound::builtin::RANGES).unwrap(),
    );
    // `Calls` holds `HashMap`s: compare sorted keys and, per key, the parsed call.
    let sorted = |map: &std::collections::HashMap<u32, codriver::Call>| {
        let mut keys: Vec<u32> = map.keys().copied().collect();
        keys.sort();
        keys
    };
    assert_eq!(sorted(&a.notes), sorted(&b.notes));
    assert_eq!(a.notes, b.notes);
    assert_eq!(a.ranges, b.ranges);
    assert_eq!(a.named, b.named);
    let _ = disk;
}

#[test]
fn builtin_pack_loads_its_ladder_and_distances() {
    let calls = rbr_sound::builtin::calls().unwrap();
    for id in preview::LADDER {
        assert!(calls.notes.contains_key(&id), "ladder id {id} has no call");
    }
    assert!(!calls.notes.contains_key(&0xffc), "long stays silent");
    assert!(calls.ranges.contains_key(&100), "no 100 m distance call");
    // The mapping's load-bearing fallbacks share the more cautious takes.
    let file = |id: u32| calls.notes.get(&id).unwrap().sounds.first().cloned().unwrap();
    assert_eq!(file(5), "five_left.ogg", "grade 6 says 5");
    assert_eq!(file(26), "five_left.ogg", "flat says 5");
    assert_eq!(file(298), "opens.ogg");
    assert_eq!(file(22), "to_finish.ogg");
    assert_eq!(file(0xff8), "tightens.ogg");
    assert_eq!(file(0xffa), "dont_cut.ogg", "cut is forbidden: don't cut");
    assert_eq!(file(102), "one_left.ogg", "square left sounds like one");
    assert_eq!(file(112), "one_right.ogg", "square right sounds like one");
    assert_eq!(file(1), "two_left.ogg", "the 90-tagged one sounds like two");
    let (voice, _) = rbr_sound::custom_codriver::Voice::load_in(
        &rbr_sound::builtin::files(),
        rbr_sound::builtin::VOICE,
        rbr_sound::builtin::STYLE,
        rbr_sound::builtin::RANGES,
    )
    .unwrap();
    assert!(!voice.samples.is_empty());
}

/// Drive `notes` at 20 m/s to past the end and count the samples said (first
/// takes only, so the firing is deterministic).
fn drive(notes: Vec<Note>) -> (BTreeMap<String, usize>, usize) {
    let mut custom = CustomCoDriver::load_in(
        &rbr_sound::builtin::files(),
        rbr_sound::builtin::VOICE,
        rbr_sound::builtin::STYLE,
        rbr_sound::builtin::RANGES,
        notes,
        4.0,
    )
    .unwrap();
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

    // A BTB stage's own note file where the install has one (the shared install moves; skip without it).
    let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else {
        eprintln!("RBR_RSF is not set; BTB drive skipped");
        return;
    };
    let file = rsf.join("RX_CONTENT/Tracks/Bareyo/pacenotes.ini");
    if !file.is_file() {
        eprintln!("no {}; BTB drive skipped", file.display());
        return;
    }
    let notes = rbr_formats::pacenote::notes::read(&file).expect("Bareyo notes");
    let (said, fired) = drive(notes);
    let distinct: BTreeSet<_> = said.keys().collect();
    println!("Bareyo: {fired} spoken calls, {} distinct takes: {distinct:?}", distinct.len());
    assert_eq!(said.get("to_finish.ogg"), Some(&1), "the finish says to finish once");
    assert!(fired >= 40, "Bareyo says its corners and distances");
    assert!(said.keys().any(|s| s.starts_with("four_")), "a medium grade is said");
}
