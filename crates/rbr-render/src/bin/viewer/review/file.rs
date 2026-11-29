//! The review file: comments pinned on a stage's views, kept as JSON. Unknown fields (of the file and of each comment)
//! are kept when it is rewritten, so the parent agent's notes survive.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// The file's format version.
pub const VERSION: u32 = 1;
/// The statuses a comment takes, in the order the panel offers them.
pub const STATUSES: [&str; 4] = ["open", "fixed", "wontfix", "question"];

/// A ray through a pixel: its origin and unit direction, viewer-world metres.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Ray {
    pub origin: [f64; 3],
    pub direction: [f64; 3],
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Comment {
    pub id: u64,
    /// Local time, ISO 8601 with the offset.
    pub created: String,
    /// The stage's folder name.
    pub stage: String,
    /// What identifies the build the comment was made on.
    pub build: String,
    /// The full stage's route distance (a piece's driveline s plus `s_offset`).
    pub s: f64,
    /// `EX,EY,EZ,FX,FY,FZ`, the viewer's `--camera` format (viewer-world: x, up, north).
    pub camera: String,
    /// Horizontal field of view, degrees.
    pub fov: f64,
    /// The picked ground point (viewer-world), if the comment points at one.
    pub point: Option<[f64; 3]>,
    pub ray: Option<Ray>,
    pub text: String,
    /// One of [`STATUSES`] (others are kept as they are).
    pub status: String,
    /// Relative to the review file's folder.
    pub screenshot: String,
    /// Written by the parent: the shot after the fix, relative to the review file's folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// Written by the parent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ReviewFile {
    pub version: u32,
    pub comments: Vec<Comment>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for ReviewFile {
    fn default() -> Self {
        ReviewFile { version: VERSION, comments: Vec::new(), extra: Map::new() }
    }
}

/// What the user changed that a reload must not lose: comment ids with a new text, and with a new status.
#[derive(Default, Debug)]
pub struct Pending {
    pub text: HashSet<u64>,
    pub status: HashMap<u64, String>,
}

impl ReviewFile {
    pub fn parse(text: &str) -> Result<ReviewFile, String> {
        let mut file: ReviewFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        for c in &mut file.comments {
            if c.status.is_empty() {
                c.status = STATUSES[0].to_owned();
            }
        }
        Ok(file)
    }

    pub fn load(path: &Path) -> Result<ReviewFile, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        ReviewFile::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a review file serialises") + "\n"
    }

    /// Writes the file whole through a temporary beside it, so a reader never sees half of it.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, self.to_json()).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The next comment id: one past the greatest.
    pub fn next_id(&self) -> u64 {
        self.comments.iter().map(|c| c.id).max().unwrap_or(0) + 1
    }

    /// Takes `disk` as the file, but keeps what the user changed and has not written (`pending`) and the comments
    /// with such changes the disk lost.
    pub fn merge(&mut self, mut disk: ReviewFile, pending: &Pending) {
        for kept in &self.comments {
            let changed = pending.text.contains(&kept.id) || pending.status.contains_key(&kept.id);
            match disk.comments.iter_mut().find(|c| c.id == kept.id) {
                Some(c) => {
                    if pending.text.contains(&kept.id) {
                        c.text.clone_from(&kept.text);
                    }
                    if let Some(status) = pending.status.get(&kept.id) {
                        c.status.clone_from(status);
                    }
                }
                None if changed => disk.comments.push(kept.clone()),
                None => {}
            }
        }
        disk.comments.sort_by_key(|c| c.id);
        *self = disk;
    }
}
