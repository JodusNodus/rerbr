//! The car control at the boundary to the physics step.

/// The `CSigCarControl` payload (word order of the table in `notes/gameplay.md`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CarControl {
    pub throttle: f32,
    pub brake: f32,
    pub handbrake: f32,
    pub clutch: f32,
    /// -1 (left) to 1 (right).
    pub steering: f32,
    /// Bit 0 gear up, 1 gear down, 2 select `gear`; 0x10 and 0x20 the car-problem and reset branches.
    pub flags: u32,
    /// Word 6, written only with flag bit 2; otherwise the original leaves its stack word uninitialised.
    pub gear: Option<u32>,
    /// Word 7: one bit.
    pub aux: u32,
}

impl CarControl {
    /// The payload words; `None` for word 6 when the original leaves it uninitialised.
    pub fn words(&self) -> [Option<u32>; 8] {
        [
            Some(self.throttle.to_bits()),
            Some(self.brake.to_bits()),
            Some(self.handbrake.to_bits()),
            Some(self.clutch.to_bits()),
            Some(self.steering.to_bits()),
            Some(self.flags),
            self.gear,
            Some(self.aux),
        ]
    }

    /// The first word that differs from a recorded payload, skipping the uninitialised word 6.
    pub fn first_difference(&self, recorded: [u32; 8]) -> Option<usize> {
        self.words().iter().zip(recorded).position(|(ours, theirs)| ours.is_some_and(|w| w != theirs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_the_payload_in_order() {
        let c = CarControl {
            throttle: 1.0,
            brake: 0.5,
            handbrake: 0.0,
            clutch: 0.25,
            steering: -0.5,
            flags: 0x11,
            gear: None,
            aux: 1,
        };
        assert_eq!(
            c.words(),
            [
                Some(1.0f32.to_bits()),
                Some(0.5f32.to_bits()),
                Some(0.0f32.to_bits()),
                Some(0.25f32.to_bits()),
                Some((-0.5f32).to_bits()),
                Some(0x11),
                None,
                Some(1),
            ]
        );
    }

    #[test]
    fn first_difference_skips_the_uninitialised_word_6() {
        let c = CarControl { flags: 0x04, gear: Some(1), ..Default::default() };
        let recorded = c.words().map(|w| w.unwrap_or(0));
        assert_eq!(c.first_difference(recorded), None);
        let mut off = recorded;
        off[6] = 2;
        assert_eq!(c.first_difference(off), Some(6));
        off[0] ^= 1;
        assert_eq!(c.first_difference(off), Some(0));
    }
}
