//! NGP car packs as car specs and back (experimental; design `notes/car-model.md`).
//!
//! [`import`] reads a pack's files into a [`rbr_car_spec::car::Car`]: a field of the core wherever a key has a clear
//! physical meaning and unit (the table is [`slots`]), the pack's files verbatim in the `ngp` namespace with a hole
//! `{{field}}` where the core owns the value. [`export`] writes the pack back from that car: the namespace's text with
//! each hole filled by the inverse conversion of its core field. NGP's names stay in this crate and in the namespace;
//! the core types know none of them.
//!
//! What is read, and what is not: a key is claimed only when its value survives the round trip as the physics reads it
//! (the same `f32`), checked at import; a field whose keys cannot be written back that way stays in the namespace. A few
//! core fields are derived views (the wheelbase, the gear ratios) over keys that stay in the namespace: they are
//! recomputed on import and ignored on export (`Derived` in the car's provenance).

pub mod coverage;
mod derive;
mod figures;
pub mod fill;
pub mod gears;
pub mod geometry;
pub mod linkage;
pub mod lsp_patch;
pub mod own;
pub mod player;
pub mod scan;
pub mod slots;
pub mod strut_rates;
pub mod tree;

use rbr_car_spec::car::{Axis, Car, Corner, Curve, Namespace, NsFile, Setup, Source, Variant};
use rbr_car_spec::parts::DiffKind;
use scan::{atof, Entry};
use slots::{file_rank, file_role, Conv, Role, Slot, Val};
use std::collections::BTreeMap;
use std::path::Path;

/// The namespace's name in a car.
pub const NAMESPACE: &str = "ngp";

/// A file of a pack: its path inside the car's folder (`/` separated) and its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// The files of a pack folder, recursively, in a fixed order.
pub fn read_dir(dir: &Path) -> Result<Vec<PackFile>, String> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<PackFile>) -> Result<(), String> {
        let list = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in list {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if entry.path().is_dir() {
                walk(&entry.path(), &format!("{name}/"), out)?;
            } else {
                let bytes = std::fs::read(entry.path()).map_err(|e| format!("{}: {e}", entry.path().display()))?;
                out.push(PackFile { name, bytes });
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out)?;
    out.sort_by(|a, b| (file_rank(&a.name), &a.name).cmp(&(file_rank(&b.name), &b.name)));
    Ok(out)
}

/// The files of a retail slot car's physics folder `dir` (`Physics/s_i2003/`, the exe's table) in NGP's `physics.rbz` at
/// `archive`, named inside the folder (separators and case as the archive stores them), in name order.
pub fn retail_files(archive: &Path, dir: &str) -> Result<Vec<PackFile>, String> {
    use std::io::Read;
    let mut zip = rbr_formats::rbz::open(archive).map_err(|e| format!("{}: {e}", archive.display()))?;
    let prefix = dir.replace('\\', "/").to_ascii_lowercase();
    let mut files = Vec::new();
    for k in 0..zip.len() {
        let mut entry = zip.by_index(k).map_err(|e| format!("{}: {e}", archive.display()))?;
        let name = entry.name().map_err(|e| format!("{}: {e}", archive.display()))?.replace('\\', "/");
        let Some(rest) = name.to_ascii_lowercase().strip_prefix(&prefix).map(|_| name[prefix.len()..].to_owned())
        else {
            continue;
        };
        if rest.is_empty() || rest.ends_with('/') {
            continue;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| format!("{}/{name}: {e}", archive.display()))?;
        files.push(PackFile { name: rest, bytes });
    }
    if files.is_empty() {
        return Err(format!("{}: no files under {dir}", archive.display()));
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(files)
}

/// A retail slot car as a spec: its files ([`retail_files`]) imported as a pack's ([`import`]): the physical car loads a
/// retail slot car through it.
pub fn import_retail(archive: &Path, dir: &str) -> Result<rbr_car_spec::car::Car, String> {
    let files = retail_files(archive, dir)?;
    let folder = dir.replace('\\', "/").to_ascii_lowercase();
    let name = folder.trim_end_matches('/').rsplit('/').next().unwrap_or(&folder).to_owned();
    Ok(import(&name, &files).map_err(|e| format!("{}/{dir}: {e}", archive.display()))?.car)
}

/// Writes a pack's files under `dir`.
pub fn write_dir(files: &[PackFile], dir: &Path) -> Result<(), String> {
    for f in files {
        let path = dir.join(&f.name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&path, &f.bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// The shortest decimal text that reads as the same `f32` as `v` (what the physics stores).
pub fn format_value(v: f64) -> String {
    let target = (v as f32).to_bits();
    (1..=17)
        .filter_map(|digits| format!("{:.*e}", digits - 1, v).parse::<f64>().ok())
        .find(|x| (*x as f32).to_bits() == target)
        .map_or_else(|| format!("{v}"), |x| format!("{x}"))
}

fn decode(bytes: &[u8]) -> (String, Option<String>) {
    match std::str::from_utf8(bytes) {
        Ok(s) => (s.to_owned(), None),
        Err(_) => (bytes.iter().map(|&b| b as char).collect(), Some("latin1".into())),
    }
}

fn encode(text: &str, encoding: Option<&str>) -> Result<Vec<u8>, String> {
    match encoding {
        None => Ok(text.as_bytes().to_vec()),
        Some("latin1") => text.chars().map(|c| u8::try_from(c as u32).map_err(|_| "not latin1".to_owned())).collect(),
        Some(e) => Err(format!("encoding {e}")),
    }
}

/// What was claimed and what was not, for the report.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// Slots whose keys were found but left in the namespace, with why.
    pub unclaimed: Vec<(String, String)>,
    /// Keys the slots claim that sit in the namespace verbatim (a surface's value that differs from the core's).
    pub kept: Vec<(String, String)>,
}

/// An imported car.
pub struct Imported {
    pub car: Car,
    pub report: Report,
}

/// One key of a slot found in a file.
#[derive(Clone)]
struct Hit {
    file: usize,
    entry: usize,
    surface: Option<&'static str>,
    role: Role,
    tokens: Vec<String>,
    values: Vec<f64>,
}

fn parse_values(tokens: &[&str]) -> Vec<f64> {
    tokens.iter().map(|t| t.parse::<f64>().unwrap_or(f64::NAN)).collect()
}

/// The text of a slot's value on a surface: the inverse conversion, then each number formatted.
fn site_text(conv: Conv, val: &Val) -> Vec<String> {
    let core = match val {
        Val::N(x) => vec![*x],
        Val::V(v) => v.clone(),
    };
    conv.inverse(&core).iter().map(|v| format_value(*v)).collect()
}

fn same_reading(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| atof(x).to_bits() == atof(y).to_bits())
}

/// The torque curve's slot ids.
fn torque_ids(k: usize) -> (String, String) {
    (format!("torque.rpm.{k:02}"), format!("torque.shape.{k:02}"))
}
const TORQUE_SCALE: &str = "torque.scale";
const KNOTS: usize = 16;

struct Files<'a> {
    texts: Vec<String>,
    entries: Vec<Vec<Entry>>,
    names: Vec<&'a str>,
}

impl Files<'_> {
    /// The keys of a site in each file of its role, one hit per file that has exactly one such key with `n` numbers.
    fn hits(&self, site: &slots::Site, n: usize) -> Vec<Hit> {
        let mut out = Vec::new();
        for (f, name) in self.names.iter().enumerate() {
            let Some((role, surface)) = file_role(name) else { continue };
            if role != site.role {
                continue;
            }
            let under: Vec<&str> = site.under.iter().map(String::as_str).collect();
            let found: Vec<usize> = (0..self.entries[f].len())
                .filter(|&e| self.entries[f][e].key == site.key && self.entries[f][e].under(&under))
                .collect();
            if let [e] = found[..] {
                let tokens = self.entries[f][e].texts(&self.texts[f]);
                if tokens.len() == n && tokens.iter().all(|t| scan::is_number(t)) {
                    out.push(Hit {
                        file: f,
                        entry: e,
                        surface,
                        role,
                        values: parse_values(&tokens),
                        tokens: tokens.iter().map(|t| t.to_string()).collect(),
                    });
                }
            }
        }
        out
    }
}

/// Where a hit's differing value belongs: a surface file's is its variant's, a setup file's is that
/// surface's default setup's. A common file's is the car's own (the base). An options (`r_<surface>`) file's
/// core value is the car's own too: the options files state the same car per surface (mass included) for
/// the garage, and the boot loads them into the setup-options object, never over the physics definition
/// the common and surface files built — so a differing options value stays verbatim in the namespace,
/// claimed only where it equals the base. (The options files' setup *ranges* do patch the variant:
/// [`claim_params`].)
#[derive(Clone, Debug, PartialEq)]
enum PatchDest {
    Variant(String),
    Setup(String),
}

fn dest_of(role: Role, surface: Option<&str>, patch_options: bool) -> Option<PatchDest> {
    match role {
        Role::Common => None,
        Role::Surface => surface.map(|s| PatchDest::Variant(s.to_owned())),
        Role::Options => {
            if patch_options {
                surface.map(|s| PatchDest::Variant(s.to_owned()))
            } else {
                None
            }
        }
        Role::Setup => surface.map(|s| PatchDest::Setup(s.to_owned())),
    }
}

/// Writes one patch entry into the car's variant or setup (creating the entry, and the variant or setup
/// itself, as needed; a variant's `surfaces` names its surface).
fn insert_patch(car: &mut Car, dest: &PatchDest, path: &str, value: serde_json::Value) {
    match dest {
        PatchDest::Variant(s) => {
            car.variants
                .entry(s.clone())
                .or_insert_with(|| Variant { surfaces: vec![s.clone()], patch: Default::default() })
                .patch
                .insert(path.to_owned(), value);
        }
        PatchDest::Setup(s) => {
            let name = format!("default-{s}");
            car.setups
                .entry(name)
                .or_insert_with(|| Setup { variant: Some(s.clone()), patch: Default::default() })
                .patch
                .insert(path.to_owned(), value);
        }
    }
}

/// A patch entry's JSON for a slot value.
fn patch_json(val: &Val) -> serde_json::Value {
    match val {
        Val::N(x) => serde_json::json!(*x),
        Val::V(v) => serde_json::json!(v),
    }
}

/// Claims a slot: its base core value, the hits that carry it, all its hits, and the patches its differing
/// hits make (each with the field path the patch writes).
type Claim = (Val, Vec<usize>, Vec<Hit>, Vec<(PatchDest, String, Val)>);

fn claim(slot: &Slot, files: &Files) -> Result<Option<Claim>, String> {
    claim_sites(&slot.sites, slot.conv, files, false, slot.bind.patches())
}

fn claim_sites(
    sites: &[slots::Site],
    conv: Conv,
    files: &Files,
    patch_options: bool,
    patch: bool,
) -> Result<Option<Claim>, String> {
    let n = match conv {
        Conv::Inertia | Conv::Position => 3,
        _ => 1,
    };
    let mut hits: Vec<Hit> = sites.iter().flat_map(|s| files.hits(s, n)).collect();
    if hits.is_empty() {
        return Ok(None);
    }
    hits.sort_by_key(|h| file_rank(files.names[h.file]));
    let core = |h: &Hit| conv.forward(&h.values);
    let base_hit = hits.iter().find(|h| h.role == Role::Common).unwrap_or(&hits[0]);
    let base = core(base_hit);
    if base.iter().any(|v| !v.is_finite()) {
        return Err("a value is not finite".into());
    }
    let mut patches: Vec<(PatchDest, String, Val)> = Vec::new();
    let mut claimed = Vec::new();
    for (i, h) in hits.iter().enumerate() {
        let v = core(h);
        // Both wheels can share one axle field. The first site in this file sets
        // its value, even if it matches the base. Claim the other wheel only
        // when it agrees, so an asymmetric pack still exports losslessly.
        if patch && sites.len() > 1 {
            if let Some(first) = hits[..i].iter().find(|other| other.file == h.file) {
                if core(first) == v {
                    claimed.push(i);
                }
                continue;
            }
        }
        let val = if n == 3 { Val::V(v.clone()) } else { Val::N(v[0]) };
        if v == base {
            claimed.push(i);
        } else if patch {
            if let Some(dest) = dest_of(h.role, h.surface, patch_options) {
                // One patch per destination (a second differing hit there stays verbatim in the namespace).
                let already = patches.iter().any(|(d, _, _)| d == &dest);
                if !already {
                    patches.push((dest, String::new(), val));
                    claimed.push(i);
                }
            }
        }
    }
    let base_val = if n == 3 { Val::V(base) } else { Val::N(base[0]) };
    // The check that makes the claim safe: each claimed key, written back from the core (its patch's value
    // where it has one), reads as it did.
    for &i in &claimed {
        let h = &hits[i];
        let resolved = patches
            .iter()
            .find(|(d, _, _)| dest_of(h.role, h.surface, patch_options).as_ref() == Some(d))
            .map(|(_, _, v)| v)
            .unwrap_or(&base_val);
        let text = site_text(conv, resolved);
        if !same_reading(&text, &h.tokens) {
            return Err(format!("{} does not read back ({:?} -> {:?})", files.names[h.file], h.tokens, text));
        }
    }
    Ok(Some((base_val, claimed, hits, patches)))
}

/// Reads a pack's files into a car.
pub fn import(name: &str, pack: &[PackFile]) -> Result<Imported, String> {
    import_with(name, pack, true)
}

/// Read a generated pack or an edited export. A frozen namespace holds NGP values directly.
/// Older editable namespaces wrote lock values without converting them and lack the unit marker.
pub fn import_like(car: &Car, files: &[PackFile]) -> Result<Imported, String> {
    let ngp_locks = car.namespaces.get(NAMESPACE).is_some_and(|ns| {
        let contains = |text: &str| ns.files.iter().any(|f| f.lines.iter().any(|l| l.contains(text)));
        !contains("{{") || contains(slots::NGP_LOCK)
    });
    import_with(&car.name, files, ngp_locks)
}

/// `ngp_locks`: the torque-biasing diffs' locks are NGP's, converted to the core's meaning ([`Conv::Lock`]).
fn import_with(name: &str, pack: &[PackFile], ngp_locks: bool) -> Result<Imported, String> {
    let mut decoded = Vec::new();
    for f in pack {
        let (text, encoding) = decode(&f.bytes);
        if text.contains("{{") {
            return Err(format!("{}: holds `{{{{`, which the namespace uses for its holes", f.name));
        }
        decoded.push((text, encoding));
    }
    let mut entries = Vec::new();
    for (f, (text, _)) in pack.iter().zip(&decoded) {
        entries.push(if file_role(&f.name).is_some() {
            scan::entries(text).map_err(|e| format!("{}: {e}", f.name))?
        } else {
            vec![]
        });
    }
    let files = Files {
        texts: decoded.iter().map(|d| d.0.clone()).collect(),
        entries,
        names: pack.iter().map(|f| f.name.as_str()).collect(),
    };
    let mut car = Car::new(name);
    car.source = Some(Source::Ngp);
    // The diff kinds first: a diff's maximum torque is claimed as its preload or its scale torque by its kind.
    derive::drive_views(&files_view(&files), &mut car);
    let mut report = Report::default();
    // (file, value span) -> hole id.
    let mut holes: Vec<Vec<(scan::Span, String)>> = vec![vec![]; pack.len()];
    let put = |h: &Hit, id: &str, files: &Files, holes: &mut Vec<Vec<(scan::Span, String)>>| {
        if let Some(span) = files.entries[h.file][h.entry].value_span() {
            holes[h.file].push((span, id.to_owned()));
        }
    };
    let kinds = diff_kinds(&car);
    let ngp_lock = |g: Option<usize>| ngp_locks && g.is_some_and(|g| kinds[g] == Some(DiffKind::TorqueBiasing));
    for mut slot in slots::slots() {
        if ngp_lock(slot.bind.lock_of()) {
            slot.id.push_str(slots::NGP_LOCK);
            slot.conv = slot.conv.of_ngp_lock();
        }
        // The top mounts are claimed in order, each after the one before it.
        if let slots::Bind::TopMount(w, k) = slot.bind {
            if car.suspension[w].top_mounts.len() != k {
                continue;
            }
        }
        match claim(&slot, &files) {
            Ok(None) => {}
            Ok(Some((val, claimed, hits, patches))) => {
                let path = slot.bind.field();
                slot.bind.set(&mut car, val);
                for (dest, _, pval) in patches {
                    insert_patch(&mut car, &dest, &path, patch_json(&pval));
                }
                for (i, h) in hits.iter().enumerate() {
                    if claimed.contains(&i) {
                        put(h, &slot.id, &files, &mut holes);
                    } else {
                        report.kept.push((slot.id.clone(), files.names[h.file].to_owned()));
                    }
                }
            }
            Err(why) => report.unclaimed.push((slot.id.clone(), why)),
        }
    }
    claim_torque(&files, &mut car, &mut holes, &mut report);
    claim_params(&files, &mut car, &mut holes, &mut report, &ngp_lock);
    claim_strut_terms(&files, &mut car, &mut holes, &mut report);
    claim_bump_stops(&files, &mut car, &mut holes, &mut report);
    claim_fast_rebound(&files, &mut car, &mut holes, &mut report);
    claim_diff_torques_maps(&files, &mut car, &mut holes, &mut report);
    for s in SURFACES {
        if files.names.iter().any(|n| n.eq_ignore_ascii_case(&format!("{s}.lsp"))) {
            car.variants
                .entry(s.to_string())
                .or_insert_with(|| Variant { surfaces: vec![s.to_string()], patch: Default::default() });
            car.setups
                .entry(format!("default-{s}"))
                .or_insert_with(|| Setup { variant: Some(s.to_string()), patch: Default::default() });
        }
    }
    // The strut rates in the core's meaning (true element rates, see `strut_rates`).
    strut_rates::convert(&mut car, &strut_rates::factors(pack), true)?;
    derive::fill(&files_view(&files), &mut car);
    patch_surface_views(&files, &mut car);
    derive::fill_parts(&files_view(&files), &mut car);
    let mut ns = Namespace::default();
    for (f, file) in pack.iter().enumerate() {
        let mut text = files.texts[f].clone();
        let mut spans = holes[f].clone();
        spans.sort_by_key(|(s, _)| std::cmp::Reverse(s.0));
        for ((a, b), id) in spans {
            text.replace_range(a..b, &format!("{{{{{id}}}}}"));
        }
        ns.files.push(NsFile {
            name: file.name.clone(),
            encoding: decoded[f].1.clone(),
            lines: text.split('\n').map(str::to_owned).collect(),
        });
    }
    car.namespaces.insert(NAMESPACE.into(), ns);
    for name in car.variants.keys() {
        car.resolve(Some(name), None).map_err(|e| format!("variant {name}: {e}"))?;
    }
    for (name, entry) in &car.setups {
        car.resolve(entry.variant.as_deref(), Some(name)).map_err(|e| format!("setup {name}: {e}"))?;
    }
    Ok(Imported { car, report })
}

/// Each surface's own gearing and handbrake, where its default setup (and options) file gives other values than the
/// base's: derived views like the base's (no hole reads them, so the export ignores them), as that surface's
/// `default-<surface>` setup patch.
fn patch_surface_views(files: &Files, car: &mut Car) {
    for s in SURFACES {
        let view = derive::View { names: &files.names, texts: &files.texts, entries: &files.entries, surface: Some(s) };
        let v = derive::surface_views(&view, car);
        let set = |car: &mut Car, path: &str, differs: bool, value: serde_json::Value| {
            if differs {
                insert_patch(car, &PatchDest::Setup(s.to_owned()), path, value);
            }
        };
        // The choices come from the options file: a surface's differing list is its variant's, as the ranges are.
        let choices = derive::final_drive_choices(&view);
        let base = car.setup.get("driveline.final_drive").and_then(|p| p.values.clone()).unwrap_or_default();
        if !choices.is_empty() && choices != base {
            insert_patch(
                car,
                &PatchDest::Variant(s.to_owned()),
                "setup.driveline.final_drive.values",
                serde_json::json!(choices),
            );
        }
        if !v.gear_ratios.is_empty() {
            set(
                car,
                "driveline.gear_ratios",
                v.gear_ratios != car.driveline.gear_ratios,
                serde_json::json!(v.gear_ratios),
            );
            set(
                car,
                "driveline.reverse_ratio",
                v.reverse_ratio != car.driveline.reverse_ratio,
                serde_json::json!(v.reverse_ratio),
            );
            set(
                car,
                "driveline.final_drive",
                v.final_drive != car.driveline.final_drive,
                serde_json::json!(v.final_drive),
            );
        }
        set(
            car,
            "brakes.handbrake_torque",
            v.handbrake_torque.is_some() && v.handbrake_torque != car.brakes.handbrake_torque,
            serde_json::json!(v.handbrake_torque),
        );
    }
}

/// The poses of the four wheels at the given strut travels (m; `None`: the rest travel), by the physics' pose function: a
/// check of the view against a live wheel (`--trace-hubs`), not part of a car.
pub fn poses_at(
    name: &str,
    pack: &[PackFile],
    travels: [Option<f32>; 4],
) -> Result<Vec<Option<rbr_car_spec::parts::InitPose>>, String> {
    let done = import(name, pack)?;
    let radius = done.car.tyre_radius.ok_or("no tyre radius")?;
    let (texts, names): (Vec<String>, Vec<&str>) =
        (pack.iter().map(|f| decode(&f.bytes).0).collect(), pack.iter().map(|f| f.name.as_str()).collect());
    let entries: Vec<Vec<Entry>> = texts
        .iter()
        .zip(&names)
        .map(|(t, n)| if file_role(n).is_some() { scan::entries(t) } else { Ok(vec![]) })
        .collect::<Result<_, _>>()?;
    let view = derive::View { names: &names, texts: &texts, entries: &entries, surface: None };
    Ok((0..4).map(|w| derive::pose(&view, w, radius, travels[w])).collect())
}

/// The wheel centres at the rest travel (NGP's hub position, before the tyre's `HubOffset` moves the anchor), spec
/// frame: a check of the core's `hub_offset` against the pose.
pub fn wheel_centres_at_init(pack: &[PackFile]) -> Vec<Option<[f64; 3]>> {
    let (texts, names): (Vec<String>, Vec<&str>) =
        (pack.iter().map(|f| decode(&f.bytes).0).collect(), pack.iter().map(|f| f.name.as_str()).collect());
    let entries: Vec<Vec<Entry>> = texts
        .iter()
        .zip(&names)
        .map(|(t, n)| if file_role(n).is_some() { scan::entries(t).unwrap_or_default() } else { vec![] })
        .collect();
    let view = derive::View { names: &names, texts: &texts, entries: &entries, surface: None };
    (0..4).map(|w| derive::pose_parts(&view, w, 0.3, None).map(|p| p.centre)).collect()
}

/// Each wheel's rest pose and motion ratio on `surface`, from the pack's files, as the JSON a car has them in.
fn surface_poses(pack: &[PackFile], surface: &str, radius: f64) -> Result<serde_json::Value, String> {
    let files = Files {
        names: pack.iter().map(|f| f.name.as_str()).collect(),
        texts: pack.iter().map(|f| decode(&f.bytes).0).collect(),
        entries: pack
            .iter()
            .map(|f| if file_role(&f.name).is_some() { scan::entries(&decode(&f.bytes).0) } else { Ok(vec![]) })
            .collect::<Result<_, _>>()?,
    };
    let view = derive::View { surface: Some(surface), ..files_view(&files) };
    let wheels = (0..4).map(|w| {
        serde_json::json!({
            "at_init": derive::pose(&view, w, radius, None),
            "motion_ratio_at_init": derive::centre_motion_ratio(&view, w),
        })
    });
    Ok(serde_json::json!({ "suspension": wheels.collect::<Vec<_>>() }))
}

fn files_view<'a>(f: &'a Files) -> derive::View<'a> {
    derive::View { names: &f.names, texts: &f.texts, entries: &f.entries, surface: None }
}

/// The setup parameters: each `<name>Min`, `<name>Max` and `<name>Step` of an options file's group is the range of one
/// adjustable value (`setup`), named by the core field it adjusts or, where the core has none, `ngp:<group>.<name>`.
/// The diffs' kinds, for the conversions that read by kind.
fn diff_kinds(car: &Car) -> [Option<DiffKind>; 3] {
    [car.driveline.diffs.centre.kind, car.driveline.diffs.front.kind, car.driveline.diffs.rear.kind]
}

fn claim_params(
    files: &Files,
    car: &mut Car,
    holes: &mut [Vec<(scan::Span, String)>],
    report: &mut Report,
    ngp_lock: &dyn Fn(Option<usize>) -> bool,
) {
    let mut found: BTreeMap<(String, String, &'static str), String> = BTreeMap::new();
    for (f, name) in files.names.iter().enumerate() {
        if file_role(name).map(|r| r.0) != Some(Role::Options) {
            continue;
        }
        for e in &files.entries[f] {
            let (Some(group), Some((stem, part))) = (e.path.last(), slots::param_split(&e.key)) else { continue };
            found.insert((group.clone(), stem.to_owned(), part), e.key.clone());
        }
    }
    for ((group, stem, part), key) in found {
        let site = slots::Site { role: Role::Options, under: vec![group.clone()], key };
        let (field, mut conv) = slots::param_field(&group, &stem, &diff_kinds(car));
        let mut id = format!("setup:{group}.{stem}.{part}");
        if ngp_lock(slots::lock_range_of(&stem)) {
            id.push_str(slots::NGP_LOCK);
            conv = conv.of_ngp_lock();
        }
        match claim_sites(&[site], conv, files, true, true) {
            Ok(Some((base_val, claimed, hits, patches))) => {
                let value = match base_val {
                    Val::N(x) => Some(x),
                    Val::V(_) => None,
                };
                {
                    let param = car.setup.entry(field.clone()).or_default();
                    match part {
                        "min" => param.min = value,
                        "max" => param.max = value,
                        _ => param.step = value,
                    }
                }
                for (dest, _, pval) in patches {
                    insert_patch(&mut *car, &dest, &format!("setup.{field}.{part}"), patch_json(&pval));
                }
                for (i, h) in hits.iter().enumerate() {
                    if claimed.contains(&i) {
                        if let Some(span) = files.entries[h.file][h.entry].value_span() {
                            holes[h.file].push((span, id.clone()));
                        }
                    } else {
                        report.kept.push((id.clone(), files.names[h.file].to_owned()));
                    }
                }
            }
            Ok(_) => {}
            Err(why) => report.unclaimed.push((id, why)),
        }
    }
}

/// The torque curve: `Tq_NN_RPM_NGP` (rpm) and `Tq_NN_NGP` (a shape, the torque over the peak) in `common.lsp`, the peak
/// (`MaxTorque_NGP`, N·m) in the options files. The core holds the torque in N·m; the shape and the peak come back as the
/// table's over its largest value, which is the pack's own when its shape peaks at 1.
fn claim_torque(files: &Files, car: &mut Car, holes: &mut [Vec<(scan::Span, String)>], report: &mut Report) {
    let site = |role, under: &[&str], key: &str| slots::Site {
        role,
        under: under.iter().map(|s| s.to_string()).collect(),
        key: key.to_owned(),
    };
    let one = |s: slots::Site| files.hits(&s, 1);
    let scale_hits = one(site(Role::Options, &["EngineOptions"], "MaxTorque_NGP"));
    let mut knots = Vec::new();
    for k in 0..KNOTS {
        let rpm = one(site(Role::Common, &["Engine"], &format!("Tq_{k:02}_RPM_NGP")));
        let shape = one(site(Role::Common, &["Engine"], &format!("Tq_{k:02}_NGP")));
        match (rpm.into_iter().next(), shape.into_iter().next()) {
            (Some(r), Some(s)) => knots.push((r, s)),
            _ => return,
        }
    }
    let Some(base) = scale_hits.first() else { return };
    let scale = base.values[0];
    let points: Vec<[f64; 2]> = knots.iter().map(|(r, s)| [r.values[0], s.values[0] * scale]).collect();
    let curve = Curve { x: Axis::new("engine speed", "rpm"), y: Axis::new("torque", "N·m"), points };
    let mut claimed: Vec<(&Hit, String)> = Vec::new();
    for (k, (r, s)) in knots.iter().enumerate() {
        let (rpm_id, shape_id) = torque_ids(k);
        claimed.push((r, rpm_id));
        claimed.push((s, shape_id));
    }
    for h in scale_hits.iter().filter(|h| h.values == base.values) {
        claimed.push((h, TORQUE_SCALE.to_owned()));
    }
    for (h, id) in &claimed {
        let text = torque_text(&curve, id);
        if !text.is_some_and(|t| same_reading(&[t], &h.tokens)) {
            report.unclaimed.push(("engine.torque".into(), format!("{id} does not read back")));
            return;
        }
    }
    car.engine.torque = Some(curve);
    for (h, id) in claimed {
        if let Some(span) = files.entries[h.file][h.entry].value_span() {
            holes[h.file].push((span, id));
        }
    }
}

/// The text of a torque curve's hole.
fn torque_text(curve: &Curve, id: &str) -> Option<String> {
    let peak = curve.points.iter().map(|p| p[1]).fold(0.0, f64::max);
    if id == TORQUE_SCALE {
        return Some(format_value(peak));
    }
    let k: usize = id.rsplit('.').next()?.parse().ok()?;
    let p = curve.points.get(k)?;
    match id.split('.').nth(1)? {
        "rpm" => Some(format_value(p[0])),
        "shape" => Some(format_value(p[1] / peak)),
        _ => None,
    }
}

/// The wheel names as the core lists them, and as NGP's wheel blocks name them.
const WHEEL_CORE: [&str; 4] = ["LF", "RF", "LR", "RR"];
const WHEEL_BLOCK: [&str; 4] = ["LF", "RF", "LB", "RB"];

fn put_hole(files: &Files, holes: &mut [Vec<(scan::Span, String)>], hit: &Hit, id: &str) {
    if let Some(span) = files.entries[hit.file][hit.entry].value_span() {
        holes[hit.file].push((span, id.to_owned()));
    }
}

/// One key's hit on one surface, when the pack has exactly one there.
fn hit_at(files: &Files, site: &slots::Site, surface: &str) -> Option<Hit> {
    files.hits(site, 1).into_iter().find(|h| h.surface == Some(surface))
}

fn site(role: slots::Role, under: &[&str], key: &str) -> slots::Site {
    slots::Site { role, under: under.iter().map(|s| s.to_string()).collect(), key: key.to_owned() }
}

/// A claimed value on one surface: its core figure, its hit, and whether that hit carries a hole for it.
/// `dest` and `paths` say where a differing surface's figure belongs as a patch (the field paths it writes).
struct ClaimVal {
    surface: &'static str,
    core: f64,
    hit: Hit,
    hole: bool,
    /// This key's own hole id, where the same core field is carried by different keys on different surfaces.
    id: Option<String>,
    dest: PatchDest,
    paths: Vec<String>,
}

/// The patches a plain claim makes: (destination, field path, the field's JSON value) per entry.
type PlainPatches = Vec<(PatchDest, String, serde_json::Value)>;

/// Claims a plain value from per-surface figures (`ngp_of` its inverse conversion back to the key's number):
/// the first surface's figure is the car's, a differing surface's becomes a patch at its `dest`/`paths`.
/// Every hole's key is checked to read back as it did; a failure leaves the whole field in the namespace,
/// as [`claim_sites`] does. Returns the base figure and the patches to write.
fn apply_plain(
    id: &str,
    vals: Vec<ClaimVal>,
    files: &Files,
    holes: &mut [Vec<(scan::Span, String)>],
    report: &mut Report,
    ngp_of: &dyn Fn(f64, &str) -> f64,
) -> Option<(f64, PlainPatches)> {
    let (first, rest) = vals.split_first()?;
    let mut patches = Vec::new();
    for v in rest {
        if v.core != first.core {
            for path in &v.paths {
                patches.push((v.dest.clone(), path.clone(), serde_json::json!(v.core)));
            }
        }
    }
    for v in &vals {
        if v.hole {
            let text = format_value(ngp_of(v.core, v.surface));
            if !same_reading(&[text], &v.hit.tokens) {
                report.unclaimed.push((id.into(), format!("{} does not read back", files.names[v.hit.file])));
                return None;
            }
        }
    }
    for v in &vals {
        if v.hole {
            put_hole(files, holes, &v.hit, v.id.as_deref().unwrap_or(id));
        }
    }
    Some((first.core, patches))
}

/// Writes a claimed plain value and its patches into the car (`assign` the base figure to its field).
fn finish_plain(car: &mut Car, claimed: Option<(f64, PlainPatches)>, assign: &dyn Fn(&mut Car, f64)) {
    if let Some((base, patches)) = claimed {
        assign(car, base);
        for (dest, path, value) in patches {
            insert_patch(car, &dest, &path, value);
        }
    }
}

/// The strut terms: lengths along the strut axis from its foot on the lower arm (the core's reference). In
/// NGP's terms a strut length is `StrutDimZ` (its surface file) plus the setup's `StrutPlatformHeight` plus
/// the travel, so the conversions carry those beside each key. The helper spring's minimum length is not a
/// core term: it stays verbatim in the setup files, and the core holds the helper's span instead. The main
/// spring's length is where its force is zero in its own branch: `SpringLength` plus that minimum, along the
/// strut. The stop lengths are the stop keys themselves along the strut. Rates, helper rate included, are per
/// metre of that length, as the pack states them.
fn claim_strut_terms(files: &Files, car: &mut Car, holes: &mut [Vec<(scan::Span, String)>], report: &mut Report) {
    for w in 0..4 {
        let b = WHEEL_BLOCK[w];
        let core_w = WHEEL_CORE[w];
        let setup_damper = format!("SpringDamper{b}");
        let setup_wheel = format!("Wheel{b}");
        let block = format!("CAR_WHEEL_{b}");
        // Per surface: StrutDimZ, StrutPlatformHeight and HelperSpringMinLength, each where the pack states it.
        struct Ctx {
            surface: &'static str,
            dim: Option<f64>,
            platform: Option<f64>,
            hmin: Option<f64>,
        }
        let ctx: Vec<Ctx> = SURFACES
            .iter()
            .map(|&s| {
                let dim = hit_at(files, &site(slots::Role::Surface, &[&block], "StrutDimZ"), s).map(|h| h.values[0]);
                let platform =
                    hit_at(files, &site(slots::Role::Setup, &["CarSetup", &setup_wheel], "StrutPlatformHeight"), s)
                        .map(|h| h.values[0]);
                let hmin =
                    hit_at(files, &site(slots::Role::Setup, &["CarSetup", &setup_damper], "HelperSpringMinLength"), s)
                        .map(|h| h.values[0]);
                Ctx { surface: s, dim, platform, hmin }
            })
            .collect();
        let at = |s: &str| ctx.iter().find(|c| c.surface == s);
        // The main spring's free strut length.
        let vals: Vec<ClaimVal> = ctx
            .iter()
            .filter_map(|c| {
                let hit =
                    hit_at(files, &site(slots::Role::Setup, &["CarSetup", &setup_damper], "SpringLength"), c.surface)?;
                let core = c.dim? + c.platform? + hit.values[0] + c.hmin?;
                Some(ClaimVal {
                    surface: c.surface,
                    core,
                    hit,
                    hole: true,
                    id: None,
                    dest: PatchDest::Setup(c.surface.to_owned()),
                    paths: vec![format!("corners.{core_w}.spring_free_strut_length")],
                })
            })
            .collect();
        let id = format!("strut.spring_free_length.{core_w}");
        finish_plain(
            car,
            apply_plain(&id, vals, files, holes, report, &|core, s| {
                let c = at(s).unwrap();
                core - c.dim.unwrap() - c.platform.unwrap() - c.hmin.unwrap()
            }),
            &|c, base| c.corners[w].spring_free_strut_length = Some(base),
        );
        // The helper spring's span.
        let vals: Vec<ClaimVal> = ctx
            .iter()
            .filter_map(|c| {
                let hit = hit_at(
                    files,
                    &site(slots::Role::Setup, &["CarSetup", &setup_damper], "HelperSpringLength"),
                    c.surface,
                )?;
                Some(ClaimVal {
                    surface: c.surface,
                    core: hit.values[0] - c.hmin?,
                    hit,
                    hole: true,
                    id: None,
                    dest: PatchDest::Setup(c.surface.to_owned()),
                    paths: vec![format!("corners.{core_w}.helper_spring_span")],
                })
            })
            .collect();
        let id = format!("strut.helper_span.{core_w}");
        finish_plain(
            car,
            apply_plain(&id, vals, files, holes, report, &|core, s| core + at(s).unwrap().hmin.unwrap()),
            &|c, base| c.corners[w].helper_spring_span = Some(base),
        );
        // The bump and droop stops' strut lengths.
        for (key, id_head, set) in [
            ("InnerBumpRubberPos", "strut.bump_stop_length", 0usize),
            ("OuterBumpRubberPos", "strut.droop_stop_length", 1usize),
        ] {
            let vals: Vec<ClaimVal> = ctx
                .iter()
                .filter_map(|c| {
                    let hit = hit_at(files, &site(slots::Role::Surface, &[&block, "SpringDamper"], key), c.surface)?;
                    Some(ClaimVal {
                        surface: c.surface,
                        core: c.dim? + hit.values[0],
                        hit,
                        hole: true,
                        id: None,
                        dest: PatchDest::Variant(c.surface.to_owned()),
                        paths: vec![format!(
                            "corners.{core_w}.{}",
                            if set == 0 { "bump_stop_length" } else { "droop_stop_length" }
                        )],
                    })
                })
                .collect();
            let id = format!("{id_head}.{core_w}");
            finish_plain(
                car,
                apply_plain(&id, vals, files, holes, report, &|core, s| core - at(s).unwrap().dim.unwrap()),
                &|c, base| {
                    if set == 0 {
                        c.corners[w].bump_stop_length = Some(base);
                    } else {
                        c.corners[w].droop_stop_length = Some(base);
                    }
                },
            );
        }
    }
}

/// The bump stop's effective figures per corner: the setup's axle values where the pack gives them (they
/// override the corner rubber's at NGP's init), else the corner rubber's own. The overridden source stays
/// verbatim in the namespace. An axle setup key is one site for both its wheels: the left corner's hole
/// carries it, and the right corner's figure is the same value read back on the next import. The rebound
/// damping falls back to the bump damping where no rebound value is given, as the old build fell back.
fn claim_bump_stops(files: &Files, car: &mut Car, holes: &mut [Vec<(scan::Span, String)>], report: &mut Report) {
    for w in 0..4 {
        let a = w / 2;
        let axle_name = ["Front", "Rear"][a];
        let block = format!("CAR_WHEEL_{}", WHEEL_BLOCK[w]);
        let corner = |key: &str, s: &str| hit_at(files, &site(slots::Role::Surface, &[&block, "SpringDamper"], key), s);
        let setup = |key: &str, s: &str| hit_at(files, &site(slots::Role::Setup, &["CarSetup", "Drive"], key), s);
        let first = w == 2 * a;
        // Rate and bump damping: the axle setup value where given, else the corner rubber's.
        for (kind, corner_key, axle_key) in [
            (0usize, "BumpRubberStiffness", format!("BumpStopStiffness{axle_name}_NGP")),
            (1usize, "DampingBumpRubber", format!("BumpStopDampingBump{axle_name}_NGP")),
        ] {
            let (head, axle_head) = match kind {
                0 => ("strut.bump_stop_rate", "strut.bump_stop_rate_axle"),
                _ => ("strut.bump_stop_damping", "strut.bump_stop_damping_axle"),
            };
            let vals: Vec<ClaimVal> = SURFACES
                .iter()
                .filter_map(|&s| {
                    let c = corner(corner_key, s);
                    let x = setup(&axle_key, s);
                    let field = if kind == 0 { "bump_stop_rate" } else { "bump_stop_damping" };
                    let (core, hit, hole, id, dest) = match (&x, first) {
                        (Some(x), true) => (
                            x.values[0],
                            x.clone(),
                            true,
                            Some(format!("{axle_head}.{a}")),
                            PatchDest::Setup(s.to_owned()),
                        ),
                        (Some(x), _) => (x.values[0], x.clone(), false, None, PatchDest::Setup(s.to_owned())),
                        (None, _) => {
                            let c = c?;
                            (
                                c.values[0],
                                c.clone(),
                                true,
                                Some(format!("{head}.{}", WHEEL_CORE[w])),
                                PatchDest::Variant(s.to_owned()),
                            )
                        }
                    };
                    Some(ClaimVal {
                        surface: s,
                        core,
                        hit,
                        hole,
                        id,
                        dest,
                        paths: vec![format!("corners.{}.{}", WHEEL_CORE[w], field)],
                    })
                })
                .collect();
            let id = format!("{head}.{}", WHEEL_CORE[w]);
            finish_plain(car, apply_plain(&id, vals, files, holes, report, &|core, _| core), &|c, base| {
                if kind == 0 {
                    c.corners[w].bump_stop_rate = Some(base);
                } else {
                    c.corners[w].bump_stop_damping = Some(base);
                }
            });
        }
        // Rebound damping: the axle rebound value where given, else the bump damping just claimed's source.
        let vals: Vec<ClaimVal> = SURFACES
            .iter()
            .filter_map(|&s| {
                let x = setup(&format!("BumpStopDampingRebound{axle_name}_NGP"), s);
                let bump_hit = corner("DampingBumpRubber", s);
                let axle_bump = setup(&format!("BumpStopDampingBump{axle_name}_NGP"), s);
                let (core, hit, hole, id, dest) = match (&x, first) {
                    (Some(x), true) => (
                        x.values[0],
                        x.clone(),
                        true,
                        Some(format!("strut.bump_stop_damping_rebound_axle.{a}")),
                        PatchDest::Setup(s.to_owned()),
                    ),
                    (Some(x), _) => (x.values[0], x.clone(), false, None, PatchDest::Setup(s.to_owned())),
                    (None, _) => {
                        let src = axle_bump.as_ref().or(bump_hit.as_ref())?;
                        let dest = if axle_bump.is_some() {
                            PatchDest::Setup(s.to_owned())
                        } else {
                            PatchDest::Variant(s.to_owned())
                        };
                        (src.values[0], src.clone(), false, None, dest)
                    }
                };
                Some(ClaimVal {
                    surface: s,
                    core,
                    hit,
                    hole,
                    id,
                    dest,
                    paths: vec![format!("corners.{}.bump_stop_damping_rebound", WHEEL_CORE[w])],
                })
            })
            .collect();
        let id = format!("strut.bump_stop_damping_rebound.{}", WHEEL_CORE[w]);
        finish_plain(car, apply_plain(&id, vals, files, holes, report, &|core, _| core), &|c, base| {
            c.corners[w].bump_stop_damping_rebound = Some(base);
        });
    }
}

/// The fast rebound stage: NGP states one damping and threshold per axle (in its setup), so the axle figure
/// fills both corners' own stages. The hole is the axle key's, carried by the left corner; at export the two
/// corners must still agree, or the claim fails rather than one corner silently writing the other's key.
fn claim_fast_rebound(files: &Files, car: &mut Car, holes: &mut [Vec<(scan::Span, String)>], report: &mut Report) {
    for a in 0..2 {
        let name = ["Front", "Rear"][a];
        for (field, key) in [
            ("fast_rebound_damping", format!("HighSpeedDampingRebound{name}_NGP")),
            ("fast_rebound_threshold", format!("HighSpeedBreakRebound{name}_NGP")),
        ] {
            let id = format!("strut.{field}_axle.{a}");
            let vals: Vec<ClaimVal> = SURFACES
                .iter()
                .filter_map(|&s| {
                    let hit = hit_at(files, &site(slots::Role::Setup, &["CarSetup", "Drive"], &key), s)?;
                    Some(ClaimVal {
                        surface: s,
                        core: hit.values[0],
                        hit,
                        hole: true,
                        id: Some(id.clone()),
                        dest: PatchDest::Setup(s.to_owned()),
                        paths: vec![
                            format!("corners.{}.{}", WHEEL_CORE[2 * a], field),
                            format!("corners.{}.{}", WHEEL_CORE[2 * a + 1], field),
                        ],
                    })
                })
                .collect();
            finish_plain(car, apply_plain(&id, vals, files, holes, report, &|core, _| core), &|c, base| {
                for w in 2 * a..2 * a + 2 {
                    match field {
                        "fast_rebound_damping" => c.corners[w].fast_rebound_damping = Some(base),
                        _ => c.corners[w].fast_rebound_threshold = Some(base),
                    }
                }
            });
        }
    }
}

/// The diffs' maximum torques and lock maps, per surface. The maximum torque is the mapped diff's
/// scale torque (its lock fraction times it), any other kind's preload. The pedal maps' knot 0 is the
/// lock-power/coast keys the generic slots already claim; the maps are claimed whole per surface here, and
/// a surface differing from the base curve becomes that surface's default-setup patch.
fn claim_diff_torques_maps(files: &Files, car: &mut Car, holes: &mut [Vec<(scan::Span, String)>], report: &mut Report) {
    let vcu = ["CarSetup", "VehicleControlUnit"];
    for (g, name) in ["Center", "Front", "Rear"].into_iter().enumerate() {
        let mapped = car.driveline.diffs.get(g).kind == Some(DiffKind::Mapped);
        let vals: Vec<ClaimVal> = SURFACES
            .iter()
            .filter_map(|&s| {
                let hit = hit_at(
                    files,
                    &site(slots::Role::Setup, &["CarSetup", "Drive"], &format!("{name}DiffMaxTorque")),
                    s,
                )?;
                Some(ClaimVal {
                    surface: s,
                    core: hit.values[0],
                    hit,
                    hole: true,
                    id: None,
                    dest: PatchDest::Setup(s.to_owned()),
                    paths: vec![format!(
                        "driveline.diffs.{}.{}",
                        ["centre", "front", "rear"][g],
                        if mapped { "scale_torque" } else { "preload_torque" }
                    )],
                })
            })
            .collect();
        let id = format!("diff.max_torque.{g}");
        finish_plain(car, apply_plain(&id, vals, files, holes, report, &|core, _| core), &|c, base| {
            let d = c.driveline.diffs.get_mut(g);
            if mapped {
                d.scale_torque = Some(base);
            } else {
                d.preload_torque = Some(base);
            }
        });
        // The pedal maps (11 knots evenly over 0..1).
        for (which, key_head) in [(0usize, "DiffThrottle"), (1usize, "DiffBrake")] {
            let mut per_surface: Vec<(&'static str, Curve, Vec<Hit>)> = Vec::new();
            for &s in &SURFACES {
                let mut hits = Vec::new();
                let mut points = Vec::new();
                let mut complete = true;
                for k in 0..11usize {
                    match hit_at(files, &site(slots::Role::Setup, &vcu, &format!("{name}{key_head}_{k:02}")), s) {
                        Some(h) => {
                            points.push([k as f64 / 10.0, h.values[0]]);
                            hits.push(h);
                        }
                        None => {
                            complete = false;
                            break;
                        }
                    }
                }
                if complete {
                    let (input, _) =
                        if which == 0 { ("throttle pedal", "dimensionless") } else { ("brake pedal", "dimensionless") };
                    per_surface.push((
                        s,
                        Curve { x: Axis::new(input, "dimensionless"), y: Axis::new("lock", "dimensionless"), points },
                        hits,
                    ));
                }
            }
            if per_surface.is_empty() {
                continue;
            }
            let base_curve = per_surface[0].1.clone();
            let head = if which == 0 { "diff.lock_throttle" } else { "diff.lock_brake" };
            let mut ok = true;
            'check: for (_s, curve, hits) in &per_surface {
                for (k, hit) in hits.iter().enumerate().skip(1) {
                    let text = format_value(curve.points[k][1]);
                    if !same_reading(&[text], &hit.tokens) {
                        report
                            .unclaimed
                            .push((format!("{head}.{g}"), format!("{} does not read back", files.names[hit.file])));
                        ok = false;
                        break 'check;
                    }
                }
            }
            if !ok {
                continue;
            }
            for (_, _, hits) in &per_surface {
                for (k, hit) in hits.iter().enumerate().skip(1) {
                    put_hole(files, holes, hit, &format!("{head}.{g}.{k:02}"));
                }
            }
            {
                let d = car.driveline.diffs.get_mut(g);
                if which == 0 {
                    d.lock_throttle = Some(base_curve.clone());
                } else {
                    d.lock_brake = Some(base_curve.clone());
                }
            }
            let curve_path = format!(
                "driveline.diffs.{}.{}",
                ["centre", "front", "rear"][g],
                if which == 0 { "lock_throttle" } else { "lock_brake" }
            );
            for (s, curve, _) in &per_surface[1..] {
                if curve.points != base_curve.points {
                    insert_patch(
                        car,
                        &PatchDest::Setup(s.to_string()),
                        &curve_path,
                        serde_json::to_value(curve).expect("a curve is plain data"),
                    );
                }
            }
        }
        // The speed map (a knot at each velocity key).
        let mut per_surface: Vec<(&'static str, Curve, Vec<Hit>, Vec<Hit>)> = Vec::new();
        for &s in &SURFACES {
            let mut vels = Vec::new();
            let mut facts = Vec::new();
            let mut points = Vec::new();
            let mut complete = true;
            for k in 0..11usize {
                let v = hit_at(files, &site(slots::Role::Setup, &vcu, &format!("{name}SpeedMapVelocity_{k:02}")), s);
                let f = hit_at(files, &site(slots::Role::Setup, &vcu, &format!("{name}SpeedMapFactor_{k:02}")), s);
                match (v, f) {
                    (Some(v), Some(f)) => {
                        points.push([v.values[0], f.values[0]]);
                        vels.push(v);
                        facts.push(f);
                    }
                    _ => {
                        complete = false;
                        break;
                    }
                }
            }
            if complete {
                per_surface.push((
                    s,
                    Curve { x: Axis::new("forward speed", "m/s"), y: Axis::new("lock", "dimensionless"), points },
                    vels,
                    facts,
                ));
            }
        }
        if !per_surface.is_empty() {
            let base_curve = per_surface[0].1.clone();
            let mut ok = true;
            'check: for (_s, curve, vels, facts) in &per_surface {
                for k in 0..11usize {
                    for (text, hit) in
                        [(format_value(curve.points[k][0]), &vels[k]), (format_value(curve.points[k][1]), &facts[k])]
                    {
                        if !same_reading(&[text], &hit.tokens) {
                            report.unclaimed.push((
                                format!("diff.lock_speed.{g}"),
                                format!("{} does not read back", files.names[hit.file]),
                            ));
                            ok = false;
                            break 'check;
                        }
                    }
                }
            }
            if ok {
                for (_, _, vels, facts) in &per_surface {
                    for k in 0..11usize {
                        put_hole(files, holes, &vels[k], &format!("diff.lock_speed_vel.{g}.{k:02}"));
                        put_hole(files, holes, &facts[k], &format!("diff.lock_speed_factor.{g}.{k:02}"));
                    }
                }
                car.driveline.diffs.get_mut(g).lock_speed = Some(base_curve.clone());
                let curve_path = format!("driveline.diffs.{}.lock_speed", ["centre", "front", "rear"][g]);
                for (s, curve, _, _) in &per_surface[1..] {
                    if curve.points != base_curve.points {
                        insert_patch(
                            car,
                            &PatchDest::Setup(s.to_string()),
                            &curve_path,
                            serde_json::to_value(curve).expect("a curve is plain data"),
                        );
                    }
                }
            }
        }
    }
}

/// A number a namespace file states verbatim (no hole): the geometry constants the strut conversions need.
fn ns_number(car: &Car, filename: &str, under: &[&str], key: &str) -> Option<f64> {
    let ns = car.namespaces.get(NAMESPACE)?;
    let f = ns.files.iter().find(|f| f.name.eq_ignore_ascii_case(filename))?;
    let text = f.lines.join("\n");
    let entries = scan::entries(&text).ok()?;
    let e = entries.iter().find(|e| e.key == key && e.under(under))?;
    e.texts(&text).first()?.parse().ok()
}

/// The core figure a claimed-in-`crate` hole is filled from, by its id (see the claim functions): the strut
/// terms' inverse conversions (with the namespace's constants), the bump stops' effective figures, the diffs'
/// torques and lock knots. `Ok(None)` when `id` is not one of those holes.
fn custom_value(car: &Car, id: &str, surface: Option<&str>) -> Result<Option<f64>, String> {
    let wheel = |name: &str| WHEEL_CORE.iter().position(|w| *w == name);
    let err = |what: &str| -> String { format!("hole {id}: {what}") };
    if let Some(name) = id.strip_prefix("strut.spring_free_length.") {
        let w = wheel(name).ok_or_else(|| err("no such wheel"))?;
        let s = surface.ok_or_else(|| err("no surface"))?;
        let free = car.corners[w]
            .spring_free_strut_length
            .ok_or_else(|| err(&format!("the core has no corners.{name}.spring_free_strut_length")))?;
        let block = WHEEL_BLOCK[w];
        let dim = ns_number(car, &format!("{s}.lsp"), &[&format!("CAR_WHEEL_{block}")], "StrutDimZ")
            .ok_or_else(|| err("the namespace has no StrutDimZ for this wheel"))?;
        let platform = car.suspension[w]
            .platform_height
            .ok_or_else(|| err(&format!("the core has no suspension.{name}.platform_height")))?;
        let hmin = ns_number(
            car,
            &format!("setups/d_{s}.lsp"),
            &["CarSetup", &format!("SpringDamper{block}")],
            "HelperSpringMinLength",
        )
        .ok_or_else(|| err("the namespace has no HelperSpringMinLength for this wheel"))?;
        return Ok(Some(free - dim - platform - hmin));
    }
    if let Some(name) = id.strip_prefix("strut.helper_span.") {
        let w = wheel(name).ok_or_else(|| err("no such wheel"))?;
        let s = surface.ok_or_else(|| err("no surface"))?;
        let span = car.corners[w]
            .helper_spring_span
            .ok_or_else(|| err(&format!("the core has no corners.{name}.helper_spring_span")))?;
        let block = WHEEL_BLOCK[w];
        let hmin = ns_number(
            car,
            &format!("setups/d_{s}.lsp"),
            &["CarSetup", &format!("SpringDamper{block}")],
            "HelperSpringMinLength",
        )
        .ok_or_else(|| err("the namespace has no HelperSpringMinLength for this wheel"))?;
        return Ok(Some(hmin + span));
    }
    for (head, field) in
        [("strut.bump_stop_length.", "bump_stop_length"), ("strut.droop_stop_length.", "droop_stop_length")]
    {
        if let Some(name) = id.strip_prefix(head) {
            let w = wheel(name).ok_or_else(|| err("no such wheel"))?;
            let s = surface.ok_or_else(|| err("no surface"))?;
            let corner = &car.corners[w];
            let len = match field {
                "bump_stop_length" => corner.bump_stop_length,
                _ => corner.droop_stop_length,
            }
            .ok_or_else(|| err(&format!("the core has no corners.{name}.{field}")))?;
            let block = WHEEL_BLOCK[w];
            let dim = ns_number(car, &format!("{s}.lsp"), &[&format!("CAR_WHEEL_{block}")], "StrutDimZ")
                .ok_or_else(|| err("the namespace has no StrutDimZ for this wheel"))?;
            return Ok(Some(len - dim));
        }
    }
    if let Some(rest) = id
        .strip_prefix("strut.fast_rebound_damping_axle.")
        .or_else(|| id.strip_prefix("strut.fast_rebound_threshold_axle."))
    {
        let a: usize = rest.parse().map_err(|_| err("no such axle"))?;
        let threshold = id.contains("threshold");
        let get = |c: &Corner| {
            if threshold {
                c.fast_rebound_threshold
            } else {
                c.fast_rebound_damping
            }
        };
        let (l, r) = (get(&car.corners[2 * a]), get(&car.corners[2 * a + 1]));
        if l != r {
            return Err(err("the axle's two corners disagree on this figure"));
        }
        let field = if threshold { "fast_rebound_threshold" } else { "fast_rebound_damping" };
        return Ok(Some(l.ok_or_else(|| err(&format!("the core has no corners.{}.{field}", WHEEL_CORE[2 * a])))?));
    }
    for (head, axle) in [
        ("strut.bump_stop_rate_axle.", false),
        ("strut.bump_stop_damping_axle.", false),
        ("strut.bump_stop_damping_rebound_axle.", false),
        ("strut.bump_stop_rate.", true),
        ("strut.bump_stop_damping_rebound.", true),
        ("strut.bump_stop_damping.", true),
    ] {
        if let Some(rest) = id.strip_prefix(head) {
            let _s = surface.ok_or_else(|| err("no surface"))?;
            let w = if axle {
                wheel(rest).ok_or_else(|| err("no such wheel"))?
            } else {
                let a: usize = rest.parse().map_err(|_| err("no such axle"))?;
                2 * a
            };
            let corner = &car.corners[w];
            let v = match head {
                h if h.contains("rate") => corner.bump_stop_rate,
                h if h.contains("rebound") => corner.bump_stop_damping_rebound,
                _ => corner.bump_stop_damping,
            };
            let field = match head {
                h if h.contains("rate") => "bump_stop_rate",
                h if h.contains("rebound") => "bump_stop_damping_rebound",
                _ => "bump_stop_damping",
            };
            return Ok(Some(v.ok_or_else(|| err(&format!("the core has no corners.{}.{field}", WHEEL_CORE[w])))?));
        }
    }
    if let Some(rest) = id.strip_prefix("diff.max_torque.") {
        let g: usize = rest.parse().map_err(|_| err("no such diff"))?;
        let _s = surface.ok_or_else(|| err("no surface"))?;
        let d = car.driveline.diffs.get(g);
        let (v, field) = if d.kind == Some(DiffKind::Mapped) {
            (d.scale_torque, "scale_torque")
        } else {
            (d.preload_torque, "preload_torque")
        };
        let name = ["centre", "front", "rear"][g];
        return Ok(Some(v.ok_or_else(|| err(&format!("the core has no driveline.diffs.{name}.{field}")))?));
    }
    for (head, which) in [("diff.lock_throttle.", 0usize), ("diff.lock_brake.", 1usize)] {
        if let Some(rest) = id.strip_prefix(head) {
            let (g, k) = parse_gk(rest).ok_or_else(|| err("no such knot"))?;
            let _s = surface.ok_or_else(|| err("no surface"))?;
            let d = car.driveline.diffs.get(g);
            let curve = (if which == 0 { &d.lock_throttle } else { &d.lock_brake }).as_ref();
            let name = ["centre", "front", "rear"][g];
            let field = if which == 0 { "lock_throttle" } else { "lock_brake" };
            let curve = curve.ok_or_else(|| err(&format!("the core has no driveline.diffs.{name}.{field}")))?;
            return Ok(Some(curve.points.get(k).ok_or_else(|| err("no such knot"))?[1]));
        }
    }
    if let Some(rest) = id.strip_prefix("diff.lock_speed_vel.") {
        let (g, k) = parse_gk(rest).ok_or_else(|| err("no such knot"))?;
        let _s = surface.ok_or_else(|| err("no surface"))?;
        let curve = car.driveline.diffs.get(g).lock_speed.as_ref();
        let name = ["centre", "front", "rear"][g];
        let curve = curve.ok_or_else(|| err(&format!("the core has no driveline.diffs.{name}.lock_speed")))?;
        return Ok(Some(curve.points.get(k).ok_or_else(|| err("no such knot"))?[0]));
    }
    if let Some(rest) = id.strip_prefix("diff.lock_speed_factor.") {
        let (g, k) = parse_gk(rest).ok_or_else(|| err("no such knot"))?;
        let _s = surface.ok_or_else(|| err("no surface"))?;
        let curve = car.driveline.diffs.get(g).lock_speed.as_ref();
        let name = ["centre", "front", "rear"][g];
        let curve = curve.ok_or_else(|| err(&format!("the core has no driveline.diffs.{name}.lock_speed")))?;
        return Ok(Some(curve.points.get(k).ok_or_else(|| err("no such knot"))?[1]));
    }
    Ok(None)
}

fn parse_gk(rest: &str) -> Option<(usize, usize)> {
    let (g, k) = rest.split_once('.')?;
    Some((g.parse().ok()?, k.parse().ok()?))
}

fn fill_atoms(
    car: &Car,
    slots: &BTreeMap<String, Slot>,
    id: &str,
    surface: Option<&str>,
) -> Result<Vec<String>, String> {
    let (id, ngp_lock) = id.strip_suffix(slots::NGP_LOCK).map_or((id, false), |id| (id, true));
    let written = |conv: Conv| if ngp_lock { conv.of_ngp_lock() } else { conv };
    if id.starts_with("torque.") {
        let curve = car.engine.torque.as_ref().ok_or("no torque curve")?;
        return Ok(vec![torque_text(curve, id).ok_or_else(|| format!("hole {id}"))?]);
    }
    if let Some(rest) = id.strip_prefix("setup:") {
        let (group_stem, part) = rest.rsplit_once('.').ok_or_else(|| format!("hole {id}"))?;
        let (group, stem) = group_stem.split_once('.').ok_or_else(|| format!("hole {id}"))?;
        let (field, conv) = slots::param_field(group, stem, &diff_kinds(car));
        let param = car.setup.get(&field).ok_or_else(|| format!("hole {id}: the core has no {field}"))?;
        let value = match part {
            "min" => param.min,
            "max" => param.max,
            _ => param.step,
        };
        let val = value.map(Val::N).ok_or_else(|| format!("hole {id}: no value on {surface:?}"))?;
        return Ok(site_text(written(conv), &val));
    }
    if let Some(v) = custom_value(car, id, surface)? {
        return Ok(vec![format_value(v)]);
    }
    let slot = slots.get(id).ok_or_else(|| format!("no field for hole {id}"))?;
    let val = slot.bind.get(car).ok_or_else(|| format!("hole {id}: the core has no {}", slot.bind.field()))?;
    Ok(site_text(written(slot.conv), &val))
}

fn fill(car: &Car, slots: &BTreeMap<String, Slot>, id: &str, surface: Option<&str>) -> Result<String, String> {
    Ok(fill_atoms(car, slots, id, surface)?.join(" "))
}

/// The surfaces a pack carries its own files for.
pub const SURFACES: [&str; 3] = ["tarmac", "gravel", "snow"];

/// The car as one of its files reads it: resolved with that file's variant and setup (a surface file and
/// its options file under the surface's variant, a setup file under its `default-<surface>` setup, the
/// common file under neither; a file outside the pack's roles under neither).
fn resolved_for(car: &Car, filename: &str) -> Result<Car, String> {
    let Some((role, surface)) = file_role(filename) else { return Ok(car.clone()) };
    let variant = car.variant_for(surface.unwrap_or("")).map(str::to_owned);
    let setup = match role {
        Role::Setup => surface.and_then(|s| {
            let name = format!("default-{s}");
            car.setups.contains_key(&name).then_some(name)
        }),
        _ => None,
    };
    car.resolve(variant.as_deref(), setup.as_deref())
}

/// The parsed trees the car init consumes for `surface`: `common.lsp`, `<surface>.lsp`, `r_<surface>.lsp` and
/// `setups/d_<surface>.lsp` (the boot's `car_files` in `rbr-standalone`), keyed by that name, lowercased. The
/// namespace's files are parsed once (they are stored as text lines, with a `{{field}}` hole where the core owns
/// a value) and each hole atom is replaced by the number atoms the core field gives through its slot's inverse
/// conversion — the same `slots` table `import` and `export` use, so a key's meaning and conversion are defined
/// once. Nothing unclaimed is touched: it stays exactly as the namespace parses. No text is rendered for the
/// init; the boot's loader takes these trees as it takes a pack's parsed files, for a car that has no pack.
pub fn init_nodes(car: &Car, surface: &str) -> Result<BTreeMap<String, Vec<rbr_formats::lsp::Node>>, String> {
    use rbr_formats::lsp::Node;
    if !SURFACES.contains(&surface) {
        return Err(format!("surface {surface}: tarmac, gravel or snow"));
    }
    let ngp = ngp_meaning(car)?;
    let car = &ngp;
    let ns = car.namespaces.get(NAMESPACE).ok_or("the car has no ngp namespace")?;
    let slots: BTreeMap<String, Slot> = slots::slots().into_iter().map(|s| (s.id.clone(), s)).collect();
    fn substituted(
        items: Vec<Node>,
        car: &Car,
        slots: &BTreeMap<String, Slot>,
        surface: Option<&str>,
        file: &str,
    ) -> Result<Vec<Node>, String> {
        let mut out = Vec::new();
        for item in items {
            match item {
                Node::Atom(ref a) if a.len() > 4 && a.starts_with("{{") && a.ends_with("}}") => {
                    let atoms =
                        fill_atoms(car, slots, &a[2..a.len() - 2], surface).map_err(|e| format!("{file}: {e}"))?;
                    out.extend(atoms.into_iter().map(Node::Atom));
                }
                Node::List(inner) => out.push(Node::List(substituted(inner, car, slots, surface, file)?)),
                other => out.push(other),
            }
        }
        Ok(out)
    }
    let names = [
        "common.lsp".to_owned(),
        format!("{surface}.lsp"),
        format!("r_{surface}.lsp"),
        format!("setups/d_{surface}.lsp"),
    ];
    let mut out = BTreeMap::new();
    for name in &names {
        let f = ns
            .files
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| format!("the ngp namespace has no {name} (the init needs it for {surface})"))?;
        let file_surface = file_role(&f.name).and_then(|r| r.1);
        let text = f.lines.join("\n");
        let tree = rbr_formats::lsp::parse(&text).map_err(|e| format!("{}: {e}", f.name))?;
        let resolved = resolved_for(car, &f.name)?;
        out.insert(name.clone(), substituted(tree, &resolved, &slots, file_surface, &f.name)?);
    }
    Ok(out)
}

/// The number the car's `ngp` namespace holds for `key` (a key kept verbatim: `ForceFeedbackSensitivity_NGP`), if any.
pub fn key_value(car: &Car, key: &str) -> Option<f64> {
    let files = &car.namespaces.get(NAMESPACE)?.files;
    files.iter().flat_map(|f| &f.lines).find_map(|line| {
        let mut words = line.split_whitespace();
        (words.next() == Some(key)).then(|| words.next()?.parse().ok()).flatten()
    })
}

/// A car from its JSON, any version. A version 4 or older car with an `ngp` namespace holds its strut rates in the
/// old meaning (`rbr_car_spec::car::VERSION_5`); its pack (the namespace's text with the core's values, written as
/// it stands) gives the exact factors, so it is converted in place: a rate from AC (provenance `ac`, the wheel's rate
/// that `fill` wrote verbatim) becomes the strut's element rate (times the ratio squared, as `fill` now gives), any
/// other an NGP figure (times the factor, as the import now gives). The derived views the old version lacked (the
/// knuckle points, the ratio at the wheel centre, and the hub offset, which the old namespace keeps as its own
/// text) come from the pack's import. Every other car reads as [`Car::from_json`] reads it. A double wishbone axle filled
/// before its hardpoints were placed in the car's frame gets them placed ([`geometry::place_hardpoints`]), and a garage range
/// kept in NGP's name whose value has a core field since is that field's ([`rename_ranges`]).
pub fn upgrade(text: &str) -> Result<Car, String> {
    let (mut car, ngp_rates) = Car::from_json_keeping_strut_rates(text)?;
    rename_ranges(&mut car);
    if ngp_rates {
        convert_old_rates(&mut car)?;
    }
    geometry::place_hardpoints(&mut car)?;
    Ok(car)
}

/// The garage ranges a car keeps in NGP's names (`ngp:TyreOptionsLF.Pressure`) for a value that got its core field after
/// the car was written, under that field, where the pack's holes and the setup page look for them. The figures stay: a
/// range is stored in the unit its key converts to, with a field or without. A range the field already has wins.
fn rename_ranges(car: &mut Car) {
    let kinds = diff_kinds(car);
    let renamed = |name: &str| {
        let (group, stem) = name.strip_prefix("ngp:")?.split_once('.')?;
        Some(slots::param_field(group, stem, &kinds).0).filter(|field| field != name)
    };
    for (name, range) in std::mem::take(&mut car.setup) {
        match renamed(&name) {
            Some(field) => drop(car.setup.entry(field).or_insert(range)),
            None => drop(car.setup.insert(name, range)),
        }
    }
    for variant in car.variants.values_mut() {
        for (path, value) in std::mem::take(&mut variant.patch) {
            let field = path
                .strip_prefix("setup.")
                .and_then(|p| p.rsplit_once('.'))
                .and_then(|(name, part)| Some(format!("setup.{}.{part}", renamed(name)?)));
            match field {
                Some(field) => drop(variant.patch.entry(field).or_insert(value)),
                None => drop(variant.patch.insert(path, value)),
            }
        }
    }
}

/// [`upgrade`]'s conversion of a version 4 or older car's strut rates.
fn convert_old_rates(car: &mut Car) -> Result<(), String> {
    let pack = export_as_is(car)?;
    let fresh = import(&car.name, &pack)?.car;
    // AC states a corner's figures per axle (`fill` marks them, not always on both corners): a figure is AC's where
    // either corner of its axle has it from AC.
    let from_ac = |field: &str| {
        let partner = ["LF", "RF", "LR", "RR"].iter().position(|w| field.contains(&format!(".{w}."))).map(|w| {
            let other = ["LF", "RF", "LR", "RR"][w ^ 1];
            field.replacen(&format!(".{}.", ["LF", "RF", "LR", "RR"][w]), &format!(".{other}."), 1)
        });
        std::iter::once(field.to_owned()).chain(partner).any(|f| car.provenance.get(&f) == Some(&Source::Ac))
    };
    let ac: Vec<String> = strut_rates::FIELDS.iter().map(|f| f.to_string()).filter(|f| from_ac(f)).collect();
    strut_rates::convert_fields(car, &strut_rates::factors(&pack), true, &|f| !ac.iter().any(|a| a == f))?;
    strut_rates::wheel_rates_on_the_strut(car, &pack, &|f| ac.iter().any(|a| a == f))?;
    for (t, f) in car.tyres.iter_mut().zip(&fresh.tyres) {
        t.hub_offset = t.hub_offset.or(f.hub_offset);
    }
    for (s, f) in car.suspension.iter_mut().zip(&fresh.suspension) {
        s.at_init = f.at_init.clone();
        s.motion_ratio_at_init = f.motion_ratio_at_init;
    }
    for name in ["LF", "RF", "LR", "RR"] {
        for field in ["at_init", "motion_ratio_at_init"] {
            let key = format!("suspension.{name}.{field}");
            if let Some(source) = fresh.provenance.get(&key) {
                car.provenance.insert(key, source.clone());
            }
        }
    }
    Ok(())
}

/// [`upgrade`] from a file.
pub fn read_car(path: &Path) -> Result<Car, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    upgrade(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The car with what its rear axle has and NGP's wheels, each on its own spring, have not, written as the roll bar NGP's
/// pack has, added to a separate bar's rate; the core itself keeps them apart. `MR` is the spec's motion ratio at init.
/// - A twist beam: its torsional stiffness at the wheels, `K_t / track^2 x MR^2` as the physical car reads it
///   (`rerbr-car-physics`' `build.rs`).
/// - A live axle's springs: closer together than the wheels they hold less against roll than as much spring at the wheels,
///   so the bar is less by `k (1 - (spring base / track)^2) / 2`, and may come out under 0.
pub fn beam_as_bar(car: &Car) -> Car {
    use rbr_car_spec::parts::SuspensionKind::{LiveAxle, TwistBeam};
    let mut out = car.clone();
    for a in 0..2 {
        let g = &car.axle_geometry[a];
        let of_both = |values: [Option<f64>; 2]| {
            let known: Vec<f64> = values.into_iter().flatten().collect();
            (!known.is_empty()).then(|| known.iter().sum::<f64>() / known.len() as f64)
        };
        let bar = match (g.kind, g.beam_torsional_stiffness, g.spring_base, g.track) {
            (Some(TwistBeam), Some(k), _, Some(track)) => {
                let mr = of_both([2 * a, 2 * a + 1].map(|i| car.suspension[i].motion_ratio_at_init)).unwrap_or(1.0);
                k / (track * track) * mr * mr
            }
            (Some(LiveAxle), _, Some(base), Some(track)) => {
                let Some(k) = of_both([2 * a, 2 * a + 1].map(|i| car.corners[i].spring_rate)) else { continue };
                -0.5 * k * (1.0 - (base / track).powi(2))
            }
            _ => continue,
        };
        out.axles[a].anti_roll_bar = Some(car.axles[a].anti_roll_bar.unwrap_or(0.0) + bar);
    }
    out
}

/// The car with its strut rates in NGP's meaning (see [`strut_rates`]): the factors come from the geometry the
/// car's own pack has, which the rates do not change, so a first fill of the holes gives them.
pub fn ngp_meaning(car: &Car) -> Result<Car, String> {
    let car = &beam_as_bar(car);
    let factors = strut_rates::factors(&export_as_is(car)?);
    let mut out = car.clone();
    strut_rates::convert(&mut out, &factors, false)?;
    Ok(out)
}

/// The car's `ngp` namespace with every hole filled from the core and left as plain text: a pack the core no longer
/// drives. For a car whose core is not the pack's (a twist-beam rear, a frame of its own) with the pack filled from it
/// once (`ngp-car fill --keep-core`).
pub fn frozen_namespace(car: &Car) -> Result<rbr_car_spec::car::Namespace, String> {
    let ns = car.namespaces.get(NAMESPACE).ok_or("the car has no ngp namespace")?;
    let files = export(car)?;
    let mut out = ns.clone();
    for (file, pack) in out.files.iter_mut().zip(&files) {
        let text = if file.encoding.as_deref() == Some("latin1") {
            pack.bytes.iter().map(|&b| b as char).collect::<String>()
        } else {
            String::from_utf8(pack.bytes.clone()).map_err(|e| format!("{}: {e}", file.name))?
        };
        file.lines = text.split('\n').map(str::to_owned).collect();
    }
    Ok(out)
}

/// `source` filled from the installed packs `peers` and kept exactly as it is: its own core with the `ngp` namespace
/// the fill made, every hole filled from the core and left as plain text ([`frozen_namespace`]). What `ngp-car fill
/// --keep-core` does, for a core the pack's holes cannot read. The fill's report goes with it.
pub fn fill_keeping_core(source: &Car, peers: &[fill::Peer]) -> Result<(Car, fill::FillReport), String> {
    let mut filled = source.clone();
    let report = fill::fill_ngp(&mut filled, peers)?;
    let frozen = frozen_namespace(&filled)?;
    let mut kept = source.clone();
    kept.namespaces.insert(NAMESPACE.to_owned(), frozen);
    Ok((kept, report))
}

/// The pack's files from a car: the `ngp` namespace's text with each hole filled from the core.
pub fn export(car: &Car) -> Result<Vec<PackFile>, String> {
    export_as_is(&ngp_meaning(car)?)
}

/// [`export`] with the core's figures written as they stand (no strut-rate conversion).
fn export_as_is(car: &Car) -> Result<Vec<PackFile>, String> {
    let ns = car.namespaces.get(NAMESPACE).ok_or("the car has no ngp namespace")?;
    let slots: BTreeMap<String, Slot> = slots::slots().into_iter().map(|s| (s.id.clone(), s)).collect();
    let mut out = Vec::new();
    for f in &ns.files {
        let surface = file_role(&f.name).and_then(|r| r.1);
        let resolved = resolved_for(car, &f.name)?;
        let text = f.lines.join("\n");
        let mut done = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(a) = rest.find("{{") {
            let b = rest[a..].find("}}").ok_or_else(|| format!("{}: an unclosed hole", f.name))? + a;
            done.push_str(&rest[..a]);
            done.push_str(&fill(&resolved, &slots, &rest[a + 2..b], surface).map_err(|e| format!("{}: {e}", f.name))?);
            rest = &rest[b + 2..];
        }
        done.push_str(rest);
        out.push(PackFile { name: f.name.clone(), bytes: encode(&done, f.encoding.as_deref())? });
    }
    Ok(out)
}
