//! A cooked package (`.uasset`, `.umap`) as the containers hold it: its names, what it refers to in other packages and
//! in the game's code, and its exports, the objects in it. The layout and its evidence: `notes/acr.md`, "Packages".
use crate::container::Container;
use crate::content::{Content, Entry};
use crate::props::{self, Props};
use rbr_formats::le::{u32_at, Reader};
use std::collections::HashMap;
use std::sync::Arc;

/// The names of the game's own classes, by the hash packages refer to them with (the `global` container).
pub struct Scripts(HashMap<u64, Arc<str>>);

/// A name's index without the bits that say which table it is in.
const NAME_INDEX: u32 = 0x3fff_ffff;

/// The names of a package or of the global table: lengths first, then the characters.
fn name_batch(r: &mut Reader<String>) -> Result<Vec<Arc<str>>, String> {
    let count = r.u32()? as usize;
    if count == 0 {
        return Ok(Vec::new());
    }
    r.take(12)?;
    r.require(count, 10)?;
    r.take(8 * count)?;
    let lengths = r.take(2 * count)?;
    lengths
        .chunks_exact(2)
        .map(|h| {
            let length = usize::from(u16::from_be_bytes([h[0] & 0x7f, h[1]]));
            if h[0] & 0x80 == 0 {
                return Ok(String::from_utf8_lossy(r.take(length)?).into());
            }
            r.take(r.pos() % 2)?;
            let units: Vec<u16> =
                r.take(2 * length)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            Ok(String::from_utf16_lossy(&units).into())
        })
        .collect()
}

/// A name with its number: `Mesh` and 3 are `Mesh_2`.
fn numbered(name: &Arc<str>, number: u32) -> Arc<str> {
    if number == 0 {
        name.clone()
    } else {
        format!("{name}_{}", number - 1).into()
    }
}

impl Scripts {
    /// The script objects of the `global` container.
    pub fn read(global: &Container) -> Result<Scripts, String> {
        // The script objects are its one chunk with names in it, the largest.
        let sizes = (0..).map_while(|c| global.size(c).ok());
        let (chunk, size) = sizes.enumerate().max_by_key(|(_, s)| *s).ok_or("global.utoc is empty")?;
        let bytes = global.read(chunk as u32, 0..size)?;
        let mut r = Reader::<String>::new(&bytes);
        let names = name_batch(&mut r)?;
        let count = r.u32()? as usize;
        r.require(count, 32)?;
        let mut out = HashMap::with_capacity(count);
        for _ in 0..count {
            let [name, number, low, high, ..] = r.words::<8>()?;
            let name = names.get((name & NAME_INDEX) as usize).ok_or("a script object has no name")?;
            out.insert(u64::from(high) << 32 | u64::from(low), numbered(name, number));
        }
        Ok(Scripts(out))
    }

    /// For tests: a table of the given names.
    #[cfg(test)]
    pub fn of(names: &[(u64, &str)]) -> Scripts {
        Scripts(names.iter().map(|(hash, name)| (*hash, (*name).into())).collect())
    }
}

/// What an object reference points at.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Object {
    /// An export of the same package.
    Export(usize),
    /// Something in the game's code, by its name.
    Script(Arc<str>),
    /// The asset of another package, by the package's path.
    Package(Arc<str>),
}

impl Object {
    /// The other package's path.
    pub fn package(&self) -> Option<&Arc<str>> {
        match self {
            Object::Package(path) => Some(path),
            _ => None,
        }
    }
}

/// An object in a package.
#[derive(Clone, Debug)]
pub struct Export {
    pub name: Arc<str>,
    /// The object it lies in (a component's actor).
    pub outer: Option<usize>,
    pub class: Option<Object>,
    offset: u64,
    size: u64,
}

impl Export {
    /// The name of its class in the game's code; empty for a blueprint's, which lies in a package.
    pub fn class_name(&self) -> &str {
        match &self.class {
            Some(Object::Script(name)) => name,
            _ => "",
        }
    }

    /// Whether its class is a blueprint's of that name (`.../BC_Start.BC_Start_C`: the package is named as the class).
    pub fn is_blueprint(&self, name: &str) -> bool {
        self.class.as_ref().and_then(Object::package).is_some_and(|p| p.rsplit('/').next() == Some(name))
    }

    pub fn size(&self) -> u64 {
        self.size
    }
}

/// Where a block of bulk data (a texture's level, a mesh's buffers) lies.
#[derive(Clone, Copy, Debug)]
pub struct Bulk {
    offset: u64,
    size: u64,
    flags: u32,
}

impl Bulk {
    /// It follows its place in the object's own data, not in the `.ubulk` file.
    const INLINE: u32 = 0x40;
    /// It is in a file of its own that the game only has where it is wanted (`.uptnl`).
    const OPTIONAL: u32 = 0x800;
}

/// The package's tables, without its objects' data.
pub struct Tables {
    pub names: Vec<Arc<str>>,
    bulk: Vec<Bulk>,
    imports: Vec<Option<Object>>,
    pub exports: Vec<Export>,
}

impl Tables {
    /// The size of the header (what [`Tables::parse`] needs), from the package's first bytes.
    pub fn header_size(start: &[u8]) -> Result<u64, String> {
        match (u32_at(start, 0), u32_at(start, 4)) {
            (Some(0), Some(size)) => Ok(size.into()),
            (Some(_), _) => Err("a package with its own versions, not a cooked one".into()),
            _ => Err("the package is cut short".into()),
        }
    }

    pub fn parse(bytes: &[u8], scripts: &Scripts) -> Result<Tables, String> {
        let header = Self::header_size(bytes)?;
        let mut r = Reader::<String>::new(bytes);
        let w = r.words::<15>()?.map(|v| v as usize);
        let names = name_batch(&mut r)?;
        let pad = r.words::<2>()?[0] as usize;
        r.take(pad)?;
        let size = r.words::<2>()?[0] as usize;
        let bulk = r.take(size)?.chunks_exact(32).map(|b| {
            let quad = |at: usize| u64::from_le_bytes(std::array::from_fn(|i| b[at + i]));
            Bulk { offset: quad(0), size: quad(16), flags: quad(24) as u32 }
        });
        let bulk = bulk.collect();
        let (import_at, export_at, export_end, package_names) = (w[7], w[8], w[13], w[12]);
        let slice = |from: usize, to: usize| bytes.get(from..to).ok_or("a package table lies outside its header");
        // The other packages' names, then their numbers.
        let mut r = Reader::<String>::at(bytes, package_names)?;
        let packages = name_batch(&mut r)?;
        let numbers = r.u32s(packages.len())?;
        let packages: Vec<Arc<str>> = packages.iter().zip(numbers).map(|(name, n)| numbered(name, n)).collect();
        // The top two bits say what a reference is; all ones is none.
        let object = |v: u64| -> Result<Option<Object>, String> {
            Ok(match v >> 62 {
                _ if v == u64::MAX => None,
                0 => Some(Object::Export(v as usize)),
                1 => Some(Object::Script(scripts.0.get(&v).cloned().unwrap_or_else(|| "?".into()))),
                2 => {
                    let at = (v >> 32) as u32 & NAME_INDEX;
                    Some(Object::Package(packages.get(at as usize).ok_or("an import names no package")?.clone()))
                }
                _ => return Err("an unknown kind of reference".into()),
            })
        };
        let quad = |b: &[u8]| u64::from_le_bytes(std::array::from_fn(|i| b[i]));
        let imports =
            slice(import_at, export_at)?.chunks_exact(8).map(|b| object(quad(b))).collect::<Result<_, _>>()?;
        let exports = slice(export_at, export_end)?
            .chunks_exact(72)
            .map(|b| {
                let word = |at: usize| u32::from_le_bytes(std::array::from_fn(|i| b[at + i]));
                let name = names.get((word(16) & NAME_INDEX) as usize).ok_or("an export has no name")?;
                Ok(Export {
                    name: numbered(name, word(20)),
                    outer: match object(quad(&b[24..]))? {
                        Some(Object::Export(at)) => Some(at),
                        _ => None,
                    },
                    class: object(quad(&b[32..]))?,
                    offset: header.checked_add(quad(b)).ok_or("an export lies outside the package")?,
                    size: quad(&b[8..]),
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Tables { names, bulk, imports, exports })
    }

    /// The object of a property's reference: positive for an export, negative for an import, 0 for none.
    pub fn object(&self, reference: i32) -> Option<Object> {
        match reference {
            0 => None,
            r if r > 0 => Some(Object::Export(r as usize - 1)),
            r => self.imports.get(r.unsigned_abs() as usize - 1).cloned().flatten(),
        }
    }

    /// The text of a name in the data: its index and number.
    pub fn name(&self, r: &mut Reader<String>) -> Result<Arc<str>, String> {
        let [index, number] = r.words::<2>()?;
        let name = self.names.get((index & NAME_INDEX) as usize);
        name.map(|n| numbered(n, number)).ok_or_else(|| format!("name {index} of {}", self.names.len()))
    }
}

/// An installed package: its tables, and its objects' data read as they are asked for (a stage's level is over a
/// gigabyte).
pub struct Package<'a> {
    pub path: String,
    content: &'a Content,
    entry: Entry,
    pub tables: Tables,
}

impl<'a> Package<'a> {
    pub fn open(content: &'a Content, path: &str) -> Result<Package<'a>, String> {
        Self::version(content, path, content.package(path)?)
    }

    /// The version `entry` of the package `path` ([`Content::versions`]).
    pub fn version(content: &'a Content, path: &str, entry: Entry) -> Result<Package<'a>, String> {
        let named = |e: String| format!("{path}: {e}");
        let size = content.size(entry)?;
        let header = Tables::header_size(&content.read(entry, 0..size.min(8))?).map_err(named)?;
        let tables = Tables::parse(&content.read(entry, 0..header)?, &content.scripts).map_err(named)?;
        Ok(Package { path: path.to_owned(), content, entry, tables })
    }

    pub fn exports(&self) -> &[Export] {
        &self.tables.exports
    }

    /// The first export of the class `class`.
    pub fn first(&self, class: &str) -> Option<usize> {
        self.exports().iter().position(|e| e.class_name() == class)
    }

    /// The data of the export `at`.
    pub fn data(&self, at: usize) -> Result<Vec<u8>, String> {
        let e = self.exports().get(at).ok_or_else(|| format!("{}: no export {at}", self.path))?;
        let end = e.offset.checked_add(e.size).ok_or("an export lies outside the package")?;
        self.content.read(self.entry, e.offset..end)
    }

    /// The bulk data whose number stands at `r`, which an object's data has next: its bytes, from there or from the
    /// package's `.ubulk` file. `None` where the game's files leave it out.
    pub fn bulk(&self, r: &mut Reader<String>) -> Result<Option<Vec<u8>>, String> {
        let number = r.u32()?;
        let bulk =
            self.tables.bulk.get(number as usize).ok_or_else(|| format!("{}: no bulk data {number}", self.path))?;
        if bulk.flags & Bulk::INLINE != 0 {
            return Ok(Some(r.take(bulk.size as usize)?.to_vec()));
        }
        let Some(file) = self.content.bulk(&self.path).filter(|_| bulk.flags & Bulk::OPTIONAL == 0) else {
            return Ok(None);
        };
        let end = bulk.offset.checked_add(bulk.size).ok_or("bulk data lies outside its file")?;
        self.content.read(file, bulk.offset..end).map(Some)
    }

    /// The properties at the start of the export `at`'s data, read as `class` lists them, and where they end.
    pub fn props_as<'d>(&self, at: usize, class: &str, data: &'d [u8]) -> Result<(Props<'d>, usize), String> {
        let mut r = Reader::<String>::new(data);
        let props = props::read(&mut r, class, &self.tables)
            .map_err(|e| format!("{}: {} ({class}): {e}", self.path, self.exports()[at].name))?;
        Ok((props, r.pos()))
    }

    /// [`Package::props_as`] its own class.
    pub fn props<'d>(&self, at: usize, data: &'d [u8]) -> Result<(Props<'d>, usize), String> {
        self.props_as(at, self.exports()[at].class_name(), data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_package_is_an_error() {
        let object = |class, outer| crate::testing::Object { class, outer, data: vec![1, 2, 3] };
        let file = crate::testing::package(&[object("Level", None), object("StaticMeshActor", Some(0))], &[8]);
        let scripts = Scripts::of(&[(1 << 62, "Level"), (1 << 62 | 1, "StaticMeshActor")]);
        let tables = Tables::parse(&file, &scripts).unwrap();
        let got: Vec<_> = tables.exports.iter().map(|e| (e.class_name(), e.outer, e.size)).collect();
        assert_eq!(got, [("Level", None, 3), ("StaticMeshActor", Some(0), 3)]);
        rbr_formats::damage::never_panics(&file, &[0, 0x7f, 0xff], |b| drop(Tables::parse(b, &scripts)));
    }
}
