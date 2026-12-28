//! A car as free rigid bodies held together by joints (maximal coordinates), to check the physical car's one travel per
//! wheel against: every wheel carrier has six freedoms of its own, its arms are rods and a strut a slide, and the joints'
//! forces are solved with the accelerations. It shares no code with the car: where a wheel goes, what a force does to its
//! travel and what the body and the rack feel all come out of the joints.
//!
//! All in the car's ISO axes (x forward, y left, z up) at one instant, the body's frame at its design place. Points are
//! given where they are in the design pose.
#![allow(dead_code)]

use glam::{DMat3, DQuat, DVec3};

/// A velocity, or an acceleration, or a force and its moment about the body's centre.
#[derive(Clone, Copy, Debug, Default)]
pub struct Twist {
    pub v: DVec3,
    pub w: DVec3,
}

impl Twist {
    pub fn dot(self, o: Twist) -> f64 {
        self.v.dot(o.v) + self.w.dot(o.w)
    }
    pub fn scaled(self, k: f64) -> Twist {
        Twist { v: self.v * k, w: self.w * k }
    }
    pub fn plus(self, o: Twist) -> Twist {
        Twist { v: self.v + o.v, w: self.w + o.w }
    }
    fn from_slice(x: &[f64]) -> Twist {
        Twist { v: DVec3::from_slice(x), w: DVec3::from_slice(&x[3..]) }
    }
    fn array(self) -> [f64; 6] {
        [self.v.x, self.v.y, self.v.z, self.w.x, self.w.y, self.w.z]
    }
}

/// A body's place: its centre of mass and its turn from the design pose.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub home: DVec3,
    pub x: DVec3,
    pub r: DMat3,
}

impl Frame {
    pub fn design(home: DVec3) -> Frame {
        Frame { home, x: home, r: DMat3::IDENTITY }
    }
    /// The design point `p` where the body has it now.
    pub fn at(&self, p: DVec3) -> DVec3 {
        self.x + self.r * (p - self.home)
    }
    /// The place after moving at `t` for `h`.
    fn moved(&self, t: Twist, h: f64) -> Frame {
        let r = DMat3::from_quat(DQuat::from_scaled_axis(t.w * h)) * self.r;
        Frame { x: self.x + t.v * h, r, ..*self }
    }
    /// The wrench of a force at the point `p` (where it is now).
    pub fn wrench(&self, p: DVec3, force: DVec3) -> Twist {
        Twist { v: force, w: (p - self.x).cross(force) }
    }
}

/// One scalar relation between the car's body and a part.
#[derive(Clone, Copy, Debug)]
pub enum Joint {
    /// The distance between a point of the body and one of the part.
    Rod { body: DVec3, part: DVec3 },
    /// How far a point of the body stands from the part's point `foot` along `dir`, which turns with the part.
    Along { body: DVec3, foot: DVec3, dir: DVec3 },
    /// The height in the body of a point of the part.
    Height { part: DVec3 },
}

/// A joint's value now, and what a motion of the body and of the part changes it by.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub value: f64,
    pub body: Twist,
    pub part: Twist,
}

impl Joint {
    pub fn read(&self, body: &Frame, part: &Frame) -> Row {
        match *self {
            Joint::Rod { body: b, part: p } => {
                let (b, p) = (body.at(b), part.at(p));
                let d = (p - b).normalize();
                Row { value: (p - b).length(), body: body.wrench(b, -d), part: part.wrench(p, d) }
            }
            Joint::Along { body: b, foot, dir } => {
                let (b, f, d) = (body.at(b), part.at(foot), part.r * dir);
                // The part's push along `d` acts at the body's point: the slide's line turns with the part.
                Row { value: (b - f).dot(d), body: body.wrench(b, d), part: part.wrench(b, -d) }
            }
            Joint::Height { part: p } => {
                let (p, up) = (part.at(p), body.r * DVec3::Z);
                Row { value: (p - body.x).dot(up), body: body.wrench(p, -up), part: part.wrench(p, up) }
            }
        }
    }
}

/// A wheel on a part, at its design place.
#[derive(Clone, Copy, Debug)]
pub struct Hub {
    pub centre: DVec3,
    /// The spin axis, out of the car.
    pub spin: DVec3,
    pub mass: f64,
}

/// A wheel carrier, or a live axle with both its wheels: a rigid piece whose mass stands at its wheels' centres.
#[derive(Clone, Debug)]
pub struct Part {
    pub hubs: Vec<Hub>,
    /// What holds it, each at its design value.
    pub joints: Vec<Joint>,
    /// The joint that is the tie rod, and the rack's direction that steers right.
    pub tie_rod: Option<(usize, DVec3)>,
    /// What its travels are counted by, one for each wheel.
    pub gauges: Vec<Joint>,
}

impl Part {
    pub fn home(&self) -> DVec3 {
        self.hubs.iter().map(|h| h.centre).sum::<DVec3>() / self.hubs.len() as f64
    }
    pub fn mass(&self) -> f64 {
        self.hubs.iter().map(|h| h.mass).sum()
    }
    fn inertia(&self, frame: &Frame) -> DMat3 {
        self.hubs.iter().fold(DMat3::ZERO, |sum, h| {
            let d = frame.at(h.centre) - frame.x;
            let square = DMat3::from_cols(d * d.x, d * d.y, d * d.z);
            sum + (DMat3::IDENTITY * d.length_squared() - square) * h.mass
        })
    }
    /// This part with the rack moved `rack` to the right.
    pub fn steered(&self, rack: f64) -> Part {
        let mut moved = self.clone();
        if let Some((rod, dir)) = self.tie_rod {
            if let Joint::Rod { body, .. } = &mut moved.joints[rod] {
                *body += dir * rack;
            }
        }
        moved
    }

    /// Where its joints put it with its gauges at `values` and the rack at `rack`, by Newton's method from the design pose.
    pub fn place(&self, body: &Frame, values: &[f64], rack: f64) -> Frame {
        const STAGES: usize = 12;
        let mut frame = Frame::design(self.home());
        let lengths: Vec<f64> = self.joints.iter().map(|j| j.read(body, &frame).value).collect();
        let start: Vec<f64> = self.gauges.iter().map(|g| g.read(body, &frame).value).collect();
        for stage in 1..=STAGES {
            let share = stage as f64 / STAGES as f64;
            let steered = self.steered(rack * share);
            for round in 0.. {
                let (mut rows, mut miss) = (Vec::new(), Vec::new());
                for (j, want) in steered.joints.iter().zip(&lengths) {
                    let row = j.read(body, &frame);
                    rows.push(row.part.array().to_vec());
                    miss.push(want - row.value);
                }
                for ((g, from), to) in steered.gauges.iter().zip(&start).zip(values) {
                    let row = g.read(body, &frame);
                    rows.push(row.part.array().to_vec());
                    miss.push(from + (to - from) * share - row.value);
                }
                if miss.iter().all(|m| m.abs() < 1e-12) {
                    break;
                }
                assert!(round < 60, "the joints do not close: {miss:?}");
                frame = frame.moved(Twist::from_slice(&solve(rows, miss)), 1.0);
            }
        }
        frame
    }

    /// Its velocity in the body with its gauges changing at `rates` and the rack at `rack` (m/s to the right).
    pub fn motion(&self, body: &Frame, frame: &Frame, rates: &[f64], rack: f64) -> Twist {
        let mut rows = Vec::new();
        let mut want = Vec::new();
        for (k, j) in self.joints.iter().enumerate() {
            let row = j.read(body, frame);
            rows.push(row.part.array().to_vec());
            // The rack carries the rod's inner end: the rest of the rod's length is the part's to keep.
            want.push(match self.tie_rod {
                Some((rod, dir)) if rod == k => -row.body.v.dot(dir) * rack,
                _ => 0.0,
            });
        }
        for (g, rate) in self.gauges.iter().zip(rates) {
            rows.push(g.read(body, frame).part.array().to_vec());
            want.push(*rate);
        }
        Twist::from_slice(&solve(rows, want))
    }
}

/// A body with its place, its velocity and the wrench on it.
#[derive(Clone, Copy, Debug)]
pub struct Moving {
    pub frame: Frame,
    pub twist: Twist,
    pub load: Twist,
}

/// What the joints solve to.
pub struct Solved {
    pub body: Twist,
    pub parts: Vec<Twist>,
    /// The second rate of each part's gauges.
    pub gauges: Vec<Vec<f64>>,
    /// Each joint's force, as a tension's opposite: positive pushing its two ends apart.
    pub forces: Vec<Vec<f64>>,
}

/// The accelerations of a body of `mass` and `inertia` (about its axes) and its parts, with every joint kept: Newton's and
/// Euler's laws for each piece and the joints' second rates at zero, solved together. `loads` hold all but the joints'
/// forces and the pieces' own `w x I w`.
pub fn accelerations(mass: f64, inertia: DVec3, body: &Moving, parts: &[(Part, Moving)]) -> Solved {
    let joints: usize = parts.iter().map(|(p, _)| p.joints.len()).sum();
    let (free, n) = (6 * (1 + parts.len()), 6 * (1 + parts.len()) + joints);
    let (mut a, mut b) = (vec![vec![0.0; n]; n], vec![0.0; n]);
    let mut piece = |at: usize, mass: f64, inertia: DMat3, m: &Moving| {
        for k in 0..3 {
            a[at + k][at + k] = mass;
            for l in 0..3 {
                a[at + 3 + k][at + 3 + l] = inertia.col(l)[k];
            }
        }
        let gyro = m.twist.w.cross(inertia * m.twist.w);
        for (k, f) in m.load.plus(Twist { v: DVec3::ZERO, w: -gyro }).array().into_iter().enumerate() {
            b[at + k] = f;
        }
    };
    piece(0, mass, DMat3::from_diagonal(inertia), body);
    for (i, (part, m)) in parts.iter().enumerate() {
        piece(6 * (i + 1), part.mass(), part.inertia(&m.frame), m);
    }
    // How fast a joint's own rate changes as the pieces move on as they do.
    let carried = |j: &Joint, m: &Moving| {
        const H: f64 = 1e-5;
        let rate = |h: f64| {
            let row = j.read(&body.frame.moved(body.twist, h), &m.frame.moved(m.twist, h));
            row.body.dot(body.twist) + row.part.dot(m.twist)
        };
        (rate(H) - rate(-H)) / (2.0 * H)
    };
    let mut at = free;
    for (i, (part, m)) in parts.iter().enumerate() {
        for j in &part.joints {
            let row = j.read(&body.frame, &m.frame);
            for (k, (on_body, on_part)) in row.body.array().into_iter().zip(row.part.array()).enumerate() {
                for (col, x) in [(k, on_body), (6 * (i + 1) + k, on_part)] {
                    a[at][col] = x;
                    a[col][at] = -x;
                }
            }
            b[at] = -carried(j, m);
            at += 1;
        }
    }
    let x = solve(a, b);
    let body_moves = Twist::from_slice(&x);
    let moves: Vec<Twist> = (0..parts.len()).map(|i| Twist::from_slice(&x[6 * (i + 1)..])).collect();
    let mut rest = x[free..].iter().copied();
    let forces = parts.iter().map(|(p, _)| rest.by_ref().take(p.joints.len()).collect()).collect();
    let gauges = parts.iter().zip(&moves).map(|((p, m), t)| {
        let second = |g: &Joint| {
            let row = g.read(&body.frame, &m.frame);
            row.body.dot(body_moves) + row.part.dot(*t) + carried(g, m)
        };
        p.gauges.iter().map(second).collect()
    });
    Solved { body: body_moves, gauges: gauges.collect(), parts: moves, forces }
}

/// Solves `a x = b` by elimination, the largest pivot of each column first.
pub fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    assert!(a.len() == n && a.iter().all(|row| row.len() == n), "{} relations for {n} unknowns", a.len());
    for c in 0..n {
        let p = (c..n).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs())).unwrap();
        assert!(a[p][c].abs() > 1e-12, "the joints leave a freedom open or hold one twice");
        a.swap(c, p);
        b.swap(c, p);
        let (top, below) = a.split_at_mut(c + 1);
        let pivot = &top[c];
        for (i, row) in below.iter_mut().enumerate() {
            let k = row[c] / pivot[c];
            if k != 0.0 {
                row[c..].iter_mut().zip(&pivot[c..]).for_each(|(x, p)| *x -= k * p);
                b[c + 1 + i] -= k * b[c];
            }
        }
    }
    for c in (0..n).rev() {
        let sum: f64 = (c + 1..n).map(|k| a[c][k] * b[k]).sum();
        b[c] = (b[c] - sum) / a[c][c];
    }
    b
}
