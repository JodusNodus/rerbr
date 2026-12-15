//! A hash line of each live picture's fields, for comparing two builds where a change must leave what presentation
//! reads as it was (`scripts/same-build.sh`): `$RBR_PICTURE_HASH` names the file, one line a picture.

use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufWriter, Write};
use std::sync::{Mutex, OnceLock};

use super::picture::Picture;

static OUT: OnceLock<Option<Mutex<BufWriter<File>>>> = OnceLock::new();

/// Appends `picture`'s line when `$RBR_PICTURE_HASH` is set.
pub fn record(picture: &Picture) {
    let out = OUT.get_or_init(|| {
        let path = std::env::var_os("RBR_PICTURE_HASH")?;
        Some(Mutex::new(BufWriter::new(File::create(path).expect("RBR_PICTURE_HASH: the file"))))
    });
    let Some(out) = out else { return };
    let mut out = out.lock().unwrap();
    writeln!(out, "{}", line(picture)).expect("RBR_PICTURE_HASH: write");
}

/// Flushes the picture hash file when `$RBR_PICTURE_HASH` is set.
pub fn flush() {
    if let Some(Some(out)) = OUT.get() {
        out.lock().unwrap().flush().expect("RBR_PICTURE_HASH: flush");
    }
}

/// Each field's name, hash and length.
fn line(p: &Picture) -> String {
    let scenery: Vec<u8> = p
        .scenery
        .iter()
        .flat_map(|s| {
            s.handle
                .to_le_bytes()
                .into_iter()
                .chain(s.position.into_iter().chain(s.orientation).flat_map(f32::to_le_bytes))
        })
        .collect();
    let fields: [(&str, &[u8]); 19] = [
        ("body", &p.body),
        ("hud", &p.hud),
        ("damage", &p.damage),
        ("tyres", &p.tyres),
        ("events", &p.events),
        ("detached", &p.detached),
        ("doors", &p.doors),
        ("splits", &p.splits),
        ("steering", &p.steering),
        ("sound", &p.sound),
        ("pace", &p.pace),
        ("dash", &p.dash),
        ("flow", &p.flow),
        ("ngp_sound", &p.ngp_sound),
        ("gearbox", &p.gearbox),
        ("hub", &p.hub),
        ("fmod", &p.fmod_block),
        ("carried", &p.carried),
        ("scenery", &scenery),
    ];
    let hash = |bytes: &[u8]| {
        let mut h = DefaultHasher::new();
        bytes.hash(&mut h);
        h.finish()
    };
    fields.iter().map(|(name, bytes)| format!("{name}={:x}/{}", hash(bytes), bytes.len())).collect::<Vec<_>>().join(" ")
}
