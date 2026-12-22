//! The player's NGP setup on a car spec: a setup file (the root group of `setups/d_<surface>.lsp`'s shape, the
//! launcher's `--setup`) read through the pack import's own mapping into a named setup of the spec.
//!
//! The file's values are written into the car's default setup text (`setups/d_<surface>.lsp` of the car's exported
//! pack), and the pack is imported again: every key the import claims lands in the same core field it does for a
//! pack's own default setup, every key it does not claim stays in the namespace, which the physical car never reads.
//! The setup is the difference between that import and the import of the unedited text (both with the text in every
//! surface's setup file, so the car's derived views, the gear ratios and the final drive, follow the surface's file),
//! as paths of the spec's setup patch over the car's own default setup. A key the player did not change is not in it.
//!
//! The change is applied to the car's own value, not replaced by the import's: a spec whose core is its own (a filled
//! car: the namespace's import is an approximation of it) moves by what the key changed in the import (a sum; a ratio for
//! the final drive), and a path the core states none of (a curve, a range, a field the import has and the core has not)
//! is left out. Three keys the core states differently are mapped by hand ([`restate`]): the brake pressure (the
//! core's total torque and front share), a twist beam's roll bar (the beam's stiffness), the static camber and toe
//! (the axle's own figures, which the car's build lays over the pose).

use crate::scan::atof;
use crate::{decode, encode, export, import_like, PackFile};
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
    let default = car.default_setup_for(surface).map(str::to_owned);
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
        let imported = import_like(car, &files)?.car;
        let setup = imported.setups.contains_key(&format!("default-{surface}")).then(|| format!("default-{surface}"));
        let plain = imported.resolve(imported.variant_for(surface), setup.as_deref())?;
        serde_json::to_value(plain).map_err(|e| e.to_string())
    };
    let own =
        car.resolve(variant.as_deref(), default.as_deref()).map_err(|e| format!("the car's default setup: {e}"))?;
    let own = serde_json::to_value(&own).map_err(|e| e.to_string())?;
    let (mut patch, mut left_out) = (Patch::new(), Vec::new());
    diff(&resolved(&text)?, &resolved(&edited)?, Some(&own), "", "", &mut patch, &mut left_out)?;
    restate(&own, &left_out, &mut patch);
    let mut out = car.clone();
    let mut full = default.as_ref().map(|d| out.setups[d].patch.clone()).unwrap_or_default();
    full.extend(patch);
    out.setups.insert(PLAYER.to_owned(), Setup { variant, patch: full });
    out.resolve(out.setups[PLAYER].variant.as_deref(), Some(PLAYER))?;
    Ok(out)
}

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
/// surface's default setup file and the car's own pose moves by what that changed, as [`with_player_setup`] has it. The
/// poses `patch` carries (a setup opened from a setup file) are left out: they are this same change.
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
        let poses = |car: &Car| crate::surface_poses(&export(car)?, surface, radius);
        diff(&poses(car)?, &poses(&linked)?, Some(&own), "", "", &mut out, &mut Vec::new())?;
    }
    Ok(out)
}

/// The text of the car's `setups/d_<surface>.lsp` with the spec setup `setup` in place of its default setup: what the
/// NGP boot takes as the player's setup. The setup goes through the export's own mapping, so a path with no key leaves
/// the namespace's value, and a strut rate is converted at the surface's factor (the patch is completed with the
/// rate fields the default setup leaves to the car, which the conversion reads from the setup's patch).
pub fn ngp_setup_text(car: &Car, surface: &str, setup: &Setup) -> Result<String, String> {
    let with = with_spec_setup(car, surface, setup)?;
    let variant = with.setups[PLAYER].variant.clone();
    let resolved = serde_json::to_value(with.resolve(variant.as_deref(), Some(PLAYER))?).map_err(|e| e.to_string())?;
    let mut patch = setup.patch.clone();
    for path in crate::strut_rates::FIELDS.iter() {
        if let Some(value) = core_value(&resolved, path).filter(|v| !v.is_null()) {
            patch.entry(path.clone()).or_insert_with(|| value.clone());
        }
    }
    let mut ngp = car.clone();
    ngp.setups.insert(format!("default-{surface}"), Setup { variant, patch });
    let name = format!("setups/d_{surface}.lsp");
    let files = export(&ngp).map_err(|e| format!("the car has no NGP files to write a setup over ({e})"))?;
    let file = files
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case(&name))
        .ok_or_else(|| format!("the car has no {name} to write a setup over"))?;
    Ok(decode(&file.bytes).0)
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

/// `text` (a car's default setup file) with the values of the setup file's root group set where they differ.
fn edit(text: &str, root: &[Node]) -> Result<String, String> {
    // Centre speed maps put velocity and factor on the same line. Replace the numeric tokens
    // independently, from the end of the file so that the scan's byte spans stay valid.
    let entries = crate::scan::entries(text)?;
    let mut edits = std::collections::BTreeMap::new();
    for group in root.windows(2) {
        let [Node::Atom(name), Node::List(items)] = group else { continue };
        let words: Vec<&Node> = items.iter().filter(|n| !matches!(n, Node::Quoted(_))).collect();
        for pair in words.chunks(2) {
            let [Node::Atom(key), Node::Atom(value)] = pair else { continue };
            let entry = entries
                .iter()
                .find(|e| e.key == *key && e.under(&[name]))
                .ok_or_else(|| format!("the setup's {name} {key}: the car's default has none"))?;
            let &[span] = entry.values.as_slice() else {
                return Err(format!("the setup's {name} {key}: expected one number"));
            };
            edits.insert(span, value);
        }
    }
    let mut edited = text.to_owned();
    for ((start, end), value) in edits.into_iter().rev() {
        let old = &text[start..end];
        if old != value && atof(old).to_bits() != atof(value).to_bits() {
            edited.replace_range(start..end, value);
        }
    }
    Ok(edited)
}

#[test]
fn shared_line_setup_keys_keep_their_own_values_and_comments() {
    let text = r#"(("CarSetup" Drive ("Drive" Velocity 12.0   Factor 0.1 ; map
    )))"#;
    let change = r#"(("CarSetup" Drive ("Drive" Factor 0.75 Velocity 6)))"#;
    let file = rbr_formats::lsp::parse(change).unwrap();
    let [Node::List(outer)] = file.as_slice() else { panic!("no file") };
    let [Node::List(root)] = outer.as_slice() else { panic!("no setup") };
    assert_eq!(edit(text, root).unwrap(), text.replace("12.0   Factor 0.1", "6   Factor 0.75"));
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

/// The patch from `a` to `b`, two cars' JSON, over `own` (the car's own value at the same place, if it has one):
/// objects by key, arrays the patch paths index by wheel or axle name element by element, anything else whole. What
/// the car's core states none of is not in the patch but in `left_out` (path, `a`, `b`).
fn diff(
    a: &Value,
    b: &Value,
    own: Option<&Value>,
    path: &str,
    parent: &str,
    out: &mut Patch,
    left_out: &mut Vec<(String, Value, Value)>,
) -> Result<(), String> {
    let join = |key: &str| if path.is_empty() { key.to_owned() } else { format!("{path}.{key}") };
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for key in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                // The cars' ranges (`setup`) are the setup page's, not the physics'.
                if path.is_empty()
                    && matches!(key.as_str(), "namespaces" | "variants" | "setups" | "provenance" | "setup")
                {
                    continue;
                }
                let (p, q) = (x.get(key).unwrap_or(&Value::Null), y.get(key).unwrap_or(&Value::Null));
                diff(p, q, own.and_then(|o| o.get(key)), &join(key), key, out, left_out)?;
            }
        }
        (Value::Array(x), Value::Array(y))
            if x.len() == y.len() && !x.is_empty() && (0..x.len()).all(|i| element_name(parent, i).is_some()) =>
        {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                let name = element_name(parent, i).ok_or_else(|| format!("{path}: {i} has no name"))?;
                diff(p, q, own.and_then(|o| o.get(i)), &join(&name), &name, out, left_out)?;
            }
        }
        _ if a != b => match own.filter(|o| !o.is_null()) {
            None if !a.is_null() => left_out.push((path.to_owned(), a.clone(), b.clone())),
            None => {
                out.insert(path.to_owned(), b.clone());
            }
            Some(own) if own == a => {
                out.insert(path.to_owned(), b.clone());
            }
            Some(own) => {
                out.insert(
                    path.to_owned(),
                    moved(a, b, own, path.ends_with("final_drive")).unwrap_or_else(|| b.clone()),
                );
            }
        },
        _ => {}
    }
    Ok(())
}

/// `own` moved as `a` became `b`: by the difference, or by the ratio for a ratio (the final drive); numbers, and arrays
/// of them of the same shape (a curve's knots); `None` for anything else.
fn moved(a: &Value, b: &Value, own: &Value, ratio: bool) -> Option<Value> {
    match (a, b, own) {
        (Value::Number(a), Value::Number(b), Value::Number(own)) => {
            let (a, b, own) = (a.as_f64()?, b.as_f64()?, own.as_f64()?);
            let value = if ratio && a != 0.0 { own * (b / a) } else { own + (b - a) };
            serde_json::Number::from_f64(value).map(Value::Number)
        }
        (Value::Array(a), Value::Array(b), Value::Array(own)) if a.len() == b.len() && a.len() == own.len() => a
            .iter()
            .zip(b)
            .zip(own)
            .map(|((a, b), own)| if a == b { Some(own.clone()) } else { moved(a, b, own, ratio) })
            .collect::<Option<Vec<_>>>()
            .map(Value::Array),
        _ => None,
    }
}

/// The keys the core states differently, from what the import changed (`left_out` of [`diff`], the paths it
/// moved in `patch`), over the car's own values `own`:
/// - the brake pressure (`brakes.max_pressure`): a core with only a total torque and its front share (no pads, pistons
///   or radii) has the axle's torque follow the pressure's ratio;
/// - a twist beam's roll bar (`axles.<a>.anti_roll_bar`, which the import makes of the beam as `rbr_ngp_car::beam_as_bar`
///   does): the beam's torsional stiffness moves by the bar's change, back through the same factor;
/// - the axles' static camber and toe (degrees; the build lays them over the pose, so a changed pose alone changes
///   nothing): by the mean of the axle's two wheels' change of the pose's camber and toe;
/// - a tyre's running pressure (`corners.<w>.tyre_pressure`) where the core states none: the edited value, absolute.
fn restate(own: &Value, left_out: &[(String, Value, Value)], patch: &mut Patch) {
    let num = |v: Option<&Value>| v.and_then(Value::as_f64);
    let set = |patch: &mut Patch, path: &str, v: f64| {
        if let Some(n) = serde_json::Number::from_f64(v) {
            patch.insert(path.to_owned(), Value::Number(n));
        }
    };
    let mut axle_ratio = [1.0; 2];
    for (path, a, b) in left_out {
        let (Some(a), Some(b)) = (a.as_f64(), b.as_f64()) else { continue };
        // A running pressure the core states none of: the page shows the absolute pressure, so the edited value is it.
        if path.starts_with("corners.") && path.ends_with(".tyre_pressure") {
            set(patch, path, b);
        }
        for (i, axle) in ["front", "rear"].into_iter().enumerate() {
            if *path == format!("brakes.max_pressure.{axle}") && a > 0.0 {
                axle_ratio[i] = b / a;
            }
            if *path == format!("axles.{axle}.anti_roll_bar") {
                let geometry = &own["axle_geometry"][i];
                let mr: Vec<f64> =
                    (2 * i..2 * i + 2).filter_map(|w| num(own["suspension"][w].get("motion_ratio_at_init"))).collect();
                let mr = if mr.is_empty() { 1.0 } else { mr.iter().sum::<f64>() / mr.len() as f64 };
                if let (Some("twist_beam"), Some(k), Some(track)) = (
                    geometry.get("kind").and_then(Value::as_str),
                    num(geometry.get("beam_torsional_stiffness")),
                    num(geometry.get("track")),
                ) {
                    set(
                        patch,
                        &format!("axle_geometry.{axle}.beam_torsional_stiffness"),
                        (k + (b - a) * track * track / (mr * mr)).max(0.0),
                    );
                }
            }
        }
    }
    if axle_ratio != [1.0; 2] {
        let brakes = &own["brakes"];
        if let Some(total) = num(brakes.get("total_torque")) {
            let share = num(brakes.get("front_share")).unwrap_or(0.65);
            let (front, rear) = (total * share * axle_ratio[0], total * (1.0 - share) * axle_ratio[1]);
            set(patch, "brakes.total_torque", front + rear);
            set(patch, "brakes.front_share", front / (front + rear));
        }
    }
    for (i, axle) in ["front", "rear"].into_iter().enumerate() {
        for (field, pose) in [("static_camber_deg", "camber"), ("static_toe_deg", "toe")] {
            let Some(static_deg) = num(own["axles"][i].get(field)) else { continue };
            let change: f64 = (2 * i..2 * i + 2)
                .map(|w| {
                    let path = format!("suspension.{}.at_init.{pose}", rbr_car_spec::car::WHEELS[w]);
                    let was = num(own["suspension"][w]["at_init"].get(pose));
                    patch.get(&path).and_then(Value::as_f64).zip(was).map_or(0.0, |(new, was)| new - was)
                })
                .sum::<f64>()
                / 2.0;
            if change != 0.0 {
                set(patch, &format!("axles.{axle}.{field}"), static_deg + change.to_degrees());
            }
        }
    }
}
