//! Where each key of a converted pack got its value: written from an AC value, computed from AC values, or what the
//! installed NGP cars the baseline is made of supplied (whole from the nearest, their median, or identical in all).
use crate::synth::{identified, Chain, Sources};
use crate::tree::{Block, Item};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    /// An AC value, in NGP's unit.
    Ac,
    /// Computed from AC values (geometry, spring length, brake pressure, gear rows, ...).
    Derived,
    /// The nearest peer's, whole.
    Nearest,
    /// The median of the peers'.
    Median,
    /// Identical in every peer that has the key.
    Common,
}

impl Source {
    pub const ALL: [Source; 5] = [Source::Ac, Source::Derived, Source::Nearest, Source::Median, Source::Common];

    pub fn name(self) -> &'static str {
        match self {
            Source::Ac => "ac",
            Source::Derived => "derived",
            Source::Nearest => "nearest",
            Source::Median => "median",
            Source::Common => "common",
        }
    }

    /// Whether the peers (the NGP cars installed) decide the value.
    pub fn from_peers(self) -> bool {
        matches!(self, Source::Nearest | Source::Median)
    }
}

/// A key the conversion writes that is computed from AC values rather than an AC number in NGP's unit.
pub fn is_derived(key: &str) -> bool {
    const PREFIXES: [&str; 21] = [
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
    const EXACT: [&str; 4] = ["MaxTorque_NGP", "DragCoefficient", "FrontBrakePressureMax", "RearBrakePressureMax"];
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
    sources: &'a BTreeMap<String, Sources>,
    writes: HashMap<(String, String), Vec<Vec<String>>>,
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
            Item::Entry { key, .. } => {
                let written = ctx
                    .writes
                    .get(&(file.to_owned(), key.clone()))
                    .is_some_and(|paths| paths.iter().any(|p| matches(p, labels)));
                let source = match (written, is_derived(key)) {
                    (true, true) => Source::Derived,
                    (true, false) => Source::Ac,
                    _ => ctx.sources.get(file).and_then(|m| m.get(chain)).copied().unwrap_or(Source::Nearest),
                };
                let path: Vec<&str> = labels
                    .iter()
                    .map(|l| l.first().map_or("", String::as_str))
                    .chain(std::iter::once(key.as_str()))
                    .collect();
                out.push(Provenance { file: file.to_owned(), path: path.join("/"), source });
            }
        }
        chain.pop();
    }
}

/// The source of every entry of the pack's `files`: what `convert` wrote (`writes`) is `ac` or `derived`, the rest is
/// what the baseline's merge recorded in `sources`.
pub fn classify(
    files: &BTreeMap<String, Vec<u8>>,
    sources: &BTreeMap<String, Sources>,
    writes: &Writes,
) -> Result<Vec<Provenance>, String> {
    let mut by_key: HashMap<(String, String), Vec<Vec<String>>> = HashMap::new();
    for (file, path, key) in writes {
        by_key.entry((file.clone(), key.clone())).or_default().push(path.clone());
    }
    let ctx = Ctx { sources, writes: by_key };
    let mut out = Vec::new();
    for file in sources.keys() {
        let text = String::from_utf8_lossy(files.get(file).ok_or_else(|| format!("no {file}"))?).into_owned();
        let root = Block::parse(&text).map_err(|e| format!("{file}: {e}"))?;
        walk(&root, file, &mut Vec::new(), &mut Vec::new(), &ctx, &mut out);
    }
    Ok(out)
}

/// Keys per file and source.
pub fn counts(p: &[Provenance]) -> BTreeMap<String, [usize; 5]> {
    let mut m: BTreeMap<String, [usize; 5]> = BTreeMap::new();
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
        out += &format!("{:>9}", s.name());
    }
    out += "\n";
    let mut total = [0usize; 5];
    for (file, row) in counts(p) {
        out += &format!("{file:24}");
        for (i, n) in row.iter().enumerate() {
            out += &format!("{n:>9}");
            total[i] += n;
        }
        out += "\n";
    }
    out += &format!("{:24}", "total");
    for n in total {
        out += &format!("{n:>9}");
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
