//! A co-driver mod of the RSF install (`RBR_RSF`'s `Plugins/Pacenote`, `PaceNote.ini`'s voice) calls a stage: the
//! MyPacenotes notes of Tanner, driven through at 25 m/s, and the stage's own `.dls` keys (`RBR_DATA`). Skipped
//! without them. In the `Numeric.ini` style: the plugin's `Rbr.ini` leaves its corners and distances to 1.02's own voice
//! ("legacy sound"), which is gone.

use std::path::PathBuf;

use rbr_formats::data::Data;
use rbr_formats::pacenote::{codriver, notes as pacenotes};
use rbr_sound::custom_codriver::{Choice, CustomCoDriver};
use rbr_sound::voice::{Command, Speech};

/// The calls of a drive from 0 to `end` m at 25 m/s, a 7 ms step at a time, as sample names.
fn drive(custom: &mut CustomCoDriver, end: f32) -> Vec<String> {
    let (mut x, mut said) = (0.0, Vec::new());
    while x < end {
        for command in custom.step(x, 25.0, || 0) {
            said.push(match command {
                Command::Speech(Speech::Sample(k)) => custom.sample_name(k).unwrap_or("?").to_owned(),
                other => panic!("{other:?}"),
            });
        }
        x += 25.0 * 0.007;
    }
    said
}

#[test]
fn the_installed_voice_calls_mypacenotes_and_dls_notes() {
    let Some(root) = std::env::var_os("RBR_RSF").map(PathBuf::from) else {
        eprintln!("RBR_RSF is not set; skipped");
        return;
    };
    let Some(plugin) = codriver::plugin_dir(&root) else {
        eprintln!("{}: no Plugins/Pacenote; skipped", root.display());
        return;
    };
    let Some(data) = Data::from_env() else {
        eprintln!("RBR_DATA is not set; skipped");
        return;
    };
    let notes = pacenotes::my_pacenotes_dir(&root).and_then(|dir| pacenotes::my_pacenotes(&dir, &["Tanner"]));
    let choice = Choice {
        plugin,
        style: "Numeric.ini".into(),
        ranges: "Extended.ini".into(),
        notes: notes.clone(),
        ..Choice::default()
    };
    if notes.is_some() {
        let mut custom = CustomCoDriver::load(&data, "track-54_O", &choice, 4.0).unwrap();
        let said = drive(&mut custom, 9000.0);
        eprintln!("{} calls: {}", said.len(), said[..said.len().min(60)].join(" "));
        assert!(said.len() > 100 && !said.iter().any(|s| s == "?"));
    }
    let mut custom = CustomCoDriver::load(&data, "track-54_O", &Choice { notes: None, ..choice }, 4.0).unwrap();
    let said = drive(&mut custom, 9000.0);
    eprintln!("{} calls on the .dls notes: {}", said.len(), said[..said.len().min(60)].join(" "));
    assert!(said.len() > 100);
}
