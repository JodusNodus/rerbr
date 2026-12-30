//! Files that cannot be opened, with the reason. An installer's reader would replace the installer line.

use std::path::Path;

use rbr_lang::t;

use super::{Fail, Source};

pub fn installer() -> &'static str {
    t!("content.installer")
}

pub fn open(path: &Path) -> Option<Result<Box<dyn Source>, Fail>> {
    let name = path.to_string_lossy().to_ascii_lowercase();
    let refused = !path.is_dir() && [".exe", ".msi"].iter().any(|e| name.ends_with(e));
    refused.then(|| Err(installer().into()))
}
