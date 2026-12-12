//! NGP's strut rates in the core's meaning (spec v5): true element rates.
//!
//! NGP loads its strut travel `q` with the tyre force along the knuckle's slide axis, so a pack's spring, damper,
//! helper, bump-stop and roll-bar figures per metre of `q` are not the rates of an element whose force reaches the
//! wheel by virtual work through the wheel's path, which is what the core states (`rbr_car_spec::car::Corner`). The
//! import multiplies each by the wheel's [`derive::strut_rate_factor`] on each surface (`MR / c` at the rest
//! travel: the factor that gives the same wheel force and rate there), and the export divides it back on the
//! surface's own geometry, so the pack round trips: the factor is computed the same way from the same geometry keys
//! on both sides. Lengths and speeds along the strut (free lengths, stops, the fast stage's threshold) are the
//! element's own and stay as they are. A roll bar takes its axle's two corners' mean factor (exact where the two
//! sides agree, as in every pack measured).

use crate::derive::{self, View};
use crate::scan::{self, Entry};
use crate::slots::file_role;
use crate::{PackFile, SURFACES};
use rbr_car_spec::car::Car;
use std::collections::BTreeMap;

/// The factor per surface the pack carries files for and wheel (LF, RF, LR, RR); 1 where a pose fails.
pub type Factors = BTreeMap<&'static str, [f64; 4]>;

/// The core's corner fields stated along the strut that NGP loads by its travel.
const CORNER_RATES: [&str; 9] = [
    "spring_rate",
    "bump_damping",
    "rebound_damping",
    "fast_bump_damping",
    "fast_rebound_damping",
    "helper_spring_rate",
    "bump_stop_rate",
    "bump_stop_damping",
    "bump_stop_damping_rebound",
];

const WHEELS: [&str; 4] = ["LF", "RF", "LR", "RR"];
const AXLES: [&str; 2] = ["front", "rear"];

/// The factors of a pack's files.
pub fn factors(pack: &[PackFile]) -> Factors {
    per_surface(pack, derive::strut_rate_factor)
}

/// A per-wheel figure of the pack's geometry on each surface it has a file for.
fn per_surface(pack: &[PackFile], of: fn(&View, usize) -> Option<f64>) -> Factors {
    let names: Vec<&str> = pack.iter().map(|f| f.name.as_str()).collect();
    let texts: Vec<String> = pack.iter().map(|f| f.bytes.iter().map(|&b| b as char).collect()).collect();
    let entries: Vec<Vec<Entry>> = texts
        .iter()
        .zip(&names)
        .map(|(t, n)| if file_role(n).is_some() { scan::entries(t).unwrap_or_default() } else { vec![] })
        .collect();
    let mut out = Factors::new();
    for s in SURFACES {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&format!("{s}.lsp"))) {
            continue;
        }
        let view = View { names: &names, texts: &texts, entries: &entries, surface: Some(s) };
        out.insert(s, std::array::from_fn(|w| of(&view, w).unwrap_or(1.0)));
    }
    out
}

/// Every rate field converted (by its path; the setup ranges follow their field).
pub static FIELDS: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
    let mut out: Vec<String> =
        WHEELS.iter().flat_map(|w| CORNER_RATES.iter().map(move |f| format!("corners.{w}.{f}"))).collect();
    out.extend(AXLES.iter().map(|a| format!("axles.{a}.anti_roll_bar")));
    out
});

/// Rates stated at the wheel (an element at the wheel, AC's) as the rates of the pack's strut, in the core's
/// meaning: times the ratio squared (`k_wheel = k_element / MR^2`), per surface, for the fields `keep` takes. The
/// pack's export then writes `k / factor`, which gives NGP the same wheel rate at init.
pub fn wheel_rates_on_the_strut(car: &mut Car, pack: &[PackFile], keep: &dyn Fn(&str) -> bool) -> Result<(), String> {
    let squared = motion_ratios(pack).into_iter().map(|(s, r)| (s, r.map(|r| r * r))).collect();
    convert_fields(car, &squared, true, keep)
}

/// The wheel centre's rise per metre of strut travel at the rest travel ([`derive::centre_motion_ratio`]), per
/// surface and wheel as [`factors`]; 1 where a pose fails.
pub fn motion_ratios(pack: &[PackFile]) -> Factors {
    per_surface(pack, derive::centre_motion_ratio)
}

/// One converted number: its patch path, its field's path (the rate it is or is the range of), its place in the
/// car's JSON, and the factor it takes on a surface.
struct Item {
    path: String,
    field: String,
    segs: Vec<String>,
    factor: Box<dyn Fn(&[f64; 4]) -> f64>,
}

/// Every converted number: the rate fields and the garage's ranges of them (`setup.<field>.<min|max|step>`).
fn items() -> Vec<Item> {
    let mut fields: Vec<(String, Vec<String>, Box<dyn Fn(&[f64; 4]) -> f64>)> = Vec::new();
    for (w, name) in WHEELS.iter().enumerate() {
        for field in CORNER_RATES {
            let segs = vec!["corners".into(), w.to_string(), field.to_string()];
            // NGP holds the fast rebound damping once per axle: both corners take the axle's mean factor.
            let factor: Box<dyn Fn(&[f64; 4]) -> f64> = if field == "fast_rebound_damping" {
                let a = w / 2;
                Box::new(move |f: &[f64; 4]| (f[2 * a] + f[2 * a + 1]) / 2.0)
            } else {
                Box::new(move |f: &[f64; 4]| f[w])
            };
            fields.push((format!("corners.{name}.{field}"), segs, factor));
        }
    }
    for (a, name) in AXLES.iter().enumerate() {
        let segs = vec!["axles".into(), a.to_string(), "anti_roll_bar".into()];
        let mean = move |f: &[f64; 4]| (f[2 * a] + f[2 * a + 1]) / 2.0;
        fields.push((format!("axles.{name}.anti_roll_bar"), segs, Box::new(mean)));
    }
    let mut out = Vec::new();
    for (path, segs, factor) in fields {
        let factor: std::rc::Rc<dyn Fn(&[f64; 4]) -> f64> = factor.into();
        for part in ["min", "max", "step"] {
            let f = factor.clone();
            out.push(Item {
                path: format!("setup.{path}.{part}"),
                field: path.clone(),
                segs: vec!["setup".into(), path.clone(), part.into()],
                factor: Box::new(move |x: &[f64; 4]| f(x)),
            });
        }
        out.push(Item { field: path.clone(), path, segs, factor: Box::new(move |x: &[f64; 4]| factor(x)) });
    }
    out
}

/// A number in a car's JSON by its segments (array indices as numbers).
fn get(root: &serde_json::Value, segs: &[String]) -> Option<f64> {
    let mut v = root;
    for seg in segs {
        v = match v {
            serde_json::Value::Object(m) => m.get(seg)?,
            serde_json::Value::Array(a) => a.get(seg.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    v.as_f64()
}

/// Sets a number that is there (`get` finds it) in the car.
fn set(car: &mut Car, segs: &[String], value: f64) {
    let seg = |i: usize| segs[i].as_str();
    let idx = |i: usize| segs[i].parse::<usize>().unwrap_or(usize::MAX);
    let slot: Option<&mut Option<f64>> = match seg(0) {
        "corners" => car.corners.get_mut(idx(1)).and_then(|c| match seg(2) {
            "spring_rate" => Some(&mut c.spring_rate),
            "bump_damping" => Some(&mut c.bump_damping),
            "rebound_damping" => Some(&mut c.rebound_damping),
            "fast_bump_damping" => Some(&mut c.fast_bump_damping),
            "fast_rebound_damping" => Some(&mut c.fast_rebound_damping),
            "helper_spring_rate" => Some(&mut c.helper_spring_rate),
            "bump_stop_rate" => Some(&mut c.bump_stop_rate),
            "bump_stop_damping" => Some(&mut c.bump_stop_damping),
            "bump_stop_damping_rebound" => Some(&mut c.bump_stop_damping_rebound),
            _ => None,
        }),
        "axles" => car.axles.get_mut(idx(1)).map(|a| &mut a.anti_roll_bar),
        "setup" => car.setup.get_mut(seg(1)).and_then(|p| match seg(2) {
            "min" => Some(&mut p.min),
            "max" => Some(&mut p.max),
            "step" => Some(&mut p.step),
            _ => None,
        }),
        _ => None,
    };
    if let Some(slot) = slot.filter(|s| s.is_some()) {
        *slot = Some(value);
    }
}

/// Converts the car's strut rates, base and every surface's layers: `to_core` multiplies NGP's figures by the
/// factors (the import), else divides the core's by them (the export). Each surface's resolved figure (its variant
/// alone, and with its default setup) becomes that figure converted at the surface's factor; a variant patch is
/// written where the converted figure differs from the converted base or a patch was there, a setup's only where it
/// had one, so the surface files and the setup files each read their own surface's figure back.
pub fn convert(car: &mut Car, factors: &Factors, to_core: bool) -> Result<(), String> {
    convert_fields(car, factors, to_core, &|_| true)
}

/// [`convert`] of the rate fields `keep` takes (by their path, `corners.LF.spring_rate`) and their setup ranges.
pub fn convert_fields(
    car: &mut Car,
    factors: &Factors,
    to_core: bool,
    keep: &dyn Fn(&str) -> bool,
) -> Result<(), String> {
    let Some((&base_surface, _)) = SURFACES.iter().find_map(|s| factors.get_key_value(s)) else { return Ok(()) };
    let bare = Car { namespaces: Default::default(), ..car.clone() };
    let json = |c: &Car| serde_json::to_value(c).map_err(|e| format!("car: {e}"));
    let base_root = json(&bare)?;
    // The resolved layers per surface, before any change.
    let mut layers: Vec<(&'static str, Option<serde_json::Value>, Option<serde_json::Value>)> = Vec::new();
    for (&s, _) in factors.iter() {
        let variant = bare.variants.contains_key(s).then_some(s);
        let setup_name = format!("default-{s}");
        let setup = bare.setups.contains_key(&setup_name).then_some(setup_name.as_str());
        let v = match variant {
            Some(v) => Some(json(&bare.resolve(Some(v), None)?)?),
            None => None,
        };
        let st = match setup {
            Some(name) => Some(json(&bare.resolve(variant, Some(name))?)?),
            None => None,
        };
        layers.push((s, v, st));
    }
    let apply = |x: f64, f: f64| if to_core { x * f } else { x / f };
    for Item { path, field, segs, factor: factor_of } in items() {
        if !keep(&field) {
            continue;
        }
        let Some(base) = get(&base_root, &segs) else { continue };
        let new_base = apply(base, factor_of(&factors[base_surface]));
        set(car, &segs, new_base);
        for (s, variant_root, setup_root) in &layers {
            let f = factor_of(&factors[s]);
            if let Some(root) = variant_root {
                if let Some(x) = get(root, &segs) {
                    let value = apply(x, f);
                    let entry = car.variants.get_mut(*s).expect("the variant was resolved");
                    if entry.patch.contains_key(&path) || value != new_base {
                        entry.patch.insert(path.clone(), serde_json::json!(value));
                    }
                }
            }
            if let Some(root) = setup_root {
                let name = format!("default-{s}");
                let entry = car.setups.get_mut(&name).expect("the setup was resolved");
                if entry.patch.contains_key(&path) {
                    if let Some(x) = get(root, &segs) {
                        entry.patch.insert(path.clone(), serde_json::json!(apply(x, f)));
                    }
                }
            }
        }
    }
    Ok(())
}
