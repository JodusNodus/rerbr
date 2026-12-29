//! Short sections of the sheet pushed out by the leading tyres. Keep them where the tyre met the surface so
//! they peel away as the car passes. Spacing, lift, depth response and the share that becomes mist are guesses.

use super::{Launch, Throw, SPLASH_SPEED};
use crate::particles::sim::Rng;
use glam::Vec3;
use rbr_math::math::smoothstep;

pub(crate) const MAX_SHEETS: usize = 64;
const SPACING: f32 = 0.36;

#[derive(Debug, Clone)]
pub(crate) struct Sheets {
    pub(crate) live: Vec<Launch>,
    last: [Option<Vec3>; 2],
    rng: Rng,
}

impl Default for Sheets {
    fn default() -> Self {
        Self { live: Vec::new(), last: [None; 2], rng: Rng::new(0x5eed_0010) }
    }
}

impl Sheets {
    pub(super) fn contact(&mut self, wheel: usize, w: &Throw, depth: f32, water: f32, film: bool, dt: f32) -> bool {
        let Some(last) = self.last.get_mut(wheel) else { return false };
        let motion = smoothstep(SPLASH_SPEED, w.speed);
        if film || water * motion < 0.06 {
            *last = None;
            return false;
        }
        let at = (w.edges[0] + w.edges[1]) * 0.5;
        // Subdivide a long step, but never draw a ribbon across a jump or a seek.
        let from = last.unwrap_or(at);
        let distance = at.distance(from);
        let first = last.is_none() || distance > w.speed * dt + 2.0 * SPACING;
        let count = if first { 1 } else { (distance / SPACING) as usize };
        let full = smoothstep([0.004, 0.14], depth);
        let strength = water.sqrt() * motion.sqrt() * (0.32 + 0.68 * full.sqrt());
        // On a fast, sustained crossing keep the leading edge and retire the oldest spray first.
        let count = count.min(MAX_SHEETS);
        let expired = (self.live.len() + count).saturating_sub(MAX_SHEETS);
        self.live.drain(..expired);
        for i in 1..=count {
            let t = if first { 1.0 } else { i as f32 * SPACING / distance };
            let p = from.lerp(at, t);
            let life = 0.18 + 0.33 * strength;
            let mut section = Launch::new(w, p, w.velocity, strength, self.rng.unit(), life);
            section.origin[3] = dt * (1.0 - t);
            self.live.push(section);
            *last = Some(p);
        }
        true
    }
}
