//! Test installs: containers with packages made here, in the layout `container` and `package` read.
use crate::content::Content;
use std::path::{Path, PathBuf};

pub fn words(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// A string as the containers and the objects have it: its length, its bytes and a NUL.
pub fn string(text: &str) -> Vec<u8> {
    [&words(&[text.len() as u32 + 1])[..], text.as_bytes(), &[0]].concat()
}

/// An object without properties up to where its own data starts: the empty list and no id.
pub const PLAIN: [u8; 6] = [0, 1, 0, 0, 0, 0];

/// The classes the test packages' objects can have, by their place here.
const CLASSES: [&str; 4] = ["Level", "StaticMeshActor", "Texture2D", "StaticMesh"];

fn names(list: &[&str]) -> Vec<u8> {
    let lengths = list.iter().flat_map(|n| (n.len() as u16).to_be_bytes()).collect::<Vec<u8>>();
    let head = [words(&[list.len() as u32]), vec![0; if list.is_empty() { 0 } else { 12 + 8 * list.len() }]].concat();
    [head, lengths, list.concat().into_bytes()].concat()
}

/// An object of a test package: its class, the object it lies in and its data.
pub struct Object {
    pub class: &'static str,
    pub outer: Option<usize>,
    pub data: Vec<u8>,
}

/// A package of `objects`, whose bulk data, of these sizes, lies in the objects' own data.
pub fn package(objects: &[Object], bulk: &[usize]) -> Vec<u8> {
    let quad = |v: u64| v.to_le_bytes().to_vec();
    let mut tables = [vec![0; 60], names(&["Object"]), vec![0; 8], quad(32 * bulk.len() as u64)].concat();
    for size in bulk {
        tables.extend([quad(0), quad(u64::MAX), quad(*size as u64), quad(0x40)].concat());
    }
    let imports = tables.len();
    let mut at = 0;
    for object in objects {
        let class = CLASSES.iter().position(|c| *c == object.class).expect("a class of the test installs") as u64;
        let outer = object.outer.map_or(u64::MAX, |o| o as u64);
        let mut export =
            [quad(at), quad(object.data.len() as u64), quad(0), quad(outer), quad(1 << 62 | class)].concat();
        export.resize(72, 0);
        tables.extend(export);
        at += object.data.len() as u64;
    }
    let exports = tables.len();
    tables.extend(names(&[]));
    for (word, value) in [(1, tables.len()), (7, imports), (8, imports), (12, exports), (13, exports)] {
        tables[4 * word..4 * word + 4].copy_from_slice(&(value as u32).to_le_bytes());
    }
    objects.iter().fold(tables, |file, object| [file, object.data.clone()].concat())
}

/// The table of contents of a container with these files, unpacked in a block each, and its data.
pub fn container(files: &[(&str, &[u8])]) -> (Vec<u8>, Vec<u8>) {
    const BLOCK: u64 = 1 << 20;
    let count = files.len() as u32;
    let big = |v: u64| v.to_be_bytes()[3..].to_vec();
    let little = |v: u64, bytes: usize| v.to_le_bytes()[..bytes].to_vec();
    let (mut chunks, mut blocks, mut data) = (Vec::new(), Vec::new(), Vec::new());
    for (i, (_, bytes)) in files.iter().enumerate() {
        let size = bytes.len() as u64;
        chunks.extend([big(i as u64 * BLOCK), big(size)].concat());
        blocks.extend([little(data.len() as u64, 5), little(size, 3), little(size, 3), vec![0]].concat());
        data.extend_from_slice(bytes);
        data.resize(data.len().next_multiple_of(16), 0);
    }
    // One folder with every file in it, each named by its whole path.
    let next = |i: u32| if i + 1 < count { i + 1 } else { u32::MAX };
    let mut index = [string("../../../"), words(&[1, u32::MAX, u32::MAX, u32::MAX, 0, count])].concat();
    (0..count).for_each(|i| index.extend(words(&[i, next(i), i])));
    index.extend(words(&[count]));
    files.iter().for_each(|(name, _)| index.extend(string(name)));
    let mut table = [&b"-==--==--==--==-"[..], &[8, 0, 0, 0]].concat();
    table.extend(words(&[144, count, count, 12, 0, 32, BLOCK as u32, index.len() as u32, 1]));
    table.extend([vec![0; 24 + 4 + 4], little(u64::MAX, 8)].concat());
    table.resize(144 + 12 * files.len(), 0);
    ([table, chunks, blocks, index].concat(), data)
}

/// An install in a folder of its own, removed with it.
pub struct Install {
    pub folder: PathBuf,
}

impl Install {
    pub fn new(name: &str) -> Install {
        let folder = std::env::temp_dir().join(format!("rerbr-acr-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let install = Install { folder };
        // The names of the game's classes.
        let mut table = [names(&CLASSES), words(&[CLASSES.len() as u32])].concat();
        for i in 0..CLASSES.len() as u32 {
            table.extend(words(&[i, 0, i, 1 << 30, 0, 0, 0, 0]));
        }
        install.add("global", &[("", &table)]);
        install
    }

    /// Adds a container to its `Paks` folder.
    pub fn add(&self, name: &str, files: &[(&str, &[u8])]) {
        let path = self.folder.join("acr/Content/Paks").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let (table, data) = container(files);
        std::fs::write(path.with_extension("utoc"), table).unwrap();
        std::fs::write(path.with_extension("ucas"), data).unwrap();
    }

    pub fn open(&self) -> Content {
        Content::open(Path::new(&self.folder), &[]).unwrap()
    }
}

impl Drop for Install {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}
