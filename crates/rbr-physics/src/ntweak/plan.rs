//! The NTweak walk over [`Words`]: the group's effects worked out before anything is written (`super` describes
//! the walk, `layout` applies the plan on game memory and holds the readers' entries and the tweak words' offsets).

use rbr_formats::lsp::Node;
use rbr_formats::lsp_keys::{Class, KeyInfo, ReaderKind};
use rbr_formats::lsp_keys_ngp::ngp_key_info;
use rbr_formats::lsp_tables;

use super::layout::{
    float_word, member_at, INTEGER_VTABLE, ITEM_BLOCK, NGP_TABLE, NGP_TABLE_VTABLE, REAL_VTABLE, UNSIGNED_VTABLE,
    VALUE, VECTOR4_VTABLE, VECTOR_VALUE, VECTOR_VTABLE,
};
use super::{atof, atoi, is_float, is_integer, quoted_name, set_bit, Unsupported};
use crate::store::records::Words;

/// The floats NGP's reader takes after the unsigned: three rows of ten.
pub(crate) const NGP_TABLE_LEN: usize = 30;

fn atom(item: Option<&Node>) -> Option<&str> {
    match item {
        Some(Node::Atom(t)) => Some(t),
        _ => None,
    }
}

/// One effect of the walk, in the original's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Action<'a> {
    /// A copy of the name on the token heap; the object points at it.
    Name(u32, String),
    /// A member's value word (address, value).
    Store(u32, u32),
    /// A token-heap block for an inner group's item, holding what `quoted_name` takes from the item.
    Item(String),
    /// The registry index of the name, appended to the object's links when the registry has the name.
    Link(u32, String),
    /// The definition manager's inner-group entry on an item: the factory, the definition's name and the item's group.
    /// The name's block is the last item's.
    Define(&'a str, String, &'a [Node]),
    /// The object's post-walk entry.
    After(u32),
}

/// The floats from item `i` on, up to `n`, as words from `at`: what a real, vector or four-vector reader takes.
/// Returns the item after the last one taken.
fn floats(items: &[Node], i: usize, n: usize, at: u32, out: &mut Vec<Action>) -> usize {
    let taken = (0..n)
        .map_while(|k| atom(items.get(i + k)).filter(|v| is_float(v)))
        .enumerate()
        .map(|(k, v)| Action::Store(float_word(at, k), atof(v).to_bits()));
    let before = out.len();
    out.extend(taken);
    i + out.len() - before
}

/// NGP's reader on the unsigned at `member`: the unsigned parse, whose result it ignores, then up to
/// [`NGP_TABLE_LEN`] floats into the table, stopping at the first item that is not one. Returns the item after the last
/// one taken.
fn ngp_table(items: &[Node], i: usize, member: u32, out: &mut Vec<Action>) -> usize {
    let i = match atom(items.get(i)).filter(|v| is_integer(v)) {
        Some(v) => {
            out.push(Action::Store(member + VALUE, atoi(v)));
            i + 1
        }
        None => i,
    };
    floats(items, i, NGP_TABLE_LEN, member + NGP_TABLE, out)
}

/// How a member reads its items.
#[derive(Clone, Copy)]
enum Reader {
    Real,
    Vector,
    Vector4,
    /// An unsigned or an integer: one `atoi`.
    Integer,
    NgpTable,
    BitField(&'static [&'static str]),
    Object,
}

/// The member's reader: the key table's where it has one, else (a key NGP appends, whose member is of the type the
/// constructor made it) by the member's own table word.
fn reader_of<S: Words + ?Sized>(store: &S, member: u32, info: &KeyInfo) -> Result<Reader, Unsupported> {
    Ok(match info.reader {
        ReaderKind::Real => Reader::Real,
        ReaderKind::Vector => Reader::Vector,
        ReaderKind::Unsigned | ReaderKind::Integer => Reader::Integer,
        ReaderKind::Child => Reader::Object,
        ReaderKind::Bitfield => match lsp_tables::bit_names(info.class, info.key) {
            Some(names) => Reader::BitField(names),
            None => return Err(Unsupported("a bit-field of a class not ported")),
        },
        ReaderKind::ObjIdQueue => return Err(Unsupported("a member whose reader is not ported")),
        ReaderKind::Unknown => match store.u32(member) {
            REAL_VTABLE => Reader::Real,
            VECTOR_VTABLE => Reader::Vector,
            VECTOR4_VTABLE => Reader::Vector4,
            UNSIGNED_VTABLE | INTEGER_VTABLE => Reader::Integer,
            NGP_TABLE_VTABLE => Reader::NgpTable,
            _ => return Err(Unsupported("a member whose reader is not ported")),
        },
    })
}

/// What an object's inner groups do, by its class: an entity definition links the group's name, the definition manager
/// defines, every other object skips.
#[derive(Clone, Copy)]
enum InnerGroup {
    Skip,
    Link,
    Define,
}

fn inner_group_of(class: Class) -> InnerGroup {
    match class {
        Class::SolidDef
        | Class::CarDef
        | Class::HingedDef
        | Class::MountedDef
        | Class::WheelDef
        | Class::GroundDef
        | Class::CarBodyDef => InnerGroup::Link,
        Class::DefManager => InnerGroup::Define,
        _ => InnerGroup::Skip,
    }
}

/// The word at `at` as the walk has left it so far: its last store, else memory's.
fn current<S: Words + ?Sized>(store: &S, out: &[Action], at: u32) -> u32 {
    out.iter()
        .rev()
        .find_map(|a| match a {
            Action::Store(to, value) if *to == at => Some(*value),
            _ => None,
        })
        .unwrap_or_else(|| store.u32(at))
}

/// The bit-field at `member`: the items from `i` on that start with `+` or `-`, each setting or clearing its bit in
/// the mask. Returns the item after the last one taken.
fn bit_field<S: Words + ?Sized>(
    store: &S,
    member: u32,
    names: &[&str],
    items: &[Node],
    i: usize,
    out: &mut Vec<Action>,
) -> usize {
    let at = member + VALUE;
    let mut mask = current(store, out, at);
    let mut next = i;
    while let Some(item) = atom(items.get(next)).filter(|t| t.starts_with(['+', '-'])) {
        mask = set_bit(mask, names, item);
        next += 1;
    }
    if next > i {
        out.push(Action::Store(at, mask));
    }
    next
}

/// The key record of `key` in `class` from NGP's tables (its renamed and appended keys, `notes/ngp.md` "Load path").
pub(super) fn lookup(class: Class, key: &str) -> Option<KeyInfo> {
    ngp_key_info(class, key)
}

/// One step of the walk at item `i`: the item to go on at, or `None` when the walk ends.
fn step<'a, S: Words + ?Sized>(
    store: &S,
    this: u32,
    class: Class,
    items: &'a [Node],
    i: usize,
    out: &mut Vec<Action<'a>>,
) -> Result<Option<usize>, Unsupported> {
    let t = match &items[i] {
        Node::Atom(t) => t,
        Node::Quoted(_) => return Ok(Some(i + 1)),
        Node::List(group) => {
            inner_group(this, class, group, out)?;
            return Ok(Some(i + 1));
        }
    };
    let Some(info) = (!is_float(t)).then(|| lookup(class, t)).flatten() else {
        return Ok(Some(i + 1));
    };
    let i = i + 1;
    if i == items.len() {
        return Ok(None);
    }
    let member = member_at(this, &info);
    Ok(Some(match reader_of(store, member, &info)? {
        Reader::NgpTable => ngp_table(items, i, member, out),
        Reader::Real => floats(items, i, 1, member + VALUE, out),
        Reader::Vector => floats(items, i, 3, member + VECTOR_VALUE, out),
        Reader::Vector4 => floats(items, i, 4, member + VECTOR_VALUE, out),
        Reader::Integer => match atom(items.get(i)).filter(|v| is_integer(v)) {
            Some(v) => {
                out.push(Action::Store(member + VALUE, atoi(v)));
                i + 1
            }
            None => i,
        },
        Reader::BitField(names) => bit_field(store, member, names, items, i, out),
        Reader::Object => match (&items[i], info.child) {
            (Node::List(group), Some(child)) => {
                walk(store, member, child, group, out)?;
                i + 1
            }
            _ => return Err(Unsupported("a member object without a group of a known class")),
        },
    }))
}

/// A group inside the group, handed to the object's inner-group entry once per item after its leading quoted name, each
/// item's quoted name first copied to a token-heap block. The walk takes a group token only when it holds
/// whitespace; a group of one item may have none, so the walk declines it.
fn inner_group<'a>(this: u32, class: Class, group: &'a [Node], out: &mut Vec<Action<'a>>) -> Result<(), Unsupported> {
    let [Node::Quoted(name), items @ ..] = group else {
        return Err(Unsupported("an inner group without a name"));
    };
    if items.is_empty() {
        return Err(Unsupported("an inner group of one item"));
    }
    let entry = inner_group_of(class);
    for item in items {
        let quoted = quoted_name(item, ITEM_BLOCK);
        out.push(Action::Item(quoted.clone()));
        match (entry, item) {
            (InnerGroup::Skip, _) => {}
            (InnerGroup::Link, _) => out.push(Action::Link(this, name.clone())),
            (InnerGroup::Define, Node::List(def)) => out.push(Action::Define(name, quoted, def)),
            (InnerGroup::Define, _) => return Err(Unsupported("a definition that is not a group")),
        }
    }
    Ok(())
}

/// The walk over one group: the name, the items, then the post-walk entry. A member object's group (a base member,
/// such as a wheel's spring-damper) is walked in place, as its own parse does it.
fn walk<'a, S: Words + ?Sized>(
    store: &S,
    this: u32,
    class: Class,
    items: &'a [Node],
    out: &mut Vec<Action<'a>>,
) -> Result<(), Unsupported> {
    let mut i = match items.first() {
        Some(Node::Quoted(name)) => {
            out.push(Action::Name(this, name.clone()));
            1
        }
        _ => 0,
    };
    while i < items.len() {
        match step(store, this, class, items, i, out)? {
            Some(next) => i = next,
            None => break,
        }
    }
    out.push(Action::After(this));
    Ok(())
}

/// What a group does to its object and its member objects, worked out before anything is written. A definition the
/// definition manager makes is walked when the plan is applied, as it does not exist before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan<'a> {
    pub(super) actions: Vec<Action<'a>>,
}

/// The walk over the group, or `Unsupported` for a group it does not cover.
pub fn plan<'a, S: Words + ?Sized>(
    store: &S,
    this: u32,
    class: Class,
    items: &'a [Node],
) -> Result<Plan<'a>, Unsupported> {
    let mut actions = Vec::new();
    walk(store, this, class, items, &mut actions)?;
    Ok(Plan { actions })
}
