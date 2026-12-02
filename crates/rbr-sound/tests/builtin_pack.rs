//! The built-in co-driver pack's sources (`sounds/codriver/`): they load, their preview
//! ladder and distances are complete, and they fire on a retail stage and a
//! BTB stage's notes. Needs no game data for the load; the drives run only
//! with `RBR_DATA` (retail Tanner) and `RBR_RSF` (BTB Bareyo) set.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use rbr_formats::pacenote::notes::Note;
use rbr_sound::custom_codriver::{Choice, CustomCoDriver};
use rbr_sound::voice::{Command, Speech};

/// The pack's sources: what `build.rs` zips into the launcher.
fn pack_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sounds/codriver")
}

/// The pack's voice folder (`build_pack.py`'s `VOICE_DIR`).
const VOICE: &str = "kokoro-daniel";

fn choice(notes: Option<PathBuf>) -> Choice {
    Choice { plugin: pack_dir(), voice: VOICE.into(), style: "Rbr.ini".into(), ranges: "Rbr.ini".into(), notes }
}

/// Drive the pack with stage keys `notes` (or the note file `file`) at 20 m/s to past the end and count the
/// samples said (first takes only, so the firing is deterministic).
fn drive(notes: Vec<Note>, file: Option<PathBuf>) -> (BTreeMap<String, usize>, usize) {
    let mut custom = CustomCoDriver::load(&choice(file), notes, 4.0).unwrap();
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
    for metres in (30..=200).step_by(10).chain([250, 300, 400, 500, 1000]) {
        assert!(calls.ranges.contains_key(&metres), "no {metres} m distance call");
    }
    // Every take is a file of the voice.
    let voice = dir.join("sounds").join(VOICE);
    for call in calls.notes.values().chain(calls.named.values()).chain(calls.ranges.values()) {
        for file in &call.sounds {
            assert!(voice.join(file).is_file(), "{}: no {file}", call.name);
        }
    }
    // Each grade says its own word, and every 1.02 modifier and link has a call.
    let file = |id: u32| calls.notes.get(&id).unwrap().sounds.first().cloned().unwrap();
    for (id, take) in [(0, "hairpin_left"), (102, "one_left"), (1, "two_left"), (4, "five_left"), (5, "six_left")] {
        assert_eq!(file(id), format!("{take}.ogg"), "id {id}");
    }
    assert_eq!(file(26), "flat_left.ogg");
    assert_eq!(file(0xffa), "cut.ogg");
    assert_eq!(file(0xffc), "long.ogg");
    for name in rbr_formats::pacenote::notes::MODIFIERS.iter().map(|m| m.1).filter(|n| !n.is_empty()) {
        assert!(calls.by_name(name).is_some(), "modifier {name} has no call");
    }
    for link in ["AND", "INTO", "ONTO"] {
        assert!(calls.by_name(link).is_some_and(|c| !c.sounds.is_empty()), "link {link} has no take");
    }
}

/// Every id the Pacenote plugin's English styles define has a call in the pack (`calls.tsv` leaves out these).
#[test]
fn builtin_pack_covers_every_plugin_id() {
    let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else {
        eprintln!("RBR_RSF is not set; skipped");
        return;
    };
    let plugin = rsf.join("Plugins/Pacenote");
    let ours = rbr_formats::pacenote::codriver::load(&pack_dir(), "Rbr.ini", "Rbr.ini").unwrap();
    let left_out = ["LINE_CHANGE", "NIU_HAE", "NIU_HANG"];
    let mut styles: Vec<String> = std::fs::read_dir(plugin.join("config/pacenotes"))
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|f| f.ends_with(".ini") && !["-cz.ini", "-fr.ini", "-hu.ini"].iter().any(|l| f.ends_with(l)))
        .collect();
    styles.sort();
    assert!(styles.len() >= 5, "the plugin's English styles: {styles:?}");
    let mut missing = BTreeSet::new();
    for style in &styles {
        let theirs = rbr_formats::pacenote::codriver::load(&plugin, style, "Rbr.ini").unwrap();
        for (id, call) in &theirs.notes {
            // The distance call and the settings ids are never spoken as themselves.
            let spoken = *id != rbr_formats::pacenote::notes::id::DISTANCE_CALL && *id < 0xfea;
            if spoken && !ours.notes.contains_key(id) && !left_out.contains(&call.name.as_str()) {
                missing.insert((*id, call.name.clone()));
            }
        }
    }
    assert!(missing.is_empty(), "{} plugin ids without a call: {missing:?}", missing.len());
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
    let (said, fired) = drive(notes, None);
    let distinct: BTreeSet<_> = said.keys().collect();
    println!("Tanner: {fired} spoken calls, {} distinct takes: {distinct:?}", distinct.len());
    assert_eq!(said.get("finish.ogg"), Some(&1), "the finish says finish once");
    assert!(fired >= 40, "Tanner says its corners, crests and distances");
    assert!(
        said.keys().any(|s| s.starts_with("six_") || s.starts_with("flat_")),
        "the fast grades say their own words"
    );

    // BTB Bareyo's own note file.
    let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else {
        eprintln!("RBR_RSF is not set; BTB drive skipped");
        return;
    };
    let file = rsf.join("RX_CONTENT/Tracks/Bareyo/pacenotes.ini");
    // Bareyo's file plays through the pack's choice, not the stage keys.
    let (said, fired) = drive(Vec::new(), Some(file));
    let distinct: BTreeSet<_> = said.keys().collect();
    println!("Bareyo: {fired} spoken calls, {} distinct takes: {distinct:?}", distinct.len());
    assert!(fired >= 20, "Bareyo says its corners and crests");
}
