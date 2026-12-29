//! Anything no kind recognised: the last of the kinds, so every source has an outcome.

use super::{Ctx, Found, Item, Kind};
use crate::content::source::{Entry, Source};
use crate::content::Outcome;

pub const UNKNOWN: &str =
    "not recognised: ReRBR adds stages (BTB, classic, Assetto Corsa tracks), NGP car packs, car sounds, \
                           skins, co-drivers, pace notes, NGP and the game disc";

/// An Unreal container: a mod is read with the game it is made for, so it is added there.
const ACR_MOD: &str = "looks like an Assetto Corsa Rally mod: unpack it, then choose Assetto Corsa Rally under From \
                       games you own and add its folder there";

pub struct Unknown;

impl Kind for Unknown {
    fn detect(&self, src: &dyn Source) -> Option<Found> {
        let container = |e: &Entry| e.path.last().is_some_and(|name| name.to_lowercase().ends_with(".utoc"));
        let tag = if src.entries().iter().any(container) { ACR_MOD } else { UNKNOWN };
        Some(Found { tag, only: true, ..Found::new("not supported") })
    }

    fn add(&self, item: &Item, _: &Ctx) -> Vec<Outcome> {
        vec![Outcome::failed(&item.src.name(), item.found.label, item.found.tag)]
    }

    fn fallback(&self) -> bool {
        true
    }
}
