//! Snow clumps kicked up by the tyres. Keep the point and velocity at launch in stage space. Only the ages change after
//! that, on the same clock as the rest of the spray. Rates, sizes, speeds and lifetimes are guesses.

use super::{Kind, Launch, Material, Throw, SPIN, SPLASH_SPEED};
use crate::particles::sim::Rng;
use rbr_math::math::smoothstep;

pub(crate) const MAX_CHUNKS: usize = 192;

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
        Launch::advance(&mut self.live, dt);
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
