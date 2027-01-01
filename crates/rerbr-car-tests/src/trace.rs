//! One run's samples and the series the metrics read (ours): the Rust port of `harness/handling.py`'s
//! `Run` (and the trace columns `car_pace.py`/`brake_test.py`/`coast_test.py` read), over samples
//! recorded through the contract instead of a trace file.
//!
//! Conventions are `handling.py`'s: the run's series start at the first sample whose `since` (the pad
//! manoeuvre's seconds from its run start) is at least 0, times are seconds from that sample, the
//! steering series is positive to the left (the payload's negative) and `beta` is the turn sideslip in
//! degrees (positive when the velocity points outside the turn). Lateral/longitudinal specific force
//! in g is the autopilot trace's (`specific_force` in `autopilot/drive.rs`): the velocity change over
//! the step less gravity, along the body's forward and left axes, 0 on the first sample. The yaw rate
//! is the unwrapped forward heading's rate over ±0.02 s, in deg/s.

use rerbr_car_contract::{CarControl, CarPose};

/// Gravity the specific force removes, m/s² (the trace's 9.81).
pub const GRAVITY: f64 = 9.81;
/// The lateral g's moving mean, s (`handling.py`'s `MEAN`).
pub const MEAN_G: f64 = 0.25;

/// One step's recorded reads (the control that stepped the car, and the state after it).
#[derive(Clone, Copy, Debug)]
pub struct RawSample {
    /// Seconds from the run's first step (the runner's clock, f64).
    pub t: f64,
    /// The pad manoeuvre's seconds from its run start for this step's control, else `None`.
    pub since: Option<f64>,
    pub pose: CarPose,
    pub control: CarControl,
    pub gear: i32,
    /// Engine speed, rad/s.
    pub engine: f32,
    /// Rim speeds |ωR| (m/s, FL FR RL RR), as the trace's wheel columns read them.
    pub rim: [f32; 4],
    /// Normal loads (N, FL FR RL RR).
    pub load: [f32; 4],
    /// Strut travels (m, FL FR RL RR).
    pub travel: [f32; 4],
    /// Wheel centres (m, in the car's frame: the anchor moved by the hub offset along the axle).
    pub wheel_centre: [[f32; 3]; 4],
    /// Centre of gravity (m, in the car's frame; NGP's read gives 0, see `metrics::analyse_rest`).
    pub cg: [f32; 3],
}

/// One sample with its derived series values.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub t: f64,
    pub since: Option<f64>,
    pub pose: CarPose,
    pub gear: i32,
    pub engine: f64,
    /// Speed, m/s.
    pub v: f64,
    pub thr: f64,
    pub brk: f64,
    /// Payload steering from the control (positive right).
    pub steering_payload: f64,
    /// Steering positive to the left, a fraction of full lock (handling's `steer`).
    pub steer: f64,
    /// Lateral specific force, g, positive to the left (handling's `g`, the trace's `glat`).
    pub g: f64,
    /// Longitudinal specific force, g, positive forwards (the trace's `glong`).
    pub gl: f64,
    /// Yaw rate, deg/s, positive left.
    pub r: f64,
    /// Turn sideslip, deg (outside of a left turn positive).
    pub beta: f64,
    /// Forward heading, rad, unwrapped.
    pub yaw: f64,
    pub rim: [f64; 4],
    pub load: [f64; 4],
    pub travel: [f64; 4],
    pub wheel_centre: [[f64; 3]; 4],
    pub cg: [f64; 3],
    /// The control's throttle/brake as recorded (for the brake onset/coast lift cuts).
    pub control: CarControl,
}

impl Sample {
    /// The handling tests count a spin above 60 degrees of sideslip while moving faster than 3 m/s.
    pub(crate) fn spinning(&self) -> bool {
        self.beta.abs() > 60.0 && self.v > 3.0
    }

    fn from_raw(raw: &RawSample, before: Option<&CarPose>, dt: f64) -> Self {
        let pose = raw.pose;
        let f = pose.forward();
        let yaw = f64::from(libm::atan2f(f[1], f[0]));
        let v = f64::from(pose.speed());
        // The body sideslip (rad, counter-clockwise positive from the nose to the ground velocity),
        // 0 under 0.5 m/s ground speed, as the trace writes it; the series negates it.
        let [vx, vy, _] = pose.velocity;
        let beta_ccw = if libm::hypot(f64::from(vx), f64::from(vy)) < 0.5 {
            0.0
        } else {
            let (fx, fy) = (f64::from(f[0]), f64::from(f[1]));
            libm::atan2(fx * f64::from(vy) - fy * f64::from(vx), fx * f64::from(vx) + fy * f64::from(vy))
        };
        let (gl, g) = match before {
            None => (0.0, 0.0),
            Some(prev) if dt > 0.0 => {
                let a: [f64; 3] = std::array::from_fn(|i| {
                    (f64::from(pose.velocity[i]) - f64::from(prev.velocity[i])) / dt
                        + if i == 2 { GRAVITY } else { 0.0 }
                });
                let along = |axis: [f32; 3]| {
                    (a[0] * f64::from(axis[0]) + a[1] * f64::from(axis[1]) + a[2] * f64::from(axis[2])) / GRAVITY
                };
                (along(pose.forward()), along(pose.rotate([1.0, 0.0, 0.0])))
            }
            Some(_) => (0.0, 0.0),
        };
        Sample {
            t: raw.t,
            since: raw.since,
            pose,
            gear: raw.gear,
            engine: f64::from(raw.engine),
            v,
            thr: f64::from(raw.control.throttle),
            brk: f64::from(raw.control.brake),
            steering_payload: f64::from(raw.control.steering),
            steer: -f64::from(raw.control.steering),
            g,
            gl,
            r: 0.0,
            beta: -beta_ccw.to_degrees(),
            yaw,
            rim: raw.rim.map(f64::from),
            load: raw.load.map(f64::from),
            travel: raw.travel.map(f64::from),
            wheel_centre: raw.wheel_centre.map(|c| c.map(f64::from)),
            cg: raw.cg.map(f64::from),
            control: raw.control,
        }
    }

    /// A series value by `handling.py`'s name.
    pub fn series(&self, name: &str) -> f64 {
        match name {
            "v" => self.v,
            "thr" => self.thr,
            "brk" => self.brk,
            "gear" => f64::from(self.gear),
            "steer" => self.steer,
            "g" => self.g,
            "gl" => self.gl,
            "r" => self.r,
            "beta" => self.beta,
            _ => f64::NAN,
        }
    }

    /// One wheel centre's world height (m) in this sample.
    pub fn wheel_centre_world(&self, wheel: usize) -> f64 {
        let c = self.wheel_centre[wheel].map(|v| v as f32);
        f64::from(self.pose.to_world(c)[2])
    }

    /// The centre of gravity's world height (m) in this sample.
    pub fn cg_height(&self) -> f64 {
        let c = self.cg.map(|v| v as f32);
        f64::from(self.pose.position[2]) + f64::from(self.pose.rotate(c)[2])
    }
}

/// A run's samples with the run trimmed as `handling.py`'s `Run` trims it.
pub struct Trace {
    /// Every sample of the drive (the approach included), with derived series over all of them.
    pub all: Vec<Sample>,
    /// The index of the first run sample: the first with `since >= 0`, else 0.
    pub start: usize,
    /// Cumulative sums over the run series, per handling name (for `mean`).
    sums: Vec<(String, Vec<f64>)>,
}

impl Trace {
    pub fn new(raw: Vec<RawSample>) -> Self {
        let n = raw.len();
        let dt = if n > 1 { (raw[n - 1].t - raw[0].t) / (n - 1) as f64 } else { 0.0 };
        let mut all: Vec<Sample> = Vec::with_capacity(n);
        for (i, r) in raw.iter().enumerate() {
            let before = (i > 0).then(|| &raw[i - 1].pose);
            let step_dt = if i > 0 { r.t - raw[i - 1].t } else { dt };
            all.push(Sample::from_raw(r, before, step_dt));
        }
        // Unwrap the heading, then the yaw rate over ±0.02 s (`handling.py`'s Run).
        for i in 1..n {
            let d = all[i].yaw - all[i - 1].yaw;
            let wrapped = (d + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
            all[i].yaw = all[i - 1].yaw + wrapped;
        }
        if n > 1 && dt > 0.0 {
            let k = ((0.02 / dt).round() as usize).max(1);
            for i in 0..n {
                let (lo, hi) = (i.saturating_sub(k), (i + k).min(n - 1));
                let span = all[hi].t - all[lo].t;
                all[i].r = if span > 0.0 { (all[hi].yaw - all[lo].yaw).to_degrees() / span } else { 0.0 };
            }
        }
        let start = all.iter().position(|s| s.since.is_some_and(|x| x >= 0.0)).unwrap_or(0);
        let names = ["v", "thr", "brk", "gear", "steer", "g", "gl", "r", "beta"];
        let sums = names
            .iter()
            .map(|name| {
                let mut acc = vec![0.0];
                for s in &all[start..] {
                    acc.push(acc.last().unwrap() + s.series(name));
                }
                ((*name).to_owned(), acc)
            })
            .collect();
        Trace { all, start, sums }
    }

    /// Whether the run started: for a pad trace, a sample with `since >= 0`.
    pub fn ok(&self) -> bool {
        if self.all.iter().any(|s| s.since.is_some()) {
            self.all.iter().any(|s| s.since.is_some_and(|x| x >= 0.0))
        } else {
            !self.all.is_empty()
        }
    }

    /// The run samples (from `start`).
    pub fn run(&self) -> &[Sample] {
        &self.all[self.start..]
    }

    /// Run-relative time of run sample `i` (0 at the first run sample).
    pub fn t_run(&self, i: usize) -> f64 {
        self.all[self.start + i].t - self.all[self.start].t
    }

    /// Whether the run has no samples.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The run's length in samples.
    pub fn len(&self) -> usize {
        self.all.len() - self.start
    }

    /// The mean step of the whole drive (s), as `handling.py`'s `dt`.
    pub fn dt(&self) -> f64 {
        if self.all.len() > 1 {
            (self.all.last().unwrap().t - self.all.first().unwrap().t) / (self.all.len() - 1) as f64
        } else {
            0.0
        }
    }

    fn sum(&self, name: &str) -> &[f64] {
        self.sums.iter().find(|(n, _)| n == name).map(|(_, s)| s.as_slice()).unwrap_or(&[])
    }

    /// The mean of a series over run-relative t in [a, b] (the sample at a if the span is shorter
    /// than a step), `handling.py`'s `mean`.
    pub fn mean(&self, name: &str, a: f64, b: f64) -> f64 {
        let run = self.run();
        if run.is_empty() {
            return f64::NAN;
        }
        let first_t = run[0].t;
        let rel = |t: f64| t - first_t;
        let mut i = run.partition_point(|s| rel(s.t) < a);
        let mut j = (i + 1).max(run.partition_point(|s| rel(s.t) <= b));
        j = j.min(run.len());
        i = i.min(j - 1);
        let s = self.sum(name);
        if s.len() <= j || i >= j {
            return run[i.min(run.len() - 1)].series(name);
        }
        (s[j] - s[i]) / (j - i) as f64
    }

    /// The mean over t ± `w` (handling's `at`, w = 0.05 s unless given).
    pub fn at(&self, name: &str, t: f64, w: f64) -> f64 {
        self.mean(name, t - w, t + w)
    }

    /// The mean over [a, b] of the raw run samples' field by a closure (for travels/loads/heights).
    pub fn mean_run(&self, a: f64, b: f64, mut f: impl FnMut(&Sample) -> f64) -> f64 {
        let run = self.run();
        if run.is_empty() {
            return f64::NAN;
        }
        let first_t = run[0].t;
        let lo = run.partition_point(|s| s.t - first_t < a);
        let hi = run.partition_point(|s| s.t - first_t <= b).max(lo + 1).min(run.len());
        let (lo, hi) = (lo.min(hi - 1), hi);
        let sum: f64 = run[lo..hi].iter().map(&mut f).sum();
        sum / (hi - lo) as f64
    }

    /// The first run-relative sample time in [a, b] where `test(index into the run)` holds.
    pub fn first(&self, a: f64, b: Option<f64>, test: impl Fn(usize, &Trace) -> bool) -> Option<f64> {
        let run = self.run();
        if run.is_empty() {
            return None;
        }
        let first_t = run[0].t;
        let i = run.partition_point(|s| s.t - first_t < a);
        let j = b.map_or(run.len(), |b| run.partition_point(|s| s.t - first_t <= b));
        (i..j).find(|&k| test(k, self)).map(|k| run[k].t - first_t)
    }

    /// The extreme of a series over run-relative [a, b] by `key` (handling's `peak`, abs by default).
    pub fn peak(&self, name: &str, a: f64, b: f64, neg: bool) -> f64 {
        let run = self.run();
        if run.is_empty() {
            return f64::NAN;
        }
        let first_t = run[0].t;
        let i = run.partition_point(|s| s.t - first_t < a);
        let j = run.partition_point(|s| s.t - first_t <= b).max(i + 1).min(run.len());
        run[i..j]
            .iter()
            .map(|s| s.series(name))
            .max_by(|&x, &y| {
                let kx = if neg { -x } else { x.abs() };
                let ky = if neg { -y } else { y.abs() };
                kx.total_cmp(&ky)
            })
            .unwrap_or(f64::NAN)
    }

    /// The peak (by abs, or signed when `signed`) — see `peak_signed`.
    pub fn peak_abs(&self, name: &str, a: f64, b: f64) -> f64 {
        self.peak(name, a, b, false)
    }

    /// `|sideslip| over 60 deg while faster than 3 m/s` over run-relative [a, b] (handling's `spun`).
    pub fn spun(&self, a: f64, b: Option<f64>) -> bool {
        let run = self.run();
        if run.is_empty() {
            return false;
        }
        let first_t = run[0].t;
        let i = run.partition_point(|s| s.t - first_t < a);
        let j = b.map_or(run.len(), |b| run.partition_point(|s| s.t - first_t <= b));
        run[i..j.min(run.len())].iter().any(Sample::spinning)
    }

    /// The samples before the run: 2.5 s before its start (handling's `before`).
    pub fn before(&self) -> &[Sample] {
        if self.start == 0 {
            return &[];
        }
        let dt = self.dt();
        let lead = if dt > 0.0 { self.start.saturating_sub((2.5 / dt).round() as usize) } else { 0 };
        &self.all[lead..self.start]
    }

    /// The body's roll and pitch (rad) as the trace's body columns write them: roll positive to the
    /// right (`asin` of the left axis's world z), pitch `asin` of the forward axis's world z.
    pub fn roll_pitch(s: &Sample) -> (f64, f64) {
        let left = s.pose.rotate([1.0, 0.0, 0.0]);
        let forward = s.pose.forward();
        (f64::from(libm::asinf(left[2])), f64::from(libm::asinf(forward[2])))
    }
}

/// The 0.25 s trailing mean of the lateral g at every run sample (`handling.py`'s `trailing_series`).
pub fn trailing_g(trace: &Trace) -> Vec<f64> {
    let run = trace.run();
    let mut out = Vec::with_capacity(run.len());
    let mut j = 0usize;
    let mut acc = 0.0f64;
    for i in 0..run.len() {
        acc += run[i].g;
        while run[j].t < run[i].t - MEAN_G {
            acc -= run[j].g;
            j += 1;
        }
        out.push(acc / (i + 1 - j) as f64);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(t: f64, speed: f32) -> RawSample {
        // Facing +Y, moving +Y.
        RawSample {
            t,
            since: Some(t),
            pose: CarPose {
                position: [0.0, speed as f64 as f32 * t as f32, 0.0],
                orientation: [0.0, 0.0, 1.0, 0.0],
                velocity: [0.0, speed, 0.0],
            },
            control: CarControl::default(),
            gear: 2,
            engine: 400.0,
            rim: [speed; 4],
            load: [3000.0; 4],
            travel: [0.0; 4],
            wheel_centre: [[0.0; 3]; 4],
            cg: [0.0; 3],
        }
    }

    #[test]
    fn ramp_records_the_first_moving_spin_even_after_the_peak_window() {
        use crate::metrics::analyse_ramp;

        let mut samples: Vec<_> = (0..700).map(|i| raw(i as f64 * 0.01, 20.0)).collect();
        for (i, sample) in samples.iter_mut().enumerate() {
            sample.since = Some(sample.t - 1.0);
            // Give the ramp an early peak, then a late slide to the right (negative lateral g).
            sample.pose.velocity[0] = if (120..150).contains(&i) { -1.0 } else { 0.0 };
        }
        samples[0].pose.velocity = [20.0, 0.0, 0.0]; // approach
        for sample in &mut samples[550..] {
            sample.pose.velocity = [3.0, 0.0, 0.0]; // too slow
        }
        let steady = analyse_ramp(&Trace::new(samples.clone())).unwrap();
        assert!(!steady.spun && steady.spin.is_none());

        samples[600].pose.velocity = [17.0, 0.0, 0.0];
        samples[600].control.steering = -0.75;
        samples[600].control.throttle = 0.625;
        for sample in &mut samples[601..] {
            sample.pose.velocity = [18.0, 0.0, 0.0];
        }
        let trace = Trace::new(samples);
        let ramp = analyse_ramp(&trace).unwrap();
        assert!(ramp.spun && trace.spun(0.0, None));
        let spin = ramp.spin.unwrap();
        assert_eq!(spin.t, 5.0);
        assert!(spin.t > ramp.peak_t + 3.0 && !ramp.os);
        assert_eq!((spin.v, spin.steer, spin.throttle), (17.0, 0.75, 0.625));
        assert!((ramp.max_abs_beta - 90.0).abs() < 0.001);
    }

    #[test]
    fn a_constant_speed_trace_reads_its_means() {
        let trace = Trace::new((0..100).map(|i| raw(i as f64 * 0.01, 20.0)).collect());
        assert!(trace.ok());
        assert_eq!(trace.len(), 100);
        assert!((trace.mean("v", 0.0, 0.5) - 20.0).abs() < 1e-9);
        assert!(trace.mean("beta", 0.0, 0.5).abs() < 1e-9, "velocity along the nose");
        assert!(trailing_g(&trace).iter().all(|g| g.abs() < 1e-6));
    }
}
