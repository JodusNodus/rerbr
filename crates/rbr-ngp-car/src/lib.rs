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
pub mod fill;
pub mod gears;
pub mod geometry;
pub mod linkage;
pub mod lsp_patch;
pub mod scan;
pub mod slots;
pub mod tree;

use rbr_car_spec::car::{Axis, Car, Corner, Curve, Layered, LayeredCurve, Namespace, NsFile, Source};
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
fn site_text(conv: Conv, val: &Val, surface: Option<&str>) -> Option<Vec<String>> {
    let core = match val {
        Val::N(x) => vec![*x],
        Val::V(v) => v.clone(),
        Val::L(l) => vec![surface.and_then(|s| l.on(s)).or(l.base)?],
    };
    Some(conv.inverse(&core).iter().map(|v| format_value(*v)).collect())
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

/// Claims a slot: its core value and the hits that carry it (with the surface override each one stands for).
/// A claimed slot: its core value, which hits carry it, and all its hits.
type Claim = (Val, Vec<usize>, Vec<Hit>);

fn claim(slot: &Slot, files: &Files) -> Result<Option<Claim>, String> {
    claim_sites(&slot.sites, slot.conv, slot.bind.layered(), files)
}

fn claim_sites(sites: &[slots::Site], conv: Conv, layered: bool, files: &Files) -> Result<Option<Claim>, String> {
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
    let mut overrides = BTreeMap::new();
    let mut claimed = Vec::new();
    for (i, h) in hits.iter().enumerate() {
        let v = core(h);
        if v == base {
            claimed.push(i);
        } else if layered {
            if let Some(s) = h.surface {
                if !overrides.contains_key(s) {
                    overrides.insert(s.to_owned(), v[0]);
                    claimed.push(i);
                }
            }
        }
    }
    let val = if layered {
        Val::L(Layered { base: Some(base[0]), overrides })
    } else if n == 3 {
        Val::V(base)
    } else {
        Val::N(base[0])
    };
    // The check that makes the claim safe: each claimed key, written back from the core, reads as it did.
    for &i in &claimed {
        let h = &hits[i];
        let text = site_text(conv, &val, h.surface).ok_or("no value on a surface")?;
        if !same_reading(&text, &h.tokens) {
            return Err(format!("{} does not read back ({:?} -> {:?})", files.names[h.file], h.tokens, text));
        }
    }
    Ok(Some((val, claimed, hits)))
}

/// Reads a pack's files into a car.
pub fn import(name: &str, pack: &[PackFile]) -> Result<Imported, String> {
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
    for slot in slots::slots() {
        // The top mounts are claimed in order, each after the one before it.
        if let slots::Bind::TopMount(w, k) = slot.bind {
            if car.suspension[w].top_mounts.len() != k {
                continue;
            }
        }
        match claim(&slot, &files) {
            Ok(None) => {}
            Ok(Some((val, claimed, hits))) => {
                slot.bind.set(&mut car, val);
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
    claim_params(&files, &mut car, &mut holes, &mut report);
    claim_strut_terms(&files, &mut car, &mut holes, &mut report);
    claim_bump_stops(&files, &mut car, &mut holes, &mut report);
    claim_fast_rebound(&files, &mut car, &mut holes, &mut report);
    claim_diff_torques_maps(&files, &mut car, &mut holes, &mut report);
    derive::fill(&files_view(&files), &mut car);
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
    Ok(Imported { car, report })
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
    let view = derive::View { names: &names, texts: &texts, entries: &entries };
    Ok((0..4).map(|w| derive::pose(&view, w, radius, travels[w])).collect())
}

fn files_view<'a>(f: &'a Files) -> derive::View<'a> {
    derive::View { names: &f.names, texts: &f.texts, entries: &f.entries }
}

/// The setup parameters: each `<name>Min`, `<name>Max` and `<name>Step` of an options file's group is the range of one
/// adjustable value (`setup`), named by the core field it adjusts or, where the core has none, `ngp:<group>.<name>`.
/// The diffs' kinds, for the conversions that read by kind.
fn diff_kinds(car: &Car) -> [Option<DiffKind>; 3] {
    [car.driveline.diffs.centre.kind, car.driveline.diffs.front.kind, car.driveline.diffs.rear.kind]
}

fn claim_params(files: &Files, car: &mut Car, holes: &mut [Vec<(scan::Span, String)>], report: &mut Report) {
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
        let (field, conv) = slots::param_field(&group, &stem, &diff_kinds(car));
        let id = format!("setup:{group}.{stem}.{part}");
        match claim_sites(&[site], conv, true, files) {
            Ok(Some((Val::L(l), claimed, hits))) => {
                let param = car.setup.entry(field).or_default();
                match part {
                    "min" => param.min = l,
                    "max" => param.max = l,
                    _ => param.step = l,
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
struct ClaimVal {
    surface: &'static str,
    core: f64,
    hit: Hit,
    hole: bool,
    /// This key's own hole id, where the same core field is carried by different keys on different surfaces.
    id: Option<String>,
}

/// Claims a layered value from per-surface figures (`ngp_of` its inverse conversion back to the key's number):
/// the first surface's figure is the base, a differing surface's an override. Every hole's key is checked to
/// read back as it did; a failure leaves the whole field in the namespace, as [`claim_sites`] does.
fn apply_layered(
    id: &str,
    vals: Vec<ClaimVal>,
    files: &Files,
    holes: &mut [Vec<(scan::Span, String)>],
    report: &mut Report,
    ngp_of: &dyn Fn(f64, &str) -> f64,
) -> Option<Layered> {
    let (first, rest) = vals.split_first()?;
    let mut overrides = BTreeMap::new();
    for v in rest {
        if v.core != first.core {
            overrides.insert(v.surface.to_owned(), v.core);
        }
    }
    let layered = Layered { base: Some(first.core), overrides };
    for v in &vals {
        if v.hole {
            let text = format_value(ngp_of(layered.on(v.surface)?, v.surface));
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
    Some(layered)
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
                Some(ClaimVal { surface: c.surface, core, hit, hole: true, id: None })
            })
            .collect();
        let id = format!("strut.spring_free_length.{core_w}");
        if let Some(l) = apply_layered(&id, vals, files, holes, report, &|core, s| {
            let c = at(s).unwrap();
            core - c.dim.unwrap() - c.platform.unwrap() - c.hmin.unwrap()
        }) {
            car.corners[w].spring_free_strut_length = l;
        }
        // The helper spring's span.
        let vals: Vec<ClaimVal> = ctx
            .iter()
            .filter_map(|c| {
                let hit = hit_at(
                    files,
                    &site(slots::Role::Setup, &["CarSetup", &setup_damper], "HelperSpringLength"),
                    c.surface,
                )?;
                Some(ClaimVal { surface: c.surface, core: hit.values[0] - c.hmin?, hit, hole: true, id: None })
            })
            .collect();
        let id = format!("strut.helper_span.{core_w}");
        if let Some(l) = apply_layered(&id, vals, files, holes, report, &|core, s| core + at(s).unwrap().hmin.unwrap())
        {
            car.corners[w].helper_spring_span = l;
        }
        // The bump and droop stops' strut lengths.
        for (key, id_head, set) in [
            ("InnerBumpRubberPos", "strut.bump_stop_length", 0usize),
            ("OuterBumpRubberPos", "strut.droop_stop_length", 1usize),
        ] {
            let vals: Vec<ClaimVal> = ctx
                .iter()
                .filter_map(|c| {
                    let hit = hit_at(files, &site(slots::Role::Surface, &[&block, "SpringDamper"], key), c.surface)?;
                    Some(ClaimVal { surface: c.surface, core: c.dim? + hit.values[0], hit, hole: true, id: None })
                })
                .collect();
            let id = format!("{id_head}.{core_w}");
            if let Some(l) =
                apply_layered(&id, vals, files, holes, report, &|core, s| core - at(s).unwrap().dim.unwrap())
            {
                if set == 0 {
                    car.corners[w].bump_stop_length = l;
                } else {
                    car.corners[w].droop_stop_length = l;
                }
            }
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
                    let (core, hit, hole, id) = match (&x, first) {
                        (Some(x), true) => (x.values[0], x.clone(), true, Some(format!("{axle_head}.{a}"))),
                        (Some(x), _) => (x.values[0], x.clone(), false, None),
                        (None, _) => {
                            let c = c?;
                            (c.values[0], c.clone(), true, Some(format!("{head}.{}", WHEEL_CORE[w])))
                        }
                    };
                    Some(ClaimVal { surface: s, core, hit, hole, id })
                })
                .collect();
            let id = format!("{head}.{}", WHEEL_CORE[w]);
            if let Some(l) = apply_layered(&id, vals, files, holes, report, &|core, _| core) {
                if kind == 0 {
                    car.corners[w].bump_stop_rate = l;
                } else {
                    car.corners[w].bump_stop_damping = l;
                }
            }
        }
        // Rebound damping: the axle rebound value where given, else the bump damping just claimed's source.
        let vals: Vec<ClaimVal> = SURFACES
            .iter()
            .filter_map(|&s| {
                let x = setup(&format!("BumpStopDampingRebound{axle_name}_NGP"), s);
                let bump_hit = corner("DampingBumpRubber", s);
                let axle_bump = setup(&format!("BumpStopDampingBump{axle_name}_NGP"), s);
                let (core, hit, hole, id) = match (&x, first) {
                    (Some(x), true) => {
                        (x.values[0], x.clone(), true, Some(format!("strut.bump_stop_damping_rebound_axle.{a}")))
                    }
                    (Some(x), _) => (x.values[0], x.clone(), false, None),
                    (None, _) => {
                        let src = axle_bump.as_ref().or(bump_hit.as_ref())?;
                        (src.values[0], src.clone(), false, None)
                    }
                };
                Some(ClaimVal { surface: s, core, hit, hole, id })
            })
            .collect();
        let id = format!("strut.bump_stop_damping_rebound.{}", WHEEL_CORE[w]);
        if let Some(l) = apply_layered(&id, vals, files, holes, report, &|core, _| core) {
            car.corners[w].bump_stop_damping_rebound = l;
        }
    }
}

/// The diffs' maximum torques and lock maps, layered by surface. The maximum torque is the mapped diff's
/// scale torque (its lock fraction times it), any other kind's preload. The pedal maps' knot 0 is the
/// lock-power/coast keys the generic slots already claim; the maps are claimed whole per surface here, and
/// a surface differing from the base curve becomes an override.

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
                    Some(ClaimVal { surface: s, core: hit.values[0], hit, hole: true, id: Some(id.clone()) })
                })
                .collect();
            if let Some(l) = apply_layered(&id, vals, files, holes, report, &|core, _| core) {
                for w in 2 * a..2 * a + 2 {
                    match field {
                        "fast_rebound_damping" => car.corners[w].fast_rebound_damping = l.clone(),
                        _ => car.corners[w].fast_rebound_threshold = l.clone(),
                    }
                }
            }
        }
    }
}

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
                Some(ClaimVal { surface: s, core: hit.values[0], hit, hole: true, id: None })
            })
            .collect();
        let id = format!("diff.max_torque.{g}");
        if let Some(l) = apply_layered(&id, vals, files, holes, report, &|core, _| core) {
            let d = car.driveline.diffs.get_mut(g);
            if mapped {
                d.scale_torque = l;
            } else {
                d.preload_torque = l;
            }
        }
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
            let (base_s, base_curve, _) = &per_surface[0];
            let mut layered = LayeredCurve { base: Some(base_curve.clone()), overrides: BTreeMap::new() };
            for (s, curve, _) in &per_surface[1..] {
                if curve.points != base_curve.points {
                    layered.overrides.insert(s.to_string(), curve.clone());
                }
            }
            let head = if which == 0 { "diff.lock_throttle" } else { "diff.lock_brake" };
            let mut ok = true;
            'check: for (s, _curve, hits) in &per_surface {
                let on = layered.on(s).expect("a claimed curve");
                for (k, hit) in hits.iter().enumerate().skip(1) {
                    let text = format_value(on.points[k][1]);
                    if !same_reading(&[text], &hit.tokens) {
                        report
                            .unclaimed
                            .push((format!("{head}.{g}"), format!("{} does not read back", files.names[hit.file])));
                        ok = false;
                        break 'check;
                    }
                }
                let _ = base_s;
            }
            if !ok {
                continue;
            }
            for (_, _, hits) in &per_surface {
                for (k, hit) in hits.iter().enumerate().skip(1) {
                    put_hole(files, holes, hit, &format!("{head}.{g}.{k:02}"));
                }
            }
            let d = car.driveline.diffs.get_mut(g);
            if which == 0 {
                d.lock_throttle = layered;
            } else {
                d.lock_brake = layered;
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
            let mut layered = LayeredCurve { base: Some(base_curve.clone()), overrides: BTreeMap::new() };
            for (s, curve, _, _) in &per_surface[1..] {
                if curve.points != base_curve.points {
                    layered.overrides.insert(s.to_string(), curve.clone());
                }
            }
            let mut ok = true;
            'check: for (s, _, vels, facts) in &per_surface {
                let on = layered.on(s).expect("a claimed curve");
                for k in 0..11usize {
                    for (text, hit) in
                        [(format_value(on.points[k][0]), &vels[k]), (format_value(on.points[k][1]), &facts[k])]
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
                car.driveline.diffs.get_mut(g).lock_speed = layered;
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
            .on(s)
            .ok_or_else(|| err(&format!("the core has no corners.{name}.spring_free_strut_length")))?;
        let block = WHEEL_BLOCK[w];
        let dim = ns_number(car, &format!("{s}.lsp"), &[&format!("CAR_WHEEL_{block}")], "StrutDimZ")
            .ok_or_else(|| err("the namespace has no StrutDimZ for this wheel"))?;
        let platform = car.suspension[w]
            .platform_height
            .on(s)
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
            .on(s)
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
                "bump_stop_length" => corner.bump_stop_length.on(s),
                _ => corner.droop_stop_length.on(s),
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
        let s = surface.ok_or_else(|| err("no surface"))?;
        let threshold = id.contains("threshold");
        let get = |c: &Corner| {
            if threshold {
                c.fast_rebound_threshold.on(s)
            } else {
                c.fast_rebound_damping.on(s)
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
            let s = surface.ok_or_else(|| err("no surface"))?;
            let w = if axle {
                wheel(rest).ok_or_else(|| err("no such wheel"))?
            } else {
                let a: usize = rest.parse().map_err(|_| err("no such axle"))?;
                2 * a
            };
            let corner = &car.corners[w];
            let v = match head {
                h if h.contains("rate") => corner.bump_stop_rate.on(s),
                h if h.contains("rebound") => corner.bump_stop_damping_rebound.on(s),
                _ => corner.bump_stop_damping.on(s),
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
        let s = surface.ok_or_else(|| err("no surface"))?;
        let d = car.driveline.diffs.get(g);
        let (v, field) = if d.kind == Some(DiffKind::Mapped) {
            (d.scale_torque.on(s), "scale_torque")
        } else {
            (d.preload_torque.on(s), "preload_torque")
        };
        let name = ["centre", "front", "rear"][g];
        return Ok(Some(v.ok_or_else(|| err(&format!("the core has no driveline.diffs.{name}.{field}")))?));
    }
    for (head, which) in [("diff.lock_throttle.", 0usize), ("diff.lock_brake.", 1usize)] {
        if let Some(rest) = id.strip_prefix(head) {
            let (g, k) = parse_gk(rest).ok_or_else(|| err("no such knot"))?;
            let s = surface.ok_or_else(|| err("no surface"))?;
            let d = car.driveline.diffs.get(g);
            let curve = (if which == 0 { &d.lock_throttle } else { &d.lock_brake }).on(s);
            let name = ["centre", "front", "rear"][g];
            let field = if which == 0 { "lock_throttle" } else { "lock_brake" };
            let curve = curve.ok_or_else(|| err(&format!("the core has no driveline.diffs.{name}.{field}")))?;
            return Ok(Some(curve.points.get(k).ok_or_else(|| err("no such knot"))?[1]));
        }
    }
    if let Some(rest) = id.strip_prefix("diff.lock_speed_vel.") {
        let (g, k) = parse_gk(rest).ok_or_else(|| err("no such knot"))?;
        let s = surface.ok_or_else(|| err("no surface"))?;
        let curve = car.driveline.diffs.get(g).lock_speed.on(s);
        let name = ["centre", "front", "rear"][g];
        let curve = curve.ok_or_else(|| err(&format!("the core has no driveline.diffs.{name}.lock_speed")))?;
        return Ok(Some(curve.points.get(k).ok_or_else(|| err("no such knot"))?[0]));
    }
    if let Some(rest) = id.strip_prefix("diff.lock_speed_factor.") {
        let (g, k) = parse_gk(rest).ok_or_else(|| err("no such knot"))?;
        let s = surface.ok_or_else(|| err("no surface"))?;
        let curve = car.driveline.diffs.get(g).lock_speed.on(s);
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
            "min" => &param.min,
            "max" => &param.max,
            _ => &param.step,
        };
        let val = Val::L(value.clone());
        return site_text(conv, &val, surface).ok_or_else(|| format!("hole {id}: no value on {surface:?}"));
    }
    if let Some(v) = custom_value(car, id, surface)? {
        return Ok(vec![format_value(v)]);
    }
    let slot = slots.get(id).ok_or_else(|| format!("no field for hole {id}"))?;
    let val = slot.bind.get(car).ok_or_else(|| format!("hole {id}: the core has no {}", slot.bind.field()))?;
    site_text(slot.conv, &val, surface).ok_or_else(|| format!("hole {id}: no value on {surface:?}"))
}

fn fill(car: &Car, slots: &BTreeMap<String, Slot>, id: &str, surface: Option<&str>) -> Result<String, String> {
    Ok(fill_atoms(car, slots, id, surface)?.join(" "))
}

/// The surfaces a pack carries its own files for.
pub const SURFACES: [&str; 3] = ["tarmac", "gravel", "snow"];

/// The parsed trees the car init consumes for `surface`: `common.lsp`, `<surface>.lsp`, `r_<surface>.lsp` and
/// `setups/d_<surface>.lsp` (the boot's `car_files` in `rbr-standalone`), keyed by that name, lowercased. The
/// namespace's files are parsed once (they are stored as text lines, with a `{{field}}` hole where the core owns
/// a value) and each hole atom is replaced by the number atoms the core field gives through its slot's inverse
/// conversion — the same `slots` table `import` and `export` use, so a key's meaning and conversion are defined
/// once. Nothing unclaimed is touched: it stays exactly as the namespace parses. No text is rendered for the
/// init; the boot's loader takes these trees as it took the pack's parsed files.
pub fn init_nodes(car: &Car, surface: &str) -> Result<BTreeMap<String, Vec<rbr_formats::lsp::Node>>, String> {
    use rbr_formats::lsp::Node;
    if !SURFACES.contains(&surface) {
        return Err(format!("surface {surface}: tarmac, gravel or snow"));
    }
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
        out.insert(name.clone(), substituted(tree, car, &slots, file_surface, &f.name)?);
    }
    Ok(out)
}

/// The pack's files from a car: the `ngp` namespace's text with each hole filled from the core.
pub fn export(car: &Car) -> Result<Vec<PackFile>, String> {
    let ns = car.namespaces.get(NAMESPACE).ok_or("the car has no ngp namespace")?;
    let slots: BTreeMap<String, Slot> = slots::slots().into_iter().map(|s| (s.id.clone(), s)).collect();
    let mut out = Vec::new();
    for f in &ns.files {
        let surface = file_role(&f.name).and_then(|r| r.1);
        let text = f.lines.join("\n");
        let mut done = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(a) = rest.find("{{") {
            let b = rest[a..].find("}}").ok_or_else(|| format!("{}: an unclosed hole", f.name))? + a;
            done.push_str(&rest[..a]);
            done.push_str(&fill(car, &slots, &rest[a + 2..b], surface).map_err(|e| format!("{}: {e}", f.name))?);
            rest = &rest[b + 2..];
        }
        done.push_str(rest);
        out.push(PackFile { name: f.name.clone(), bytes: encode(&done, f.encoding.as_deref())? });
    }
    Ok(out)
}
