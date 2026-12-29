//! Experimental tyre effects. Keep the point and velocity at launch in stage space. Only the ages change after
//! that, on the same clock as the rest of the spray. Rates, sizes, speeds and lifetimes are guesses.

use super::{puddle, Kind, Throw, Water, SPIN, SPLASH_SPEED};
use crate::particles::sim::{to_stage, Rng};
use crate::surface_trials::Trials;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use rbr_math::math::smoothstep;

pub(crate) const MAX_SHEETS: usize = 16;
pub(crate) const MAX_CHUNKS: usize = 192;
pub(crate) const WAVES: usize = 12;

/// The last component of each vector holds age, size, phase or lifetime (see impacts.wgsl).
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct Launch {
    origin: [f32; 4],
    velocity: [f32; 4],
    side: [f32; 4],
    up: [f32; 4],
}

impl Launch {
    fn new(w: &Throw, at: Vec3, velocity: Vec3, size: f32, phase: f32, life: f32) -> Self {
        Self {
            origin: to_stage(at).extend(0.0).to_array(),
            velocity: to_stage(velocity).extend(size).to_array(),
            side: to_stage(w.out).extend(phase).to_array(),
            up: to_stage(w.up).extend(life).to_array(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Impacts {
    pub(crate) sheets: Vec<Launch>,
    pub(crate) chunks: Vec<Launch>,
    /// Newest first. Centre and remaining seconds, zero after the last live ring.
    pub(crate) waves: [[f32; 4]; WAVES],
    next: [f32; 4],
    carry: [f32; 4],
    rng: Rng,
}

impl Default for Impacts {
    fn default() -> Self {
        Self {
            sheets: Vec::new(),
            chunks: Vec::new(),
            waves: [[0.0; 4]; WAVES],
            next: [0.0; 4],
            carry: [0.0; 4],
            rng: Rng::new(0x5eed_0009),
        }
    }
}

impl Impacts {
    pub(super) fn advance(&mut self, dt: f32) {
        for pool in [&mut self.sheets, &mut self.chunks] {
            pool.retain_mut(|hit| {
                hit.origin[3] += dt;
                hit.origin[3] < hit.up[3]
            });
        }
        for ring in self.waves.iter_mut().take_while(|r| r[3] > 0.0) {
            ring[3] = (ring[3] - dt).max(0.0);
        }
        for t in &mut self.next {
            *t -= dt;
        }
    }

    pub(super) fn contact(&mut self, trials: &Trials, wheel: usize, w: &Throw, here: Water, dt: f32) {
        let motion = smoothstep(SPLASH_SPEED, w.speed);
        if here.ground.kind == Kind::Snow {
            if trials.chunks {
                let spin = smoothstep(SPIN, w.slip);
                self.carry[wheel] += dt * here.ground.loose * (40.0 * motion + 76.0 * spin);
                let count = self.carry[wheel].floor();
                self.carry[wheel] -= count;
                for _ in 0..(count as usize).min(MAX_CHUNKS - self.chunks.len()) {
                    let at = w.edges[0].lerp(w.edges[1], self.rng.unit());
                    let speed = motion.max(spin);
                    let lift = (1.0 + self.rng.unit() * 3.2) * speed;
                    let kick = w.out * (0.25 + 4.0 * self.rng.unit()) * speed;
                    let launch = w.velocity * (0.18 + 0.42 * self.rng.unit())
                        + w.up * lift
                        + kick
                        + w.back * w.slip.min(15.0) * self.rng.unit() * 0.42;
                    let radius = 0.009 + self.rng.unit().powi(3) * 0.041;
                    self.chunks.push(Launch::new(w, at, launch, radius, self.rng.unit(), 2.0 * lift / 9.81));
                }
            }
            return;
        }
        let strength = puddle(here.standing) * motion;
        if here.film || strength < 0.025 || self.next[wheel] > 0.0 {
            return;
        }
        self.next[wheel] = 0.075;
        let at = w.edges[0].midpoint(w.edges[1]);
        if trials.wakes {
            self.waves.rotate_right(1);
            self.waves[0] = to_stage(at).extend(0.65).to_array();
        }
        if trials.sheets && self.sheets.len() < MAX_SHEETS {
            let phase = (at.x * 17.0 + at.y * 3.0).sin();
            self.sheets.push(Launch::new(w, at, w.velocity, strength, phase, 0.22));
        }
    }
}
