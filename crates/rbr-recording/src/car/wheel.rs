//! A wheel's part of the car: its strut, brake and tyre and the road under it.

use crate::parts::parts;
use crate::WHEELS;

/// The sectors NGP's tread has round the tyre.
pub const SECTORS: usize = 8;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Wheel {
    /// Where it meets the road, in the world, or would if it were not in the air.
    pub at: [f32; 3],
    /// The road under it; `None` in the air.
    pub contact: Option<Contact>,
    /// Its rim's speed, m/s.
    pub rim_speed: f32,
    /// Its strut's velocity, m/s, negative compressing: the frame's peak where the physics has one.
    pub strut_velocity: f32,
    /// How fast the strut last ran into its bump stop, m/s.
    pub bump: f32,
    pub damper_broken: bool,
    /// Its broken driveshaft's speed, rad/s; 0 with the shaft whole.
    pub broken_shaft: f32,
    /// The share of its air a cut has let out of its tyre, and what its rim then carries on the ground, N.
    pub air_lost: f32,
    pub rim_load: f32,
    pub strut: Strut,
    pub brake: Brake,
    pub tyre: Tyre,
}

/// A tyre on the ground.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Contact {
    /// The two surfaces the ground is blended from (`rbr_formats::world_tables`' ids), and the second one's share.
    pub surfaces: [u32; 2],
    pub share: f32,
    /// Its speed over the ground, m/s.
    pub speed: f32,
    /// How far the tyre is into a slide: 0 rolling, 1 at the peak of its grip, 2 all of it sliding.
    pub slide: f32,
    /// The spin its speed over the ground does not explain, rad/s.
    pub spin_slip: f32,
    /// What it carries, N.
    pub load: f32,
    /// The soil it throws, litres a second.
    pub soil: f32,
    /// How fast the ground presses the tread in, m/s: the frame's largest.
    pub press: f32,
}

/// A wheel's spring and damper after the last step.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Strut {
    /// Its spring's coordinate, m: NGP's travel, our strut's length.
    pub travel: f32,
    /// N, ours positive resisting compression (NGP's sign is not proven).
    pub rollbar: f32,
    pub spring: f32,
    pub damper: f32,
    pub total: f32,
    /// The damper's piston, m/s.
    pub piston_velocity: f32,
    /// The helper spring's mode, 0 off.
    pub helper: i32,
    /// How far the damper has faded, 0 to 1; 0 on our car, whose dampers do not fade.
    pub faded: f32,
}

/// K, and the wear 0 to 1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Brake {
    /// The disc's surface and the disc; one temperature on our car.
    pub layer: f32,
    pub disc: f32,
    pub wear: f32,
}

/// The tyre itself; zeros for one not built.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tyre {
    pub studded: bool,
    /// Pa.
    pub pressure: f32,
    /// K: the inner air's, the carcass's and the tread's.
    pub air: f32,
    pub carcass: f32,
    pub tread: f32,
    /// The sector on the ground, and each sector's surface; our tread is one lump, the same in all of them.
    pub sector: u32,
    pub sectors: [Sector; SECTORS],
    /// What its temperature leaves of its grip, 0 to 1.
    pub grip: f32,
    /// The temperature its grip follows, and the one it grips best at, K.
    pub grip_temperature: f32,
    pub optimum: f32,
}

/// A sector of the tread: its surface's temperature, K, and its wear, 0 new to 1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sector {
    pub temperature: f32,
    pub wear: f32,
}

impl Tyre {
    /// The mean of its sectors' wear, 0 new to 1.
    pub fn wear(&self) -> f32 {
        self.sectors.iter().map(|sector| sector.wear).sum::<f32>() / SECTORS as f32
    }
}

/// Each wheel's [`Contact::press`] over a frame under NGP: `CScratch::FillOutputs` (0x532f10) keeps the largest
/// `(tread depth + carcass radius - c - state +0x48) / dt` of the frame's tyre steps (`v > max`, so a NaN is not kept),
/// a step without contact clears the block (0x5360c0's no-contact path), and the wheel's frame finish (`CWheel::Vf28`
/// 0x53f230, `CScratch::EmitNoise`) sends it and sets it to 0 for the next frame. The terms come from the runner
/// (`rbr_physics::step::runner::Runner::take_tyre_terms`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TyreMax(pub [f32; WHEELS]);

impl TyreMax {
    /// One tyre step's fold: `term` is its `FillOutputs` term, `None` without contact.
    pub fn fold(max: f32, term: Option<f32>) -> f32 {
        match term {
            Some(v) if v > max => v,
            Some(_) => max,
            None => 0.0,
        }
    }

    /// Folds in a tyre step of wheel `k`.
    pub fn add(&mut self, k: usize, term: Option<f32>) {
        if let Some(max) = self.0.get_mut(k) {
            *max = Self::fold(*max, term);
        }
    }

    /// Gives each wheel on the ground the frame's press.
    pub fn apply(&self, wheels: &mut [Wheel; WHEELS]) {
        for (wheel, press) in wheels.iter_mut().zip(self.0) {
            if let Some(contact) = &mut wheel.contact {
                contact.press = press;
            }
        }
    }
}

parts! {
    Wheel {
        at, contact, rim_speed, strut_velocity, bump, damper_broken, broken_shaft, air_lost, rim_load, strut, brake, tyre,
    }
    Contact { surfaces, share, speed, slide, spin_slip, load, soil, press }
    Strut { travel, rollbar, spring, damper, total, piston_velocity, helper, faded }
    Brake { layer, disc, wear }
    Tyre { studded, pressure, air, carcass, tread, sector, sectors, grip, grip_temperature, optimum }
    Sector { temperature, wear }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tyre_max_keeps_the_frame_s_largest_term_and_a_lift_clears_it() {
        let fold = |terms: &[Option<f32>]| terms.iter().fold(0.0, |m, &t| TyreMax::fold(m, t));
        assert_eq!(fold(&[Some(0.5), Some(2.0), Some(1.0)]), 2.0);
        assert_eq!(fold(&[Some(-1.0)]), 0.0, "the finish's 0 stays above a negative term");
        assert_eq!(fold(&[Some(3.0), None, Some(1.0)]), 1.0, "a step off the ground clears the block");
        assert_eq!(fold(&[Some(1.0), Some(f32::NAN)]), 1.0);
        let mut wheels = [Wheel::default(); WHEELS];
        wheels[2].contact = Some(Contact::default());
        TyreMax([1.0, 0.0, 2.0, 0.0]).apply(&mut wheels);
        assert_eq!(wheels.map(|w| w.contact.map(|c| c.press)), [None, None, Some(2.0), None]);
    }
}
