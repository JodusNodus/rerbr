//! Belgian sign faces: the SVGs of the signs the stage uses, fetched from Wikimedia Commons
//! (Category:SVG road signs in Belgium and its subcategories, public domain only), rasterised once with `rsvg-convert`
//! and kept in `signs-be/` (local, never committed) with a `SOURCES.json`. `build --sign-faces DIR` textures the
//! existing procedural plates with them in place of the flat colours (the geometry is unchanged); without the flag the
//! plates stay flat.
use crate::props::SignCode;
use rbr_btb_writer::textures::Image;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A rasterised face: the PNG's RGBA texels (the SVG's transparent surround stays transparent).
pub type Face = Image;

/// The faces in `dir` (`<code>.png`), loaded once each.
pub struct SignFaces {
    dir: PathBuf,
    cache: RefCell<HashMap<SignCode, Option<Face>>>,
}

impl SignFaces {
    /// Reads the faces in `dir`.
    pub fn load(dir: &Path) -> Result<Self, String> {
        if !dir.is_dir() {
            return Err(format!("{}: no sign faces (see notes/track-maker.md)", dir.display()));
        }
        Ok(Self { dir: dir.to_owned(), cache: Default::default() })
    }

    /// The face for `code`, `None` when its file is missing or does not decode.
    pub fn get(&self, code: SignCode) -> Option<Face> {
        if let Some(hit) = self.cache.borrow().get(&code) {
            return hit.clone();
        }
        let bytes = std::fs::read(self.dir.join(format!("{}.png", code.as_str()))).ok()?;
        let face = rbr_btb_writer::textures::decode(&bytes);
        self.cache.borrow_mut().insert(code, face.clone());
        face
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_btb_writer::gltf::tests::temp_dir;

    #[test]
    fn a_missing_face_is_none_and_a_missing_folder_is_an_error() {
        let root = temp_dir("signfaces");
        let faces = SignFaces::load(&root).unwrap();
        assert!(faces.get(SignCode::B1).is_none());
        // A missing file is remembered, not re-read (still none after one appears: the cache).
        std::fs::write(root.join("B1.png"), b"not a png").unwrap();
        assert!(faces.get(SignCode::B1).is_none());
        assert!(SignFaces::load(&root.join("nowhere")).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
