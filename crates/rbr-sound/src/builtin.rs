//! The built-in co-driver pack: SentientMattress's CC BY 4.0 "Rally Co-Driver Pacenote Cues" (see
//! `sounds/codriver/`, `sounds/CREDITS.md`), embedded in the binary. It is the disc-less default: the co-driver when
//! no retail co-driver exists (no plugin, no `audio.dat`).
//!
//! The pack's sources stay in the format [`crate::custom_codriver`] reads (a Pacenote plugin folder); `build.rs`
//! embeds them as bytes and this module reads them through [`Provider`], sharing [`rbr_formats`]' one tree-walk
//! with the on-disk packs.

use rbr_formats::pacenote::codriver::{self, Calls};
use rbr_formats::pacenote::notes::Note;

use crate::custom_codriver::CustomCoDriver;
use crate::preview::{self, Preview};

/// The embedded voice, style and range set (the pack's only ones; `PaceNote.ini` and `Rbr.ini` name them too).
pub const VOICE: &str = "sentient-mattress";
pub const STYLE: &str = "Rbr.ini";
pub const RANGES: &str = "Rbr.ini";

/// The built-in pack's embedded sources, as the `rbr_formats` provider reads them.
pub struct Provider;

include!(concat!(env!("OUT_DIR"), "/codriver_registry.rs"));

impl codriver::Files for Provider {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let (_, bytes) = FILES.iter().find(|(p, _)| *p == path)?;
        Some(bytes.to_vec())
    }

    fn children(&self, dir: &str) -> Option<Vec<String>> {
        let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
        let mut out: Vec<String> = FILES
            .iter()
            .filter_map(|(p, _)| p.strip_prefix(&prefix))
            .filter(|rest| !rest.is_empty())
            .map(|rest| rest.split('/').next().unwrap().to_owned())
            .collect();
        out.sort();
        out.dedup();
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    }
}

/// The provider reading the embedded sources.
pub fn files() -> impl codriver::Files {
    Provider
}

/// The built-in pack's voices, styles and range sets (one each), and `PaceNote.ini`'s settings.
pub fn voices() -> Vec<String> {
    codriver::voices_in(&Provider)
}

/// [`voices`] for the styles.
pub fn styles() -> Vec<String> {
    codriver::styles_in(&Provider)
}

/// [`voices`] for the range sets.
pub fn range_sets() -> Vec<String> {
    codriver::range_sets_in(&Provider)
}

/// [`voices`] for `PaceNote.ini`'s settings.
pub fn settings() -> codriver::Settings {
    codriver::settings_in(&Provider)
}

/// The built-in pack's calls: [`STYLE`] and [`RANGES`] read from the embedded sources.
pub fn calls() -> Result<Calls, String> {
    codriver::load_in(&Provider, STYLE, RANGES)
}

/// The built-in co-driver on the stage's own notes `note_list` ([`crate::custom_codriver::stage_notes`]).
pub fn load(note_list: Vec<Note>, callout_time: f32) -> Result<CustomCoDriver, String> {
    CustomCoDriver::load_in(&Provider, VOICE, STYLE, RANGES, note_list, callout_time)
}

/// [`load`] without the voice (no samples are read), for the HUD.
pub fn load_for_hud(note_list: Vec<Note>, callout_time: f32) -> Result<CustomCoDriver, String> {
    CustomCoDriver::load_for_hud_in(&Provider, STYLE, RANGES, note_list, callout_time)
}

/// [`load`]'s voice saying the preview ladder and one distance call.
pub fn preview() -> Result<Preview, String> {
    preview::custom_preview_in(&Provider, VOICE, STYLE, RANGES)
}
