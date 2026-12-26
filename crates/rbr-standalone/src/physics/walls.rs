//! The stage's brake walls on our physical car, as they act on NGP's (`rbr_physics::car_body::step_car`, after the
//! solid's step): the wall under the car's position (the whole car's centre of gravity, [`WorldQuery::brake_wall`]) clamps the
//! car's velocity along the wall's normal, and a wall that counts adds to the wall contact time the race flow's
//! stuck check reads ([`super::rescue`]). A wall that only emits the penetration signal acts on nothing: NGP's raycast
//! answers no hit for it, and the signal feeds the rally school ([`Walls::emitted`]). All of it is NGP's rule on the
//! stage's own data (the wall segments, the physics definition's limit and scale): no value of ours.
//!
//! The latch that makes an emit a crossing is NGP's own rule: a segment from the body's centre to a vertex of its hull
//! (NGP's collision rays) that straddles a wall segment's crossing edge sets the wall's latch in the step's collision
//! pass, and the next raycast of the centre of gravity reads it inside an emitting segment ([`Walls::lane`]).

use rbr_physics::math::vec::Vec4;
use rbr_physics::rigid_body::impulse::contact_impulse;
use rerbr_car_contract::{BrakeWallHit, CarPose, CollisionBox, WorldQuery};

/// The penetration fraction above which a counting wall's contact adds to the contact time (`WallHit::in_contact`).
const CONTACT_PENETRATION: f32 = 0.5;

/// The car's velocity after the wall's clamp (`E46Impulse::Impulse640`, `rbr_physics::rigid_body::impulse`): along the
/// wall's normal the velocity going into the wall is removed, less where the penetration is deep and the
/// step short (the clamp's limit and scale, NGP's `BrakeWallBuffer` and `BrakeWallFactor`); `None` where the car is
/// not moving into the wall. NGP's last argument is the step.
pub fn clamped(velocity: [f32; 3], hit: &BrakeWallHit, dt: f32) -> Option<[f32; 3]> {
    let [vx, vy, vz] = velocity;
    let direction = Vec4 { x: hit.normal[0], y: hit.normal[1], z: 0.0, w: 0.0 };
    let accumulator = Vec4 { x: vx, y: vy, z: vz, w: 0.0 };
    contact_impulse(accumulator, direction, hit.perpendicular, hit.clamp_limit, hit.clamp_scale, dt)
        .map(|v| [v.x, v.y, v.z])
}

/// What the walls did on the last step, for the traces and the report.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WallStep {
    /// The car was inside a wall's segments (acting or emitting).
    pub zone: bool,
    /// A wall acted on the car (its normal velocity was clamped).
    pub acted: bool,
    /// The speed change along the normal, m/s.
    pub dv: f32,
}

/// The brake walls' state for one car.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Walls {
    /// The wall contact time, s (`CCar` +0x9ec): the steps a counting wall held the car deeper than half.
    contact: f32,
    /// The last step's emitting wall: `Some(crossed)`.
    emitted: Option<bool>,
    /// The body's centre-to-hull segments straddle a wall segment's crossing edge in this step ([`Walls::lane`]).
    latch: bool,
    pub last: WallStep,
}

/// The body's collision segments in world at `pose`: its centre and the ends, the hull's vertices (the box's corners
/// without a hull). NGP's collision rays of the car, from the centre of its collision box to each vertex of the model's
/// collision body. `pose` is the body origin's pose, the frame the box and hull are local to.
fn spokes(pose: &CarPose, shape: &CollisionBox, hull: Option<&[[f32; 3]]>) -> ([f32; 3], Vec<[f32; 3]>) {
    let centre = pose.to_world(shape.centre);
    let local: Vec<[f32; 3]> = match hull {
        Some(vertices) => vertices.to_vec(),
        None => (0..8)
            .map(|k| {
                std::array::from_fn(|axis| {
                    let sign = if k >> axis & 1 == 0 { -1.0 } else { 1.0 };
                    shape.centre[axis] + sign * shape.half[axis]
                })
            })
            .collect(),
    };
    (centre, local.into_iter().map(|v| pose.to_world(v)).collect())
}

impl Walls {
    /// Before [`Walls::step`], with the body origin at `origin`: the latch the body's centre-to-hull segments set
    /// when one straddles a wall segment's crossing edge ([`WorldQuery::brake_wall_crossed`]); the step reads it at
    /// the centre of gravity inside an emitting wall. The shape and hull are local to the body origin, so `origin`
    /// is that pose (`CarPhysics::pose`), not the pose at the centre of gravity.
    pub fn lane(&mut self, origin: &CarPose, shape: &CollisionBox, hull: Option<&[[f32; 3]]>, world: &dyn WorldQuery) {
        let (centre, ends) = spokes(origin, shape, hull);
        self.latch = world.brake_wall_crossed(centre, &ends);
    }

    /// After the car's step of `dt` to `cg` (the pose at the whole car's centre of gravity, `mass` kg): the wall is
    /// queried at that position and its clamp is on that velocity, as on NGP's car, and the impulse returned is
    /// `mass` times the velocity change there. Where the caller applies it is its body's business: the physical car
    /// applies it at its sprung centre of gravity, the point it turns about, so the clamp adds no torque.
    pub fn step(&mut self, dt: f32, cg: &CarPose, mass: f32, world: &dyn WorldQuery) -> Option<[f32; 3]> {
        self.last = WallStep::default();
        let hit = world.brake_wall([cg.position[0], cg.position[1]]);
        self.last.zone = hit.is_some();
        self.emitted = hit.filter(|h| h.emits).map(|h| h.crossed || self.latch);
        // An emitting wall answers no hit (the raycast returns 0): no impulse, no contact time.
        let hit = hit.filter(|h| !h.emits)?;
        let after = clamped(cg.velocity, &hit, dt);
        self.contact = match hit.counts && hit.penetration > CONTACT_PENETRATION {
            true => self.contact + dt,
            false => 0.0,
        };
        let after = after?;
        let dv: [f32; 3] = std::array::from_fn(|i| after[i] - cg.velocity[i]);
        self.last = WallStep { zone: true, acted: true, dv: (dv[0] * hit.normal[0] + dv[1] * hit.normal[1]).abs() };
        Some(dv.map(|d| d * mass))
    }

    /// The wall contact time, s.
    pub fn contact(&self) -> f32 {
        self.contact
    }

    /// The wall contact time cleared (the stuck check's, a placement's).
    pub fn clear(&mut self) {
        self.contact = 0.0;
    }

    /// The last step's emitting wall's signal: `Some(crossed)` (inside it, or across its edge).
    pub fn emitted(&self) -> Option<bool> {
        self.emitted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.007;

    fn wall(normal: [f32; 2], perpendicular: f32) -> BrakeWallHit {
        BrakeWallHit {
            normal,
            perpendicular,
            penetration: 0.8,
            counts: true,
            emits: false,
            crossed: false,
            clamp_limit: 0.05,
            clamp_scale: 0.5,
        }
    }

    #[test]
    fn a_shallow_hit_removes_the_velocity_into_the_wall() {
        // At the limit's depth the clamp stops the whole normal velocity (n <= 0.01 skips the cap).
        let v = clamped([-3.0, 4.0, 0.5], &wall([1.0, 0.0], 0.05), DT).expect("moving into the wall");
        assert!((v[0]).abs() < 1e-6 && v[1] == 4.0 && v[2] == 0.5, "{v:?}");
    }

    #[test]
    fn a_car_moving_away_from_the_wall_is_left_alone() {
        assert_eq!(clamped([3.0, 4.0, 0.0], &wall([1.0, 0.0], 0.05), DT), None);
        assert_eq!(clamped([0.0, 4.0, 0.0], &wall([1.0, 0.0], 0.05), DT), None, "along the wall");
    }

    #[test]
    fn a_deep_hit_takes_less_than_the_whole_normal_velocity() {
        // n = 0.5 - 0.05 = 0.45 over the 0.01 gate: dot2 = 9 / 0.9 = 10, and magnitude / dot2 = 0.3 is over the step
        // (0.007), so the magnitude is capped to dot2 * scale * step = 0.035.
        let v = clamped([-3.0, 0.0, 0.0], &wall([1.0, 0.0], 0.5), DT).expect("moving into the wall");
        assert!((v[0] - (-3.0 + 0.035)).abs() < 1e-5, "{v:?}");
    }

    #[derive(Default)]
    struct Walled(Option<BrakeWallHit>);
    impl WorldQuery for Walled {
        fn ground(&self, _: [f32; 3], _: [f32; 3], _: f32) -> Option<rerbr_car_contract::GroundHit> {
            None
        }
        fn surface(&self, _: u32) -> rerbr_car_contract::SurfaceRead {
            rerbr_car_contract::SurfaceRead {
                class: 0,
                friction_static: 0.0,
                friction_kinetic: 0.0,
                wetness: 0.0,
                soil_depth: 0.0,
                resistance: 0.0,
            }
        }
        fn brake_wall(&self, _: [f32; 2]) -> Option<BrakeWallHit> {
            self.0
        }
        fn brake_wall_crossed(&self, from: [f32; 3], ends: &[[f32; 3]]) -> bool {
            // A wall's crossing edge along x = 1: a segment with its ends on either side of it.
            ends.iter().any(|e| (from[0] - 1.0) * (e[0] - 1.0) < 0.0)
        }
    }

    fn moving(vx: f32) -> CarPose {
        CarPose { position: [0.0; 3], orientation: [0.0, 0.0, 0.0, 1.0], velocity: [vx, 0.0, 0.0] }
    }

    #[test]
    fn the_impulse_is_the_mass_times_the_velocity_change_and_the_contact_time_counts_deep_hits() {
        let mut walls = Walls::default();
        let world = Walled(Some(wall([1.0, 0.0], 0.05)));
        let j = walls.step(DT, &moving(-10.0), 1000.0, &world).expect("an impulse");
        assert!((j[0] - 10_000.0).abs() < 1.0 && j[1] == 0.0 && j[2] == 0.0, "{j:?}");
        assert!(walls.last.acted && (walls.last.dv - 10.0).abs() < 1e-3);
        walls.step(DT, &moving(0.0), 1000.0, &world);
        assert!((walls.contact() - 2.0 * DT).abs() < 1e-6, "two deep steps");
        // A shallow step resets it; no wall leaves it as it is (NGP writes it only on a hit).
        let shallow = Walled(Some(BrakeWallHit { penetration: 0.3, ..wall([1.0, 0.0], 0.05) }));
        walls.step(DT, &moving(0.0), 1000.0, &shallow);
        assert_eq!(walls.contact(), 0.0);
        walls.step(DT, &moving(0.0), 1000.0, &world);
        walls.step(DT, &moving(0.0), 1000.0, &Walled(None));
        assert!((walls.contact() - DT).abs() < 1e-6);
    }

    #[test]
    fn an_emitting_wall_acts_on_nothing_and_signals() {
        let mut walls = Walls::default();
        let world = Walled(Some(BrakeWallHit { emits: true, crossed: true, ..wall([1.0, 0.0], 0.05) }));
        assert_eq!(walls.step(DT, &moving(-10.0), 1000.0, &world), None);
        assert_eq!((walls.contact(), walls.emitted()), (0.0, Some(true)));
        assert_eq!(walls.step(DT, &moving(-10.0), 1000.0, &Walled(None)), None);
        assert_eq!(walls.emitted(), None);
    }

    #[test]
    fn a_hull_segment_across_the_crossing_edge_latches_the_emit_inside_the_wall() {
        let hull = [[0.0, -2.0, 0.0], [0.0, 2.0, 0.0], [0.5, 0.0, 0.0]];
        let shape = CollisionBox { centre: [0.0; 3], half: [1.0; 3] };
        let emitting = Walled(Some(BrakeWallHit { emits: true, ..wall([1.0, 0.0], 0.05) }));
        let mut walls = Walls::default();
        // The hull wholly before the edge: inside the wall, not crossed.
        walls.lane(&moving(0.0), &shape, Some(&hull), &emitting);
        walls.step(DT, &moving(0.0), 1000.0, &emitting);
        assert_eq!(walls.emitted(), Some(false));
        // A vertex past the edge (the body at x = 0.8): crossed.
        let ahead = CarPose { position: [0.8, 0.0, 0.0], ..moving(0.0) };
        walls.lane(&ahead, &shape, Some(&hull), &emitting);
        walls.step(DT, &ahead, 1000.0, &emitting);
        assert_eq!(walls.emitted(), Some(true));
        // The box's corners stand in for a car without a hull.
        let wide = CollisionBox { centre: [0.0; 3], half: [1.5; 3] };
        walls.lane(&moving(0.0), &wide, None, &emitting);
        walls.step(DT, &moving(0.0), 1000.0, &emitting);
        assert_eq!(walls.emitted(), Some(true), "the box's corners at x = 1.5");
    }

    /// A pose at `position` a quarter turn about z (`sign` +1: body x to world y; -1: body x to world -y).
    fn yawed(position: [f32; 3], sign: f32) -> CarPose {
        let s = std::f32::consts::FRAC_1_SQRT_2;
        CarPose { position, orientation: [0.0, 0.0, sign * s, s], velocity: [0.0; 3] }
    }

    #[test]
    fn the_box_spokes_follow_a_translated_rotated_origin_pose_with_a_nonzero_centre() {
        // The box's centre a metre along body y, half extents [0.75, 0.5, 0.5]: local to the body origin.
        let shape = CollisionBox { centre: [0.0, 1.0, 0.0], half: [0.75, 0.5, 0.5] };
        let emitting = Walled(Some(BrakeWallHit { emits: true, ..wall([1.0, 0.0], 0.05) }));
        let mut walls = Walls::default();
        // Turned a quarter turn at [0.5, 0, 0]: the centre is at world [-0.5, 0, 0] and every corner at
        // x = 0.5 - (0.5 or 1.5) <= 0, all before the crossing edge at x = 1: not crossed.
        let turned = yawed([0.5, 0.0, 0.0], 1.0);
        walls.lane(&turned, &shape, None, &emitting);
        walls.step(DT, &turned, 1000.0, &emitting);
        assert_eq!(walls.emitted(), Some(false));
        // Unturned at the same origin, the corners reach x = 1.25: crossed.
        let straight = CarPose { position: [0.5, 0.0, 0.0], orientation: [0.0, 0.0, 0.0, 1.0], velocity: [0.0; 3] };
        walls.lane(&straight, &shape, None, &emitting);
        walls.step(DT, &straight, 1000.0, &emitting);
        assert_eq!(walls.emitted(), Some(true));
    }

    #[test]
    fn the_hull_spokes_follow_a_translated_rotated_origin_pose_with_a_nonzero_centre() {
        let hull = [[0.0, -2.0, 0.0], [0.0, 1.0, 0.0]];
        let shape = CollisionBox { centre: [0.0, 0.5, 0.0], half: [1.0; 3] };
        let emitting = Walled(Some(BrakeWallHit { emits: true, ..wall([1.0, 0.0], 0.05) }));
        let mut walls = Walls::default();
        // A quarter turn at [-0.5, 0, 0]: centre [-1, 0, 0], the [0, -2, 0] vertex at [1.5, 0, 0]: crossed.
        let ahead = yawed([-0.5, 0.0, 0.0], 1.0);
        walls.lane(&ahead, &shape, Some(&hull), &emitting);
        walls.step(DT, &ahead, 1000.0, &emitting);
        assert_eq!(walls.emitted(), Some(true));
        // The other quarter turn at [-1, 0, 0]: centre [-0.5, 0, 0], vertices at x = -3 and 0: not crossed.
        let behind = yawed([-1.0, 0.0, 0.0], -1.0);
        walls.lane(&behind, &shape, Some(&hull), &emitting);
        walls.step(DT, &behind, 1000.0, &emitting);
        assert_eq!(walls.emitted(), Some(false));
        // Translated 1.5 m back from `ahead`: centre [-2.5, 0, 0], the farthest vertex at x = 0: not crossed.
        let back = yawed([-2.0, 0.0, 0.0], 1.0);
        walls.lane(&back, &shape, Some(&hull), &emitting);
        walls.step(DT, &back, 1000.0, &emitting);
        assert_eq!(walls.emitted(), Some(false));
    }

    #[test]
    fn the_step_queries_the_wall_at_the_given_pose() {
        use std::cell::Cell;

        #[derive(Default)]
        struct Recording(Cell<Option<[f32; 2]>>);
        impl WorldQuery for Recording {
            fn ground(&self, _: [f32; 3], _: [f32; 3], _: f32) -> Option<rerbr_car_contract::GroundHit> {
                None
            }
            fn surface(&self, _: u32) -> rerbr_car_contract::SurfaceRead {
                rerbr_car_contract::SurfaceRead {
                    class: 0,
                    friction_static: 0.0,
                    friction_kinetic: 0.0,
                    wetness: 0.0,
                    soil_depth: 0.0,
                    resistance: 0.0,
                }
            }
            fn brake_wall(&self, at: [f32; 2]) -> Option<BrakeWallHit> {
                self.0.set(Some(at));
                None
            }
        }

        let mut walls = Walls::default();
        let world = Recording::default();
        let pose = CarPose { position: [3.25, -2.5, 9.0], orientation: [0.0, 0.0, 0.0, 1.0], velocity: [0.0; 3] };
        walls.step(DT, &pose, 1000.0, &world);
        assert_eq!(world.0.get(), Some([3.25, -2.5]), "the query stays at the given (centre of gravity) pose");
    }
}
