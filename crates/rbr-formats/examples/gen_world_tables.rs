//! Generates `crates/rbr-formats/src/world_tables.rs`: the world values of NGP's `Physics/physics.lsp` with NGP.dll's
//! stage table applied, as Rust data. Run through `scripts/gen-world-tables.py`, which finds the inputs and checks the
//! output against the checked-in file.
//!
//! `world_tables -- PHYSICS_RBZ NGP_DLL OUT`
//!
//! Nothing is transcribed. The materials are `physics.lsp`'s entries (its keys, by the key table `lsp_keys`) with the
//! words of the DLL's first stage table (`ngp::Tables::stage[0]`, the one the supported revisions 778 and 779 take)
//! written over them, as `stage_init` does; the solids are the entries of its definition manager, the scalar keys and
//! the bit-fields are the file's, with the stage table's gravity and time step. The script fails when the file or the
//! table holds anything else than these shapes.

use rbr_formats::lsp::{self, Node};
use rbr_formats::lsp_keys::{Class, ReaderKind};
use rbr_formats::lsp_keys_ngp::{ngp_key_info, ngp_key_offset};
use rbr_formats::lsp_tables::BITFIELD_MATERIAL;
use rbr_formats::{ngp, prime_lsp, rbz};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read as _;

type R<T> = Result<T, String>;

/// The material manager in the physics definition (`+0x18`), its first entry 0xc into it, the entries 0x160 apart.
const MANAGER: u32 = 0x18;
const FIRST: u32 = 0xc;
const ENTRY: u32 = 0x160;
const TAGS: u32 = 0x100;
/// An entry's `CReal` tweaks start at +0xc, 16 bytes apart (19 of them); the `CUnsigned` type's value is at +0x148
/// (key +0x13c), the flags word at +0x158 (key +0x14c).
const REALS: usize = 19;
const CLASS_WORD: u32 = 0x148;
const FLAGS_WORD: u32 = 0x158;
/// The definition's words the stage table writes outside the manager: the time step and the gravity.
const MAX_TIME_STEP: u32 = 0x1_608c;
const GRAVITY: u32 = 0x1_60b0;

#[derive(Clone, Default)]
struct Material {
    name: String,
    reals: [u32; REALS],
    class: u32,
    flags: u32,
}

#[derive(Clone, Default)]
struct Solid {
    inverse_mass: u32,
    inertia: [u32; 3],
    sleepable: u32,
    sleep: [u32; 3],
    very_soft: u32,
}

fn atof(t: &str) -> u32 {
    (t.parse::<f64>().unwrap_or(0.0) as f32).to_bits()
}

fn atoi(t: &str) -> u32 {
    t.parse::<i64>().unwrap_or(0) as u32
}

fn atom(n: &Node) -> R<&str> {
    match n {
        Node::Atom(s) => Ok(s),
        other => Err(format!("an atom expected, found {other:?}")),
    }
}

/// `f32` as text the walk's `is_float` takes (no exponent) and Rust reads back as the same bits.
fn text(bits: u32) -> String {
    let v = f32::from_bits(bits);
    assert!(v.is_finite());
    let s = format!("{v}");
    assert_eq!(s.parse::<f32>().unwrap().to_bits(), bits, "{s} does not round-trip");
    assert_eq!((s.parse::<f64>().unwrap() as f32).to_bits(), bits, "{s} does not round-trip through a double");
    s
}

/// Rust source of an `f32` literal.
fn lit(bits: u32) -> String {
    let s = text(bits);
    if s.contains('.') {
        s
    } else {
        format!("{s}.0")
    }
}

fn main() -> R<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [physics, dll, out] = args.as_slice() else {
        return Err("usage: gen_world_tables PHYSICS_RBZ NGP_DLL OUT".into());
    };
    let mut zip = rbz::open(physics.as_ref()).map_err(|e| format!("{physics}: {e}"))?;
    let mut source = String::new();
    rbz::by_name(&mut zip, "Physics/physics.lsp")
        .map_err(|e| format!("{physics}: {e}"))?
        .read_to_string(&mut source)
        .map_err(|e| e.to_string())?;
    let file = lsp::parse(&source).map_err(|e| format!("physics.lsp: {e}"))?;
    let [Node::List(outer)] = file.as_slice() else { return Err("physics.lsp: no root group".into()) };
    let [Node::List(root)] = outer.as_slice() else { return Err("physics.lsp: no root group".into()) };
    // The key tables are NGP's: the stage's materials are named by the DLL's surface table.
    std::env::set_var("RBR_NGP_DLL", dll);
    let tables = ngp::parse(&std::fs::read(dll).map_err(|e| format!("{dll}: {e}"))?)?;

    // The root group: `"PhysicsEngine"` then keys and their values, the definition manager's group, the solver's and
    // the material manager's.
    let mut items = root.iter();
    match items.next() {
        Some(Node::Quoted(name)) if name == "PhysicsEngine" => {}
        _ => return Err("physics.lsp: the root group is not PhysicsEngine".into()),
    }

    let mut tokens = String::new();
    let mut materials = vec![Material::default(); TAGS as usize];
    let mut solids: BTreeMap<String, Solid> = BTreeMap::new();
    let mut seen_materials = false;
    let mut real_names: BTreeMap<usize, String> = BTreeMap::new();
    while let Some(item) = items.next() {
        let key = atom(item)?;
        // Tokens: the keys and their values as the file has them, the manager's entries left to the table.
        let value = items.next().ok_or_else(|| format!("physics.lsp: {key} has no value"))?;
        match (key, value) {
            ("MaterialManager", Node::List(group)) => {
                seen_materials = true;
                let [Node::Quoted(name), entries @ ..] = group.as_slice() else {
                    return Err("MaterialManager: no name".into());
                };
                writeln!(tokens, "    A(\"MaterialManager\"), O, Q({name:?}), M, C,").unwrap();
                for pair in entries.chunks(2) {
                    let [Node::Atom(entry), Node::List(body)] = pair else {
                        return Err("MaterialManager: an entry that is no pair".into());
                    };
                    let id = ngp_key_offset(Class::MaterialManager, entry)
                        .ok_or_else(|| format!("material {entry}: no id"))?;
                    material(&mut materials[id as usize], &mut real_names, entry, body)?;
                }
            }
            ("DefManager", Node::List(group)) => {
                // Ground, solids and the car, in the file's order. The solids' values are read here; the group is
                // emitted as it is, its solids' keys included.
                for def in group {
                    if let Node::List(parts) = def {
                        if let [Node::Quoted(factory), Node::List(body)] = parts.as_slice() {
                            if factory == "Solid" {
                                let [Node::Quoted(name), keys @ ..] = body.as_slice() else {
                                    return Err("Solid: no name".into());
                                };
                                solids.insert(name.clone(), solid(keys)?);
                            }
                        }
                    }
                }
                tokens.push_str("    A(\"DefManager\"), ");
                emit(&mut tokens, value);
                tokens.push_str(",\n");
            }
            _ => {
                tokens.push_str("    A(");
                tokens.push_str(&format!("{key:?}"));
                tokens.push_str("), ");
                emit(&mut tokens, value);
                // A key's value is the one item after it, but a vector or a bit-field has more: take the atoms that
                // follow until the next key (an atom that is no number and no `+`/`-` flag).
                while let Some(next) = items.clone().next() {
                    let Node::Atom(s) = next else { break };
                    let numeric = s.parse::<f64>().is_ok();
                    let flag = s.starts_with(['+', '-']) && s.len() > 1 && !numeric;
                    if !(numeric || flag) {
                        break;
                    }
                    tokens.push_str(", ");
                    emit(&mut tokens, next);
                    items.next();
                }
                tokens.push_str(",\n");
            }
        }
    }
    if !seen_materials {
        return Err("physics.lsp: no material manager".into());
    }

    // The stage table over the entries, and the definition's own words.
    let words = &tables.stage[0];
    let mut time_step = None;
    let mut gravity = [None; 3];
    for &(offset, word) in words {
        match offset.checked_sub(MANAGER + FIRST).filter(|&o| o < TAGS * ENTRY) {
            Some(o) => {
                let (id, rel) = ((o / ENTRY) as usize, o % ENTRY);
                let m = &mut materials[id];
                match rel {
                    CLASS_WORD => m.class = word,
                    FLAGS_WORD => m.flags = word,
                    r if r >= 0x18 && (r - 0x18) % 16 == 0 && ((r - 0x18) / 16) < REALS as u32 => {
                        m.reals[((r - 0x18) / 16) as usize] = word
                    }
                    r => return Err(format!("stage table: a word at entry {id} +{r:#x}")),
                }
            }
            None if offset == MAX_TIME_STEP => time_step = Some(word),
            None if (GRAVITY..GRAVITY + 12).contains(&offset) && offset % 4 == 0 => {
                gravity[((offset - GRAVITY) / 4) as usize] = Some(word)
            }
            None => return Err(format!("stage table: a definition word at {offset:#x}")),
        }
    }
    let time_step = time_step.ok_or("stage table: no time step")?;
    let [Some(gx), Some(gy), Some(gz)] = gravity else { return Err("stage table: no gravity".into()) };
    let gravity = [gx, gy, gz];
    let tokens =
        tokens.replace("A(\"MaxTimeStep\"), A(\"0.0070\")", &format!("A(\"MaxTimeStep\"), A({:?})", text(time_step)));
    if !tokens.contains(&format!("A({:?})", text(time_step))) {
        return Err("physics.lsp: no MaxTimeStep to take the stage table's".into());
    }
    let gravity_tokens =
        format!("A(\"vecGravity\"), A({:?}), A({:?}), A({:?})", text(gravity[0]), text(gravity[1]), text(gravity[2]));
    if !tokens.contains(&gravity_tokens) {
        return Err(format!("physics.lsp: its vecGravity is not the stage table's ({gravity_tokens})"));
    }

    // The scenery solids of prime.lsp, in registry order, with the definitions the file gives them.
    let scenery: Vec<(&str, Solid)> =
        prime_lsp::SCENERY.iter().map(|&name| (name, solids.remove(name).unwrap_or_default())).collect();
    let extra: Vec<&String> = solids.keys().collect();
    if !extra.is_empty() {
        return Err(format!("physics.lsp: solids prime.lsp does not list: {extra:?}"));
    }

    let mut o = String::new();
    o.push_str(HEADER);
    writeln!(o, "/// The physics definition's gravity (`vecGravity`), m/s², z up.").unwrap();
    writeln!(o, "pub const GRAVITY: [f32; 3] = [{}, {}, {}];", lit(gravity[0]), lit(gravity[1]), lit(gravity[2]))
        .unwrap();
    writeln!(o, "/// The step's longest time step (`MaxTimeStep`), s: 1/720.").unwrap();
    writeln!(o, "pub const MAX_TIME_STEP: f32 = {};\n", lit(time_step)).unwrap();
    o.push_str("/// The surfaces (material ids) that are road, sorted: NGP.dll's list (0x10171280). A wheel on any other is off\n");
    o.push_str("/// the road (the sound's rattles).\n");
    let mut roads = tables.road_surfaces.clone();
    roads.sort_unstable();
    writeln!(o, "pub const ROAD_SURFACES: &[u32] = &{roads:?};\n").unwrap();
    o.push_str(
        "/// The scenery solids' definitions in registry order (`prime_lsp::SCENERY`), as the walk makes them.\n",
    );
    o.push_str("pub const SOLIDS: &[SolidDef] = &[\n");
    for (name, s) in &scenery {
        writeln!(
            o,
            "    SolidDef {{ name: {name:?}, inverse_mass: {}, inverse_inertia: [{}, {}, {}], sleepable: {}, sleep: [{}, {}, {}], very_soft: {} }},",
            lit(s.inverse_mass),
            lit(s.inertia[0]),
            lit(s.inertia[1]),
            lit(s.inertia[2]),
            s.sleepable,
            lit(s.sleep[0]),
            lit(s.sleep[1]),
            lit(s.sleep[2]),
            s.very_soft
        )
        .unwrap();
    }
    o.push_str("];\n\n");
    o.push_str("/// The material manager's 256 entries by material id, after NGP.dll's stage table: the words the world reads\n");
    o.push_str("/// and the ones it carries. An id the file does not define is all zero (flags 0, so it reads as the first).\n");
    o.push_str(
        "#[allow(clippy::approx_constant)] // a real that is nearly pi/6 is a friction angle, not the constant\n",
    );
    o.push_str("pub static MATERIALS: [Material; 256] = [\n");
    for (id, m) in materials.iter().enumerate() {
        let reals: Vec<String> = m.reals.iter().map(|&b| lit(b)).collect();
        writeln!(
            o,
            "    Material {{ name: {:?}, reals: [{}], class: {}, flags: {} }}, // {id}",
            m.name,
            reals.join(", "),
            m.class,
            m.flags
        )
        .unwrap();
    }
    o.push_str("];\n\n");
    o.push_str("/// The material manager's key names for an entry's reals, by index (`None`: no key names it).\n");
    o.push_str("pub const REAL_KEYS: [Option<&str>; 19] = [\n");
    for k in 0..REALS {
        let name = real_names.get(&k);
        writeln!(o, "    {},", name.map_or("None".to_string(), |n| format!("Some({n:?})"))).unwrap();
    }
    o.push_str("];\n\n");
    o.push_str("/// The bit names of a material's `Flags`.\n");
    writeln!(o, "pub const FLAG_NAMES: &[&str] = &{BITFIELD_MATERIAL:?};\n").unwrap();
    o.push_str("/// The world's part of `physics.lsp` as tokens: the root group's keys and values in the file's order, with the\n");
    o.push_str("/// material manager's entries (`M`) built from [`MATERIALS`].\n");
    o.push_str("pub(crate) const TOKENS: &[Tok] = &[\n");
    o.push_str("    Q(\"PhysicsEngine\"),\n");
    o.push_str(&tokens);
    o.push_str("];\n");
    o.push_str(BODY);
    std::fs::write(out, o).map_err(|e| format!("{out}: {e}"))?;
    Ok(())
}

/// One material entry's keys on `m`.
fn material(m: &mut Material, names: &mut BTreeMap<usize, String>, name: &str, body: &[Node]) -> R<()> {
    m.name = name.to_owned();
    let [Node::Quoted(_), keys @ ..] = body else { return Err(format!("material {name}: no name")) };
    let mut it = keys.iter();
    while let Some(key) = it.next() {
        let key = atom(key)?;
        let info = ngp_key_info(Class::Material, key).ok_or_else(|| format!("material {name}: unknown key {key}"))?;
        match info.reader {
            ReaderKind::Real => {
                let v = atom(it.next().ok_or("a key without value")?)?;
                let index = ((info.offset - 0xc) / 16) as usize;
                if names.insert(index, key.to_owned()).is_some_and(|old| old != key) {
                    return Err(format!("material {name}: {key} and another key name real {index}"));
                }
                m.reals[index] = atof(v);
            }
            ReaderKind::Unsigned => m.class = atoi(atom(it.next().ok_or("a key without value")?)?),
            ReaderKind::Bitfield => {
                m.flags = 0;
                while let Some(Node::Atom(f)) = it.clone().next() {
                    if !f.starts_with(['+', '-']) {
                        break;
                    }
                    it.next();
                    let bit = BITFIELD_MATERIAL.iter().position(|n| n.eq_ignore_ascii_case(&f[1..]));
                    if let Some(bit) = bit {
                        if f.starts_with('+') {
                            m.flags |= 1 << bit;
                        } else {
                            m.flags &= !(1 << bit);
                        }
                    }
                }
            }
            other => return Err(format!("material {name}: {key} is a {other:?}")),
        }
    }
    Ok(())
}

/// One solid's keys.
fn solid(keys: &[Node]) -> R<Solid> {
    let mut s = Solid::default();
    let mut it = keys.iter();
    while let Some(key) = it.next() {
        let key = atom(key)?;
        let mut next = || -> R<&str> { atom(it.next().ok_or("a key without value")?) };
        match key {
            "InverseMass" => s.inverse_mass = atof(next()?),
            "vecLocalInverseInertiaDiagonal" => {
                for k in 0..3 {
                    s.inertia[k] = atof(next()?);
                }
            }
            "Sleepable" => s.sleepable = atoi(next()?),
            "SleepDelay" => s.sleep[0] = atof(next()?),
            "LinearSleepVelocity" => s.sleep[1] = atof(next()?),
            "AngularSleepVelocity" => s.sleep[2] = atof(next()?),
            "VerySoft" => s.very_soft = atoi(next()?),
            "iCollisionMesh" => {
                next()?;
            }
            other => return Err(format!("Solid: unknown key {other}")),
        }
    }
    Ok(s)
}

/// A node as tokens.
fn emit(out: &mut String, node: &Node) {
    match node {
        Node::Atom(s) => write!(out, "A({s:?})").unwrap(),
        Node::Quoted(s) => write!(out, "Q({s:?})").unwrap(),
        Node::List(items) => {
            out.push('O');
            for item in items {
                out.push_str(", ");
                emit(out, item);
            }
            out.push_str(", C");
        }
    }
}

const HEADER: &str = "//! The world values of NGP's `Physics/physics.lsp` with NGP.dll's stage table applied: every material's words, the\n\
//! scenery solids' definitions, gravity and the time step, the road surfaces, and the file's world part as tokens,\n\
//! so the physical car's world, the stage boot and the sound need no `physics.rbz`, no NGP.dll and no retail disc\n\
//! (`world`, the readers).\n\
//!\n\
//! Small functional game data, committed as a generated table (run `python3 -I -B scripts/gen-world-tables.py\n\
//! --write` from the repo root to regenerate); do not edit.\n\
\n\
use crate::world::{Material, SolidDef, Tok::{self, *}};\n\
\n";
const BODY: &str = "";
