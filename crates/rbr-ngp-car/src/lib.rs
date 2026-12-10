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
pub mod provenance;
pub mod scan;
pub mod slots;
pub mod tree;

use rbr_car_spec::car::{Axis, Car, Curve, Layered, Namespace, NsFile, Source};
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
        let (field, conv) = slots::param_field(&group, &stem);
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
        let (field, conv) = slots::param_field(group, stem);
        let param = car.setup.get(&field).ok_or_else(|| format!("hole {id}: the core has no {field}"))?;
        let value = match part {
            "min" => &param.min,
            "max" => &param.max,
            _ => &param.step,
        };
        let val = Val::L(value.clone());
        return site_text(conv, &val, surface).ok_or_else(|| format!("hole {id}: no value on {surface:?}"));
    }
    let slot = slots.get(id).ok_or_else(|| format!("no field for hole {id}"))?;
    let val = slot.bind.get(car).ok_or_else(|| format!("hole {id}: the core has no value"))?;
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
