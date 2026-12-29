//! The property order of the game's classes (`schema.txt`, made by `scripts/gen-acr-schema.py`): cooked packages store
//! properties by slot number, without names.
use std::collections::HashMap;
use std::sync::OnceLock;

/// What a property's value is stored as.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Bool,
    /// A whole number: its bytes, and whether it is signed.
    Int(u8, bool),
    F32,
    F64,
    Name,
    Str,
    Text,
    Object,
    Soft,
    Delegate,
    Delegates,
    Struct(&'static str),
    Array(Box<Kind>),
    Set(Box<Kind>),
    Map(Box<Kind>, Box<Kind>),
    Optional(Box<Kind>),
}

pub struct Class {
    parent: &'static str,
    slots: Vec<(&'static str, Kind)>,
}

impl Kind {
    /// The kind `text` starts with, and what follows it.
    fn parse(text: &'static str) -> Option<(Kind, &'static str)> {
        let end = text.find(['(', ')', ',']).unwrap_or(text.len());
        let (head, rest) = text.split_at(end);
        let inner = |rest: &'static str| -> Option<(Box<Kind>, &'static str)> {
            let (kind, rest) = Kind::parse(rest.strip_prefix(['(', ','])?)?;
            Some((Box::new(kind), rest))
        };
        let one = |make: fn(Box<Kind>) -> Kind| {
            let (kind, rest) = inner(rest)?;
            Some((make(kind), rest.strip_prefix(')')?))
        };
        let plain = match head {
            "array" => return one(Kind::Array),
            "set" => return one(Kind::Set),
            "optional" => return one(Kind::Optional),
            "map" => {
                let (key, rest) = inner(rest)?;
                let (value, rest) = inner(rest)?;
                return Some((Kind::Map(key, value), rest.strip_prefix(')')?));
            }
            "bool" => Kind::Bool,
            "u8" => Kind::Int(1, false),
            "u16" => Kind::Int(2, false),
            "u32" => Kind::Int(4, false),
            "u64" => Kind::Int(8, false),
            "i8" => Kind::Int(1, true),
            "i16" => Kind::Int(2, true),
            "i32" => Kind::Int(4, true),
            "i64" => Kind::Int(8, true),
            "f32" => Kind::F32,
            "f64" => Kind::F64,
            "name" => Kind::Name,
            "str" => Kind::Str,
            "text" => Kind::Text,
            "object" => Kind::Object,
            "soft" => Kind::Soft,
            "delegate" => Kind::Delegate,
            "delegates" => Kind::Delegates,
            _ => Kind::Struct(head.strip_prefix("struct:")?),
        };
        Some((plain, rest))
    }
}

fn classes() -> &'static HashMap<&'static str, Class> {
    static CLASSES: OnceLock<HashMap<&'static str, Class>> = OnceLock::new();
    CLASSES.get_or_init(|| {
        let class = |line: &'static str| {
            let mut words = line.split(' ');
            let (name, parent) = (words.next()?, words.next()?);
            let slots = words
                .map(|w| w.split_once(':').and_then(|(name, kind)| Some((name, Kind::parse(kind)?.0))))
                .collect::<Option<_>>()?;
            Some((name, Class { parent, slots }))
        };
        include_str!("schema.txt")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .map(|l| class(l).unwrap_or_else(|| panic!("schema.txt: {l}")))
            .collect()
    })
}

/// Whether the schema has `class`.
pub fn has(class: &str) -> bool {
    classes().contains_key(class)
}

/// The property in `slot` of `class`: a class's own slots come before its parent's.
pub fn slot(class: &str, mut slot: usize) -> Option<&'static (&'static str, Kind)> {
    let mut class = classes().get(class)?;
    loop {
        if let Some(found) = class.slots.get(slot) {
            return Some(found);
        }
        slot -= class.slots.len();
        class = classes().get(class.parent)?;
    }
}

/// Whether `class` is `ancestor` or derives from it.
pub fn is_a(class: &str, ancestor: &str) -> bool {
    let mut at = class;
    loop {
        if at == ancestor {
            return true;
        }
        match classes().get(at) {
            Some(class) => at = class.parent,
            None => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_continues_in_its_parent() {
        // `ReplaceableFoliageISMC` has 2 slots of its own, then its three instanced parents' 4, 11 and 21.
        assert_eq!(slot("ReplaceableFoliageISMC", 0).unwrap().0, "bForceDisableReplay");
        assert_eq!(slot("ReplaceableFoliageISMC", 2 + 4 + 11 + 21 + 4).unwrap().0, "StaticMesh");
        assert!(is_a("ReplaceableFoliageISMC", "SceneComponent") && !is_a("SceneComponent", "StaticMeshComponent"));
        assert!(slot("ReplaceableFoliageISMC", 9999).is_none());
    }

    #[test]
    fn every_struct_a_class_holds_is_listed_or_read_natively() {
        fn structs(kind: &Kind, out: &mut Vec<&'static str>) {
            match kind {
                Kind::Struct(name) => out.push(name),
                Kind::Array(k) | Kind::Set(k) | Kind::Optional(k) => structs(k, out),
                Kind::Map(k, v) => {
                    structs(k, out);
                    structs(v, out);
                }
                _ => {}
            }
        }
        let mut held = Vec::new();
        classes().values().flat_map(|c| &c.slots).for_each(|(_, kind)| structs(kind, &mut held));
        held.sort_unstable();
        held.dedup();
        held.retain(|s| !has(s) && !crate::props::is_native(s));
        assert!(held.is_empty(), "{held:?}");
    }
}
