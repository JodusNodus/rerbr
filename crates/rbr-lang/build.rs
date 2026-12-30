//! Turns `lang/*.json` into tables: English's keys sorted, and each language's texts in that order, English's where it
//! has none. A text that could not be shown right (an unknown key, a placeholder English does not have) fails the build.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;

use serde_json::Value;

const FORMS: [&str; 4] = ["one", "few", "many", "other"];

/// The texts under their keys: groups joined with a dot. An object of [`FORMS`] alone is a text's plural forms.
fn flatten(value: Value, key: String, out: &mut BTreeMap<String, BTreeMap<String, String>>) {
    match value {
        Value::String(text) => _ = out.insert(key, BTreeMap::from([("other".to_owned(), text)])),
        Value::Object(forms) if forms.contains_key("other") && forms.keys().all(|f| FORMS.contains(&f.as_str())) => {
            let forms =
                forms.into_iter().map(|(form, text)| (form, text.as_str().expect("a plural's text").to_owned()));
            _ = out.insert(key, forms.collect());
        }
        Value::Object(group) => {
            for (name, value) in group {
                flatten(value, if key.is_empty() { name } else { format!("{key}.{name}") }, out);
            }
        }
        _ => panic!("{key}: neither a text nor a group"),
    }
}

/// The `{name}`s in a text.
fn placeholders(text: &str) -> BTreeSet<&str> {
    text.split('{').skip(1).filter_map(|rest| rest.split_once('}')).map(|(name, _)| name).collect()
}

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=lang");
    let folder = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("lang");
    let mut languages = BTreeMap::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let code = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let text = std::fs::read_to_string(&path).unwrap();
        let mut texts = BTreeMap::new();
        flatten(serde_json::from_str(&text).unwrap_or_else(|e| panic!("{code}.json: {e}")), String::new(), &mut texts);
        languages.insert(code, texts);
    }
    // English first: the default.
    let english = languages.remove("en").expect("lang/en.json");
    for (code, texts) in &languages {
        for (key, forms) in texts {
            let known = english.get(key).unwrap_or_else(|| panic!("{code}.json: en.json has no {key}"));
            for text in forms.values() {
                let extra: Vec<_> = placeholders(text).difference(&placeholders(&known["other"])).copied().collect();
                assert!(extra.is_empty(), "{code}.json: {key}: English has no {extra:?}");
            }
        }
    }

    let mut out = String::from("pub(crate) static KEYS: &[(&str, &[&str])] = &[\n");
    for (key, forms) in &english {
        let names: Vec<_> = placeholders(&forms["other"]).into_iter().collect();
        writeln!(out, "    ({key:?}, &{names:?}),").unwrap();
    }
    out.push_str("];\npub static LANGUAGES: &[Language] = &[\n");
    for (code, texts) in std::iter::once(("en", &english)).chain(languages.iter().map(|(c, t)| (c.as_str(), t))) {
        let name = &texts.get("language").unwrap_or_else(|| panic!("{code}.json: no language"))["other"];
        writeln!(out, "    Language {{ code: {code:?}, name: {name:?}, texts: &[").unwrap();
        for (key, forms) in &english {
            let forms: Vec<_> = texts.get(key).unwrap_or(forms).iter().collect();
            writeln!(out, "        &{forms:?},").unwrap();
        }
        out.push_str("    ] },\n");
    }
    out.push_str("];\n");
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("tables.rs"), out).unwrap();
}
