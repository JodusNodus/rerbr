//! Snow clumps kicked up by the tyres. Keep the point and velocity at launch in stage space. Only the ages change after
//! that, on the same clock as the rest of the spray. Rates, sizes, speeds and lifetimes are guesses.

use super::{Kind, Material, Throw, SPIN, SPLASH_SPEED};
use crate::particles::sim::{to_stage, Rng};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use rbr_math::math::smoothstep;

pub(crate) const MAX_CHUNKS: usize = 192;

/// The last component of each vector holds age, size, phase or lifetime (see clumps.wgsl).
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
pub(crate) struct Clumps {
    pub(crate) live: Vec<Launch>,
    carry: [f32; 4],
    rng: Rng,
}

impl Default for Clumps {
    fn default() -> Self {
        Self { live: Vec::new(), carry: [0.0; 4], rng: Rng::new(0x5eed_0009) }
    }
}

impl Clumps {
    pub(super) fn advance(&mut self, dt: f32) {
        self.live.retain_mut(|hit| {
            hit.origin[3] += dt;
            hit.origin[3] < hit.up[3]
        });
    }

    pub(super) fn contact(&mut self, wheel: usize, w: &Throw, ground: Material, dt: f32) {
        if ground.kind != Kind::Snow {
            return;
        }
        let motion = smoothstep(SPLASH_SPEED, w.speed);
        let spin = smoothstep(SPIN, w.slip);
        self.carry[wheel] += dt * ground.loose * (40.0 * motion + 76.0 * spin);
        let count = self.carry[wheel].floor();
        self.carry[wheel] -= count;
        for _ in 0..(count as usize).min(MAX_CHUNKS - self.live.len()) {
            let at = w.edges[0].lerp(w.edges[1], self.rng.unit());
            let speed = motion.max(spin);
            let lift = (1.0 + self.rng.unit() * 3.2) * speed;
            let kick = w.out * (0.25 + 4.0 * self.rng.unit()) * speed;
            let launch = w.velocity * (0.18 + 0.42 * self.rng.unit())
                + w.up * lift
                + kick
                + w.back * w.slip.min(15.0) * self.rng.unit() * 0.42;
            let radius = 0.009 + self.rng.unit().powi(3) * 0.041;
            self.live.push(Launch::new(w, at, launch, radius, self.rng.unit(), 2.0 * lift / 9.81));
        }
    }
}
