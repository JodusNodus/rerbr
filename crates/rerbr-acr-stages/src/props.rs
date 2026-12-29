//! An object's properties as cooked packages store them: a list of the slots present, then their values, without names
//! or types (`schema`). The layout and its evidence: `notes/acr.md`, "Properties".
use crate::package::{Object, Tables};
use crate::schema::{self, Kind};
use rbr_formats::le::Reader;
use std::sync::Arc;

/// A property's value.
#[derive(Clone, Debug)]
pub enum Value<'a> {
    /// Present but zero, empty or false: stored without data.
    Zero,
    Bool(bool),
    Int(i64),
    Float(f64),
    Name(Arc<str>),
    /// An object by its package's path and its own path in there (`PersistentLevel.StaticMeshActor_3`).
    Soft(Arc<str>, Arc<str>),
    Str(String),
    /// A reference; `None` for a null one.
    Object(Option<Object>),
    /// A struct of up to 4 numbers (a vector, a colour), the rest 0.
    Vector([f64; 4]),
    Struct(Props<'a>),
    Array(Vec<Value<'a>>),
    /// An array of plain numbers: its bytes.
    Numbers(&'a [u8]),
    Map(Vec<(Value<'a>, Value<'a>)>),
    /// The vertices of a procedural mesh's section, read without a [`Props`] each: a stage has millions.
    Vertices(Vec<Vertex>),
}

/// A procedural mesh's vertex: position (the game's centimetres), normal, colour (R, G, B, A) and the four UV sets.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub colour: [u8; 4],
    pub uv: [[f32; 2]; 4],
}

/// An object's or a struct's properties by name; one not stored has its class's default.
#[derive(Clone, Debug, Default)]
pub struct Props<'a>(Vec<(&'static str, Value<'a>)>);

/// Structs stored by a fixed layout: how many numbers and each one's bytes (8 and 4 floats, 1 a colour's byte, `-4` a
/// whole number).
fn native(name: &str) -> Option<(usize, i8)> {
    Some(match name {
        "Vector" | "Rotator" => (3, 8),
        "Quat" | "Vector4" | "Plane" => (4, 8),
        "Vector2D" => (2, 8),
        "Color" => (4, 1),
        "LinearColor" | "Quat4f" => (4, 4),
        "Vector3f" => (3, 4),
        "Vector2f" => (2, 4),
        "IntPoint" => (2, -4),
        "IntVector" => (3, -4),
        "Guid" => (4, -4),
        "PerPlatformFloat" => (2, 4),
        "PerPlatformInt" | "PerPlatformBool" => (2, -4),
        "DateTime" | "Timespan" => (1, 8),
        "FrameNumber" => (1, -4),
        _ => return None,
    })
}

/// Whether the struct `name` is read by its own layout, not by the schema.
pub fn is_native(name: &str) -> bool {
    native(name).is_some()
        || matches!(name, "Box" | "Box2D" | "Matrix" | "SoftObjectPath" | "SoftClassPath" | "GameplayTagContainer")
}

/// The bytes of a number stored without a header; `None` for other kinds.
fn plain_size(kind: &Kind) -> Option<usize> {
    match kind {
        Kind::Int(bytes, _) => Some(usize::from(*bytes)),
        Kind::F32 => Some(4),
        Kind::F64 => Some(8),
        Kind::Struct(name) => native(name).map(|(count, bytes)| count * usize::from(bytes.unsigned_abs())),
        _ => None,
    }
}

/// The slots stored, and for each whether it is present as zero (without data).
fn slots(r: &mut Reader<String>) -> Result<Vec<(usize, bool)>, String> {
    let mut out: Vec<(usize, bool)> = Vec::new();
    let (mut slot, mut masked) = (0usize, Vec::new());
    loop {
        let fragment = r.u16()?;
        slot += usize::from(fragment & 0x7f);
        for _ in 0..fragment >> 9 {
            if fragment & 0x80 != 0 {
                masked.push(out.len());
            }
            out.push((slot, false));
            slot += 1;
        }
        if fragment & 0x100 != 0 {
            break;
        }
        // A class has at most a few hundred slots.
        if out.len() > 4096 {
            return Err("too many properties: a package of another game version".into());
        }
    }
    let mask = match masked.len() {
        0 => &[][..],
        1..=8 => r.take(1)?,
        9..=16 => r.take(2)?,
        n => r.take(n.div_ceil(32) * 4)?,
    };
    for (bit, at) in masked.into_iter().enumerate() {
        out[at].1 = mask[bit / 8] >> (bit % 8) & 1 != 0;
    }
    Ok(out)
}

/// The properties of a `class` at `r`.
pub fn read<'a>(r: &mut Reader<'a, String>, class: &str, tables: &Tables) -> Result<Props<'a>, String> {
    read_before(r, class, "", tables)
}

/// The properties of a `class` at `r` that lie before the property `end`: that one, and so what is behind it, has a
/// layout that is not read.
pub fn read_before<'a>(
    r: &mut Reader<'a, String>,
    class: &str,
    end: &str,
    tables: &Tables,
) -> Result<Props<'a>, String> {
    let mut out = Vec::new();
    for (slot, zero) in slots(r)? {
        let (name, kind) =
            schema::slot(class, slot).ok_or_else(|| format!("{class} has no slot {slot}: another game version"))?;
        if *name == end {
            break;
        }
        let value = if zero { Value::Zero } else { value(r, kind, tables).map_err(|e| format!("{name}: {e}"))? };
        out.push((*name, value));
    }
    Ok(Props(out))
}

fn number(r: &mut Reader<String>, bytes: i8) -> Result<f64, String> {
    Ok(match bytes {
        8 => f64::from_bits(u64::from_le_bytes(r.array()?)),
        4 => r.f32()?.into(),
        1 => r.u8()?.into(),
        _ => f64::from(r.u32()? as i32),
    })
}

fn string(r: &mut Reader<String>) -> Result<Value<'static>, String> {
    crate::container::string(r).map(Value::Str)
}

/// A shown text: its source string, or the key it is looked up by.
fn text(r: &mut Reader<String>, tables: &Tables) -> Result<Value<'static>, String> {
    r.u32()?;
    match r.u8()? as i8 {
        // None: a culture invariant string or nothing.
        -1 if r.u32()? == 0 => Ok(Value::Str(String::new())),
        -1 => string(r),
        // Base: namespace, key and source string.
        0 => {
            string(r)?;
            string(r)?;
            string(r)
        }
        // An entry of a string table: the table and the key.
        11 => {
            tables.name(r)?;
            string(r)
        }
        kind => Err(format!("a text of kind {kind}")),
    }
}

fn soft(r: &mut Reader<String>, tables: &Tables) -> Result<Value<'static>, String> {
    let package = tables.name(r)?;
    tables.name(r)?;
    Ok(Value::Soft(package, crate::container::string(r)?.into()))
}

fn list<'a, T>(
    r: &mut Reader<'a, String>,
    mut item: impl FnMut(&mut Reader<'a, String>) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    let count = r.u32()? as usize;
    // The least an item takes is a byte: a count past the data fails before anything is reserved for it.
    r.require(count, 1)?;
    (0..count).map(|_| item(r)).collect()
}

fn value<'a>(r: &mut Reader<'a, String>, kind: &Kind, tables: &Tables) -> Result<Value<'a>, String> {
    Ok(match kind {
        Kind::Bool => Value::Bool(r.u8()? != 0),
        Kind::Int(bytes, signed) => {
            let bits = r.take(usize::from(*bytes))?.iter().rev().fold(0u64, |v, &b| v << 8 | u64::from(b));
            let shift = 64 - 8 * u32::from(*bytes);
            Value::Int(if *signed { ((bits << shift) as i64) >> shift } else { bits as i64 })
        }
        Kind::F32 => Value::Float(r.f32()?.into()),
        Kind::F64 => Value::Float(number(r, 8)?),
        Kind::Name => Value::Name(tables.name(r)?),
        Kind::Str => string(r)?,
        Kind::Text => text(r, tables)?,
        Kind::Object => Value::Object(tables.object(r.u32()? as i32)),
        Kind::Soft => soft(r, tables)?,
        Kind::Delegate => {
            r.take(12)?;
            Value::Zero
        }
        Kind::Delegates => {
            list(r, |r| r.take(12).map(|_| ()))?;
            Value::Zero
        }
        Kind::Struct(name) => structure(r, name, tables)?,
        Kind::Array(inner) => match (&**inner, plain_size(inner)) {
            (Kind::Struct("ProcMeshVertex"), _) => Value::Vertices(list(r, vertex)?),
            (_, Some(size)) => {
                let count = r.u32()? as usize;
                r.require(count, size)?;
                Value::Numbers(r.take(count * size)?)
            }
            _ => Value::Array(list(r, |r| value(r, inner, tables))?),
        },
        // Sets and maps start with the entries removed from the default.
        Kind::Set(inner) => {
            list(r, |r| value(r, inner, tables))?;
            Value::Array(list(r, |r| value(r, inner, tables))?)
        }
        Kind::Map(key, item) => {
            list(r, |r| value(r, key, tables))?;
            Value::Map(list(r, |r| Ok((value(r, key, tables)?, value(r, item, tables)?)))?)
        }
        Kind::Optional(inner) => match r.u32()? {
            0 => Value::Zero,
            _ => value(r, inner, tables)?,
        },
    })
}

fn structure<'a>(r: &mut Reader<'a, String>, name: &str, tables: &Tables) -> Result<Value<'a>, String> {
    if let Some((count, bytes)) = native(name) {
        let mut out = [0.; 4];
        for v in &mut out[..count] {
            *v = number(r, bytes)?;
        }
        return Ok(Value::Vector(out));
    }
    Ok(match name {
        // The corners and a valid mark.
        "Box" => Value::Numbers(&r.take(49)?[..48]),
        "Box2D" => Value::Numbers(&r.take(33)?[..32]),
        "Matrix" => Value::Numbers(r.take(128)?),
        "SoftObjectPath" | "SoftClassPath" => soft(r, tables)?,
        "GameplayTagContainer" => Value::Array(list(r, |r| tables.name(r).map(Value::Name))?),
        _ => Value::Struct(read(r, name, tables)?),
    })
}

/// A `ProcMeshVertex`: position, normal, tangent, colour and four UV sets, in slot order.
fn vertex(r: &mut Reader<String>) -> Result<Vertex, String> {
    fn numbers<const N: usize>(r: &mut Reader<String>) -> Result<[f32; N], String> {
        let mut out = [0.; N];
        for v in &mut out {
            *v = number(r, 8)? as f32;
        }
        Ok(out)
    }
    let mut out = Vertex::default();
    for (slot, zero) in slots(r)? {
        if zero {
            continue;
        }
        match slot {
            0 => out.position = numbers(r)?,
            1 => out.normal = numbers(r)?,
            2 => {
                // The tangent: a direction and a flag, by slots of its own.
                for (slot, zero) in slots(r)? {
                    match slot {
                        _ if zero => {}
                        0 => drop(numbers::<3>(r)?),
                        _ => drop(r.u8()?),
                    }
                }
            }
            // A colour is stored B, G, R, A.
            3 => {
                let [b, g, red, a] = r.array()?;
                out.colour = [red, g, b, a];
            }
            4..=7 => out.uv[slot - 4] = numbers(r)?,
            _ => return Err(format!("a vertex has no slot {slot}")),
        }
    }
    Ok(out)
}

impl<'a> Value<'a> {
    pub fn number(&self) -> f64 {
        match self {
            Value::Bool(v) => f64::from(u8::from(*v)),
            Value::Int(v) => *v as f64,
            Value::Float(v) => *v,
            _ => 0.,
        }
    }

    pub fn text(&self) -> &str {
        match self {
            Value::Name(v) | Value::Soft(v, _) => v,
            Value::Str(v) => v,
            _ => "",
        }
    }

    pub fn items(&self) -> &[Value<'a>] {
        match self {
            Value::Array(v) => v,
            _ => &[],
        }
    }

    pub fn structure(&self) -> Option<&Props<'a>> {
        match self {
            Value::Struct(v) => Some(v),
            _ => None,
        }
    }

    pub fn object(&self) -> Option<&Object> {
        match self {
            Value::Object(v) => v.as_ref(),
            _ => None,
        }
    }

    pub fn vector(&self) -> [f64; 4] {
        match self {
            Value::Vector(v) => *v,
            _ => [0.; 4],
        }
    }
}

impl<'a> Props<'a> {
    pub fn get(&self, name: &str) -> Option<&Value<'a>> {
        self.0.iter().find(|(n, _)| *n == name).map(|(_, v)| v)
    }

    pub fn iter(&self) -> impl Iterator<Item = &(&'static str, Value<'a>)> {
        self.0.iter()
    }

    /// The number of `name`, or `default` where it is not stored.
    pub fn number(&self, name: &str, default: f64) -> f64 {
        self.get(name).map_or(default, Value::number)
    }

    pub fn bool(&self, name: &str, default: bool) -> bool {
        self.get(name).map_or(default, |v| v.number() != 0.)
    }

    /// The first three numbers of the vector `name`, or `default` where it is not stored.
    pub fn vector(&self, name: &str, default: [f64; 3]) -> [f64; 3] {
        self.get(name).map_or(default, |v| {
            let [x, y, z, _] = v.vector();
            [x, y, z]
        })
    }

    pub fn text(&self, name: &str) -> &str {
        self.get(name).map_or("", Value::text)
    }

    pub fn object(&self, name: &str) -> Option<&Object> {
        self.get(name)?.object()
    }

    pub fn structure(&self, name: &str) -> Option<&Props<'a>> {
        self.get(name)?.structure()
    }

    pub fn items(&self, name: &str) -> &[Value<'a>] {
        self.get(name).map_or(&[], Value::items)
    }

    /// The bytes of the array of plain numbers `name`.
    pub fn numbers(&self, name: &str) -> &'a [u8] {
        match self.get(name) {
            Some(Value::Numbers(bytes)) => bytes,
            _ => &[],
        }
    }
}

/// The floats of an array's bytes.
pub fn floats(bytes: &[u8]) -> impl Iterator<Item = f32> + '_ {
    bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The whole numbers of an array's bytes.
pub fn words(bytes: &[u8]) -> impl Iterator<Item = u32> + '_ {
    bytes.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}
