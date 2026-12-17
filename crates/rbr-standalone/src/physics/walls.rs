//! The stage's brake walls on our physical car, as they act on NGP's (`rbr_physics::car_body::step_car`, after the
//! solid's step): the wall under the car's position (the centre of gravity, [`WorldQuery::brake_wall`]) clamps the
//! car's velocity along the wall's normal, and a wall that counts adds to the wall contact time the race flow's
//! stuck check reads ([`super::rescue`]). A wall that only emits the penetration signal acts on nothing: NGP's raycast
//! answers no hit for it, and the signal feeds the rally school ([`Walls::emitted`]). All of it is NGP's rule on the
//! stage's own data (the wall segments, the physics definition's limit and scale): no value of ours.

use rbr_physics::math::vec::Vec4;
use rbr_physics::rigid_body::impulse::contact_impulse;
use rerbr_car_contract::{BrakeWallHit, CarPose, WorldQuery};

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
    pub last: WallStep,
}

impl Walls {
    /// After the car's step of `dt` to `pose` (at its centre of gravity, `mass` kg): the wall's impulse at the centre
    /// of gravity, if one acted.
    pub fn step(&mut self, dt: f32, pose: &CarPose, mass: f32, world: &dyn WorldQuery) -> Option<[f32; 3]> {
        self.last = WallStep::default();
        let hit = world.brake_wall([pose.position[0], pose.position[1]]);
        self.last.zone = hit.is_some();
        self.emitted = hit.filter(|h| h.emits).map(|h| h.crossed);
        // An emitting wall answers no hit (the raycast returns 0): no impulse, no contact time.
        let hit = hit.filter(|h| !h.emits)?;
        let after = clamped(pose.velocity, &hit, dt);
        self.contact = match hit.counts && hit.penetration > CONTACT_PENETRATION {
            true => self.contact + dt,
            false => 0.0,
        };
        let after = after?;
        let dv: [f32; 3] = std::array::from_fn(|i| after[i] - pose.velocity[i]);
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
            rerbr_car_contract::SurfaceRead { class: 0, friction_static: 0.0, friction_kinetic: 0.0, wetness: 0.0 }
        }
        fn brake_wall(&self, _: [f32; 2]) -> Option<BrakeWallHit> {
            self.0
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
}
