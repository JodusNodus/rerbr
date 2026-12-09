use crate::runner::Runner;

/// The time keeper after the step, for the autopilot's finish check.
pub fn time_keeper(runner: &Runner) -> rbr_gameplay::timing::TimeKeeper {
    crate::runner::time_keeper(runner.unheld_image())
}

/// The load budget: NGP's when the image holds its runtime, else 1.02's.
pub fn load_substeps(runner: &Runner) -> u32 {
    match runner.unheld_image().ngp_runtime() {
        Some(_) => rbr_gameplay::stage::NGP_LOAD_SUBSTEPS,
        None => rbr_gameplay::stage::LOAD_SUBSTEPS,
    }
}

/// The physics step's maximum time step, for the new game's clock.
pub fn max_time_step(runner: &Runner) -> f32 {
    crate::timekeeper::layout::max_time_step(runner.unheld_image())
}

/// FNV-1a 64-bit hash of the held typed state's named words (`solids` and `lists` hashed directly over their word
/// arrays, car subsystems and core hashed over their Debug representation), independent of image-memory layout.
/// Returns `None` when no typed state is held. Used by `RBR_TYPED_HASH`.
pub fn typed_state_hash(runner: &Runner) -> Option<u64> {
    let sections = typed_state_sections(runner)?;
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for (_, s) in sections {
        h = (h ^ s).wrapping_mul(0x0000_0100_0000_01b3);
    }
    Some(h)
}

/// Per-subsystem typed-state hashes for `RBR_TYPED_HASH` and diagnosing a differing step in `RBR_TYPED_HASH_AT`.
pub fn typed_state_sections(runner: &Runner) -> Option<Vec<(&'static str, u64)>> {
    use std::fmt::{Debug, Write};
    fn hash_debug(v: &impl Debug) -> u64 {
        struct Fnv(u64);
        impl Write for Fnv {
            fn write_str(&mut self, s: &str) -> std::fmt::Result {
                for &b in s.as_bytes() {
                    self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
                }
                Ok(())
            }
        }
        let mut h = Fnv(0xcbf2_9ce4_8422_2325);
        let _ = write!(h, "{v:?}");
        h.0
    }
    runner.with_held(|held| {
        let t = held?;
        Some(vec![
            ("struts", hash_debug(&*t.car.struts.borrow())),
            ("vcu", hash_debug(&t.car.vcu)),
            ("drive", hash_debug(&t.car.drive)),
            ("engine", hash_debug(&t.car.engine)),
            ("tyres", hash_debug(&*t.car.tyres.borrow())),
            ("wheels", hash_debug(&t.car.wheels)),
            ("car_own", hash_debug(&t.car.own)),
            ("collision", {
                let mut h = hash_debug(&*t.car.collision.typed.borrow());
                h = (h ^ t.car.collision.cells.words_hash()).wrapping_mul(0x0000_0100_0000_01b3);
                (h ^ t.car.collision.links.words_hash()).wrapping_mul(0x0000_0100_0000_01b3)
            }),
            ("core", hash_debug(&t.core)),
            ("solids", t.solids.words_hash()),
            ("lists", t.lists.words_hash()),
        ])
    })
}
