//! What stands about the recovered car (ours): the ground its people run on, what is in their way, and the road they
//! must be off before the car drives away ([`About::aside`]). Stage axes (y up).

use super::car::crosses;
use super::crew::vary;
use crate::stage_probe::StageProbe;
use glam::{Mat4, Vec2, Vec3};

/// A person on the ground climbs or drops this much over a [`STRIDE`] at most, metres.
const CLIMB: f32 = 0.3;
const STRIDE: f32 = 0.5;
/// The heights over the ground somebody's way must be free at: of solid things, and of all that can be seen (a
/// fence's top is under the chest), metres.
const KNEE: f32 = 0.5;
const SEEN: [f32; 2] = [0.75, 1.15];
/// How far off the driveline, and out of the car's own way, nobody needs to go further, metres.
const OFF: f32 = 4.6;
/// What a metre further back behind the car is worth of that, where a fence or a bank keeps them by the road.
const BEHIND: f32 = 0.45;
/// Two people stand no nearer than this, metres.
const APART: f32 = 1.1;
/// How far they run at most, and in how many directions and lengths places are tried.
const RUN: [f32; 6] = [6.6, 5.6, 4.7, 3.8, 3.0, 2.2];
const WAYS: usize = 20;

/// The car standing: its body's frame to the stage and the corners of its box.
#[derive(Debug, Clone, Copy)]
pub struct Standing {
    pub frame: Mat4,
    pub low: Vec3,
    pub high: Vec3,
}

/// What the plan reads of the stage about the car: its ground, and all that hides things from the camera (z up, both
/// faces).
pub struct About {
    pub ground: StageProbe,
    pub blocks: StageProbe,
    /// Where people stand, stage axes.
    pub people: Vec<Vec3>,
    /// The driveline near the car, a point every metre or few, stage axes.
    pub road: Vec<Vec3>,
}

fn swap(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.z, v.y)
}

fn level(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

/// How far `p` is from the way from `a` to `b`.
fn off(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let way = b - a;
    let along = ((p - a).dot(way) / way.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + way * along)
}

impl About {
    /// The ground's height under `at` (stage axes), from a step over its height to a step under it.
    pub fn height(&self, at: Vec3) -> Option<f32> {
        let from = Vec3::new(at.x, at.z, at.y + 0.9);
        self.ground.segment(from, from - Vec3::Z * 2.2).map(|hit| hit.point.z)
    }

    /// Whether nothing solid is between `from` and `to`.
    pub fn free(&self, from: Vec3, to: Vec3) -> bool {
        self.ground.segment(swap(from), swap(to)).is_none()
    }

    /// Whether a person can stand at `at`, near the height it has, with nothing solid between it and `car`.
    pub fn room(&self, at: Vec3, car: Vec3) -> bool {
        self.height(at)
            .is_some_and(|h| (h - at.y).abs() < 0.4 && self.free(car + Vec3::Y * 0.4, Vec3::new(at.x, h + 1.0, at.z)))
    }

    /// Where someone on the ground at `from` running straight to `to` ends, `None` where they cannot: a bank, a wall,
    /// a fence, a bush or a bystander in the way.
    pub fn run(&self, from: Vec3, to: Vec3) -> Option<Vec3> {
        let long = level(to).distance(level(from));
        let count = (long / STRIDE).ceil().max(1.0) as usize;
        let mut last = Vec3::new(from.x, self.height(from)?, from.z);
        for k in 1..=count {
            let at = from.lerp(to, k as f32 / count as f32);
            let next = Vec3::new(at.x, self.height(Vec3::new(at.x, last.y, at.z))?, at.z);
            let up = |v: Vec3, by: f32| swap(v + Vec3::Y * by);
            if (next.y - last.y).abs() > CLIMB
                || self.ground.segment(up(last, KNEE), up(next, KNEE)).is_some()
                || SEEN.iter().any(|&h| self.blocks.segment(up(last, h), up(next, h)).is_some())
            {
                return None;
            }
            last = next;
        }
        let met = |other: &Vec3| off(level(*other), level(from), level(to)) < 0.6;
        (!self.people.iter().any(met)).then_some(last)
    }

    /// How far `at` is out of the way of `car` driving off: off the driveline and beside the car's own lane, or else
    /// back behind it.
    fn clear(&self, at: Vec3, car: &Standing) -> f32 {
        let road = self.road.windows(2).map(|w| off(level(at), level(w[0]), level(w[1]))).fold(f32::MAX, f32::min);
        let own = car.frame.inverse().transform_point3(at);
        let lane = if (-14.0..7.0).contains(&own.y) { own.x.abs() - 0.5 * car.high.x } else { f32::MAX };
        // The player looks up the road from behind the car.
        if own.x.abs() < car.high.x + 1.0 && own.y > 0.0 {
            return lane.min(road).min(0.0);
        }
        road.min(lane) + BEHIND * (own.y - car.high.y).clamp(0.0, 5.0)
    }

    /// Where someone at `from` gets out of the way of `car` to, not where others are (`taken`): the nearest place well
    /// off the road they can run straight to, round the car, never across its nose. `None` when they are best off
    /// where they are. `seed` tells two people's tastes apart.
    pub fn aside(&self, from: Vec3, car: &Standing, taken: &[Vec3], seed: u32) -> Option<Vec3> {
        let own = car.frame.inverse();
        let low = Vec3::new(car.low.x - 0.35, car.low.y - 0.35, car.low.z - 1.0);
        let high = Vec3::new(car.high.x + 0.35, car.high.y + 0.35, car.high.z + 1.0);
        // Ahead of the nose too, as the car may be off already.
        let ahead = Vec3::new(low.x, low.y - 8.0, low.z);
        let a = own.transform_point3(from);
        let near = a.x > low.x && a.x < high.x && a.y > low.y && a.y < high.y;
        let worth = |at: Vec3| {
            let out = (self.clear(at, car) / OFF).clamp(0.0, 1.0);
            out - 0.03 * level(at).distance(level(from))
        };
        let mut places: Vec<(f32, Vec3)> = (0..WAYS * RUN.len())
            .filter_map(|k| {
                let turn = (k % WAYS) as f32 / WAYS as f32 * std::f32::consts::TAU + 0.2 * vary(seed, k as u32);
                let far = RUN[k / WAYS] + 0.35 * vary(seed, 1000 + k as u32);
                let at = from + Vec3::new(turn.cos(), 0.0, turn.sin()) * far;
                let b = own.transform_point3(at);
                let through = !near && crosses(a, b, ahead, high);
                let apart = taken.iter().chain(&self.people).all(|t| level(*t).distance(level(at)) > APART);
                (!through && apart).then(|| (worth(at) + 0.05 * vary(seed, 2000 + k as u32), at))
            })
            .collect();
        places.sort_by(|a, b| b.0.total_cmp(&a.0));
        let here = worth(from);
        places.into_iter().take_while(|p| p.0 > here + 0.02).find_map(|(_, at)| self.run(from, at))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Level ground at height 0, 40 m about the origin, with no road.
    pub fn plain() -> About {
        let c = |x: f32, y: f32| Vec3::new(x, y, 0.0);
        let floor =
            [[c(-40.0, -40.0), c(40.0, 40.0), c(40.0, -40.0)], [c(-40.0, -40.0), c(-40.0, 40.0), c(40.0, 40.0)]];
        let probe = || StageProbe::from_triangles(&floor);
        About { ground: probe(), blocks: probe(), people: Vec::new(), road: Vec::new() }
    }

    /// A car at the origin facing -z.
    fn car() -> Standing {
        let frame = Mat4::from_cols(Vec3::X.extend(0.0), Vec3::Z.extend(0.0), Vec3::Y.extend(0.0), glam::Vec4::W);
        Standing { frame, low: Vec3::new(-0.9, -2.0, -0.5), high: Vec3::new(0.9, 2.0, 0.9) }
    }

    #[test]
    fn people_get_off_the_road_and_out_of_the_cars_way() {
        let along = |x: f32| (-15..15).map(|k| Vec3::new(x, 0.0, k as f32)).collect::<Vec<_>>();
        for (road, from) in [(0.0, Vec3::new(1.9, 0.0, 0.4)), (-1.5, Vec3::new(-1.9, 0.0, -0.5))] {
            let about = About { road: along(road), ..plain() };
            let mut taken = Vec::new();
            for k in 0..4 {
                let at = about.aside(from, &car(), &taken, k).expect("a place");
                assert!((at.x - road).abs() > 3.2 && at.x.abs() > 3.0, "{at} is on the road at {road}");
                assert!(at.x * from.x > 0.0, "{at}: round the car");
                taken.push(at);
            }
        }
    }

    #[test]
    fn nobody_runs_through_a_wall_or_a_bystander() {
        let from = Vec3::new(1.9, 0.0, 0.0);
        let wall = |x: f32| {
            let (a, b, c) = (Vec3::new(x, -30.0, 0.0), Vec3::new(x, 30.0, 0.0), Vec3::new(x, 0.0, 30.0));
            [[a, b, c], [a, c, b]]
        };
        let floor = plain().ground.triangles_in(Vec3::splat(-50.0), Vec3::splat(50.0), usize::MAX);
        let solid: Vec<_> = floor.iter().copied().chain(wall(3.0)).collect();
        let walled = About { ground: StageProbe::from_triangles(&solid), ..plain() };
        assert!(walled.run(from, Vec3::new(5.0, 0.0, 0.0)).is_none());
        assert!(walled.aside(from, &car(), &[], 1).is_none_or(|at| at.x < 3.0));
        // A fence no higher than the waist, which only shows.
        let (a, b, c) = (Vec3::new(3.0, -30.0, 0.0), Vec3::new(3.0, 30.0, 0.0), Vec3::new(3.0, 30.0, 0.9));
        let d = Vec3::new(3.0, -30.0, 0.9);
        let fence = [[a, b, c], [a, c, b], [a, c, d], [a, d, c]];
        let seen: Vec<_> = floor.iter().copied().chain(fence).collect();
        let fenced = About { blocks: StageProbe::from_triangles(&seen), ..plain() };
        assert!(fenced.run(from, Vec3::new(5.0, 0.0, 0.0)).is_none());
        let crowded = About { people: vec![Vec3::new(3.5, 0.0, 0.0)], ..plain() };
        assert!(crowded.run(from, Vec3::new(5.0, 0.0, 0.0)).is_none());
        assert!(crowded.run(from, Vec3::new(5.0, 0.0, 3.0)).is_some());
    }
}
