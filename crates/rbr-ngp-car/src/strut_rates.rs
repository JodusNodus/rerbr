//! NGP's strut rates in the core's meaning: true element rates.
//!
//! NGP loads its strut travel `q` with the tyre force along the knuckle's slide axis, so a pack's spring, damper,
//! helper, bump-stop and roll-bar figures per metre of `q` are not the rates of an element whose force reaches the
//! wheel by virtual work through the wheel's path, which is what the core states (`rbr_car_spec::car::Corner`). The
//! import multiplies each by the wheel's [`derive::strut_rate_factor`] on each surface (`MR / c` at the rest
//! travel: the factor that gives the same wheel force and rate there), and the export divides it back on the
//! surface's own geometry, so the pack round trips: the factor is computed the same way from the same geometry keys
//! on both sides. Lengths and speeds along the strut (stops, the helper's span, the fast stage's threshold) are the
//! element's own and stay as they are. A roll bar takes its axle's two corners' mean factor (exact where the two
//! sides agree, as in every pack measured).
//!
//! The main spring's free length is the exception ([`seat`]): NGP's wheel has mass and no weight, so its springs carry
//! the hubs too, and a car whose hubs weigh on its tyres would stand higher on them.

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

/// The wheel centre's rise per metre of strut travel at the rest travel ([`derive::centre_motion_ratio`]), per
/// surface and wheel as [`factors`]; 1 where a pose fails.
pub fn motion_ratios(pack: &[PackFile]) -> Factors {
    per_surface(pack, derive::centre_motion_ratio)
}

/// Which of a surface's four factors a number takes.
#[derive(Clone, Copy)]
enum Pick {
    Wheel(usize),
    /// The axle's two corners' mean.
    Axle(usize),
}

impl Pick {
    fn of(self, f: &[f64; 4]) -> f64 {
        match self {
            Pick::Wheel(w) => f[w],
            Pick::Axle(a) => (f[2 * a] + f[2 * a + 1]) / 2.0,
        }
    }
}

/// One converted number: its patch path, its field's path (the rate it is or is the range of), its place in the
/// car's JSON, and the factor it takes on a surface.
struct Item {
    path: String,
    field: String,
    segs: Vec<String>,
    pick: Pick,
}

/// Every converted number: the rate fields and the garage's ranges of them (`setup.<field>.<min|max|step>`).
fn items() -> Vec<Item> {
    let mut fields: Vec<(String, Vec<String>, Pick)> = Vec::new();
    for (w, name) in WHEELS.iter().enumerate() {
        for field in CORNER_RATES {
            let segs = vec!["corners".into(), w.to_string(), field.to_string()];
            // NGP holds the fast rebound damping once per axle: both corners take the axle's mean factor.
            let pick = if field == "fast_rebound_damping" { Pick::Axle(w / 2) } else { Pick::Wheel(w) };
            fields.push((format!("corners.{name}.{field}"), segs, pick));
        }
    }
    for (a, name) in AXLES.iter().enumerate() {
        let segs = vec!["axles".into(), a.to_string(), "anti_roll_bar".into()];
        fields.push((format!("axles.{name}.anti_roll_bar"), segs, Pick::Axle(a)));
    }
    let mut out = Vec::new();
    for (path, segs, pick) in fields {
        for part in ["min", "max", "step"] {
            out.push(Item {
                path: format!("setup.{path}.{part}"),
                field: path.clone(),
                segs: vec!["setup".into(), path.clone(), part.into()],
                pick,
            });
        }
        out.push(Item { field: path.clone(), path, segs, pick });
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
            "spring_free_strut_length" => Some(&mut c.spring_free_strut_length),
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

/// Converts the car's strut figures from NGP's meaning to the core's (`to_core`, the import) or back (the export), on
/// the geometry of `pack`: the rates by the factors and the springs' free lengths ([`seat`]).
pub fn convert(car: &mut Car, pack: &[PackFile], to_core: bool) -> Result<(), String> {
    let (factors, ratios) = (factors(pack), motion_ratios(pack));
    if to_core {
        convert_fields(car, &factors, true, &|_| true)?;
        return seat(car, &ratios, true);
    }
    seat(car, &ratios, false)?;
    convert_fields(car, &factors, false, &|_| true)
}

/// Shortens (`to_core`) or lengthens each main spring by what the hub's weight presses it together, `m g MR / k` at the
/// core's rate. NGP moves a wheel by the tyre's force and the strut's alone (`rbr_physics::wheel`'s step), so at rest its
/// spring carries the whole wheel load. The physical car's carries that less the hub, as real ones do
/// (3.1 to 3.6 kN in front of about 3.9 on the wheel, worked out from the free lengths and platform heights of
/// `scribd-skoda-fabia-r5-evo-user-manual` and `scribd-vw-polo-gti-r5-user-manual`), and on the pack's own free length the car stood 4 to 21 mm further out of its struts than its author set it
/// (102 packs of RSF). What a maker sets is the ride height, got by moving the spring's seat for each spring (the Škoda
/// manual, 8.1.4), so the import keeps the height and moves the seat. This holds where the helper spring is closed at
/// rest, as in all of them.
fn seat(car: &mut Car, ratios: &Factors, to_core: bool) -> Result<(), String> {
    let items = WHEELS.iter().enumerate().map(|(w, name)| {
        let field = format!("corners.{name}.spring_free_strut_length");
        let segs = vec!["corners".into(), w.to_string(), "spring_free_strut_length".into()];
        Item { path: field.clone(), field, segs, pick: Pick::Wheel(w) }
    });
    rewrite(car, ratios, items.collect(), &|root, item, x, ratio| {
        let of = |name: &str| get(root, &[item.segs[0].clone(), item.segs[1].clone(), name.into()]);
        let (Some(hub), Some(rate)) = (of("unsprung_mass"), of("spring_rate").filter(|k| *k > 0.0)) else { return x };
        let sink = hub * 9.81 * ratio / rate;
        if to_core {
            x - sink
        } else {
            x + sink
        }
    })
}

/// Multiplies the rate fields `keep` takes (by their path, `corners.LF.spring_rate`) and their setup ranges by the
/// factors (`to_core`), else divides them.
pub fn convert_fields(
    car: &mut Car,
    factors: &Factors,
    to_core: bool,
    keep: &dyn Fn(&str) -> bool,
) -> Result<(), String> {
    let items = items().into_iter().filter(|item| keep(&item.field)).collect();
    rewrite(car, factors, items, &|_, _, x, f| if to_core { x * f } else { x / f })
}

/// A number's new value, from the car it stands in (resolved, as JSON), its item, itself and its surface's figure.
type Rule<'a> = &'a dyn Fn(&serde_json::Value, &Item, f64, f64) -> f64;

/// Rewrites `items`, base and every surface's layers, by `rule` with their figure of `figures`. Each surface's resolved
/// number (its variant alone, and with its default setup) becomes that number rewritten with the surface's figure; a
/// layer's patch is written where the new number differs from the layer's below or a patch was there, so the surface
/// files and the setup files each read their own surface's number back.
fn rewrite(car: &mut Car, figures: &Factors, items: Vec<Item>, rule: Rule) -> Result<(), String> {
    let Some((&base_surface, _)) = SURFACES.iter().find_map(|s| figures.get_key_value(s)) else { return Ok(()) };
    let bare = Car { namespaces: Default::default(), ..car.clone() };
    let json = |c: &Car| serde_json::to_value(c).map_err(|e| format!("car: {e}"));
    let base_root = json(&bare)?;
    // The resolved layers per surface, before any change.
    let mut layers: Vec<(&'static str, Option<serde_json::Value>, Option<serde_json::Value>)> = Vec::new();
    for &s in figures.keys() {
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
    for item in items {
        let Item { path, segs, pick, .. } = &item;
        let Some(base) = get(&base_root, segs) else { continue };
        let new_base = rule(&base_root, &item, base, pick.of(&figures[base_surface]));
        set(car, segs, new_base);
        for (s, variant_root, setup_root) in &layers {
            let figure = pick.of(&figures[s]);
            let anew = |root: &Option<serde_json::Value>| {
                let root = root.as_ref()?;
                Some(rule(root, &item, get(root, segs)?, figure))
            };
            let mut below = new_base;
            if let Some(value) = anew(variant_root) {
                let entry = car.variants.get_mut(*s).expect("the variant was resolved");
                if entry.patch.contains_key(path) || value != below {
                    entry.patch.insert(path.clone(), serde_json::json!(value));
                }
                below = value;
            }
            if let Some(value) = anew(setup_root) {
                let entry = car.setups.get_mut(&format!("default-{s}")).expect("the setup was resolved");
                if entry.patch.contains_key(path) || value != below {
                    entry.patch.insert(path.clone(), serde_json::json!(value));
                }
            }
        }
    }
    Ok(())
}
