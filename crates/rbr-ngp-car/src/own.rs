//! A car's own NGP values, `ngp.json` beside its `car.json`: every value the fill writes ([`crate::fill`]) and none of the
//! pack it was filled from, so a car of ours goes out without another car's data. [`Own::of`] makes them from the car's
//! core, [`Own::lay_over`] puts them into a pack the player has, which gives the rest (the tyres' own data, lights, body
//! parts).

use crate::fill::{file_names, nearest_to, Peer, Want, SURFACES, WHEELS};
use crate::lsp_patch::Lsp;
use rbr_car_spec::car::{Car, Namespace, NsFile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The file's name in a car's folder.
pub const FILE: &str = "ngp.json";
const FORMAT: u32 = 1;

/// A file's values: block path (`/` between the blocks), then key, to the value's text.
type Blocks = BTreeMap<String, BTreeMap<String, String>>;

/// NGP's tyre grip (`Performance_NGP`, 1 where a surface is not named) by surface, front and rear: what brings the car on
/// NGP nearest our own physics.
pub type Grip = BTreeMap<String, [f64; 2]>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Own {
    pub format: u32,
    /// Per file of a pack; `*` in a name stands for each surface that does not state the value itself.
    pub files: BTreeMap<String, Blocks>,
}

/// The surface a file is for and its name with `*` in the surface's place.
fn any_surface(file: &str) -> Option<(&'static str, String)> {
    SURFACES.iter().find(|s| file.contains(**s)).map(|s| (*s, file.replace(s, "*")))
}

impl Own {
    /// The values of `car` with the tyres' `grip`, filled from two of `peers` as unlike as its drive layout allows: the two
    /// must agree, or a value of the pack's got into them.
    pub fn of(car: &Car, grip: &Grip, peers: &[Peer]) -> Result<Own, String> {
        let near = nearest_to(peers, &Want::from_core(car)?, usize::MAX)?;
        let (first, last) = (near[0], near[near.len() - 1]);
        let mut files = values(car, first)?;
        if first.name != last.name {
            let other = values(car, last)?;
            for (file, path, key, value) in entries(&files) {
                let theirs = other.get(file).and_then(|f| f.get(path)?.get(key));
                if !theirs.is_some_and(|v| same(v, value)) {
                    return Err(format!(
                        "{file} {path}/{key} depends on the pack: {value} from {}, {} from {}",
                        first.name,
                        theirs.map_or("none", |v| v),
                        last.name
                    ));
                }
            }
        }
        for (surface, axles) in grip {
            let file = files.get_mut(&format!("{surface}.lsp")).ok_or_else(|| format!("grip on {surface:?}"))?;
            for (w, (wheel, ..)) in WHEELS.into_iter().enumerate() {
                let tyre = file.get_mut(&format!("{wheel}/Tyre")).ok_or("no tyres")?;
                tyre.insert("Performance_NGP".into(), crate::format_value(axles[w / 2]));
            }
        }
        Ok(Own { format: FORMAT, files: shared(files) })
    }

    pub fn read(path: &Path) -> Result<Own, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let own: Own = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        if own.format != FORMAT {
            return Err(format!("{}: format {}, this version reads {FORMAT}", path.display(), own.format));
        }
        Ok(own)
    }

    /// `car` with the `ngp` namespace these values make over the pack of `peers` nearest it, its core as it is. Which pack
    /// it is does not change how the car drives (`notes/ngp-fill.md`).
    pub fn lay_over(&self, car: &Car, peers: &[Peer]) -> Result<Car, String> {
        let peer = nearest_to(peers, &Want::from_core(car)?, 1)?[0];
        let mut files = Vec::new();
        for name in file_names() {
            let mut lsp = Lsp::new(peer.files.get(&name).ok_or_else(|| format!("{} has no {name}", peer.name))?.text());
            let put = |lsp: &mut Lsp, blocks: Option<&Blocks>, add: bool| -> Result<(), String> {
                for (path, values) in blocks.into_iter().flatten() {
                    let path: Vec<&str> = path.split('/').filter(|b| !b.is_empty()).collect();
                    if add && path == ["CAR_ROOT", "Drive"] {
                        lsp.ensure_drive()?;
                    }
                    for (key, value) in values {
                        match lsp.get(&path, key) {
                            Ok(_) => lsp.set(&path, key, value),
                            Err(_) if add => lsp.insert_first(&path, key, value),
                            Err(_) => Ok(()),
                        }
                        .map_err(|e| format!("{name}: {e}"))?;
                    }
                }
                Ok(())
            };
            // Some packs restate values of the common file per surface: those take the car's too.
            if SURFACES.iter().any(|s| name == format!("{s}.lsp")) {
                put(&mut lsp, self.files.get("common.lsp"), false)?;
            }
            if let Some((_, any)) = any_surface(&name) {
                put(&mut lsp, self.files.get(&any), true)?;
            }
            put(&mut lsp, self.files.get(&name), true)?;
            let lines = lsp.text.split('\n').map(str::to_owned).collect();
            files.push(NsFile { name, encoding: None, lines });
        }
        let mut out = car.clone();
        out.namespaces.insert(crate::NAMESPACE.to_owned(), Namespace { files });
        Ok(out)
    }
}

/// Every value as `(file, block path, key, value)`.
fn entries(files: &BTreeMap<String, Blocks>) -> impl Iterator<Item = (&str, &str, &str, &String)> {
    files.iter().flat_map(|(file, blocks)| {
        blocks.iter().flat_map(move |(path, values)| {
            values.iter().map(move |(key, value)| (file.as_str(), path.as_str(), key.as_str(), value))
        })
    })
}

/// Whether two texts are the same numbers, but for the last digits of the conversions there and back.
fn same(a: &str, b: &str) -> bool {
    let near = |(x, y): (&str, &str)| match (x.parse::<f64>(), y.parse::<f64>()) {
        (Ok(x), Ok(y)) => (x - y).abs() <= 1e-6 * x.abs().max(1.0),
        _ => x == y,
    };
    a.split_whitespace().count() == b.split_whitespace().count()
        && a.split_whitespace().zip(b.split_whitespace()).all(near)
}

/// A value's numbers as short as the physics' `f32` allows.
fn short(value: &str) -> String {
    let number = |t: &str| t.parse::<f64>().map_or_else(|_| t.to_owned(), crate::format_value);
    value.split_whitespace().map(number).collect::<Vec<_>>().join(" ")
}

/// The values the fill writes into `peer`'s pack for `car`, as the filled pack's text states them.
fn values(car: &Car, peer: &Peer) -> Result<BTreeMap<String, Blocks>, String> {
    let (filled, report) = crate::fill_keeping_core(car, std::slice::from_ref(peer))?;
    if report.fitted != [true; 2] {
        return Err(format!("an axle keeps {}'s linkage: {}", peer.name, report.notes.join("; ")));
    }
    let texts: BTreeMap<String, Lsp> = crate::export(&filled)?
        .into_iter()
        .map(|f| (f.name, Lsp::new(String::from_utf8_lossy(&f.bytes).into_owned())))
        .collect();
    let mut out = BTreeMap::<String, Blocks>::new();
    for (file, path, key) in report.written {
        let blocks: Vec<&str> = path.split('/').filter(|b| !b.is_empty()).collect();
        let value = texts[&file].get(&blocks, &key).map_err(|e| format!("{file}: {e}"))?;
        out.entry(file).or_default().entry(path).or_default().insert(key, short(&value));
    }
    Ok(out)
}

/// The files with every value the three surfaces share under the `*` name.
fn shared(files: BTreeMap<String, Blocks>) -> BTreeMap<String, Blocks> {
    let mut out = BTreeMap::<String, Blocks>::new();
    for (file, path, key, value) in entries(&files) {
        let same = any_surface(file).map(|(surface, any)| {
            let all = SURFACES
                .iter()
                .all(|s| files.get(&file.replace(surface, s)).and_then(|f| f.get(path)?.get(key)) == Some(value));
            (all, any)
        });
        let name = match same {
            Some((true, any)) => any,
            _ => file.to_owned(),
        };
        out.entry(name).or_default().entry(path.to_owned()).or_default().insert(key.to_owned(), value.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_the_surfaces_share_is_stated_once() {
        let blocks =
            |v: &str| Blocks::from([("A".into(), [("Same".into(), "1".into()), ("Own".into(), v.into())].into())]);
        let files = [("tarmac.lsp", "2"), ("gravel.lsp", "3"), ("snow.lsp", "3")]
            .map(|(name, v)| (name.to_owned(), blocks(v)))
            .into();
        let out = shared(files);
        assert_eq!(out["*.lsp"]["A"], [("Same".to_owned(), "1".to_owned())].into());
        assert_eq!(out["tarmac.lsp"]["A"], [("Own".to_owned(), "2".to_owned())].into());
        assert_eq!(out["snow.lsp"]["A"], [("Own".to_owned(), "3".to_owned())].into());
    }
}
