//! The built-in co-driver pack's sources (`sounds/codriver/`): they load, their preview
//! ladder and distances are complete, and they fire on a retail stage and a
//! BTB stage's notes. Needs no game data for the load; the drives run only
//! with `RBR_DATA` (retail Tanner) and `RBR_RSF` (BTB Bareyo, where installed) set.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use rbr_formats::data::Data;
use rbr_sound::custom_codriver::{Choice, CustomCoDriver};
use rbr_sound::voice::{Command, Speech};

/// The pack's sources: what `build.rs` zips into the launcher.
fn pack_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sounds/codriver")
}

/// The pack's voice folder (`build_pack.py`'s `VOICE_DIR`).
const VOICE: &str = "kokoro-daniel";

/// Drive the pack with the stage keys of `track-54_E` (or the note file `file`) at 20 m/s to past the end and count the
/// samples said (first takes only, so the firing is deterministic).
fn drive(data: &Data, file: Option<PathBuf>) -> (BTreeMap<String, usize>, usize) {
    let choice = Choice { plugin: pack_dir(), voice: Some(VOICE.into()), notes: file, ..Choice::default() };
    let mut custom = CustomCoDriver::load(data, "track-54_E", &choice, 4.0).unwrap();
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

/// The call styles the pack carries: the default and one for each convention (`build_pack.py`'s `STYLES`), each
/// the same ids as the default with every take a file of the voice, and its own texts for the corners.
#[test]
fn builtin_pack_styles_each_cover_the_default_ids() {
    let dir = pack_dir();
    let styles = rbr_formats::pacenote::codriver::styles(&dir);
    assert_eq!(
        styles,
        [
            "Descriptive.ini",
            "Numeric-Descending-Swapped.ini",
            "Numeric-Descending.ini",
            "Numeric-Swapped.ini",
            "Rbr.ini"
        ]
    );
    let strings = rbr_formats::pacenote::codriver::strings(&dir);
    let default = rbr_formats::pacenote::codriver::load(&dir, "Rbr.ini", "Rbr.ini").unwrap();
    let voice = dir.join("sounds").join(VOICE);
    let said = |calls: &rbr_formats::pacenote::codriver::Calls| -> Vec<String> {
        rbr_sound::preview::LADDER.iter().map(|id| strings[&calls.notes[id].name.to_uppercase()].clone()).collect()
    };
    let mut ladders = BTreeSet::new();
    for style in &styles {
        let calls = rbr_formats::pacenote::codriver::load(&dir, style, "Rbr.ini").unwrap();
        let ids: BTreeSet<_> = calls.notes.keys().collect();
        assert_eq!(ids, default.notes.keys().collect::<BTreeSet<_>>(), "{style}: another set of ids");
        assert_eq!(
            calls.named.keys().collect::<BTreeSet<_>>(),
            default.named.keys().collect::<BTreeSet<_>>(),
            "{style}"
        );
        for call in calls.notes.values().chain(calls.named.values()).chain(calls.ranges.values()) {
            assert!(!call.sounds.is_empty(), "{style}: {} has no take", call.name);
            for file in &call.sounds {
                assert!(voice.join(file).is_file(), "{style}: {}: no {file}", call.name);
            }
        }
        for call in calls.notes.values().chain(calls.named.values()) {
            assert!(strings.contains_key(&call.name.to_uppercase()), "{style}: {} has no text", call.name);
        }
        ladders.insert(said(&calls));
    }
    assert_eq!(ladders.len(), styles.len(), "each style says its corners its own way: {ladders:?}");
    let default_said = said(&default);
    assert_eq!(default_said[1], "One left");
    let words = said(&rbr_formats::pacenote::codriver::load(&dir, "Descriptive.ini", "Rbr.ini").unwrap());
    assert_eq!(
        words,
        ["Hairpin left", "Bad left", "Square left", "K left", "Medium left", "Fast left", "Easy left", "Flat left"]
    );
}

/// The calls that play one clip between them, in every community pack too (`build_pack.py`'s `TWINS`): the not-in-use
/// and no-link twins of a call, and the words style's grade words that are also driving calls.
const TWINS: [&[&str]; 23] = [
    &["CARE", "CARE_NOLINK"],
    &["CAUTION", "CAUTION_NOLINK"],
    &["OVERCREST", "OVERCREST_NOLINK"],
    &["CREST", "NIU_BROW"],
    &["SMALL_CREST", "NIU_SMALL_CREST_FABZ"],
    &["BRAKE_AND", "NIU_BRAKE_JATKUU"],
    &["L_FOOT_BRAKING", "NIU_DAB"],
    &["DIP", "NIU_COMPRESSION"],
    &["DROPS", "NIU_STEEP_DROP"],
    &["FENCE_IN", "NIU_BARRIER_IN"],
    &["FENCE_OUT", "NIU_BARRIER_OUT"],
    &["FLATOUT", "FLAT_SCALE"],
    &["ICY", "NIU_ICE"],
    &["INSIDE", "NIU_IN"],
    &["LATE", "NIU_LOIVA_ALKU"],
    &["NIU_EXACT", "PRECISE", "NIU_WATCH"],
    &["EASY", "EASY_SCALE"],
    &["FAST", "FAST_SCALE"],
    &["BAD", "SLOW_SCALE"],
    &["NIU_POST", "DONTBLOCK"],
    &["20", "DIST21"],
    &["NIU_LONGLONG", "VERY_LONG"],
    &["NIU_WATER", "NIU_PUDDLE"],
];

/// In every style every call plays its own clip: none is skipped (`Voice::skipped`), and no two calls share a clip
/// but the twins.
#[test]
fn builtin_pack_calls_play_their_own_clips_in_every_style() {
    let dir = pack_dir();
    for style in rbr_formats::pacenote::codriver::styles(&dir) {
        let (voice, calls) = rbr_sound::custom_codriver::Voice::load(&dir, VOICE, &style, "Rbr.ini").unwrap();
        assert!(voice.skipped.is_empty(), "{style}: no take for {:?}", voice.skipped);
        let mut by_clip: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        for call in calls.notes.values().chain(calls.named.values()) {
            assert!(!call.sounds.is_empty(), "{style}: {} has no take", call.name);
            let name = call.name.split_once('_').filter(|(tag, _)| ["NS", "ND", "NDS", "DE"].contains(tag));
            by_clip
                .entry(call.sounds[0].as_str())
                .or_default()
                .insert(name.map_or(call.name.as_str(), |(_, rest)| rest).to_owned());
        }
        for (clip, names) in by_clip.iter().filter(|(_, names)| names.len() > 1) {
            assert!(
                TWINS.iter().any(|twin| twin.iter().all(|t| names.contains(*t)) && twin.len() == names.len()),
                "{style}: {clip} is said by {names:?}"
            );
        }
    }
}

/// Every id the Pacenote plugin's English styles define has a call in every style of the pack (`calls.tsv` leaves out
/// these).
#[test]
fn builtin_pack_covers_every_plugin_id() {
    let Some(rsf) = std::env::var_os("RBR_RSF").map(PathBuf::from) else {
        eprintln!("RBR_RSF is not set; skipped");
        return;
    };
    let plugin = rsf.join("Plugins/Pacenote");
    let ours: Vec<_> = rbr_formats::pacenote::codriver::styles(&pack_dir())
        .iter()
        .map(|style| (style.clone(), rbr_formats::pacenote::codriver::load(&pack_dir(), style, "Rbr.ini").unwrap()))
        .collect();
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
            for (ours, calls) in &ours {
                if spoken && !calls.notes.contains_key(id) && !left_out.contains(&call.name.as_str()) {
                    missing.insert((ours.clone(), *id, call.name.clone()));
                }
            }
        }
    }
    assert!(missing.is_empty(), "{} plugin ids without a call: {missing:?}", missing.len());
}

#[test]
fn builtin_pack_fires_on_retail_and_btb_notes() {
    let Some(data) = Data::from_env() else {
        eprintln!("RBR_DATA is not set; skipped");
        return;
    };
    // Retail Tanner's own keys.
    let (said, fired) = drive(&data, None);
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
    if !file.is_file() {
        eprintln!("{}: not installed; BTB drive skipped", file.display());
        return;
    }
    // Bareyo's file plays through the pack's choice, not the stage keys.
    let (said, fired) = drive(&data, Some(file));
    let distinct: BTreeSet<_> = said.keys().collect();
    println!("Bareyo: {fired} spoken calls, {} distinct takes: {distinct:?}", distinct.len());
    assert!(fired >= 20, "Bareyo says its corners and crests");
}
