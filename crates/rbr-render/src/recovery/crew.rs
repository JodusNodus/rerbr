//! The people who put the car back (ours): who holds it where, how each leans into it, steps after it, lets go, steps
//! back and cheers. Planned whole when the scene starts ([`Helper::holding`], [`Helper::waving`]), so a moment of it
//! ([`Helper::at`]) is read, not stepped. Stage axes (y up), seconds since the call.

use super::body::{Foot, Hold, Rig, Stance};
use super::car::Motion;
use super::END;
use glam::{Mat4, Quat, Vec3};

/// The plan's keys, a second.
const RATE: f32 = 30.0;
/// The hip height of the figure the lengths here are for, metres (the others' scale with theirs).
const HIP: f32 = 0.895;
/// The feet stand this far to each side of the middle; a step's time and lift.
const STANCE: f32 = 0.12;
const STEP: f32 = 0.3;
const LIFT: f32 = 0.07;
/// A braced foot's ball ahead of the hips and the other's behind them, and both's standing, metres.
const BRACED: [f32; 2] = [0.24, -0.42];
const STANDING: [f32; 2] = [0.16, 0.08];
/// A hold higher than this is let go, metres.
const HIGHEST: f32 = 1.62;
/// Walking ahead faster than this, m/s, the feet pass each other; slower they shuffle.
const WALKING: f32 = 0.35;

/// A hand's place on the car: the point and the way out of it, in the body's frame.
pub type Grip = (Vec3, Vec3);

/// Where a helper takes hold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Post {
    /// The hands' places, left first.
    pub grips: [Option<Grip>; 2],
    /// The way they push, in the standing body's frame.
    pub push: Vec3,
    /// How far the body stands aside of the hands, to its left, metres.
    pub aside: f32,
    /// Where they stand at the end, in the standing body's frame.
    pub after: Vec3,
    /// How long after the others they let go and cheer, seconds.
    pub late: f32,
}

/// The body's course at a key.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Key {
    pelvis: Vec3,
    ground: f32,
    lean: f32,
    /// 1 braced against the car, 0 standing.
    braced: f32,
    /// The hands on the car.
    hold: f32,
}

/// A foot on the ground from `to`, on its way there from `from`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Step {
    from: f32,
    to: f32,
    at: Vec3,
}

/// One of the crew.
#[derive(Debug, Clone)]
pub struct Helper {
    keys: Vec<Key>,
    steps: [Vec<Step>; 2],
    ahead: Vec3,
    grips: [Option<Grip>; 2],
    cheer: f32,
    /// It watches the car, not who it waves at.
    watching: bool,
}

/// A helper at a moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// The figure's frame (it faces -z) to the stage.
    pub placement: Mat4,
    pub stance: Stance,
    /// How much of its reaction clip shows, 0 to 1, and since when.
    pub cheer: f32,
    pub since: f32,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

/// The turn about y of a figure facing `ahead`.
fn yaw(ahead: Vec3) -> f32 {
    (-ahead.x).atan2(-ahead.z)
}

/// The figure's left, facing `ahead` (stage axes are left-handed).
fn left(ahead: Vec3) -> Vec3 {
    ahead.cross(Vec3::Y)
}

impl Helper {
    /// Helper with body `rig` at `post` of the car moving by `motion` to stand at `stand` (the body's frame to the
    /// stage), on the `ground` (its height under a point near its height; `None` off it).
    pub fn holding(
        rig: &Rig,
        post: &Post,
        motion: &Motion,
        stand: &Mat4,
        ground: &dyn Fn(Vec3) -> Option<f32>,
    ) -> Helper {
        let scale = rig.hip() / HIP;
        let ahead = flat(stand.transform_vector3(post.push)).normalize_or(Vec3::Z);
        let hands = |t: f32| {
            let car = *stand * motion.at(t).body;
            let held: Vec<Vec3> = post.grips.iter().flatten().map(|g| car.transform_point3(g.0)).collect();
            held.iter().sum::<Vec3>() / held.len().max(1) as f32
        };
        let floor = {
            let first = hands(0.0);
            stand.transform_point3(Vec3::Z * motion.shape().ground()).y.min(first.y)
        };
        // Its hips leaning into its hands at `t`: the lower the hands, the deeper the lean.
        let braced = |t: f32| {
            let hands = hands(t);
            let effort = motion.effort(t + 0.05 * post.late);
            let height = ((hands.y - floor) / scale - 0.8) / 0.8;
            let lean = (mix(0.85, 0.2, height.clamp(0.0, 1.0)) + 0.1 * effort).max(0.15);
            let up = mix(0.74, 0.9, smooth(height * 1.4)) * scale - 0.03 * effort;
            let shoulder = up + lean.cos() * rig.trunk();
            let reach = rig.arm() * mix(0.7, 0.94, effort);
            let drop = hands.y - floor - shoulder;
            let out = (reach * reach - drop * drop).max(0.01).sqrt();
            let back = out + 0.09 + lean.sin() * rig.trunk();
            (flat(hands) - ahead * back + left(ahead) * post.aside, up, lean)
        };
        let let_go = (0..(END * RATE) as usize)
            .map(|k| k as f32 / RATE)
            .find(|&t| t >= motion.let_go() + post.late || hands(t).y - floor > HIGHEST * scale)
            .unwrap_or(END);
        let after = flat(stand.transform_point3(post.after));
        let (loose, loose_up, loose_lean) = braced(let_go);
        // At a walking pace, in the time there is.
        let settled = let_go + (loose.distance(after) / 0.8).clamp(0.9, (END - 0.3 - let_go).max(0.9));
        let mut keys: Vec<Key> = (0..=(END * RATE) as usize + 1)
            .map(|k| {
                let t = k as f32 / RATE;
                let (at, up, lean, held) = if t <= let_go {
                    let (at, up, lean) = braced(t);
                    (at, up, lean, 1.0)
                } else {
                    // The last of the shove carries on a little before the step back.
                    let x = (t - let_go) / (settled - let_go);
                    let carried = ahead * 0.12 * (std::f32::consts::PI * (x * 1.6).min(1.0)).sin();
                    let at = loose.lerp(after, smooth(x * 1.15 - 0.15)) + carried;
                    let up = mix(loose_up, rig.hip() * 0.985, smooth(x * 1.3));
                    (at, up, mix(loose_lean, 0.04, smooth(x * 1.4)), 1.0 - smooth((t - let_go) / 0.28))
                };
                let braced = 1.0 - smooth((t - let_go) / 0.7);
                Key { pelvis: at + Vec3::Y * up, ground: f32::NAN, lean, braced, hold: held }
            })
            .collect();
        // The ground under the hips: found every few keys, straight between.
        let every = 6;
        let mut last = floor;
        let found: Vec<f32> = keys
            .iter()
            .step_by(every)
            .map(|key| {
                last = ground(flat(key.pelvis) + Vec3::Y * last).unwrap_or(last);
                last
            })
            .collect();
        for (k, key) in keys.iter_mut().enumerate() {
            let (i, f) = (k / every, (k % every) as f32 / every as f32);
            key.ground = mix(found[i], found[(i + 1).min(found.len() - 1)], f);
            key.pelvis.y += key.ground;
        }
        let cheer = motion.landed().unwrap_or(motion.let_go() + 0.45).max(let_go + 0.35) + 0.1 + post.late;
        let mut helper =
            Helper { keys, steps: [Vec::new(), Vec::new()], ahead, grips: post.grips, cheer, watching: true };
        helper.walk(ground);
        helper
    }

    /// A marshal standing at `at` (stage axes, on the ground), waving at who comes from `toward`.
    pub fn waving(rig: &Rig, at: Vec3, toward: Vec3) -> Helper {
        let key = Key { pelvis: at + Vec3::Y * rig.hip() * 0.985, ground: at.y, lean: 0.04, braced: 0.0, hold: 0.0 };
        let ahead = flat(toward - at).normalize_or(Vec3::Z);
        let foot = |k: usize| Step {
            from: -1.0,
            to: -1.0,
            at: at + ahead * STANDING[k] + left(ahead) * STANCE * [1.0, -1.0][k],
        };
        Helper {
            keys: vec![key],
            steps: [vec![foot(0)], vec![foot(1)]],
            ahead,
            grips: [None; 2],
            cheer: -1.0,
            watching: false,
        }
    }

    /// Someone standing at `at`, turned to `toward`, cheering the car on with its eyes on it.
    pub fn cheering(rig: &Rig, at: Vec3, toward: Vec3) -> Helper {
        Helper { watching: true, ..Helper::waving(rig, at, toward) }
    }

    fn key(&self, t: f32) -> Key {
        let last = self.keys.len() - 1;
        let at = t.max(0.0) * RATE;
        let (a, b, f) = (self.keys[(at as usize).min(last)], self.keys[(at as usize + 1).min(last)], at.fract());
        Key {
            pelvis: a.pelvis.lerp(b.pelvis, f),
            ground: mix(a.ground, b.ground, f),
            lean: mix(a.lean, b.lean, f),
            braced: mix(a.braced, b.braced, f),
            hold: mix(a.hold, b.hold, f),
        }
    }

    /// Plans the steps the feet take to stay under the hips: on the ground until left behind, one at a time.
    fn walk(&mut self, ground: &dyn Fn(Vec3) -> Option<f32>) {
        let ahead = self.ahead;
        let side = |k: usize| left(ahead) * STANCE * [1.0, -1.0][k];
        // Which foot is the one ahead.
        let mut lead = usize::from(self.keys[0].pelvis.x.to_bits() % 2 == 1);
        let standing = |helper: &Helper, k: usize, lead: usize, t: f32| {
            let key = helper.key(t);
            let i = usize::from(k != lead);
            flat(key.pelvis) + ahead * mix(STANDING[i], BRACED[i], key.braced) + side(k)
        };
        let put = |helper: &Helper, at: Vec3, t: f32| {
            let near = helper.key(t).ground;
            at + Vec3::Y * ground(at + Vec3::Y * near).filter(|h| (h - near).abs() < 0.4).unwrap_or(near)
        };
        for k in 0..2 {
            let at = put(self, standing(self, k, lead, 0.0), 0.0);
            self.steps[k].push(Step { from: -1.0, to: -1.0, at });
        }
        for tick in 0..(END * 60.0) as usize {
            let t = tick as f32 / 60.0;
            if self.steps.iter().any(|steps| steps.last().is_some_and(|s| t < s.to)) {
                continue;
            }
            let hips = flat(self.key(t).pelvis);
            let moving = (flat(self.key(t + 0.15).pelvis) - hips) / 0.15;
            let speed = moving.dot(ahead);
            let walking = speed > WALKING;
            // The faster the body goes, the quicker the feet.
            let long = STEP * mix(1.0, 0.65, smooth(moving.length() / 1.8));
            let behind = |k: usize| {
                let ball = flat(self.steps[k].last().expect("planted").at);
                if walking {
                    -0.3 - (ball - hips).dot(ahead)
                } else {
                    ball.distance(standing(self, k, lead, t + 0.5 * long)) - 0.13
                }
            };
            let k = usize::from(behind(1) > behind(0));
            if behind(k) <= 0.0 {
                continue;
            }
            let to = t + long;
            let at = if walking {
                lead = k;
                flat(self.key(to).pelvis) + ahead * (0.2 + 0.14 * speed) + side(k)
            } else {
                // Under the hips halfway through its stand, while the other foot steps.
                standing(self, k, lead, to + 0.7 * long)
            };
            let at = put(self, at, to);
            self.steps[k].push(Step { from: t, to, at });
        }
    }

    /// Foot `k` at `t`: where its ball is and how far its heel is up, stage axes.
    fn foot(&self, k: usize, t: f32, hips: Vec3) -> (Vec3, f32) {
        let steps = &self.steps[k];
        let i = steps.partition_point(|s| s.from <= t).max(1) - 1;
        let step = steps[i];
        let trailing = |at: Vec3| (((hips - at).dot(self.ahead) - 0.1) * 1.3).clamp(0.0, 0.8);
        if t >= step.to || i == 0 {
            return (step.at, trailing(step.at));
        }
        let from = steps[i - 1].at;
        let x = (t - step.from) / (step.to - step.from);
        let lifted = (std::f32::consts::PI * x).sin();
        (from.lerp(step.at, smooth(x)) + Vec3::Y * LIFT * lifted, trailing(from) * (1.0 - x) + 0.3 * lifted)
    }

    /// The point between its eyes and its chest (the camera's subject).
    pub fn chest(&self, t: f32) -> Vec3 {
        let key = self.key(t);
        key.pelvis + (Vec3::Y * key.lean.cos() + self.ahead * key.lean.sin()) * 0.5
    }

    /// The point between its knees.
    pub fn knees(&self, t: f32) -> Vec3 {
        let key = self.key(t);
        Vec3::new(key.pelvis.x, 0.5 * (key.pelvis.y + key.ground), key.pelvis.z)
    }

    /// Where it stands at the end, on the ground.
    pub fn stands(&self) -> Vec3 {
        let key = self.key(END);
        flat(key.pelvis) + Vec3::Y * key.ground
    }

    /// The helper at `t` with the car's body at `car` (its frame to the stage).
    pub fn at(&self, t: f32, car: &Mat4) -> Moment {
        let key = self.key(t);
        let placement = Mat4::from_translation(flat(key.pelvis) + Vec3::Y * key.ground)
            * Mat4::from_quat(Quat::from_rotation_y(yaw(self.ahead)));
        let own = placement.inverse();
        let feet = [0, 1].map(|k| {
            let (ball, heel) = self.foot(k, t, flat(key.pelvis));
            Foot { ball: own.transform_point3(ball), yaw: [-0.12, 0.12][k], heel }
        });
        let hands = self.grips.map(|grip| {
            let (at, out) = grip?;
            Some(Hold {
                at: own.transform_point3(car.transform_point3(at)),
                out: own.transform_vector3(car.transform_vector3(out)),
                fingers: Vec3::Y + Vec3::NEG_Z * 0.5,
                weight: key.hold,
            })
            .filter(|hold| hold.weight > 0.0)
        });
        let cheer = smooth((t - self.cheer) / 0.45);
        // At the car's side it looks at its hands' work, then in at the driver.
        let seat = own.transform_point3(car.transform_point3(Vec3::new(0.0, 0.1, 0.35)));
        let look = match self.watching {
            true => seat.lerp(Vec3::new(0.0, 0.7, -1.4), 0.45 * key.hold),
            false => Vec3::new(0.0, 1.5, -5.0),
        };
        let stance = Stance { pelvis: own.transform_point3(key.pelvis), lean: key.lean, twist: 0.0, feet, hands, look };
        Moment { placement, stance, cheer, since: self.cheer }
    }
}

#[cfg(test)]
mod tests {
    use super::super::body::tests::figure;
    use super::super::car::tests::car;
    use super::*;

    /// The body's frame to stage axes, on ground at height 0.
    fn stand(motion: &Motion) -> Mat4 {
        crate::coords::physics_to_stage() * Mat4::from_translation(Vec3::Z * -motion.shape().ground())
    }

    fn roof(side: f32) -> Post {
        let grip = |y: f32| Some((Vec3::new(-0.1 * side, y, 0.9), Vec3::Z));
        // Facing the car from its left, the left hand is the one to its front.
        let grips = if side > 0.0 { [grip(0.1), grip(0.5)] } else { [grip(0.5), grip(0.1)] };
        Post { grips, push: Vec3::X * -side, aside: 0.0, after: Vec3::new(1.95 * side, 0.3, 0.0), late: 0.05 }
    }

    #[test]
    fn a_helper_stays_on_its_feet_with_its_hands_on_the_car() {
        for side in [1.0, -1.0] {
            let motion = Motion::righted(car(), side);
            let (rig, stand) = (figure(), stand(&motion));
            let helper = Helper::holding(&rig, &roof(side), &motion, &stand, &|_| Some(0.0));
            let mut last: Option<Moment> = None;
            for k in 0..(END * 60.0) as usize {
                let t = k as f32 / 60.0;
                let now = helper.at(t, &(stand * motion.at(t).body));
                // Its hands in reach of its shoulders while they hold.
                let shoulders =
                    now.stance.pelvis + Vec3::new(0.0, now.stance.lean.cos(), -now.stance.lean.sin()) * rig.trunk();
                for hold in now.stance.hands.iter().flatten().filter(|hold| hold.weight > 0.99) {
                    let far = hold.at.distance(shoulders);
                    assert!(far < rig.arm() + 0.2, "a hand {far} away at {t}");
                }
                for foot in now.stance.feet {
                    let leg = now.stance.pelvis.distance(foot.ball);
                    assert!((0.6..1.08).contains(&leg), "a foot {leg} from the hips at {t}");
                    assert!(foot.ball.y > -1e-3);
                }
                if let Some(last) = last {
                    let moved = (now.placement.w_axis - last.placement.w_axis).length();
                    assert!(moved < 0.05, "{moved} at {t}");
                }
                last = Some(now);
            }
            let clear = stand.inverse().transform_point3(helper.stands()).x * side;
            assert!((1.85..2.05).contains(&clear), "it ends {clear} from the car's middle");
        }
    }

    #[test]
    fn a_pusher_walks_after_the_car() {
        let motion = Motion::pushed(car(), |d| Some(Mat4::from_translation(Vec3::Y * d)));
        let (rig, stand) = (figure(), stand(&motion));
        let grip = |x: f32| Some((Vec3::new(x, 2.0, 0.3), Vec3::Y));
        let post = Post {
            grips: [grip(0.2), grip(-0.2)],
            push: Vec3::NEG_Y,
            aside: 0.0,
            after: Vec3::new(0.0, 3.1, 0.0),
            late: 0.0,
        };
        let helper = Helper::holding(&rig, &post, &motion, &stand, &|_| Some(0.0));
        for steps in &helper.steps {
            assert!((3..9).contains(&steps.len()), "{} steps", steps.len());
        }
        let walked = helper.key(0.0).pelvis.distance(helper.key(END).pelvis);
        assert!(walked > 1.5, "walked {walked}");
    }
}
