//! The player's setup on a car spec (`--setup FILE.json` on the physical car, the launcher's Physical page): a patch over
//! the car's core and its surface's variant, added to the spec as the setup [`PLAYER`]. NGP's setup files are NGP's
//! alone (`boot::Race::setup`): neither physics takes the other's.

use crate::{export, surface_poses};
use rbr_car_spec::car::{Car, Patch, Setup};
use serde_json::Value;

/// The name of the setup [`with_spec_setup`] adds.
pub const PLAYER: &str = "player";

/// `car` with the spec setup `setup` (a saved `.json` setup: the full patch over the car's core and variant) added
/// as the setup [`PLAYER`] for `surface`. A setup with no variant takes the surface's; one for another variant, an
/// unknown patch path or a value that does not fit its field is an error. The links the setup changes move the
/// wheels' rest poses ([`follow_links`]).
pub fn with_spec_setup(car: &Car, surface: &str, setup: &Setup) -> Result<Car, String> {
    let variant = car.variant_for(surface).map(str::to_owned);
    let own = match (&setup.variant, &variant) {
        (Some(set), Some(run)) if set != run => {
            return Err(format!("the setup is for the variant {set}, {surface} runs {run}"));
        }
        (Some(set), None) => return Err(format!("the setup is for the variant {set}, the car has none on {surface}")),
        _ => variant,
    };
    let mut out = car.clone();
    out.setups.insert(PLAYER.to_owned(), Setup { variant: own, patch: setup.patch.clone() });
    let resolved =
        out.resolve(out.setups[PLAYER].variant.as_deref(), Some(PLAYER)).map_err(|e| format!("the setup: {e}"))?;
    if let Some(radius) = resolved.tyre_radius.filter(|_| writes_links(car, surface)) {
        let patch = follow_links(car, surface, &resolved, radius, &setup.patch)?;
        out.setups.get_mut(PLAYER).expect("inserted above").patch = patch;
    }
    Ok(out)
}

/// The car's setup file for `surface` takes its links from the core: a namespace of plain text (a core of its own,
/// `ngp-car fill --keep-core`) does not follow them.
fn writes_links(car: &Car, surface: &str) -> bool {
    let name = format!("setups/d_{surface}.lsp");
    car.namespaces
        .get(crate::NAMESPACE)
        .and_then(|ns| ns.files.iter().find(|f| f.name.eq_ignore_ascii_case(&name)))
        .is_some_and(|f| f.lines.iter().any(|l| l.contains("WheelAxisInclination") && l.contains("{{")))
}

/// `patch` (a spec setup's, `edited` the car resolved with it) with the wheels' rest poses its links give. The poses are
/// derived views of the pack's files, so the wheel's tilt, the tie rod, the top mount and the platform go into the
/// surface's default setup file and the car's own pose moves by what that changed. The poses `patch` carries (a setup
/// saved from an NGP file, before 2026-12-22) are left out: they are this same change.
fn follow_links(car: &Car, surface: &str, edited: &Car, radius: f64, patch: &Patch) -> Result<Patch, String> {
    const LINKS: [&str; 4] = ["axle_inclination", "tie_rod_length", "top_mount_choice", "platform_height"];
    let is_pose = |path: &str| path.starts_with("suspension.") && path.contains("at_init");
    let mut out: Patch = patch.iter().filter(|(path, _)| !is_pose(path)).map(|(k, v)| (k.clone(), v.clone())).collect();
    let default = car.default_setup_for(surface);
    let own = car.resolve(car.variant_for(surface), default).map_err(|e| format!("the car's default setup: {e}"))?;
    let json = |car: &Car| serde_json::to_value(car).map_err(|e| e.to_string());
    let (own, edited) = (json(&own)?, json(edited)?);
    let mut with_links = default.map(|name| car.setups[name].clone()).unwrap_or_default();
    with_links.variant = car.variant_for(surface).map(str::to_owned);
    let mut moved = false;
    for wheel in rbr_car_spec::car::WHEELS {
        for link in LINKS {
            let path = format!("suspension.{wheel}.{link}");
            let value = core_value(&edited, &path).filter(|v| !v.is_null());
            if let Some(value) = value.filter(|v| core_value(&own, &path) != Some(*v)) {
                with_links.patch.insert(path, value.clone());
                moved = true;
            }
        }
    }
    if moved {
        let mut linked = car.clone();
        linked.setups.insert(format!("default-{surface}"), with_links);
        let poses = |car: &Car| surface_poses(&export(car)?, surface, radius);
        diff(&poses(car)?, &poses(&linked)?, Some(&own), "", "", &mut out);
    }
    Ok(out)
}

/// The value at a patch path (`corners.LF.spring_rate`) of a car's JSON (`serde_json::to_value(&car)`).
pub fn core_value<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    let mut at = root;
    let mut parent = "";
    for seg in path.split('.') {
        at = match at {
            Value::Object(map) => map.get(seg)?,
            Value::Array(items) => {
                let index = (0..items.len()).find(|&i| element_name(parent, i).as_deref() == Some(seg))?;
                items.get(index)?
            }
            _ => return None,
        };
        parent = seg;
    }
    Some(at)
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

/// The patch that moves `own` as `a` became `b`, the JSON of a car's part each: objects by key, arrays the patch paths
/// index by wheel or axle name element by element, anything else whole. What `own` states none of is left out.
fn diff(a: &Value, b: &Value, own: Option<&Value>, path: &str, parent: &str, out: &mut Patch) {
    let join = |key: &str| if path.is_empty() { key.to_owned() } else { format!("{path}.{key}") };
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for key in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                let (p, q) = (x.get(key).unwrap_or(&Value::Null), y.get(key).unwrap_or(&Value::Null));
                diff(p, q, own.and_then(|o| o.get(key)), &join(key), key, out);
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() && element_name(parent, 0).is_some() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                let Some(name) = element_name(parent, i) else { continue };
                diff(p, q, own.and_then(|o| o.get(i)), &join(&name), &name, out);
            }
        }
        _ if a != b => match own.filter(|o| !o.is_null()) {
            Some(own) => {
                out.insert(path.to_owned(), moved(a, b, own).unwrap_or_else(|| b.clone()));
            }
            None if a.is_null() => {
                out.insert(path.to_owned(), b.clone());
            }
            None => {}
        },
        _ => {}
    }
}

/// `own` moved by the difference from `a` to `b`: numbers, and arrays of them of the same shape; `None` for anything
/// else. An `own` that is `a` becomes `b` exactly.
fn moved(a: &Value, b: &Value, own: &Value) -> Option<Value> {
    if own == a {
        return Some(b.clone());
    }
    match (a, b, own) {
        (Value::Number(a), Value::Number(b), Value::Number(own)) => {
            serde_json::Number::from_f64(own.as_f64()? + (b.as_f64()? - a.as_f64()?)).map(Value::Number)
        }
        (Value::Array(a), Value::Array(b), Value::Array(own)) if a.len() == b.len() && a.len() == own.len() => a
            .iter()
            .zip(b)
            .zip(own)
            .map(|((a, b), own)| if a == b { Some(own.clone()) } else { moved(a, b, own) })
            .collect::<Option<Vec<_>>>()
            .map(Value::Array),
        _ => None,
    }
}
