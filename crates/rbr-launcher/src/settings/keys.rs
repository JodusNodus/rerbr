//! The `[launcher]` section: its keys read ([`Keys`]) and written ([`Line`]). Each group of settings reads its own with
//! `read`, where a key left out or not understood stays as the group has it, and writes them with `lines`.

use std::ops::RangeInclusive;
use std::str::FromStr;

use rbr_formats::ini;
use rbr_render::options::named;

use crate::pages::Choice;

/// A key and its text; one without is left out of the file.
pub type Line = (&'static str, Option<String>);

/// The section's values.
pub struct Keys<'a>(Option<&'a ini::Section>);

impl<'a> Keys<'a> {
    pub fn of(sections: &'a [ini::Section]) -> Self {
        Keys(sections.iter().find(|s| s.name == "launcher"))
    }

    /// The key's text, when the section sets it.
    pub fn get(&self, key: &str) -> Option<String> {
        self.0.and_then(|s| s.get(key)).map(str::to_owned)
    }

    /// An `on`/`off` switch.
    pub fn on_off(&self, key: &str) -> Option<bool> {
        self.one_of(key, &[true, false], on_off_word)
    }

    /// A [`Choice`] by its settings word.
    pub fn choice<T: Choice>(&self, key: &str) -> Option<T> {
        self.parsed(key, T::parse)
    }

    /// One of `all` by its `name`.
    pub fn one_of<T: Copy, N: AsRef<str>>(&self, key: &str, all: &[T], name: impl Fn(T) -> N) -> Option<T> {
        named(all, name, &self.get(key)?)
    }

    /// A value parsed from its text.
    pub fn parsed<T>(&self, key: &str, parse: impl FnOnce(&str) -> Option<T>) -> Option<T> {
        self.get(key).as_deref().and_then(parse)
    }

    /// A number as written.
    pub fn number<T: FromStr>(&self, key: &str) -> Option<T> {
        self.parsed(key, |v| v.parse().ok())
    }

    /// A number within `range`.
    pub fn ranged<T: FromStr + PartialOrd>(&self, key: &str, range: RangeInclusive<T>) -> Option<T> {
        self.number(key).filter(|v| range.contains(v))
    }

    /// One of the numbers `offered`.
    pub fn offered<T: FromStr + PartialEq>(&self, key: &str, offered: &[T]) -> Option<T> {
        self.number(key).filter(|v| offered.contains(v))
    }

    /// A word that must not be empty.
    pub fn word(&self, key: &str) -> Option<String> {
        self.get(key).filter(|v| !v.is_empty())
    }

    /// A `|` list of names, in file order.
    pub fn names(&self, key: &str) -> Vec<String> {
        self.get(key)
            .map(|v| v.split('|').map(str::trim).filter(|c| !c.is_empty()).map(str::to_owned).collect())
            .unwrap_or_default()
    }

    /// A `,` list of ids, in file order.
    pub fn ids(&self, key: &str) -> Vec<u32> {
        self.get(key).map(|v| v.split(',').filter_map(|m| m.trim().parse().ok()).collect()).unwrap_or_default()
    }
}

pub fn on_off_word(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}

/// A value as it writes itself: a number or a word.
pub fn text(value: impl ToString) -> Option<String> {
    Some(value.to_string())
}

pub fn on_off(value: bool) -> Option<String> {
    text(on_off_word(value))
}

/// A [`Choice`]'s settings word.
pub fn choice(value: impl Choice) -> Option<String> {
    text(value.name())
}

/// A `|` list of names, when any.
pub fn joined_names(names: &[String]) -> Option<String> {
    (!names.is_empty()).then(|| names.join("|"))
}

/// A `,` list of ids, when any.
pub fn joined_ids(ids: &[u32]) -> Option<String> {
    (!ids.is_empty()).then(|| ids.iter().map(u32::to_string).collect::<Vec<_>>().join(","))
}
