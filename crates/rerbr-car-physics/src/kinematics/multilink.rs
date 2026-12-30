//! One rigid upright held by five rods. A sixth constraint picks its travel. Newton steps use the same
//! instantaneous rigid-body motion that gives the virtual steering axis and the work of the rack.

use super::{Kinematics, Points, Recipe, Solved, StrutDamage, TOP_MOUNT_HEIGHT};
use crate::turn::by;
use glam::{DQuat, DVec3};
use rbr_car_spec::linkage::eliminate;

/// Five links at rest, in the car's frame. The first lower link carries the spring, the last link steers.
#[derive(Clone, Copy, Debug)]
pub struct MultiLinkPoints {
    /// Each pair is [body joint, upright joint], lower pair first, then upper pair, then tie rod.
    pub links: [[DVec3; 2]; 5],
    pub centre: DVec3,
    pub spin_axis: DVec3,
    /// Wheel centre height at travel zero less its height at rest, m.
    pub init_rise: f64,
}

#[derive(Clone, Copy)]
struct Upright {
    centre: DVec3,
    turn: DQuat,
}

/// The neighbouring solutions with the rack centred and with it turned. Keeping both follows the same
/// assembly through the travel sweep, including where the linkage admits several solutions.
type Seed = [Upright; 2];

struct Linkage {
    points: MultiLinkPoints,
    lengths: [f64; 5],
    steered: bool,
}

/// A point offset by `r` from the hub must move `miss` along `n`. Its displacement under a small
/// hub translation and rotation is `v + w × r`, whether a rod moves with the rack or its bush gives.
pub(crate) fn constraint_row(r: DVec3, n: DVec3, miss: f64) -> [f64; 7] {
    let w = r.cross(n);
    [n.x, n.y, n.z, w.x, w.y, w.z, miss]
}

impl Linkage {
    /// Close all five links, holding the upright point at offset `seat` from its centre at the given height.
    /// Each row gives the change in length for a small translation and turn about the wheel centre.
    fn place(&self, mut pose: Upright, rack: f64, seat: DVec3, height: f64) -> Option<(Upright, [[f64; 7]; 6])> {
        for _ in 0..20 {
            let mut rows = [[0.0; 7]; 6];
            for (i, [inner, outer]) in self.points.links.iter().copied().enumerate() {
                let r = pose.turn * (outer - self.points.centre);
                let body = if i == 4 { inner + DVec3::Y * rack } else { inner };
                let link = pose.centre + r - body;
                rows[i] = constraint_row(r, link.try_normalize()?, self.lengths[i] - link.length());
            }
            let r = pose.turn * seat;
            rows[5] = constraint_row(r, DVec3::Z, height - (pose.centre.z + r.z));
            if rows.iter().all(|row| row[6].abs() < 1e-13) {
                return Some((pose, rows));
            }
            let [x, y, z, a, b, c] = eliminate(&mut rows)?;
            let turn = DVec3::new(a, b, c);
            // Half a radian in one Newton step is a guessed cutoff for a jump to another
            // assembly when a rod binds between neighbouring nodes.
            if turn.length_squared() > 0.25 {
                return None;
            }
            pose.centre += DVec3::new(x, y, z);
            pose.turn = (by(turn) * pose.turn).normalize();
        }
        None
    }

    fn solve(&self, q: f64, rack: f64, [straight, turned]: Seed) -> Option<Solved<Seed>> {
        let p = &self.points;
        let height = p.centre.z + p.init_rise + q;
        let (straight, mut rows) = self.place(straight, 0.0, DVec3::ZERO, height)?;
        // At fixed spring travel hold the first lower joint's height as the rack moves. Our guess is
        // the spring acts on that link. Holding the hub instead would suppress steering jacking.
        let (pose, steer, joint, pitch) = if self.steered {
            let seat = p.links[0][1] - p.centre;
            let level = straight.centre.z + (straight.turn * seat).z;
            let (pose, mut rows) = self.place(turned, rack, seat, level)?;
            // Unit rack motion along Y. The tip velocity is v + w × r. Its component along w
            // also works against the tyre force, even though it produces no moment about the axis.
            for row in &mut rows {
                row[6] = 0.0;
            }
            rows[4][6] = rows[4][1];
            let [x, y, z, a, b, c] = eliminate(&mut rows)?;
            let v = DVec3::new(x, y, z);
            let w = DVec3::new(a, b, c);
            let axis = w.try_normalize()? * c.signum();
            let point = pose.centre + w.cross(v) / w.length_squared();
            (pose, axis, point, w.dot(v) / w.length_squared())
        } else {
            // Even at an exact rest pose the rods must locate the upright uniquely.
            eliminate(&mut rows)?;
            (straight, DVec3::Z, straight.centre, 0.0)
        };
        Some(Solved {
            centre: pose.centre,
            spin: pose.turn * p.spin_axis,
            across: pose.turn * p.spin_axis.cross(DVec3::Z).normalize(),
            steer,
            joint,
            pitch,
            seed: [straight, pose],
        })
    }
}

impl Kinematics {
    /// A multilink's travel is wheel rise with the rack centred, as for a double wishbone.
    pub fn multi_link(
        points: MultiLinkPoints,
        q_range: (f32, f32),
        rack_full: f32,
        steered: bool,
    ) -> Result<Self, String> {
        let recipe = Recipe { points: Points::MultiLink(points), q_range, rack_full, steered, scale: None };
        Self::from_links(points, recipe, None)
    }

    pub(super) fn from_links(
        mut points: MultiLinkPoints,
        recipe: Recipe,
        damage: Option<&StrutDamage>,
    ) -> Result<Self, String> {
        let mut lengths = points.links.map(|[a, b]| a.distance(b));
        if let Some(hit) = damage {
            // Damage guess as on a wishbone: both body joints of a bent pair move together.
            let moved = DVec3::from_array(hit.top_mount_move);
            points.init_rise += moved.z;
            let height = |i: usize| points.links[i][1].z;
            let span = (height(2) + height(3) - height(0) - height(1)) * 0.5;
            for [body, _] in &mut points.links[..2] {
                *body += DVec3::from_array(hit.ball_joint_move);
            }
            for [body, _] in &mut points.links[2..4] {
                *body += moved.with_z(0.0) * (span / TOP_MOUNT_HEIGHT);
            }
            lengths[4] -= hit.rod_shorter;
        }
        if lengths.iter().any(|&l| !l.is_finite() || l <= 0.0) {
            return Err("a multilink rod has no length".into());
        }
        let linkage = Linkage { points, lengths, steered: recipe.steered };
        let start = -points.init_rise;
        let seed = Upright { centre: points.centre, turn: DQuat::IDENTITY };
        let solve = |q, s, near| linkage.solve(q, s, near);
        let init = solve(start, 0.0, [seed; 2]).ok_or("the five links do not locate the wheel at rest")?;
        Self::tabulate(&solve, (start, init), recipe, damage.is_some())
    }
}
