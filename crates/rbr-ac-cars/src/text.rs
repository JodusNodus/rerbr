//! AC's file syntax: `.ini` (sections, `key=value`, `;` and `//` comments anywhere on a line, keys and sections
//! case-insensitive, a repeated key's last value wins as in the game's reader) and `.lut` (`x|y` per line).
use std::collections::HashMap;

#[derive(Debug, Default)]
pub struct Ini {
    sections: HashMap<String, HashMap<String, String>>,
}

impl Ini {
    pub fn parse(text: &str) -> Ini {
        let mut ini = Ini::default();
        let mut section = String::new();
        for raw in text.trim_start_matches('\u{feff}').lines() {
            let line = raw.split(';').next().unwrap_or("");
            let line = line.split("//").next().unwrap_or("").trim();
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.split_once(']')).map(|(n, _)| n) {
                section = name.trim().to_uppercase();
            } else if let Some((k, v)) = line.split_once('=') {
                ini.sections.entry(section.clone()).or_default().insert(k.trim().to_uppercase(), v.trim().to_owned());
            }
        }
        ini
    }

    pub fn str(&self, section: &str, key: &str) -> Option<&str> {
        self.sections.get(&section.to_uppercase())?.get(&key.to_uppercase()).map(String::as_str)
    }

    /// The value's leading number (`STEER_LOCK=396 (2.2)` is 396, as the game reads it).
    pub fn f64(&self, section: &str, key: &str) -> Option<f64> {
        self.str(section, key)?.split(',').next()?.split_whitespace().next()?.parse().ok()
    }

    /// A comma list of numbers (`0.1, 0.2, 0.3`).
    pub fn vec3(&self, section: &str, key: &str) -> Option<[f64; 3]> {
        let v: Vec<f64> = self.str(section, key)?.split(',').filter_map(|s| s.trim().parse().ok()).collect();
        (v.len() == 3).then(|| [v[0], v[1], v[2]])
    }

    pub fn has_section(&self, section: &str) -> bool {
        self.sections.contains_key(&section.to_uppercase())
    }
}

/// A `.lut`: `x|y` pairs, sorted by x as written.
pub fn lut(text: &str) -> Vec<(f64, f64)> {
    text.lines()
        .filter_map(|l| {
            let l = l.split(';').next()?.trim();
            let (x, y) = l.split_once('|')?;
            Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
        })
        .collect()
}

/// Linear interpolation on a `.lut`, held at its ends.
pub fn interp(table: &[(f64, f64)], x: f64) -> f64 {
    match table {
        [] => 0.0,
        [(_, y)] => *y,
        _ if x <= table[0].0 => table[0].1,
        _ => table.windows(2).find(|w| x <= w[1].0).map_or(table[table.len() - 1].1, |w| {
            let t = (x - w[0].0) / (w[1].0 - w[0].0);
            w[0].1 + t * (w[1].1 - w[0].1)
        }),
    }
}
