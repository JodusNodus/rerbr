//! The random numbers the sound picks with, seeded, so a drive renders the same each time.

#[derive(Debug, Clone)]
pub(crate) struct Rng(u32);

impl Rng {
    pub(crate) fn new(seed: u32) -> Rng {
        Rng(seed | 1)
    }

    /// 15 bits, as the original's `rand()` gives.
    pub(crate) fn rand(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 >> 17
    }
}
