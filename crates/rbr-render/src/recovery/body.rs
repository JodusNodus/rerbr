//! A helper's body (ours): a clip's pose bent to a [`Stance`]. The pelvis goes where the stance has it, the trunk leans
//! from the hips up, the legs reach the planted feet, the arms the hands' holds on the car and the head turns to what
//! it looks at. Pure: a pose from a pose, in the figure's frame (it faces -z, y up, its left at +x; the root mirrors
//! the figure into stage axes, so every turn here is laid over the nodes' matrices, never read back from them).

use crate::characters::anim::{between, Skeleton};
use glam::{Mat4, Quat, Vec3};
use std::ops::Range;

/// The way a figure faces, in its own frame.
const AHEAD: Vec3 = Vec3::NEG_Z;
/// The axis a forward lean turns about: up toward ahead.
const LEAN: Vec3 = Vec3::NEG_X;
/// How the lean spreads over the pelvis and the three spine joints.
const LEAN_SHARES: [f32; 4] = [0.4, 0.2, 0.2, 0.2];
/// The share of its length a limb straightens to at most.
const STRAIGHT: f32 = 0.985;
/// The steepest a foot stands on its ball, radians.
const TIPTOE: f32 = 1.0;
/// How far the head turns from the trunk, radians.
const HEAD_TURN: f32 = 1.0;

/// A hand's hold: the point under the palm, the way out of the surface there and the way the fingers point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hold {
    pub at: Vec3,
    pub out: Vec3,
    pub fingers: Vec3,
    /// How much of the arm follows it, 0 (the clip's) to 1.
    pub weight: f32,
}

/// A foot: its ball on the ground, the way it points (a turn about y from ahead) and how far the heel is up, radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Foot {
    pub ball: Vec3,
    pub yaw: f32,
    pub heel: f32,
}

/// What a figure's body does at a moment, in its own frame; left first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stance {
    pub pelvis: Vec3,
    /// How far the trunk leans ahead, and turns to its left, radians.
    pub lean: f32,
    pub twist: f32,
    pub feet: [Foot; 2],
    pub hands: [Option<Hold>; 2],
    pub look: Vec3,
}

/// An arm's or a leg's joints: the upper bone, the lower and the end.
#[derive(Debug, Clone, Copy)]
struct Limb([usize; 3]);

/// The figure's joints and its measures at rest.
#[derive(Debug, Clone)]
pub struct Rig {
    parents: Vec<Option<usize>>,
    /// Each node's last descendant's index, plus one (the tree is in depth-first order).
    ends: Vec<usize>,
    rest: Vec<Mat4>,
    pelvis: usize,
    spine: [usize; 3],
    head: usize,
    arms: [Limb; 2],
    legs: [Limb; 2],
    toes: [usize; 2],
    /// Per hand: the middle finger's first joint, the index's and the little finger's.
    fingers: [[usize; 3]; 2],
    /// Per hand: whether `fingers x thumb side` points out of the palm (1) or its back (-1).
    palm: [f32; 2],
}

fn at(m: &Mat4) -> Vec3 {
    m.w_axis.truncate()
}

fn about(pivot: Vec3, turn: Quat) -> Mat4 {
    Mat4::from_translation(pivot) * Mat4::from_quat(turn) * Mat4::from_translation(-pivot)
}

/// Where a two-bone limb from `a` with bones `upper` and `lower` long bends to reach `target`, its joint toward `pole`:
/// the joint and the end (short of `target` past its reach).
fn bend(a: Vec3, upper: f32, lower: f32, target: Vec3, pole: Vec3) -> (Vec3, Vec3) {
    let way = (target - a).normalize_or(Vec3::NEG_Y);
    let d = a.distance(target).clamp((upper - lower).abs() + 1e-3, (upper + lower) * STRAIGHT);
    let side = (pole - way * pole.dot(way)).normalize_or(way.any_orthonormal_vector());
    let along = (upper * upper + d * d - lower * lower) / (2.0 * d);
    let out = (upper * upper - along * along).max(0.0).sqrt();
    (a + way * along + side * out, a + way * d)
}

impl Rig {
    /// The joints of a figure's `skeleton`, whose nodes stand at `rest`; `None` without one of the Biped's.
    pub fn new(skeleton: &Skeleton, rest: Vec<Mat4>) -> Option<Rig> {
        let find = |name: &str| skeleton.find(&format!("Bip01 {name}"));
        let limb = |side: &str, bones: [&str; 3]| -> Option<Limb> {
            let [a, b, c] = bones.map(|bone| find(&format!("{side} {bone}")));
            Some(Limb([a?, b?, c?]))
        };
        let both = |bones: [&str; 3]| Some([limb("L", bones)?, limb("R", bones)?]);
        let mut ends: Vec<usize> = (1..=skeleton.nodes.len()).collect();
        for i in (0..skeleton.nodes.len()).rev() {
            if let Some(parent) = skeleton.nodes[i].parent {
                ends[parent] = ends[parent].max(ends[i]);
            }
        }
        let fingers = both(["Finger2", "Finger1", "Finger4"])?.map(|limb| limb.0);
        let arms = both(["UpperArm", "Forearm", "Hand"])?;
        // At rest the arms hang out to the sides, the palms down and in.
        let palm = [0, 1].map(|k| {
            let inward = Vec3::new(if k == 0 { -1.0 } else { 1.0 }, -1.0, 0.0);
            let (f, s) = hand_axes(&rest, arms[k].0[2], fingers[k]);
            f.cross(s).dot(inward).signum()
        });
        Some(Rig {
            parents: skeleton.nodes.iter().map(|node| node.parent).collect(),
            ends,
            pelvis: find("Pelvis")?,
            spine: [find("Spine")?, find("Spine1")?, find("Spine2")?],
            head: find("Head")?,
            arms,
            legs: both(["Thigh", "Calf", "Foot"])?,
            toes: [find("L Toe0")?, find("R Toe0")?],
            fingers,
            palm,
            rest,
        })
    }

    fn rest_at(&self, node: usize) -> Vec3 {
        at(&self.rest[node])
    }

    /// The pelvis' height standing, and the shoulders' over it.
    pub fn hip(&self) -> f32 {
        self.rest_at(self.pelvis).y
    }

    pub fn trunk(&self) -> f32 {
        self.rest_at(self.arms[0].0[0]).y - self.hip()
    }

    /// The arm's length from the shoulder to the wrist.
    pub fn arm(&self) -> f32 {
        self.length(self.arms[0], 0) + self.length(self.arms[0], 1)
    }

    fn length(&self, limb: Limb, bone: usize) -> f32 {
        self.rest_at(limb.0[bone]).distance(self.rest_at(limb.0[bone + 1]))
    }

    /// Whether `node` is a finger's (those lie flat on a held surface, as at rest).
    pub fn finger(&self, node: usize) -> Option<usize> {
        (0..2).find(|&k| (self.arms[k].0[2] + 1..self.ends[self.arms[k].0[2]]).contains(&node))
    }

    fn below(&self, node: usize) -> Range<usize> {
        node..self.ends[node]
    }

    /// Lays `turn` over `node` and all it carries, but for the subtrees of `skip`.
    fn turn(&self, world: &mut [Mat4], node: usize, turn: Mat4, skip: &[usize]) {
        for i in self.below(node) {
            if !skip.iter().any(|&s| self.below(s).contains(&i)) {
                world[i] = turn * world[i];
            }
        }
    }

    /// Bends `limb` to reach `target`, its joint toward `pole`.
    fn reach(&self, world: &mut [Mat4], limb: Limb, target: Vec3, pole: Vec3) {
        let [a, b, c] = limb.0;
        let (joint, end) =
            bend(at(&world[a]), self.length(limb, 0), self.length(limb, 1), target, pole.normalize_or(AHEAD));
        for (from, to, goal) in [(a, b, joint), (b, c, end)] {
            let pivot = at(&world[from]);
            let arc = Quat::from_rotation_arc(
                (at(&world[to]) - pivot).normalize_or(Vec3::NEG_Y),
                (goal - pivot).normalize_or(Vec3::NEG_Y),
            );
            self.turn(world, from, about(pivot, arc), &[]);
        }
    }

    /// Bends the clip pose `world` (every node's matrix in the figure's frame) to `stance`.
    pub fn pose(&self, mut world: Vec<Mat4>, stance: &Stance) -> Vec<Mat4> {
        let w = &mut world;
        let thighs = [self.legs[0].0[0], self.legs[1].0[0]];
        let carried = Mat4::from_translation(stance.pelvis - at(&w[self.pelvis]));
        self.turn(w, self.pelvis, carried, &[]);
        for (k, node) in [self.pelvis, self.spine[0], self.spine[1], self.spine[2]].into_iter().enumerate() {
            // The thighs hang from the first spine joint in the Biped, but follow the pelvis.
            let skip: &[usize] = if k == 0 { &[] } else { &thighs };
            let turn = Quat::from_axis_angle(LEAN, stance.lean * LEAN_SHARES[k])
                * Quat::from_rotation_y(-stance.twist * LEAN_SHARES[k]);
            let turn = about(at(&w[node]), turn);
            self.turn(w, node, turn, skip);
        }
        for k in 0..2 {
            self.leg(w, k, stance.feet[k]);
        }
        self.look(w, stance.look, stance.lean, 1.0);
        for k in 0..2 {
            if let Some(hold) = stance.hands[k].filter(|hold| hold.weight > 0.0) {
                self.arm_to(w, k, hold);
            }
        }
        world
    }

    /// Stands leg `k` on `foot`: the heel comes up as far as the leg needs to reach.
    fn leg(&self, world: &mut [Mat4], k: usize, foot: Foot) {
        let Limb([thigh, _, ankle]) = self.legs[k];
        let (hip, toe) = (at(&world[thigh]), self.toes[k]);
        let yaw = Quat::from_rotation_y(foot.yaw);
        let back = self.rest_at(ankle) - self.rest_at(toe);
        let raised = |heel: f32| yaw * Quat::from_axis_angle(LEAN, heel);
        let reach = (self.length(self.legs[k], 0) + self.length(self.legs[k], 1)) * STRAIGHT;
        let far = |heel: f32| hip.distance(foot.ball + raised(heel) * back) > reach;
        let mut heel = foot.heel;
        let mut ball = foot.ball;
        if far(TIPTOE.max(heel)) {
            // Out of reach on the toes too, it is dragged along the ground.
            let ankle = foot.ball + raised(TIPTOE.max(heel)) * back;
            let way = Vec3::new(ankle.x - hip.x, 0.0, ankle.z - hip.z);
            let most = (reach * reach - (hip.y - ankle.y).powi(2)).max(0.0).sqrt() * 0.999;
            ball -= way * (1.0 - most / way.length().max(most)).max(0.0);
        }
        let far = |heel: f32| hip.distance(ball + raised(heel) * back) > reach;
        if far(heel) {
            let (mut low, mut high) = (heel, TIPTOE.max(heel));
            for _ in 0..12 {
                let middle = 0.5 * (low + high);
                if far(middle) {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            heel = high;
        }
        let turn = raised(heel);
        let out = Vec3::X * if k == 0 { 0.12 } else { -0.12 };
        self.reach(world, self.legs[k], ball + turn * back, yaw * (AHEAD + out));
        let end = at(&world[ankle]);
        // The sole as at rest, tipped up on its ball; the toes stay flat.
        for i in self.below(ankle) {
            world[i] = Mat4::from_translation(end)
                * Mat4::from_quat(turn)
                * Mat4::from_translation(-self.rest_at(ankle))
                * self.rest[i];
        }
        let ball = at(&world[toe]);
        for i in self.below(toe) {
            world[i] = Mat4::from_translation(ball)
                * Mat4::from_quat(yaw)
                * Mat4::from_translation(-self.rest_at(toe))
                * self.rest[i];
        }
    }

    /// The pose `weight` of the way from the `stood` one to the `walked` one, joint by joint (nodes' matrices in the
    /// figure's frame), the head then turned `glance` of the way to look at `to`.
    pub fn stride(&self, stood: &[Mat4], walked: &[Mat4], weight: f32, (to, glance): (Vec3, f32)) -> Vec<Mat4> {
        let mut world: Vec<Mat4> = Vec::with_capacity(stood.len());
        for (i, parent) in self.parents.iter().enumerate() {
            let local = |pose: &[Mat4]| parent.map_or(pose[i], |p| pose[p].inverse() * pose[i]);
            let local = between(local(stood), local(walked), weight);
            world.push(parent.map_or(local, |p| world[p] * local));
        }
        if glance > 0.0 {
            self.look(&mut world, to, 0.0, glance * weight);
        }
        world
    }

    /// Whether `node` is of an arm.
    pub fn of_arm(&self, node: usize) -> bool {
        self.arms.iter().any(|arm| self.below(arm.0[0]).contains(&node))
    }

    /// Whether a hand is up at the chest or over it in the pose `world`.
    pub fn raised(&self, world: &[Mat4]) -> bool {
        self.arms.iter().any(|arm| at(&world[arm.0[2]]).y > self.hip() * 1.22)
    }

    /// Turns the head `share` of the way to look at `to`: with the trunk leant by `lean` it first comes back up with
    /// the neck.
    fn look(&self, world: &mut [Mat4], to: Vec3, lean: f32, share: f32) {
        let pivot = at(&world[self.head]);
        let leant = Quat::from_axis_angle(LEAN, lean) * AHEAD;
        let turn = Quat::from_rotation_arc(leant, (to - pivot).normalize_or(AHEAD));
        let (axis, angle) = turn.to_axis_angle();
        let turn = Quat::from_axis_angle(axis, angle.min(HEAD_TURN) * share);
        self.turn(world, self.head, about(pivot, turn), &[]);
    }

    /// Lays hand `k` on `hold`: the elbow down and out, half of the wrist's turn taken by the forearm.
    fn arm_to(&self, world: &mut [Mat4], k: usize, hold: Hold) {
        let limb = self.arms[k];
        let [_, forearm, hand] = limb.0;
        let side = if k == 0 { Vec3::X } else { Vec3::NEG_X };
        let weight = hold.weight.min(1.0);
        let out = hold.out.normalize_or(-AHEAD);
        let fingers = (hold.fingers - out * hold.fingers.dot(out)).normalize_or(Vec3::Y);
        // The wrist: behind the palm, along the fingers, off the surface by the hand's half thickness.
        let palm = self.rest_at(self.fingers[k][0]).distance(self.rest_at(hand)) * 0.8;
        let wrist = hold.at - fingers * palm + out * 0.03;
        let target = at(&world[hand]).lerp(wrist, weight);
        self.reach(world, limb, target, side * 0.55 + Vec3::NEG_Y);

        // The palm on the surface, by the hand's own axes.
        let (f, s) = hand_axes(world, hand, self.fingers[k]);
        let n = f.cross(s);
        let facing = -out * self.palm[k];
        let to = glam::Mat3::from_cols(fingers, facing.cross(fingers), facing);
        let from = glam::Mat3::from_cols(f, s, n);
        let turn = Quat::from_mat3(&(to * from.transpose())).normalize();
        let turn = Quat::IDENTITY.slerp(turn, weight);
        // The part of that turn about the forearm, half of it by the forearm itself.
        let bone = (at(&world[hand]) - at(&world[forearm])).normalize_or(f);
        let about_bone = Vec3::new(turn.x, turn.y, turn.z).dot(bone);
        let twist = 2.0 * about_bone.atan2(turn.w);
        let twist = (twist + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        let half = Quat::from_axis_angle(bone, 0.5 * twist);
        self.turn(world, forearm, about(at(&world[forearm]), half), &[]);
        let wrist = at(&world[hand]);
        self.turn(world, hand, about(wrist, turn * half.inverse()), &[]);
    }
}

/// A hand's axes in `world`: along its fingers and toward its thumb's side, square to each other.
fn hand_axes(world: &[Mat4], hand: usize, [middle, index, little]: [usize; 3]) -> (Vec3, Vec3) {
    let f = (at(&world[middle]) - at(&world[hand])).normalize_or(Vec3::NEG_Y);
    let s = at(&world[index]) - at(&world[little]);
    (f, (s - f * s.dot(f)).normalize_or(f.any_orthonormal_vector()))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::characters::anim::Node;

    /// A Biped's joints as Rocketbox places them at rest, mirrored into stage axes.
    pub fn figure() -> Rig {
        let side = |s: f32| {
            let name = |bone: &str| format!("Bip01 {} {bone}", if s > 0.0 { "L" } else { "R" });
            let p = move |x: f32, y: f32, z: f32| Vec3::new(s * x, y, -z);
            (
                vec![
                    (name("Thigh"), "Bip01 Spine".to_owned(), p(0.088, 0.895, 0.0)),
                    (name("Calf"), name("Thigh"), p(0.109, 0.497, 0.016)),
                    (name("Foot"), name("Calf"), p(0.117, 0.102, -0.015)),
                    (name("Toe0"), name("Foot"), p(0.151, 0.002, 0.119)),
                ],
                vec![
                    (name("Clavicle"), "Bip01 Neck".to_owned(), p(0.073, 1.459, -0.024)),
                    (name("UpperArm"), name("Clavicle"), p(0.21, 1.428, -0.025)),
                    (name("Forearm"), name("UpperArm"), p(0.416, 1.23, -0.019)),
                    (name("Hand"), name("Forearm"), p(0.588, 1.046, 0.081)),
                    (name("Finger1"), name("Hand"), p(0.638, 0.981, 0.133)),
                    (name("Finger2"), name("Hand"), p(0.646, 0.977, 0.111)),
                    (name("Finger4"), name("Hand"), p(0.64, 0.973, 0.068)),
                ],
            )
        };
        let ((left_leg, left_arm), (right_leg, right_arm)) = (side(1.0), side(-1.0));
        let bone = |name: &str, parent: &str, y: f32| (format!("Bip01 {name}"), parent.to_owned(), Vec3::Y * y);
        let joints: Vec<(String, String, Vec3)> = [bone("Pelvis", "", 0.895), bone("Spine", "Bip01 Pelvis", 1.015)]
            .into_iter()
            .chain(left_leg)
            .chain(right_leg)
            .chain([bone("Spine1", "Bip01 Spine", 1.168), bone("Spine2", "Bip01 Spine1", 1.321)])
            .chain([bone("Neck", "Bip01 Spine2", 1.521), bone("Head", "Bip01 Neck", 1.587)])
            .chain(left_arm)
            .chain(right_arm)
            .collect();
        let nodes = joints
            .iter()
            .map(|(name, parent, _)| Node {
                name: name.clone(),
                parent: joints.iter().position(|(other, ..)| other == parent),
            })
            .collect();
        let rest = joints.iter().map(|&(_, _, p)| Mat4::from_translation(p)).collect();
        Rig::new(&Skeleton { nodes }, rest).expect("a Biped")
    }

    fn stance() -> Stance {
        let foot = |x: f32, z: f32| Foot { ball: Vec3::new(x, 0.0, z), yaw: 0.0, heel: 0.0 };
        Stance {
            pelvis: Vec3::new(0.0, 0.8, 0.0),
            lean: 0.7,
            twist: 0.0,
            feet: [foot(0.12, -0.2), foot(-0.12, 0.45)],
            hands: [None; 2],
            look: Vec3::new(0.0, 1.0, -2.0),
        }
    }

    #[test]
    fn the_hands_and_feet_reach_what_they_hold() {
        let rig = figure();
        let hold = |x: f32| Hold { at: Vec3::new(x, 1.05, -0.72), out: Vec3::Z, fingers: Vec3::Y, weight: 1.0 };
        let stance = Stance { hands: [Some(hold(0.18)), Some(hold(-0.18))], ..stance() };
        let world = rig.pose(rig.rest.clone(), &stance);
        for k in 0..2 {
            let ball = at(&world[rig.toes[k]]);
            assert!(ball.distance(stance.feet[k].ball) < 0.02, "foot {k} at {ball}");
            let [_, _, hand] = rig.arms[k].0;
            let (fingers, thumb) = hand_axes(&world, hand, rig.fingers[k]);
            assert!(fingers.dot(Vec3::Y) > 0.98, "hand {k}'s fingers {fingers}");
            let palm = fingers.cross(thumb) * rig.palm[k];
            assert!(palm.dot(Vec3::NEG_Z) > 0.98, "hand {k}'s palm {palm}");
            // The thumbs are inward with the fingers up and the palms ahead.
            assert!(thumb.x * [-1.0, 1.0][k] > 0.9, "hand {k}'s thumb {thumb}");
            let off = (at(&world[hand]) - hold(0.0).at).z;
            assert!((0.0..0.08).contains(&off), "hand {k} is {off} off the surface");
        }
    }

    #[test]
    fn a_foot_out_of_reach_is_dragged_not_kicked_up() {
        let rig = figure();
        let mut stance = stance();
        stance.feet[0].ball.z = -1.3;
        let world = rig.pose(rig.rest.clone(), &stance);
        let toes = at(&world[rig.toes[0]]);
        assert!(toes.y.abs() < 0.03 && (-1.0..-0.3).contains(&toes.z), "the toes at {toes}");
    }

    #[test]
    fn a_far_foot_lifts_its_heel_and_the_bones_keep_their_lengths() {
        let rig = figure();
        let world = rig.pose(rig.rest.clone(), &stance());
        let [_, _, ankle] = rig.legs[1].0;
        assert!(at(&world[ankle]).y > 0.13, "the back heel is up: {}", at(&world[ankle]).y);
        for limb in rig.legs.iter().chain(&rig.arms) {
            for bone in 0..2 {
                let long = at(&world[limb.0[bone]]).distance(at(&world[limb.0[bone + 1]]));
                assert!((long - rig.length(*limb, bone)).abs() < 2e-3, "{limb:?} {bone}: {long}");
            }
        }
        // The knees point ahead.
        for leg in &rig.legs {
            let [hip, knee, ankle] = leg.0.map(|i| at(&world[i]));
            assert!(knee.z < 0.5 * (hip.z + ankle.z), "{hip} {knee} {ankle}");
        }
    }
}
