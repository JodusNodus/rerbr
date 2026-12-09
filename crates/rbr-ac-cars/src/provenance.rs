//! Where each key of a converted pack got its value: written from an AC value, computed from AC values, or what the
//! installed NGP cars the baseline is made of supplied (whole from the nearest, their median, or identical in all).
use crate::synth::{identified, Chain, Sources};
use crate::tree::{Block, Item};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    /// A spec value, in NGP's unit.
    Spec,
    /// Computed from spec values alone (geometry, spring length, gear rows, torque shape, ...).
    Derived,
    /// From the reference pack: carried over, or computed with a value of the reference's (`Provenance::computed`).
    NgpConstant,
    /// The median-baseline path only: the nearest peer's, whole.
    Nearest,
    /// The median-baseline path only: the median of the peers'.
    Median,
    /// The median-baseline path only: identical in every peer that has the key.
    Common,
}

impl Source {
    pub const ALL: [Source; 6] =
        [Source::Spec, Source::Derived, Source::NgpConstant, Source::Nearest, Source::Median, Source::Common];

    pub fn name(self) -> &'static str {
        match self {
            Source::Spec => "spec",
            Source::Derived => "derived",
            Source::NgpConstant => "ngp-constant",
            Source::Nearest => "nearest",
            Source::Median => "median",
            Source::Common => "common",
        }
    }

    /// Whether the installed NGP cars decide the value.
    pub fn from_peers(self) -> bool {
        matches!(self, Source::NgpConstant | Source::Nearest | Source::Median)
    }
}

/// A key the conversion writes that is computed from AC values rather than an AC number in NGP's unit.
pub fn is_derived(key: &str) -> bool {
    const PREFIXES: [&str; 24] = [
        "BrakeRadiusEff",
        "BrakePlateArea",
        "BrakeVentArea",
        "vec",
        "Wishbone",
        "Strut",
        "SteeringRod",
        "SteeringSign",
        "SteeringRackRatio",
        "DriveAxle",
        "TopMount",
        "nTopMount",
        "WheelAxis",
        "SpringLength",
        "CarId",
        "Carcass",
        "SideWall",
        "TreadWidth",
        "Gear",
        "FinalDrive",
        "DropGear",
        "MaxBrakePressure",
        "MaxHandbrake",
        "CenterDiff",
    ];
    const EXACT: [&str; 6] = [
        "MaxTorque_NGP",
        "DragCoefficient",
        "FrontBrakePressureMax",
        "RearBrakePressureMax",
        "CylinderVolume_NGP",
        "EngineMass_NGP",
    ];
    (key.starts_with("Tq_") && !key.ends_with("_RPM_NGP"))
        || EXACT.contains(&key)
        || PREFIXES.iter().any(|p| key.starts_with(p))
}

/// One key of a pack and its source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provenance {
    pub file: String,
    /// The blocks' names from the file's root, then the key.
    pub path: String,
    pub source: Source,
    /// An `ngp-constant` key whose value the adapter computed from spec values and a value of the reference pack's
    /// (the brake pressures, a kept axle's spring length), not one carried over.
    pub computed: bool,
    /// The key's value as the pack holds it.
    pub value: String,
}

/// The writes `convert` made: file, the block path it was given, the key.
pub type Writes = Vec<(String, Vec<String>, String)>;

/// Whether `path` (the names `Edit` is given, wrappers skipped) ends at the block with `labels` (each block's
/// own names, root to leaf).
fn matches(path: &[String], labels: &Labels) -> bool {
    let (Some(last), Some(parent)) = (path.last(), labels.last()) else { return false };
    if !parent.contains(last) {
        return false;
    }
    let mut at = labels.len() - 1;
    for want in path[..path.len() - 1].iter().rev() {
        match labels[..at].iter().rposition(|l| l.contains(want)) {
            Some(i) => at = i,
            None => return false,
        }
    }
    true
}

struct Ctx<'a> {
    sources: Option<&'a BTreeMap<String, Sources>>,
    writes: HashMap<(String, String), Vec<Vec<String>>>,
    ref_writes: HashMap<(String, String), Vec<Vec<String>>>,
}

/// Each block's own names (the word before it and its quoted name), root to leaf.
type Labels = Vec<Vec<String>>;

fn walk(block: &Block, file: &str, chain: &mut Chain, labels: &mut Labels, ctx: &Ctx, out: &mut Vec<Provenance>) {
    for (id, item) in identified(block) {
        chain.push(id);
        match item {
            Item::Child(c) => {
                labels.push([c.via.clone(), c.name.clone()].into_iter().flatten().collect());
                walk(c, file, chain, labels, ctx, out);
                labels.pop();
            }
            Item::Entry { key, values } => {
                let wrote = |m: &HashMap<(String, String), Vec<Vec<String>>>| {
                    m.get(&(file.to_owned(), key.clone())).is_some_and(|paths| paths.iter().any(|p| matches(p, labels)))
                };
                let written = wrote(&ctx.writes);
                let computed = !written && wrote(&ctx.ref_writes);
                let source = match (written, is_derived(key)) {
                    (true, true) => Source::Derived,
                    (true, false) => Source::Spec,
                    _ if computed => Source::NgpConstant,
                    _ => match ctx.sources {
                        None => Source::NgpConstant,
                        Some(m) => m.get(file).and_then(|m| m.get(chain)).copied().unwrap_or(Source::Nearest),
                    },
                };
                let path: Vec<&str> = labels
                    .iter()
                    .map(|l| l.first().map_or("", String::as_str))
                    .chain(std::iter::once(key.as_str()))
                    .collect();
                out.push(Provenance {
                    file: file.to_owned(),
                    path: path.join("/"),
                    source,
                    computed,
                    value: values.join(" "),
                });
            }
        }
        chain.pop();
    }
}

/// The source of every entry of the pack's `files`: what the adapter wrote from the spec (`writes`) is `spec` or
/// `derived`, what it wrote with a reference value in the computation (`ref_writes`) and the rest is `ngp-constant`
/// (with `sources`, the median baseline's merge record, the rest is what that recorded).
pub fn classify(
    files: &BTreeMap<String, Vec<u8>>,
    sources: Option<&BTreeMap<String, Sources>>,
    writes: &Writes,
    ref_writes: &Writes,
) -> Result<Vec<Provenance>, String> {
    let by_key = |w: &Writes| {
        let mut m: HashMap<(String, String), Vec<Vec<String>>> = HashMap::new();
        for (file, path, key) in w {
            m.entry((file.clone(), key.clone())).or_default().push(path.clone());
        }
        m
    };
    let ctx = Ctx { sources, writes: by_key(writes), ref_writes: by_key(ref_writes) };
    let mut out = Vec::new();
    for (file, bytes) in files {
        let text = String::from_utf8_lossy(bytes).into_owned();
        let root = Block::parse(&text).map_err(|e| format!("{file}: {e}"))?;
        walk(&root, file, &mut Vec::new(), &mut Vec::new(), &ctx, &mut out);
    }
    Ok(out)
}

/// Keys per file and source.
pub fn counts(p: &[Provenance]) -> BTreeMap<String, [usize; 6]> {
    let mut m: BTreeMap<String, [usize; 6]> = BTreeMap::new();
    for e in p {
        let row = m.entry(e.file.clone()).or_default();
        row[Source::ALL.iter().position(|s| *s == e.source).unwrap()] += 1;
    }
    m
}

/// The counts as a table: a row per file, a column per source, and the total row.
pub fn table(p: &[Provenance]) -> String {
    let mut out = format!("{:24}", "file");
    for s in Source::ALL {
        out += &format!("{:>13}", s.name());
    }
    out += "\n";
    let mut total = [0usize; 6];
    for (file, row) in counts(p) {
        out += &format!("{file:24}");
        for (i, n) in row.iter().enumerate() {
            out += &format!("{n:>13}");
            total[i] += n;
        }
        out += "\n";
    }
    out += &format!("{:24}", "total");
    for n in total {
        out += &format!("{n:>13}");
    }
    out + "\n"
}

/// The keys the peers decided (`nearest` and `median`), one `file<TAB>source<TAB>path` line each.
pub fn peer_keys(p: &[Provenance]) -> String {
    p.iter()
        .filter(|e| e.source.from_peers())
        .map(|e| format!("{}\t{}\t{}\n", e.file, e.source.name(), e.path))
        .collect()
}

/// An `ngp-constant` key's family: the file with its surface named `<surface>`, the blocks it is in with the wheel and
/// number stripped, and the key with its digits and wheel letters gathered (`Tq_03_NGP` is `Tq_NN_NGP`).
fn family(e: &Provenance) -> (String, String, String) {
    let file = ["tarmac", "gravel", "snow"].iter().fold(e.file.clone(), |f, s| f.replace(s, "<surface>"));
    let mut parts: Vec<&str> = e.path.split('/').collect();
    let key = parts.pop().unwrap_or("");
    let squash = |text: &str| {
        let mut out = String::new();
        let mut digits = false;
        for c in text.chars() {
            if c.is_ascii_digit() {
                if !digits {
                    out.push('N');
                }
                digits = true;
            } else {
                digits = false;
                out.push(c);
            }
        }
        ["LF", "RF", "LB", "RB", "LR", "RR"].iter().fold(out, |t, w| t.replace(w, "<wheel>"))
    };
    (file, squash(&parts.join("/")), squash(key))
}

/// The `ngp-constant` keys by family: file, block path, and the count and key names, `[computed]` where the adapter
/// computed them from the spec with a reference value. One line per file and block.
pub fn ngp_constant_families(p: &[Provenance]) -> String {
    /// Keys, of them computed, and the key names (true where one is computed).
    type Group = (usize, usize, BTreeMap<String, bool>);
    let mut groups: BTreeMap<(String, String), Group> = BTreeMap::new();
    for e in p.iter().filter(|e| e.source == Source::NgpConstant) {
        let (file, blocks, key) = family(e);
        let g = groups.entry((file, blocks)).or_default();
        g.0 += 1;
        g.1 += usize::from(e.computed);
        *g.2.entry(key).or_default() |= e.computed;
    }
    groups
        .into_iter()
        .map(|((file, blocks), (count, computed, keys))| {
            let names: Vec<String> =
                keys.into_iter().map(|(k, c)| if c { format!("{k}[computed]") } else { k }).collect();
            format!("{file}\t{blocks}\t{count} keys ({computed} computed)\t{}\n", names.join(" "))
        })
        .collect()
}
