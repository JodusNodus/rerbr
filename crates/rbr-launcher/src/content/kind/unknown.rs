//! Anything no kind recognised: the last of the kinds, so every source has an outcome.

use rbr_lang::t;

use super::{Ctx, Found, Item, Kind};
use crate::content::source::Source;
use crate::content::Outcome;

pub struct Unknown;

impl Kind for Unknown {
    fn detect(&self, _: &dyn Source) -> Option<Found> {
        Some(Found { tag: t!("content.unknown"), only: true, ..Found::new(t!("content.kind.unsupported")) })
    }

    fn add(&self, item: &Item, _: &Ctx) -> Vec<Outcome> {
        vec![Outcome::failed(&item.src.name(), item.found.label, item.found.tag)]
    }

    fn fallback(&self) -> bool {
        true
    }
}
