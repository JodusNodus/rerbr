//! Experimental comparisons only. Set RERBR_SURFACE_TRIALS to "none" or a comma-separated subset to isolate a look.

use std::sync::LazyLock;

#[derive(Default)]
pub(crate) struct Trials {
    pub sheets: bool,
    pub chunks: bool,
    pub ruts: bool,
    pub scatter: bool,
    pub wakes: bool,
}

impl Trials {
    /// The road and the screen-space rays need the same water normal.
    pub fn wake_override(&self) -> (&'static str, f64) {
        ("TYRE_WAKES", f64::from(u8::from(self.wakes)))
    }
}

pub(crate) static TRIALS: LazyLock<Trials> = LazyLock::new(|| {
    let list = std::env::var("RERBR_SURFACE_TRIALS").unwrap_or_else(|_| "all".into());
    let on = |key| list.split(',').map(str::trim).any(|s| s == "all" || s == key);
    Trials { sheets: on("sheets"), chunks: on("chunks"), ruts: on("ruts"), scatter: on("scatter"), wakes: on("wakes") }
});
