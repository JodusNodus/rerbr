//! The ground under a side road at its junction. The terrain is levelled across the stage road only: on a slope its
//! edge stands a step over or under the road, and the side road (a lane between banks the terrain's 0.95 m pixels blur)
//! climbed that step and the lumps behind it (Theux 1.85 km: 0.6 m up and 0.9 m down within 4 m of the mouth). A real
//! junction is graded: the bed runs straight from the stage road's edge to the terrain's own smoothed height [`RAMP`]
//! metres out, follows that to [`LENGTH`], and is level across the road with a [`FEATHER`] to the terrain either side.
use crate::osmroads::SideRoad;
use crate::sideroads::Paved;
use rbr_btb_writer::road::Line;

const LENGTH: usize = 45;
const RAMP: usize = 12;
const FEATHER: f64 = 2.5;
/// The bed's end fades back to the terrain over this many metres.
const END: usize = 8;
/// The terrain's height along the road is its mean over this many metres either side.
const SMOOTH: usize = 4;
/// The bed starts at the edge of the stage road's levelled strip and is whole this far out, metres.
const CLEAR: f64 = 0.5;

pub struct Bed {
    points: Vec<[f64; 2]>,
    target: Vec<f64>,
    half: f64,
    bounds: [f64; 4],
    /// The stage line about the mouth with its half widths.
    stage: Vec<([f64; 2], f64)>,
}

impl Bed {
    /// The bed of `road` on the terrain `height`, `None` where the terrain has a hole under it.
    pub fn new(road: &SideRoad, line: &Line, height: &dyn Fn(f64, f64) -> Option<f64>) -> Option<Bed> {
        let (s0, _) = rbr_btb_writer::road::project(line, [road.points[0][0], road.points[0][1], 0.]);
        let stage: Vec<([f64; 2], f64)> = (0..=120)
            .map(|k| (s0 - 60. + k as f64).clamp(0., line.length()))
            .map(|s| (line.sample(s).0, line.width_at(s) / 2.))
            .map(|(p, half)| ([p[0], p[1]], half))
            .collect();
        let outside = |p: &[f64; 2]| stage.iter().all(|(q, half)| (q[0] - p[0]).hypot(q[1] - p[1]) > *half);
        // [`LENGTH`] metres past the stage road's edge: a through road starts 45 m back along the stage road
        // (`sideroads::LEAD`), and its bed ended a few metres past the edge, the lane beyond on the bare terrain (Theux
        // route 1866 m: 25 cm up and 56 cm down within 3 m, 14 m out; the user's note 16, "doesn't look natural").
        let edge = if road.branch { 0 } else { road.points.iter().position(outside).unwrap_or(0).saturating_sub(1) };
        let points: Vec<[f64; 2]> = road.points.iter().take(edge + LENGTH).copied().collect();
        if points.len() < edge + RAMP + 2 {
            return None;
        }
        let raw: Vec<f64> = points.iter().map(|p| height(p[0], p[1])).collect::<Option<_>>()?;
        let n = raw.len();
        let smooth: Vec<f64> = (0..n)
            .map(|i| {
                let window = &raw[i.saturating_sub(SMOOTH)..(i + SMOOTH + 1).min(n)];
                window.iter().sum::<f64>() / window.len() as f64
            })
            .collect();
        // A branch starts on another side road's bed: no ramp from the stage road.
        let target = if road.branch {
            smooth
        } else {
            let to = (edge + RAMP).min(n - 1);
            (0..n)
                .map(|i| match i {
                    _ if i <= edge => raw[edge],
                    _ if i < to => raw[edge] + (smooth[to] - raw[edge]) * (i - edge) as f64 / (to - edge) as f64,
                    _ => smooth[i],
                })
                .collect()
        };
        let bounds = crate::trees::bounds(&points);
        Some(Bed { points, target, half: road.width / 2. + 0.5, bounds, stage })
    }

    /// The terrain's height `z` at `(x, y)` with the bed in it.
    pub fn level(&self, x: f64, y: f64, z: f64) -> f64 {
        let reach = self.half + FEATHER;
        if crate::trees::outside(self.bounds, x, y, reach) {
            return z;
        }
        let (i, d) = self.nearest(x, y);
        if d >= reach {
            return z;
        }
        let clear = self.clear(x, y);
        let weight =
            ease((reach - d) / FEATHER) * ease(clear / CLEAR) * ease((self.points.len() - 1 - i) as f64 / END as f64);
        z + weight * (self.target[i] - z)
    }
}

/// The over-relaxation of a junction's grading sweeps.
const RELAX: f64 = 1.85;

/// A junction's surveyed paved ground ([`Paved`]) graded: between the stage road's strip and the side road's bed, which
/// it keeps, the heights relax to a smooth surface (each node the mean of its paved neighbours), and the terrain
/// [`FEATHER`] metres about it comes over to that.
pub struct Square {
    corner: [f64; 2],
    m: usize,
    /// Per node: the graded height and its weight.
    nodes: Vec<(f64, f64)>,
    /// The nodes on the paved ground itself.
    paved: Vec<bool>,
    stage: Vec<([f64; 2], f64)>,
}

impl Bed {
    pub fn square(&self, paved_ground: &Paved, height: &dyn Fn(f64, f64) -> Option<f64>) -> Square {
        const STEP: f64 = Paved::STEP;
        let m = paved_ground.m;
        let at =
            |i: usize| [paved_ground.corner[0] + (i % m) as f64 * STEP, paved_ground.corner[1] + (i / m) as f64 * STEP];
        let clear = |p: [f64; 2]| self.clear(p[0], p[1]);
        // The nodes' heights: `None` off the paved ground; `fixed` on the stage road and along the bed's middle.
        let mut value: Vec<Option<f64>> =
            (0..m * m).map(|i| (paved_ground.field[i] >= 0.5).then(|| height(at(i)[0], at(i)[1])).flatten()).collect();
        let mut fixed = vec![false; m * m];
        for i in 0..m * m {
            if value[i].is_none() {
                continue;
            }
            let p = at(i);
            let (j, d) = self.nearest(p[0], p[1]);
            if clear(p) < 0. {
                fixed[i] = true;
            } else if d < 1. {
                (value[i], fixed[i]) = (Some(self.target[j]), true);
            }
        }
        let around = |i: usize| {
            let (x, y) = (i % m, i / m);
            [(x > 0).then(|| i - 1), (x + 1 < m).then(|| i + 1), (y > 0).then(|| i - m), (y + 1 < m).then(|| i + m)]
        };
        // Over-relaxed ([`RELAX`]): plain sweeps of the mean move a hump 20 m across by a few per cent in 400 rounds, and
        // the terrain's ridges stood on the junction as dunes (Theux route 1850 m, the user's note 16: "doesn't look
        // natural").
        for _ in 0..400 {
            for i in 0..m * m {
                let Some(old) = value[i].filter(|_| !fixed[i]) else { continue };
                let near: Vec<f64> = around(i).into_iter().flatten().filter_map(|j| value[j]).collect();
                if !near.is_empty() {
                    value[i] = Some(old + RELAX * (near.iter().sum::<f64>() / near.len() as f64 - old));
                }
            }
        }
        // Out over the feather: each ring takes its graded neighbours' mean and a smaller weight.
        let paved: Vec<bool> = value.iter().map(Option::is_some).collect();
        let rings = (FEATHER / STEP) as usize;
        let mut nodes: Vec<Option<(f64, f64)>> = value.iter().map(|v| v.map(|v| (v, 1.))).collect();
        for ring in 1..=rings {
            let found: Vec<(usize, f64)> = (0..m * m)
                .filter(|&i| nodes[i].is_none())
                .filter_map(|i| {
                    let near: Vec<f64> =
                        around(i).into_iter().flatten().filter_map(|j| nodes[j].map(|n| n.0)).collect();
                    (!near.is_empty()).then(|| (i, near.iter().sum::<f64>() / near.len() as f64))
                })
                .collect();
            for (i, v) in found {
                nodes[i] = Some((v, ease(1. - ring as f64 / (rings + 1) as f64)));
            }
        }
        // The window's rim is where the roads go on: back to the terrain towards it.
        let middle = [paved_ground.corner[0] + Paved::AROUND, paved_ground.corner[1] + Paved::AROUND];
        let nodes = (0..m * m)
            .map(|i| {
                let p = at(i);
                let rim = Paved::AROUND - 1. - (p[0] - middle[0]).hypot(p[1] - middle[1]);
                nodes[i].map_or((0., 0.), |(v, w)| (v, w * ease(rim / 5.)))
            })
            .collect();
        Square { corner: paved_ground.corner, m, nodes, paved, stage: self.stage.clone() }
    }

    fn nearest(&self, x: f64, y: f64) -> (usize, f64) {
        let distances = self.points.iter().map(|p| (p[0] - x).hypot(p[1] - y)).enumerate();
        distances.fold((0, f64::MAX), |a, b| if b.1 < a.1 { b } else { a })
    }

    /// Metres outside the stage road's strip.
    fn clear(&self, x: f64, y: f64) -> f64 {
        clear(&self.stage, x, y)
    }
}

fn clear(stage: &[([f64; 2], f64)], x: f64, y: f64) -> f64 {
    stage.iter().map(|(q, half)| (q[0] - x).hypot(q[1] - y) - half).fold(f64::MAX, f64::min)
}

fn ease(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Square {
    /// Whether `(x, y)` lies on the junction's paved ground (nothing grows there).
    pub fn paved(&self, x: f64, y: f64) -> bool {
        let (u, v) = (((x - self.corner[0]) / Paved::STEP).round(), ((y - self.corner[1]) / Paved::STEP).round());
        u >= 0.
            && v >= 0.
            && (u as usize) < self.m
            && (v as usize) < self.m
            && self.paved[v as usize * self.m + u as usize]
    }

    /// The terrain's height `z` at `(x, y)` with the graded ground in it.
    pub fn level(&self, x: f64, y: f64, z: f64) -> f64 {
        let (weight, sum) = self.sample(x, y);
        if weight <= 0. {
            return z;
        }
        z + weight * ease(clear(&self.stage, x, y) / CLEAR) * (sum / weight - z)
    }

    /// How much of the graded ground the terrain at `(x, y)` takes, 0 to 1 (1 on the paved ground, easing out over
    /// [`FEATHER`]).
    pub fn share(&self, x: f64, y: f64) -> f64 {
        self.sample(x, y).0
    }

    /// The nodes' weight and weighted height about `(x, y)`, bilinear; none off the window.
    fn sample(&self, x: f64, y: f64) -> (f64, f64) {
        let (u, v) = ((x - self.corner[0]) / Paved::STEP, (y - self.corner[1]) / Paved::STEP);
        if u < 0. || v < 0. || u >= (self.m - 1) as f64 || v >= (self.m - 1) as f64 {
            return (0., 0.);
        }
        let (i, j, fu, fv) = (u as usize, v as usize, u.fract(), v.fract());
        let corners = [(0, 0, (1. - fu) * (1. - fv)), (1, 0, fu * (1. - fv)), (0, 1, (1. - fu) * fv), (1, 1, fu * fv)];
        let (mut weight, mut sum) = (0., 0.);
        for (dx, dy, share) in corners {
            let (value, w) = self.nodes[(j + dy) * self.m + i + dx];
            weight += share * w;
            sum += share * w * value;
        }
        (weight, sum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ridge_at_the_mouth_is_graded_and_the_stage_road_and_the_far_ground_are_kept() {
        let line = Line::new((0..=100).map(|i| [f64::from(i), 0., 0.]).collect(), vec![5.; 101]);
        // A metre of bank from 4 to 6 m off the line, on ground climbing 2 cm a metre.
        let terrain = |_: f64, y: f64| Some(0.02 * y + if (4. ..6.).contains(&y) { 1. } else { 0. });
        let road = SideRoad {
            way: 1,
            class: "unclassified".into(),
            points: (0..60).map(|k| [50., f64::from(k)]).collect(),
            width: 3.,
            shift: 0.,
            solid: 31,
            branch: false,
            open: false,
            follows: None,
            crosses: None,
        };
        let bed = Bed::new(&road, &line, &terrain).unwrap();
        let at = |x: f64, y: f64| bed.level(x, y, terrain(x, y).unwrap());
        assert!(at(50., 5.) < 0.35, "the ridge on the road: {}", at(50., 5.));
        assert!(at(51., 5.) < 0.35, "and beside its middle: {}", at(51., 5.));
        assert_eq!(at(50., 1.), 0.02, "the stage road's strip");
        assert_eq!(at(70., 5.), 1.1, "the bank away from the mouth");
        assert!((at(50., 46.) - 0.92).abs() < 1e-9, "the bed's end, LENGTH past the edge, is the terrain's");
    }
}
