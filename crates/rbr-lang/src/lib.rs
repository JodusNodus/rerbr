//! The texts a player reads, one JSON file per language (`lang/<code>.json`), built in. [`t!`] gives a text by its key
//! in the language chosen ([`set`]). English is complete; another language shows English where it has no text yet.
//!
//! ```
//! use rbr_lang::t;
//! assert_eq!(t!("language"), "English");
//! ```
//!
//! A `{name}` in a text takes the argument of that name, already formatted. A text that counts takes `count` and has a
//! form for each plural its language knows (`one`, `few`, `many`, `other`). A key that `en.json` does not have, or
//! arguments that are not its text's, do not compile.

use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering};

include!(concat!(env!("OUT_DIR"), "/tables.rs"));

/// A language's file.
#[derive(Debug)]
pub struct Language {
    /// Its file's name, an ISO 639-1 code.
    pub code: &'static str,
    /// Its name in itself.
    pub name: &'static str,
    /// The texts in the keys' order, each its plural forms by name (`other` alone when it does not count).
    texts: &'static [&'static [(&'static str, &'static str)]],
}

impl PartialEq for Language {
    fn eq(&self, other: &Self) -> bool {
        self.code == other.code
    }
}

impl Default for &'static Language {
    fn default() -> Self {
        &LANGUAGES[0]
    }
}

static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// The language the texts are in: English until another is [`set`].
pub fn current() -> &'static Language {
    &LANGUAGES[CURRENT.load(Ordering::Relaxed)]
}

/// The language of `code`, if there is one.
pub fn by_code(code: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|language| language.code == code)
}

/// Shows the texts in `language` from now on.
pub fn set(language: &'static Language) {
    let at = LANGUAGES.iter().position(|l| l == language);
    CURRENT.store(at.unwrap_or(0), Ordering::Relaxed);
}

/// The text of a key, a `&'static str`; with arguments (`t!("drive.on", stage = name)`) a `String`.
#[macro_export]
macro_rules! t {
    ($key:literal) => {
        $crate::text(const { $crate::index($key, &[]) })
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::fill(
            const { $crate::index($key, &[$(stringify!($name)),+]) },
            &[$((stringify!($name), &$value)),+],
        )
    };
}

/// Where `key` is in the tables; [`t!`] runs it at compile time, where a panic is an error at the call.
#[doc(hidden)]
pub const fn index(key: &str, arguments: &[&str]) -> usize {
    let (mut low, mut high) = (0, KEYS.len());
    while low < high {
        let middle = (low + high) / 2;
        match compare(KEYS[middle].0, key) {
            0 => {
                let names = KEYS[middle].1;
                assert!(names.len() == arguments.len(), "the text in lang/en.json takes other arguments");
                let mut i = 0;
                while i < names.len() {
                    let mut j = 0;
                    while j < arguments.len() && compare(names[i], arguments[j]) != 0 {
                        j += 1;
                    }
                    assert!(j < arguments.len(), "the text in lang/en.json takes other arguments");
                    i += 1;
                }
                return middle;
            }
            1.. => high = middle,
            _ => low = middle + 1,
        }
    }
    panic!("lang/en.json has no such key")
}

/// The sign of `a` against `b`, in the byte order the keys are sorted in.
const fn compare(a: &str, b: &str) -> i32 {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut i = 0;
    while i < a.len() && i < b.len() {
        if a[i] != b[i] {
            return a[i] as i32 - b[i] as i32;
        }
        i += 1;
    }
    a.len() as i32 - b.len() as i32
}

#[doc(hidden)]
pub fn text(index: usize) -> &'static str {
    form(current().texts[index], "other")
}

#[doc(hidden)]
pub fn fill(index: usize, arguments: &[(&str, &dyn Display)]) -> String {
    let arguments: Vec<(&str, String)> = arguments.iter().map(|(name, value)| (*name, value.to_string())).collect();
    let language = current();
    let count = arguments.iter().find(|(name, _)| *name == "count").and_then(|(_, n)| n.parse().ok());
    put(form(language.texts[index], count.map_or("other", |n| plural(language.code, n))), &arguments)
}

/// The text of the plural form `name`, or of `other`, which every text has.
fn form(forms: &'static [(&'static str, &'static str)], name: &str) -> &'static str {
    let of = |name: &str| forms.iter().find(|(form, _)| *form == name).map(|(_, text)| *text);
    of(name).or_else(|| of("other")).unwrap_or_default()
}

/// The plural form `n` takes in the language of `code` (Unicode CLDR's cardinal rules): a language whose rule is not
/// English's gets an arm here.
fn plural(_code: &str, n: u64) -> &'static str {
    if n == 1 {
        "one"
    } else {
        "other"
    }
}

/// `text` with its `{name}`s replaced, in one pass: a value with braces in it is left alone.
fn put(text: &str, arguments: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        let named = after.split_once('}').and_then(|(name, tail)| {
            arguments.iter().find(|(argument, _)| *argument == name).map(|(_, value)| (value, tail))
        });
        rest = match named {
            Some((value, tail)) => {
                out.push_str(value);
                tail
            }
            None => {
                out.push('{');
                after
            }
        };
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_with_braces_is_not_filled_again() {
        let arguments = [("car", "{stage}".to_owned()), ("stage", "Joukkovaara".to_owned())];
        assert_eq!(put("{stage}: {car} {other", &arguments), "Joukkovaara: {stage} {other");
    }

    /// A key no code names is a text translators would work on for nothing.
    #[test]
    fn every_text_is_used() {
        fn sources(folder: &std::path::Path, out: &mut String) {
            for path in std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
                if path.is_dir() {
                    sources(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push_str(&std::fs::read_to_string(path).unwrap());
                }
            }
        }
        let mut code = String::new();
        for krate in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).unwrap() {
            let source = krate.unwrap().path().join("src");
            if source.is_dir() {
                sources(&source, &mut code);
            }
        }
        let used: std::collections::HashSet<&str> = code
            .split("t!(")
            .skip(1)
            .filter_map(|call| call.trim_start().strip_prefix('"')?.split('"').next())
            .collect();
        let unused: Vec<_> = KEYS.iter().map(|(key, _)| *key).filter(|key| !used.contains(key)).collect();
        assert!(unused.is_empty(), "no code uses {unused:?}");
    }
}
