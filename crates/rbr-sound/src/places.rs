//! Where on the car each of its sounds comes from, as the listener has it (ours, a proof of concept; 1.02 gives its
//! voices' positions to DirectSound 3D). The mixer's stage (`crate::mixer::stage`, off unless asked for) plays each
//! sound at its place. Pure.
//!
//! The places are the car's own ([`Placer::layout`]): its wheels where the physics has them, its engine and exhaust where its
//! model does ([`Points`]). They are fixed in its frame and taken from one frame's camera and car together, so neither a
//! physics step between two frames nor a knock moves a sound that sits still in the car.

use rbr_formats::cars;
use rbr_recording::particles::CarDamage;
use rbr_recording::sound::{TYRE_CONTACT, TYRE_WORDS};

use crate::impact::MIN_POWER;
use crate::tyre;
use crate::world::Scene;

/// A place on the car.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Engine,
    /// The gearbox: under the floor's middle, or behind with the engine.
    Gearbox,
    Exhaust,
    /// A wheel's contact with the road: left front, right front, left rear, right rear.
    Wheel(u8),
    /// Where the body was hit last.
    Impact,
    Roof,
    Windscreen,
    /// Under the floor's middle.
    Floor,
    RearAxle,
}

impl Source {
    pub const COUNT: usize = 12;

    pub fn index(self) -> usize {
        match self {
            Source::Engine => 0,
            Source::Gearbox => 1,
            Source::Exhaust => 2,
            Source::Wheel(k) => 3 + usize::from(k % 4),
            Source::Impact => 7,
            Source::Roof => 8,
            Source::Windscreen => 9,
            Source::Floor => 10,
            Source::RearAxle => 11,
        }
    }
}

/// Each [`Source`]'s offset from the listener, metres along its right, up and forward.
pub type Places = [[f32; 3]; Source::COUNT];

/// The places in the car's frame, metres right, up and forward of its centre of mass: the reference drives' wheels
/// (`rbr_recording::pose`: 1.09 m before it and 1.37 behind, 1.5 m apart) on a ground 0.45 m under it, a front engine
/// and a rear exhaust. What a car does not tell of its own stays here.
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
    [0.0, -0.2, 0.3],
    [0.0, -0.2, -1.37],
];
/// The body's box in the same frame, which a hit is held in.
const BODY: [[f32; 2]; 3] = [[-0.9, 0.9], [-0.4, 0.95], [-2.0, 2.0]];

/// The share of its weight on the front wheels under which a car has its engine behind the seats. Of the 102 RSF cars those have
/// 38 to 45 % there, the others 47 to 65 %.
const TAIL_HEAVY: f32 = 0.46;

/// Where a car's model has its engine and its exhaust (the `.ini`'s `[Point_engine]` and `[Point_exhaust1]`, which its smoke and
/// flames come from): metres left of its middle, over the road and behind the rear axle.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Points {
    pub engine: Option<[f32; 3]>,
    pub exhaust: Option<[f32; 3]>,
}

impl Points {
    /// From the text of the car's `.ini`.
    pub fn read(ini: &str) -> Points {
        Points { engine: cars::point(ini, "Point_engine"), exhaust: cars::point(ini, "Point_exhaust1") }
    }
}

/// The car's places, and where it was hit last, in its frame.
#[derive(Debug, Clone)]
pub struct Placer {
    points: Points,
    car: Places,
    /// The wheels have been seen on the ground, which placed all the rest.
    placed: bool,
    hit: [f32; 3],
}

impl Default for Placer {
    fn default() -> Placer {
        Placer { points: Points::default(), car: CAR, placed: false, hit: CAR[Source::Impact.index()] }
    }
}

/// The places of a car whose `wheels` touch the road there, in its frame, and whose model has these `points`.
fn layout(wheels: [[f32; 3]; 4], points: Points) -> Places {
    let mean = |a: usize, b: usize, i: usize| (wheels[a][i] + wheels[b][i]) / 2.0;
    let (front, rear, road) = (mean(0, 1, 2), mean(2, 3, 2), (mean(0, 1, 1) + mean(2, 3, 1)) / 2.0);
    // The frame's origin is the centre of mass, so the axles' distances from it tell the weight on each.
    let tail_heavy = -rear / (front - rear) < TAIL_HEAVY;
    let of = |p: [f32; 3]| [-p[0], road + p[1], rear - p[2]];
    let mut car = CAR;
    let mut put = |source: Source, at: [f32; 3]| car[source.index()] = at;
    (0..4u8).for_each(|k| put(Source::Wheel(k), wheels[usize::from(k)]));
    put(Source::RearAxle, [0.0, road + 0.25, rear]);
    // A few models have a front engine's point left in a car whose weight says otherwise (Stratos, Exige, a 911).
    let engine = points.engine.map(of).filter(|at| !(tail_heavy && at[2] > 0.0));
    let engine = engine.unwrap_or([0.0, road + 0.5, if tail_heavy { rear } else { front + 0.1 }]);
    put(Source::Engine, engine);
    if engine[2] < 0.0 {
        put(Source::Gearbox, [0.0, road + 0.25, rear]);
    }
    put(Source::Exhaust, points.exhaust.map(of).unwrap_or([0.3, road + 0.25, rear - 0.5]));
    car
}

impl Placer {
    /// The places of a car whose model has these `points`.
    pub fn new(points: Points) -> Placer {
        Placer { points, ..Placer::default() }
    }

    /// Takes the car's places from its wheels (`tyres`: their tyre-noise blocks), once all four stand on the road.
    pub fn layout(&mut self, scene: &Scene, tyres: &[[u32; TYRE_WORDS]; 4]) {
        if self.placed || tyres.iter().any(|t| t[TYRE_CONTACT] == 0) {
            return;
        }
        let wheels = tyres.map(|t| {
            let from = std::array::from_fn(|i| f32::from_bits(t[tyre::PLACE + i]) - scene.car[i]);
            scene.body.map(|axis| dot(from, axis))
        });
        // A wheel is where a wheel can be, or the block and the camera's car are not of one moment (a jump to the start).
        let near = |k: usize| (0.6..3.0).contains(&(wheels[k][2] * if k < 2 { 1.0 } else { -1.0 }));
        if (0..4).all(near) {
            (self.car, self.placed) = (layout(wheels, self.points), true);
        }
    }

    /// The places at a step, whose strongest hit (the one `crate::impact` plays) moves [`Source::Impact`].
    pub fn step(&mut self, scene: &Scene, hits: &[CarDamage]) -> Places {
        let hit = hits.iter().filter(|h| h.force >= MIN_POWER).max_by(|a, b| a.force.total_cmp(&b.force));
        if let Some(hit) = hit {
            let from = std::array::from_fn(|i| hit.at[i] - scene.car[i]);
            let at = scene.body.map(|axis| dot(from, axis));
            self.hit = std::array::from_fn(|i| at[i].clamp(BODY[i][0], BODY[i][1]));
        }
        let ear = scene.ear();
        let mut car = self.car;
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

    /// A car's wheels on the road with its front axle `front` m before its centre of mass and its rear one `rear` behind.
    fn wheels(front: f32, rear: f32) -> [[f32; 3]; 4] {
        [[-0.7, -0.4, front], [0.7, -0.4, front], [-0.7, -0.4, -rear], [0.7, -0.4, -rear]]
    }

    #[test]
    fn the_engine_is_where_the_car_has_it() {
        let at = |wheels, engine| layout(wheels, Points { engine, exhaust: None });
        // The Sierra's and the 037's own points (metres behind the rear axle).
        let sierra = at(wheels(1.25, 1.36), Some([0.0, 0.512, -2.711]));
        assert!(close(sierra[Source::Engine.index()], [0.0, 0.112, 1.351]), "{sierra:?}");
        assert_eq!(sierra[Source::Gearbox.index()], CAR[Source::Gearbox.index()]);
        let lancia = at(wheels(1.37, 1.07), Some([0.0, 0.55, -0.091]));
        assert!(close(lancia[Source::Engine.index()], [0.0, 0.15, -0.979]), "{lancia:?}");
        assert!(lancia[Source::Gearbox.index()][2] < -1.0);
        // The Stratos' model has a front engine's point: its weight knows better. Without a point the weight alone tells.
        for point in [Some([0.0, 0.657, -2.777]), None] {
            assert!(at(wheels(1.24, 0.94), point)[Source::Engine.index()][2] < -0.9);
        }
        assert!(at(wheels(1.09, 1.37), None)[Source::Engine.index()][2] > 1.0);
    }

    #[test]
    fn the_places_come_from_the_first_step_with_every_wheel_down() {
        let scene = driving([500.0, -20.0, 7.0], UPRIGHT);
        let tyres = |down: [bool; 4]| {
            let at = wheels(1.37, 1.07);
            std::array::from_fn(|k| {
                let mut block = [0; TYRE_WORDS];
                block[TYRE_CONTACT] = u32::from(down[k]);
                (0..3).for_each(|i| {
                    let world = scene.car[i] + (0..3).map(|a| scene.body[a][i] * at[k][a]).sum::<f32>();
                    block[tyre::PLACE + i] = world.to_bits();
                });
                block
            })
        };
        let mut placer = Placer::new(Points { engine: Some([0.0, 0.55, -0.091]), exhaust: None });
        let mut ahead = |down| {
            placer.layout(&scene, &tyres(down));
            placer.step(&scene, &[])[Source::Engine.index()][2]
        };
        assert!(ahead([true, true, true, false]) > 1.0);
        assert!(ahead([true; 4]) < -0.6);
        assert!(ahead([false; 4]) < -0.6);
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
