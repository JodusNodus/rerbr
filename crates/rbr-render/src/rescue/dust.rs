//! The helicopter's dust: `CRescueHelicopter::Burst` (0x49bf90) throws the map's smoke from the ground under the
//! helicopter ([`Burst`], [`smoke`]).

use crate::characters::random::CrtRand;
use glam::Vec3;

/// A particle of the dust: the playback frame it is thrown on, its point and velocity (physics axes).
pub type Thrown = (usize, Vec3, Vec3);

/// The helicopter's dust on a map ([`smoke`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Smoke {
    pub emitter: &'static str,
    /// `Activate` writes it into the emitter's particle class at `+0x6c`: the intermediate colour's alpha (the
    /// class's colours are read from `+0x50` by `E83_Read13`, 0x5dfb50: start RGBA, the set-in at `+0x80`, then the
    /// intermediate and the end RGBA).
    pub mid_alpha: f32,
}

/// `Activate`'s smoke by rally (the map's tens, index `map / 10 - 1` of its two stack tables): Arctic, Pirelli
/// (British), Canberra, Mont Blanc (the British emitter again), Hokkaido and Ramada; the alphas are 0x72f674,
/// 0x72f664, 0x730888, 0x730884 and 0x72f428 twice.
const SMOKES: [Smoke; 6] = [
    Smoke { emitter: "ar_smoke_b_emitter", mid_alpha: 0.7 },
    Smoke { emitter: "br2_fakesmoke_a_emitter", mid_alpha: 0.4 },
    Smoke { emitter: "au_fakesmoke_a_emitter", mid_alpha: 0.25 },
    Smoke { emitter: "br2_fakesmoke_a_emitter", mid_alpha: 0.075 },
    Smoke { emitter: "ho_DAMP_fakesmoke_emitter", mid_alpha: 0.2 },
    Smoke { emitter: "us1_fakesmoke_a_emitter", mid_alpha: 0.2 },
];
/// `Activate` scales the emitter's particle class's life (`+0xb0`) by this (0x72f428).
pub const SMOKE_LIFE: f32 = 0.2;
/// `Burst`: particles per second of its timer (0x72f5f8), the full rate below this height over the ground (0x730898
/// = 1/30), the speed they leave at (0x730894) and their upward speed (0x7307f8).
const BURST_RATE: f32 = 60.0;
const BURST_HEIGHT: f32 = 30.0;
const BURST_SPEED: f32 = 15.0;
const BURST_UP: f32 = 0.5;
/// The ground probe's hit is lifted by this (0x72b068) before the particles start there.
pub const BURST_LIFT: f32 = 0.1;

/// The helicopter's smoke on map `map` (`Activate`; none outside the six rallies).
pub fn smoke(map: u32) -> Option<Smoke> {
    SMOKES.get((map / 10).checked_sub(1)? as usize).copied()
}

/// `CRescueHelicopter::Burst` (0x49bf90): the dust the rotor blows off the ground under the helicopter.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Burst {
    /// +0x64: the time since `Activate`.
    time: f32,
    /// +0x68: the time of the last throw.
    last: f32,
}

impl Burst {
    /// One frame of `dt` seconds with the helicopter `height` over the ground under it (`None`: the probe 100 m down
    /// found none): how many particles to throw. They come in 60 a second, at least two at a time, all of them up to
    /// 30 m over the ground and fewer above (none from 30.1 m).
    pub fn tick(&mut self, dt: f32, height: Option<f32>) -> u32 {
        self.time += dt;
        let n = ((self.time - self.last) * BURST_RATE) as i32;
        if n < 2 {
            return 0;
        }
        self.last = self.time;
        let Some(height) = height else { return 0 };
        let f = (1.0 - (height - BURST_LIFT) * (1.0 / BURST_HEIGHT)).clamp(0.0, 1.0);
        ((n as f32 * f) as i32).max(0) as u32
    }
}

/// A thrown particle's velocity (physics axes): a random horizontal direction from two `rand()`s, scaled to 15 m/s
/// over its length with the upward 0.5, then 0.5 up. Ours: the first particle of a throw takes 0.5 for that
/// upward lane too (the game's is the stack's old value).
pub fn burst_velocity(crt: &mut CrtRand) -> Vec3 {
    let dx = crt.draw() as f32 * (1.0 / 32767.0) - 0.5;
    let dy = crt.draw() as f32 * (1.0 / 32767.0) - 0.5;
    let d = Vec3::new(dx, dy, BURST_UP);
    let scaled = d * (BURST_SPEED / d.length());
    Vec3::new(scaled.x, scaled.y, BURST_UP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_burst_throws_sixty_a_second_below_thirty_metres() {
        let mut burst = Burst::default();
        let thrown: u32 = (0..1000).map(|_| burst.tick(0.007, Some(0.1))).sum();
        // 7 s of 7 ms frames: two every fifth frame (35 ms), so 57 a second.
        assert!((395..=405).contains(&thrown), "{thrown}");
        let mut high = Burst::default();
        assert_eq!((0..1000).map(|_| high.tick(0.007, Some(31.0))).sum::<u32>(), 0);
        assert_eq!(smoke(15), Some(Smoke { emitter: "ar_smoke_b_emitter", mid_alpha: 0.7 }));
        assert_eq!(smoke(41), Some(Smoke { emitter: "br2_fakesmoke_a_emitter", mid_alpha: 0.075 }));
        assert_eq!(smoke(5), None);
        let mut crt = CrtRand::srand(1);
        let v = burst_velocity(&mut crt);
        assert!(v.z == 0.5 && v.truncate().length() < 15.0 && v.truncate().length() > 1.0, "{v}");
    }
}
