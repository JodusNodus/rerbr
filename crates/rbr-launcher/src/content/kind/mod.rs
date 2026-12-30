//! The kinds of content the Add knows, one module each: how to recognise it in a [`Source`], and how to add it. A new
//! kind is one module here and one line in the registry (`super::KINDS`).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use super::source::{Entry, Source};
use super::Outcome;
use crate::archive::within;
use crate::job::{Progress, Report};

pub mod ac;
pub mod btb;
pub mod car;
pub mod classic;
pub mod codriver;
pub mod disc;
pub mod ngp;
pub mod pack;
pub mod skin;
pub mod unknown;

/// What a kind found in a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// What it is, for the player.
    pub label: &'static str,
    /// A word the kind keeps for itself (a car piece's role, a refusal's reason).
    pub tag: &'static str,
    /// Where in the source it is: one path of parts each (a BTB stage's folder).
    pub at: Vec<Vec<String>>,
    /// It is all the source is: no other kind is asked.
    pub only: bool,
}

impl Found {
    pub fn new(label: &'static str) -> Found {
        Found { label, tag: "", at: Vec::new(), only: false }
    }
}

/// A source and what a kind found in it.
pub struct Item<'a> {
    pub src: &'a dyn Source,
    pub found: Found,
}

/// What the launcher lists, for the kinds that give a thing a number (classic stages).
#[derive(Debug, Clone, Default)]
pub struct Known {
    /// The numbers of the listed maps: the retail ones, the game folder's stages, the player's BTB and added stages.
    pub numbers: Vec<u32>,
    /// The cars a skin can dress.
    pub cars: Vec<skin::Target>,
    /// The cars a sound can be for.
    pub sounds: Vec<crate::car_sounds::Target>,
}

/// What a kind needs to add: the player's folder, what is listed, the progress report and the cancel flag.
pub struct Ctx<'a> {
    pub home: &'a Path,
    pub known: &'a Known,
    pub report: Report<'a>,
    pub cancel: &'a AtomicBool,
}

impl Ctx<'_> {
    pub fn step(&self, step: &'static str) {
        (self.report)(&Progress { step, ..Progress::default() });
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

pub trait Kind: Sync {
    /// What the source holds of this kind, if anything.
    fn detect(&self, src: &dyn Source) -> Option<Found>;

    /// Adds what was found in one source: an outcome for each thing.
    fn add(&self, item: &Item, ctx: &Ctx) -> Vec<Outcome>;

    /// Adds what was found in all the sources: kinds that put sources together (car pieces) override it.
    fn add_all(&self, items: &[Item], ctx: &Ctx) -> Vec<Outcome> {
        let one = |item: &Item| match ctx.cancelled() {
            true => vec![Outcome::failed(&item.src.name(), item.found.label, crate::job::CANCELLED)],
            false => self.add(item, ctx),
        };
        items.iter().flat_map(one).collect()
    }

    /// Asked only when no other kind found anything: a refusal, or a skin (a car model and a stage have textures too).
    fn fallback(&self) -> bool {
        false
    }
}

/// File endings that are never copied from a stage or a pack.
const PROGRAMS: [&str; 9] = ["exe", "dll", "msi", "bat", "cmd", "com", "scr", "sh", "so"];

/// Whether `name` ends as one of [`PROGRAMS`].
pub fn program(name: &str) -> bool {
    ends_in(name, &PROGRAMS)
}

fn ends_in(name: &str, endings: &[&str]) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| endings.iter().any(|s| e.eq_ignore_ascii_case(s)))
}

/// The entries below `dir` whose file ending is not in `skipped` (ignoring case).
fn wanted<'a>(src: &'a dyn Source, dir: &[String], skipped: &[&str]) -> Vec<&'a Entry> {
    let skip = |name: &String| ends_in(name, skipped);
    src.entries().iter().filter(|e| within(&e.path, dir) && !e.path.last().is_some_and(skip)).collect()
}
