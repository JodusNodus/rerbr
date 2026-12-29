//! A tyre held at one input, as on a test rig: what the tests measure a tyre with.

mod capacity;
pub use capacity::capacity;

use crate::wheel::{Force, Input, Surface, Tyre};

impl Surface {
    /// Dry, hard ground of one `class` at the static `friction` level.
    pub fn hard(class: u32, friction: f32) -> Surface {
        Surface { class: [class; 2], friction: [friction; 2], ..Surface::default() }
    }
}

impl Input {
    /// The motion of an upright wheel that rolls freely on `rolling_radius`, m, its contact going at `velocity`, m/s
    /// forward and left. The step, the load, the tyre's size and the surface are the caller's to fill in.
    pub fn rolling(velocity: [f32; 2], rolling_radius: f32) -> Input {
        let [v_forward, v_left] = velocity;
        Input { v_forward, v_left, spin: v_forward / rolling_radius, ..Input::default() }
    }
}

/// The tyre's answer after `steps` steps of `x`.
pub fn settle(tyre: &mut dyn Tyre, x: &Input, steps: usize) -> Force {
    (0..steps).map(|_| tyre.contact(x)).last().unwrap()
}
