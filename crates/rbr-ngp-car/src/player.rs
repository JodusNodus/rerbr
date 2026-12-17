//! The player's NGP setup on a car spec: a setup file (the root group of `setups/d_<surface>.lsp`'s shape, the
//! launcher's `--setup`) read through the pack import's own mapping into a named setup of the spec.
//!
//! The file's values are written into the car's default setup text (`setups/d_<surface>.lsp` of the car's exported
//! pack), and the pack is imported again: every key the import claims lands in the same core field it does for a
//! pack's own default setup, every key it does not claim stays in the namespace, which the physical car never reads.
//! The setup is the difference between that import and the import of the unedited text (both with the text in every
//! surface's setup file, so the car's derived views, the gear ratios and the final drive, follow the surface's file),
//! as paths of the spec's setup patch over the car's own default setup. A key the player did not change is not in it.

use crate::lsp_patch::Lsp;
use crate::scan::atof;
use crate::{decode, encode, export, import, PackFile};
use rbr_car_spec::car::{Car, Patch, Setup};
use rbr_formats::lsp::Node;
use serde_json::Value;

/// The name of the setup [`with_player_setup`] adds.
pub const PLAYER: &str = "player";

/// `car` with the setup `PLAYER` added for `surface`: its default setup there with the values of `setup` (the root
/// group's items of a setup file, layered over the car's default text) in place. Fails where the car has no `ngp`
/// namespace to read the file over, no setup file for the surface, or a key the file sets that the default lacks.
pub fn with_player_setup(car: &Car, surface: &str, setup: &[Node]) -> Result<Car, String> {
    let variant = car.variant_for(surface).map(str::to_owned);
    let default = variant.as_ref().map(|v| format!("default-{v}")).filter(|name| car.setups.contains_key(name));
    let files = export(car).map_err(|e| format!("the car has no NGP files to read a setup over ({e})"))?;
    let name = format!("setups/d_{surface}.lsp");
    let file = files
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case(&name))
        .ok_or_else(|| format!("the car has no {name} to read a setup over"))?;
    let (text, encoding) = decode(&file.bytes);
    let edited = edit(&text, setup)?;
    let resolved = |text: &str| -> Result<Value, String> {
        let files: Vec<PackFile> = files
            .iter()
            .map(|f| match crate::slots::file_role(&f.name) {
                Some((crate::slots::Role::Setup, _)) => {
                    encode(text, encoding.as_deref()).map(|bytes| PackFile { name: f.name.clone(), bytes })
                }
                _ => Ok(f.clone()),
            })
            .collect::<Result<_, _>>()?;
        let imported = import(&car.name, &files)?.car;
        let setup = imported.setups.contains_key(&format!("default-{surface}")).then(|| format!("default-{surface}"));
        let plain = imported.resolve(imported.variant_for(surface), setup.as_deref())?;
        serde_json::to_value(plain).map_err(|e| e.to_string())
    };
    let mut patch = Patch::new();
    diff(&resolved(&text)?, &resolved(&edited)?, "", "", &mut patch)?;
    let mut out = car.clone();
    let mut full = default.as_ref().map(|d| out.setups[d].patch.clone()).unwrap_or_default();
    full.extend(patch);
    out.setups.insert(PLAYER.to_owned(), Setup { variant, patch: full });
    out.resolve(out.setups[PLAYER].variant.as_deref(), Some(PLAYER))?;
    Ok(out)
}

/// `text` (a car's default setup file) with the values of the setup file's root group set where they differ.
fn edit(text: &str, root: &[Node]) -> Result<String, String> {
    let mut lsp = Lsp::new(text.to_owned());
    for group in root.windows(2) {
        let [Node::Atom(name), Node::List(items)] = group else { continue };
        let words: Vec<&Node> = items.iter().filter(|n| !matches!(n, Node::Quoted(_))).collect();
        for pair in words.chunks(2) {
            let [Node::Atom(key), Node::Atom(value)] = pair else { continue };
            let old = lsp
                .get(&[name], key)
                .map_err(|e| format!("the setup's {name} {key}: the car's default has none ({e})"))?;
            if old != *value && atof(&old).to_bits() != atof(value).to_bits() {
                lsp.set(&[name], key, value)?;
            }
        }
    }
    Ok(lsp.text)
}

/// The names `Car::resolve`'s patch paths give the elements of an array under `parent`.
fn element_name(parent: &str, index: usize) -> Option<String> {
    let pick = |names: &[&str]| names.get(index).map(|n| (*n).to_owned());
    match parent {
        "corners" | "suspension" | "wheels" => pick(&rbr_car_spec::car::WHEELS),
        "axles" | "tyres" | "axle_geometry" | "max_pressure" => pick(&["front", "rear"]),
        _ => None,
    }
}

/// The patch from `a` to `b`, two cars' JSON: objects by key, arrays the patch paths index by wheel or axle name
/// element by element, anything else whole.
fn diff(a: &Value, b: &Value, path: &str, parent: &str, out: &mut Patch) -> Result<(), String> {
    let join = |key: &str| if path.is_empty() { key.to_owned() } else { format!("{path}.{key}") };
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for key in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                if path.is_empty() && matches!(key.as_str(), "namespaces" | "variants" | "setups" | "provenance") {
                    continue;
                }
                let (p, q) = (x.get(key).unwrap_or(&Value::Null), y.get(key).unwrap_or(&Value::Null));
                diff(p, q, &join(key), key, out)?;
            }
        }
        (Value::Array(x), Value::Array(y))
            if x.len() == y.len() && !x.is_empty() && (0..x.len()).all(|i| element_name(parent, i).is_some()) =>
        {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                let name = element_name(parent, i).ok_or_else(|| format!("{path}: {i} has no name"))?;
                diff(p, q, &join(&name), &name, out)?;
            }
        }
        _ if a != b => {
            out.insert(path.to_owned(), b.clone());
        }
        _ => {}
    }
    Ok(())
}
