//! A program's options: the arguments a flag makes ([`Args`]) and the value read after one ([`Flag`]).

use std::fmt::Display;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::str::FromStr;

/// The one of `all` that `name` calls `text`.
pub fn named<T: Copy, N: AsRef<str>>(all: &[T], name: impl Fn(T) -> N, text: &str) -> Option<T> {
    all.iter().copied().find(|value| name(*value).as_ref() == text)
}

/// A flag being read: its name and the arguments after it. A missing value and a wrong one say what it `needs`.
pub struct Flag<'a> {
    pub name: &'a str,
    pub rest: &'a mut dyn Iterator<Item = String>,
}

impl Flag<'_> {
    pub fn text(&mut self, needs: &str) -> Result<String, String> {
        self.rest.next().ok_or_else(|| format!("{} needs {needs}", self.name))
    }

    pub fn path(&mut self, needs: &str) -> Result<PathBuf, String> {
        self.text(needs).map(PathBuf::from)
    }

    /// The value `parse` makes of the text.
    pub fn parsed<T>(&mut self, needs: &str, parse: impl FnOnce(&str) -> Option<T>) -> Result<T, String> {
        let text = self.text(needs)?;
        parse(&text).ok_or_else(|| format!("{} {text}: needs {needs}", self.name))
    }

    pub fn number<T: FromStr>(&mut self, needs: &str) -> Result<T, String> {
        self.parsed(needs, |text| text.parse().ok())
    }

    /// A number of `unit` in `range`.
    pub fn within<T: FromStr + PartialOrd + Display>(
        &mut self,
        unit: &str,
        range: RangeInclusive<T>,
    ) -> Result<T, String> {
        let needs = format!("{unit} from {} to {}", range.start(), range.end());
        self.parsed(&needs, |text| text.parse().ok().filter(|n| range.contains(n)))
    }

    pub fn on_off(&mut self) -> Result<bool, String> {
        self.one_of(&[true, false], |on| if on { "on" } else { "off" })
    }

    /// One of `all` by its `name`.
    pub fn one_of<T: Copy, N: AsRef<str>>(&mut self, all: &[T], name: impl Fn(T) -> N) -> Result<T, String> {
        let names: Vec<N> = all.iter().map(|value| name(*value)).collect();
        let needs = names.iter().map(N::as_ref).collect::<Vec<_>>().join(", ");
        self.parsed(&format!("one of {needs}"), |text| named(all, name, text))
    }
}
