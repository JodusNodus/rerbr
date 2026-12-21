//! The character scripts the exe finds for a stage's `(2, 14)` items (`Root/Scripts.rbz`, a rally's folder in it, and an
//! RSF stage's own `CustomData/Scripts` over them), parsed on demand ([`crate::lua`]). Shared by the renderer, which runs
//! them, and the physics host, which only asks what [`Scripts::collides`] says (rbr-recomp `notes/stage-characters.md`).

use crate::data::Data;
use crate::lua::{self, Chunk};
use crate::{exe_data, rbz, rsf, stage_files};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

/// `E01FrontendName` (0x43cd60): the `.data` table of script folders, one per ten maps (`"arctic"` for 10-19).
const RALLY_FOLDERS: u32 = 0x007C_03DC;
/// The table's last rally entry (`rallyschool`, maps 70-79); the entries after it are not folders.
const RALLY_FOLDER_LAST: u32 = 7;

/// The rally's script folder for map `map`, from the 1.02 exe's table (`exe_data`). Empty when the entry is missing.
pub fn rally_folder(map: u32) -> String {
    let index = map / 10;
    if index > RALLY_FOLDER_LAST {
        return String::new();
    }
    exe_data::u32(RALLY_FOLDERS + 4 * index).and_then(exe_data::c_str).unwrap_or_default()
}

/// The scripts archive (the 1.02 patch's when present, else the retail one patched as 1.02), by lowercase path.
pub struct Scripts {
    files: HashMap<String, Vec<u8>>,
    parsed: HashMap<String, Option<Arc<Chunk>>>,
}

impl Scripts {
    pub fn open(data: &Data) -> Result<Scripts, String> {
        let path =
            data.resolve("Scripts.rbz").or_else(|| data.resolve("Root/Scripts.rbz")).ok_or("Scripts.rbz: not found")?;
        let mut zip = rbz::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut files = HashMap::new();
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
            let name = entry.name().map_err(|e| e.to_string())?.to_ascii_lowercase();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            files.insert(name.replace('\\', "/"), bytes);
        }
        // The 1.02 patch's one script change: the `1a` can loads the `1b` model (the retail disc has both).
        if let Some(bytes) = files.get_mut("scripts/load_sp_redbull_can1a.lua") {
            *bytes = String::from_utf8_lossy(bytes).replace("REDBULL_CAN1a_01", "REDBULL_CAN1b_01").into_bytes();
        }
        Ok(Scripts { files, parsed: HashMap::new() })
    }

    /// The archive with stage `name`'s own scripts over it, when it is an RSF stage with an `AnimationPath`.
    pub fn for_stage(data: &Data, name: &str) -> Result<Scripts, String> {
        let mut scripts = Scripts::open(data)?;
        if let Some(folder) = stage_files::folder(name) {
            if let Some(path) = rsf::open(folder).ok().and_then(|s| s.animation_path) {
                scripts.overlay(&stage_files::in_dir(folder, &path).unwrap_or(folder.join(path)).join("Scripts"));
            }
        }
        Ok(scripts)
    }

    /// Adds the `.lua` files of `dir` as `scripts/<file>`, over the archive's: a community stage's own scripts
    /// (RallySimFans's `AnimationPath`, `<stage folder>/CustomData/Scripts`; ours, RSF's lookup is not traced).
    fn overlay(&mut self, dir: &Path) {
        for path in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_ascii_lowercase) else { continue };
            if let (true, Ok(bytes)) = (name.ends_with(".lua"), std::fs::read(&path)) {
                self.files.insert(format!("scripts/{name}"), bytes);
            }
        }
    }

    /// `E01ResolveA` (0x43cdd0): `scripts/<folder>/<file>` when it exists, else `scripts/<file>`. Only the item path's
    /// file name counts (`CArchivePath::m_file`), so `.../SCRIPTS/NEW/X.LUA` reads `scripts/x.lua` too.
    pub fn resolve(&self, folder: &str, item_path: &str) -> Option<String> {
        let file = item_path.rsplit(['/', '\\']).next()?.to_ascii_lowercase();
        let candidates = [format!("scripts/{folder}/{file}"), format!("scripts/{file}")];
        candidates.into_iter().find(|p| self.files.contains_key(p))
    }

    pub fn chunk(&mut self, path: &str) -> Option<Arc<Chunk>> {
        if let Some(parsed) = self.parsed.get(path) {
            return parsed.clone();
        }
        let parsed = self.files.get(path).and_then(|bytes| lua::parse(bytes).ok()).map(Arc::new);
        self.parsed.insert(path.to_owned(), parsed.clone());
        parsed
    }

    /// Whether the load script `item_path` (as a `(2, 14)` item names it) of rally `folder` gives its character a
    /// collision box: its `CreateCollisionMesh()` returns a nonzero number (`E03AnimImpl::LoadAnim`, 0x445090; a script
    /// without the function has none). The retail scripts all return a constant.
    pub fn collides(&mut self, folder: &str, item_path: &str) -> bool {
        let chunk = self.resolve(folder, item_path).and_then(|path| self.chunk(&path));
        chunk.and_then(|c| c.returns("CreateCollisionMesh")).is_some_and(|n| n != 0.0)
    }
}
