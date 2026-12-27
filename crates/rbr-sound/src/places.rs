//! Where on the car each of its sounds comes from, as the listener has it (ours, a proof of concept; 1.02 gives its
//! voices' positions to DirectSound 3D). The mixer's stage (`crate::mixer::stage`, off unless asked for) plays each
//! sound at its place. Pure.
//!
//! The places are fixed in the car's frame and taken from one frame's camera and car together, so neither a physics
//! step between two frames nor a knock moves a sound that sits still in the car.

use rbr_recording::particles::CarDamage;

use crate::impact::MIN_POWER;
use crate::world::Scene;

/// A place on the car.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Engine,
    /// The gearbox, under the floor's middle.
    Gearbox,
    Exhaust,
    /// A wheel's contact with the road: left front, right front, left rear, right rear.
    Wheel(u8),
    /// Where the body was hit last.
    Impact,
    Roof,
    Windscreen,
}

impl Source {
    pub const COUNT: usize = 10;

    pub fn index(self) -> usize {
        match self {
            Source::Engine => 0,
            Source::Gearbox => 1,
            Source::Exhaust => 2,
            Source::Wheel(k) => 3 + usize::from(k % 4),
            Source::Impact => 7,
            Source::Roof => 8,
            Source::Windscreen => 9,
        }
    }
}

/// Each [`Source`]'s offset from the listener, metres along its right, up and forward.
pub type Places = [[f32; 3]; Source::COUNT];

/// The places in the car's frame, metres right, up and forward of its centre of mass: the reference drives' wheels
/// (`rbr_recording::pose`: 1.09 m before it and 1.37 behind, 1.5 m apart) on a ground 0.45 m under it, a front engine
/// and a rear exhaust. Every car has these for now: 10 cm is a few degrees at these distances.
pub(crate) const CAR: Places = [
    [0.0, 0.05, 1.2],
    [0.0, -0.2, 0.3],
    [0.3, -0.2, -1.9],
    [-0.75, -0.45, 1.09],
    [0.75, -0.45, 1.09],
    [-0.75, -0.45, -1.37],
    [0.75, -0.45, -1.37],
    [0.0, 0.0, 1.9],
    [0.0, 0.95, -0.3],
    [0.0, 0.65, 0.5],
];
/// The body's box in the same frame, which a hit is held in.
const BODY: [[f32; 2]; 3] = [[-0.9, 0.9], [-0.4, 0.95], [-2.0, 2.0]];

/// Where the car was hit last, in its frame.
#[derive(Debug, Clone)]
pub struct Placer {
    hit: [f32; 3],
}

impl Default for Placer {
    fn default() -> Placer {
        Placer { hit: CAR[Source::Impact.index()] }
    }
}

impl Placer {
    /// The places at a step, whose strongest hit (the one `crate::impact` plays) moves [`Source::Impact`].
    pub fn step(&mut self, scene: &Scene, hits: &[CarDamage]) -> Places {
        let hit = hits.iter().filter(|h| h.force >= MIN_POWER).max_by(|a, b| a.force.total_cmp(&b.force));
        if let Some(hit) = hit {
            let from = std::array::from_fn(|i| hit.at[i] - scene.car[i]);
            let at = scene.body.map(|axis| dot(from, axis));
            self.hit = std::array::from_fn(|i| at[i].clamp(BODY[i][0], BODY[i][1]));
        }
        let ear = scene.ear();
        let mut car = CAR;
        car[Source::Impact.index()] = self.hit;
        car.map(|at| {
            let from: [f32; 3] = std::array::from_fn(|i| {
                scene.car[i] - scene.listener[i] + (0..3).map(|k| scene.body[k][i] * at[k]).sum::<f32>()
            });
            ear.map(|axis| dot(from, axis))
        })
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The driver's seat: left of the middle, over the centre of mass and a little behind it.
    const EYE: [f32; 3] = [-0.35, 0.55, -0.3];
    const UPRIGHT: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]];

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
    }

    /// The driver of a car at `car` whose right, up and forward are `body`.
    fn driving(car: [f32; 3], body: [[f32; 3]; 3]) -> Scene {
        let listener = std::array::from_fn(|i| car[i] + (0..3).map(|k| body[k][i] * EYE[k]).sum::<f32>());
        Scene { car, body, listener, right: body[0], up: body[1], ..Scene::default() }
    }

    #[test]
    fn the_driver_hears_the_wheels_below_and_the_roof_above_however_the_car_lies() {
        // Heading along +y on its wheels, and along +y on its roof (rolled half round: right and up both turn over).
        let on_its_roof = [[-1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]];
        for body in [UPRIGHT, on_its_roof] {
            let at = Placer::default().step(&driving([500.0, -20.0, 7.0], body), &[]);
            assert!(close(at[Source::Wheel(0).index()], [-0.4, -1.0, 1.39]), "{at:?}");
            assert!(close(at[Source::Wheel(3).index()], [1.1, -1.0, -1.07]), "{at:?}");
            assert!(close(at[Source::Roof.index()], [0.35, 0.4, 0.0]), "{at:?}");
        }
    }

    #[test]
    fn a_hit_is_heard_where_the_body_took_it() {
        let scene = driving([10.0, 0.0, 1.0], UPRIGHT);
        let hit = |force, at| CarDamage { code: 0, kind: 2, index: 0, force, at };
        let mut placer = Placer::default();
        let mut heard = |hits: &[CarDamage]| placer.step(&scene, hits)[Source::Impact.index()];
        // The strongest of the step, on the roof's left.
        let roof = [-0.15, 0.35, 0.3];
        assert!(close(heard(&[hit(300.0, [10.0, 2.0, 1.0]), hit(900.0, [9.5, 0.0, 1.9])]), roof));
        // It stays there while the car is only brushed; one past the body is held to it.
        assert!(close(heard(&[hit(MIN_POWER - 1.0, [10.0, 2.0, 1.0])]), roof));
        assert!(close(heard(&[hit(900.0, [30.0, 0.0, 1.0])]), [1.25, -0.55, 0.3]));
    }
}
