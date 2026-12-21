//! The closeness metrics (ours): `harness/car_pace.py`, `brake_test.py`, `coast_test.py` and
//! `handling.py`, ported with the same definitions over a contract [`Trace`], in time and distance
//! (so the two cars' different steps do not matter). Where a script reads a trace column the
//! contract has no plain equivalent for (the driveline off-distance, the car's drag file), the port
//! notes it and uses the pad/contract quantity instead; no definition is redefined silently.

use crate::trace::Trace;

/// g, m/s² (`car_pace.py`'s `G`; the trace's specific force uses 9.81, kept in `trace`).
pub const G: f64 = 9.80665;

// ---------- straight-line pace (car_pace.analyse, launch part) ----------

/// The launch-aligned pace metrics of one flat-out run.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pace {
    pub t60: Option<f64>,
    pub t100: Option<f64>,
    pub t150: Option<f64>,
    /// Time from the launch to 400 m of path, s (the note's 400 m time; `car_pace` has no 400 m
    /// column, so this is the path distance from the launch sample).
    pub t400: Option<f64>,
    /// Top speed in the window, km/h.
    pub vtop_kmh: f64,
    /// Seconds from 90 % to 98 % of the top speed (from the launch).
    pub t90_98: Option<f64>,
    /// Seconds from the launch to the top speed.
    pub ttop: f64,
}

/// The first index of sustained motion (`car_pace.find_launch`, in time: > 0.5 m/s with the next
/// 1.0 s all over 0.4 m/s; the script's 720-sample window is 1 s at NGP's step).
pub fn find_launch(trace: &Trace) -> Option<usize> {
    let all = &trace.all;
    for i in 0..all.len() {
        if all[i].v > 0.5 {
            let end = all[i].t + 1.0;
            let j = all.partition_point(|s| s.t < end);
            if j > i && all[i..j].iter().all(|s| s.v > 0.4) {
                return Some(i);
            }
            if j == i {
                return Some(i);
            }
        }
    }
    None
}

/// `car_pace.analyse`'s launch, crossing times and top speed over the whole trace (the pad runs
/// hold full throttle to their stop, so the window ends (brake/off-road/steer) of the script — which
/// guard a stage drive's window — do not apply; the stop conditions are the schedule's).
pub fn analyse_pace(trace: &Trace) -> Result<Pace, String> {
    let launch = find_launch(trace).ok_or("no launch (never moved)")?;
    let all = &trace.all;
    let origin = all[launch].t;
    let cross = |kmh: f64| -> Option<f64> {
        let want = kmh / 3.6;
        all[launch..].iter().find(|s| s.v >= want).map(|s| s.t - origin)
    };
    let (mut top, mut itop) = (0.0f64, launch);
    for (k, s) in all[launch..].iter().enumerate() {
        if s.v > top {
            top = s.v;
            itop = launch + k;
        }
    }
    let vtop = top * 3.6;
    let t90 = cross(0.90 * vtop);
    let t98 = cross(0.98 * vtop);
    // 400 m of path from the launch sample.
    let mut dist = 0.0f64;
    let mut t400 = None;
    for w in all[launch..].windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let d = ((b.pose.position[0] - a.pose.position[0]).powi(2)
            + (b.pose.position[1] - a.pose.position[1]).powi(2)
            + (b.pose.position[2] - a.pose.position[2]).powi(2)) as f64;
        dist += d.sqrt();
        if dist >= 400.0 {
            t400 = Some(b.t - origin);
            break;
        }
    }
    Ok(Pace {
        t60: cross(60.0),
        t100: cross(100.0),
        t150: cross(150.0),
        t400,
        vtop_kmh: vtop,
        t90_98: match (t90, t98) {
            (Some(a), Some(b)) => Some(b - a),
            _ => None,
        },
        ttop: all[itop].t - origin,
    })
}

// ---------- braking (car_pace.analyse_brake + brake_test.band_decel) ----------

/// One braking run's metrics.
#[derive(Clone, Copy, Debug, Default)]
pub struct Brake {
    /// Time after pedal onset when each loaded wheel first locks above 5 m/s, seconds.
    pub lock: [Option<f64>; 4],
    /// Minimum rear axle load in the first half second of the stop, N.
    pub rear_min: f64,
    pub dist: f64,
    pub time: f64,
    /// Mean deceleration, m/s² (energy over the stop).
    pub decel: f64,
    /// The decel with the road's rise over the stop removed (`decel_flat`).
    pub decel_flat: f64,
    /// Mean deceleration while the speed falls through 32/64/100 km/h ±1.5 m/s (`brake_test`'s bands).
    pub band32: Option<f64>,
    pub band64: Option<f64>,
    pub band100: Option<f64>,
}

const BRK_ONSET: f64 = 0.05;
const STOP_SPEED: f64 = 0.35;
const CRASH_DROP_KMH: f64 = 25.0;

/// `car_pace.analyse_brake` over the trace: flat-out to `from_kmh`, then the brake to a stop. The
/// script's crash refusals that read the driveline (`off`) have no pad equivalent and are left out;
/// its speed-drop and reset-jump refusals are kept. The stop's 6-sample sustain is 6 NGP steps
/// (1/120 s) in time, so the definition does not depend on the car's step.
pub fn analyse_brake(trace: &Trace, from_kmh: f64) -> Result<Brake, String> {
    let all = &trace.all;
    let launch = find_launch(trace).ok_or("no launch (never moved)")?;
    let frm = from_kmh / 3.6;
    let trig = all[launch..]
        .iter()
        .position(|s| s.v >= frm)
        .map(|k| launch + k)
        .ok_or_else(|| format!("never reached {from_kmh:.0} km/h"))?;
    let onset = (trig..all.len()).find(|&i| all[i].brk > BRK_ONSET).ok_or("brake never engaged")?;
    let stop = (onset..all.len()).find(|&i| {
        if all[i].v >= STOP_SPEED {
            return false;
        }
        // The sustain (6 NGP steps = 1/120 s) in time: the consecutive under-speed run from i
        // lasts at least that long, or reaches the trace end (the runner stops at the stop).
        let j = (i..all.len()).find(|&k| all[k].v >= STOP_SPEED).unwrap_or(all.len());
        j == all.len() || all[j - 1].t - all[i].t >= 1.0 / 120.0
    });
    let stop = stop.ok_or("never stopped")?;
    // The 0.25 s speed drop past CRASH_DROP is a wall, not braking.
    let mut worst_drop = 0.0f64;
    for i in onset..stop {
        let j = all.partition_point(|s| s.t < all[i].t + 0.25);
        if j > i && j <= stop {
            worst_drop = worst_drop.max((all[i].v - all[j - 1].v) * 3.6);
        }
    }
    if worst_drop > CRASH_DROP_KMH {
        return Err(format!("hit something while braking (drop {worst_drop:.0} km/h)"));
    }
    // A jump of the car's position past 0.5 m in one step is the game's reset, not a stop.
    let jump = (onset..stop.min(all.len() - 1)).map(|i| {
        let (a, b) = (&all[i], &all[i + 1]);
        (((b.pose.position[0] - a.pose.position[0]).powi(2)
            + (b.pose.position[1] - a.pose.position[1]).powi(2)
            + (b.pose.position[2] - a.pose.position[2]).powi(2)) as f64)
            .sqrt()
    });
    if jump.fold(0.0f64, f64::max) > 0.5 {
        return Err("reset by the game while braking".into());
    }
    let dist = {
        let (a, b) = (&all[onset], &all[stop]);
        (((b.pose.position[0] - a.pose.position[0]).powi(2) + (b.pose.position[1] - a.pose.position[1]).powi(2)) as f64)
            .sqrt()
    };
    let _ = dist.max(0.0);
    let v0 = all[onset].v;
    let rise = f64::from(all[stop].pose.position[2]) - f64::from(all[onset].pose.position[2]);
    let decel = if dist > 0.0 { v0 * v0 / (2.0 * dist) } else { 0.0 };
    let braking = &all[onset..stop];
    let lock = std::array::from_fn(|i| {
        braking.iter().find(|s| s.v > 5. && s.load[i] > 1. && s.rim[i].abs() < 0.1).map(|s| s.t - all[onset].t)
    });
    let rear_min = braking
        .iter()
        .take_while(|s| s.t - all[onset].t <= 0.5)
        .map(|s| s.load[2] + s.load[3])
        .fold(f64::INFINITY, f64::min);
    Ok(Brake {
        lock,
        rear_min,
        dist,
        time: all[stop].t - all[onset].t,
        decel,
        decel_flat: if dist > 0.0 { decel - G * rise / dist } else { 0.0 },
        band32: band_decel(trace, onset, 32.0 / 3.6),
        band64: band_decel(trace, onset, 64.0 / 3.6),
        band100: band_decel(trace, onset, 100.0 / 3.6),
    })
}

/// `brake_test.band_decel`: the mean deceleration while the speed falls from centre + 1.5 m/s to
/// centre − 1.5 m/s past the onset, or `None` if the run does not cross the band.
pub fn band_decel(trace: &Trace, onset: usize, centre: f64) -> Option<f64> {
    const HALF: f64 = 1.5;
    let all = &trace.all;
    let hi = (onset..all.len()).find(|&i| all[i].v <= centre + HALF)?;
    let lo = (hi..all.len()).find(|&i| all[i].v <= centre - HALF)?;
    if hi == onset || all[lo].t <= all[hi].t {
        return None;
    }
    Some((all[hi].v - all[lo].v) / (all[lo].t - all[hi].t))
}

// ---------- coast-down (coast_test.pieces + fit) ----------

/// One coast run's fit.
#[derive(Clone, Copy, Debug)]
pub struct Coast {
    /// Rolling coefficient at the held drag (median, dimensionless).
    pub crr: f64,
    /// The pieces' spread (g, IQR/1.35).
    pub spread: f64,
    /// The held drag b (1/m).
    pub drag: f64,
    /// The free fit's rolling coefficient.
    pub crr_free: f64,
    /// The free fit's drag term (1/m).
    pub b_free: f64,
    /// Straight pieces kept, of all pieces.
    pub n: usize,
    pub of: usize,
}

const COAST_SETTLE: f64 = 1.5;
const SEG: f64 = 10.0;
const LAT_MAX: f64 = 0.5;
const OUTLIER: f64 = 0.004;
/// The coast's end unless given, m/s (10 km/h).
pub const COAST_TO: f64 = 10.0 / 3.6;

struct Piece {
    v: f64,
    res: f64,
    lat: f64,
}

/// `coast_test.pieces`: the coast from `from_kmh`, 1.5 s past the lift, cut into `SEG` metre pieces
/// (the driveline `off` refusal has no pad equivalent and is left out; the reset-jump refusal stays).
fn coast_pieces(trace: &Trace, from_kmh: f64, to: f64) -> Result<Vec<Piece>, String> {
    let all = &trace.all;
    let launch = find_launch(trace).ok_or("no launch")?;
    let frm = from_kmh / 3.6;
    let trig =
        (launch..all.len()).find(|&i| all[i].v >= frm).ok_or_else(|| format!("never reached {from_kmh:.0} km/h"))?;
    let lift = (trig..all.len()).find(|&i| all[i].thr < 0.01).ok_or("never lifted")?;
    let start = (lift..all.len()).find(|&i| all[i].t - all[lift].t >= COAST_SETTLE).unwrap_or(all.len());
    let mut out = Vec::new();
    let mut i = start;
    while i + 1 < all.len() && all[i].v > to {
        let (mut s, mut j) = (0.0f64, i);
        while j + 1 < all.len() && s < SEG {
            let (a, b) = (&all[j], &all[j + 1]);
            let step = (((b.pose.position[0] - a.pose.position[0]).powi(2)
                + (b.pose.position[1] - a.pose.position[1]).powi(2)
                + (b.pose.position[2] - a.pose.position[2]).powi(2)) as f64)
                .sqrt();
            if step > 0.5 {
                return Ok(out);
            }
            s += step;
            j += 1;
        }
        if s < SEG {
            break;
        }
        let (a, m, b) = (&all[i], &all[(i + j) / 2], &all[j]);
        let turn = {
            let raw = (f64::from(b.pose.position[1]) - f64::from(m.pose.position[1]))
                .atan2(f64::from(b.pose.position[0]) - f64::from(m.pose.position[0]))
                - (f64::from(m.pose.position[1]) - f64::from(a.pose.position[1]))
                    .atan2(f64::from(m.pose.position[0]) - f64::from(a.pose.position[0]));
            (raw + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
        };
        let v = s / (b.t - a.t);
        out.push(Piece {
            v,
            res: -(0.5 * (b.v * b.v - a.v * a.v) + G * (f64::from(b.pose.position[2]) - f64::from(a.pose.position[2])))
                / s,
            lat: v * v * turn / (s / 2.0),
        });
        i = j;
    }
    Ok(out)
}

fn line_fit(x: &[f64], y: &[f64]) -> (f64, f64) {
    let n = x.len() as f64;
    let (mx, my) = (x.iter().sum::<f64>() / n, y.iter().sum::<f64>() / n);
    let denom: f64 = x.iter().map(|v| (v - mx).powi(2)).sum();
    if denom == 0.0 {
        return (f64::NAN, f64::NAN);
    }
    let b = x.iter().zip(y).map(|(xi, yi)| (xi - mx) * (yi - my)).sum::<f64>() / denom;
    (my - b * mx, b)
}

/// `coast_test.analyse`'s fit at a held `drag` (1/m): the runner computes it from the spec core
/// (0.5·rho·Cd·A/m at the pad's height, the script's `car_drag` over the car's file).
pub fn analyse_coast(trace: &Trace, from_kmh: f64, drag: f64) -> Result<Coast, String> {
    let pieces = coast_pieces(trace, from_kmh, COAST_TO)?;
    let kept: Vec<&Piece> = pieces.iter().filter(|p| p.lat.abs() < LAT_MAX).collect();
    if kept.len() < 3 {
        return Err(format!("{} straight pieces", kept.len()));
    }
    let mut rest: Vec<f64> = kept.iter().map(|p| (p.res - drag * p.v * p.v) / G).collect();
    rest.sort_by(|a, b| a.total_cmp(b));
    let q = |f: f64| rest[((f * rest.len() as f64) as usize).min(rest.len() - 1)];
    let crr = q(0.5);
    let clean: Vec<&Piece> =
        kept.iter().filter(|p| ((p.res - drag * p.v * p.v) / G - crr).abs() < OUTLIER).copied().collect();
    let (a, b) = if clean.len() >= 3 {
        line_fit(&clean.iter().map(|p| p.v * p.v).collect::<Vec<_>>(), &clean.iter().map(|p| p.res).collect::<Vec<_>>())
    } else {
        (f64::NAN, f64::NAN)
    };
    Ok(Coast {
        crr,
        spread: (q(0.75) - q(0.25)) / 1.35,
        drag,
        crr_free: a / G,
        b_free: b,
        n: kept.len(),
        of: pieces.len(),
    })
}

// ---------- handling (handling.py) ----------

/// The first spin during a steering ramp. Time is relative to the start of the ramp.
#[derive(Clone, Copy, Debug)]
pub struct RampSpin {
    /// Seconds.
    pub t: f64,
    /// Speed in m/s.
    pub v: f64,
    /// Fraction of lock, positive left.
    pub steer: f64,
    pub throttle: f64,
}

/// The ramp steer's metrics (`analyse_ramp`).
#[derive(Clone, Debug)]
pub struct Ramp {
    /// Peak lateral g (0.25 s trailing mean, g).
    pub peak: f64,
    pub peak_t: f64,
    pub fell: bool,
    /// Steering (fraction of lock) at 0.4 g absolute and at 0.9 of the peak g: the script's
    /// `reach(0.4)` for `steer04` (absolute) against `reach(0.9·peak)` for `steer09`.
    pub steer04: Option<f64>,
    pub steer09: Option<f64>,
    pub steer_peak: Option<f64>,
    /// Steering at each share of the peak g in `FRACTIONS` (0.9 first).
    pub steers: Vec<(f64, Option<f64>)>,
    pub beta04: Option<f64>,
    pub beta_peak: f64,
    pub beta_after: f64,
    pub dgdt: Option<f64>,
    /// true = oversteer (OS), false = understeer (US).
    pub os: bool,
    pub spun: bool,
    /// Largest absolute sideslip in degrees over the whole run, including late slides.
    pub max_abs_beta: f64,
    pub spin: Option<RampSpin>,
    pub v: f64,
    pub gear: i32,
}

/// Shares of the peak g a circle manoeuvre may start from, highest first (`handling.py`'s `FRACTIONS`).
pub const FRACTIONS: [f64; 6] = [0.9, 0.8, 0.7, 0.6, 0.5, 0.4];
/// Turn sideslip steps: over this (deg) within 3 s of the g peak the rear axle saturated first (OS).
const OVERSTEER_DEG: f64 = 10.0;
/// The ramp steer's rate: the steering rises at this per second (fraction of lock).
pub const RAMP_RATE: f64 = 0.015;

/// `handling.analyse_ramp` over the run.
pub fn analyse_ramp(trace: &Trace) -> Result<Ramp, String> {
    let g = crate::trace::trailing_g(trace);
    let run = trace.run();
    if run.len() < 2 {
        return Err("the run never started".into());
    }
    let ip = g.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i).unwrap_or(0);
    let pk = g[ip];
    let after = if ip < g.len() { g[ip..].iter().copied().fold(f64::INFINITY, f64::min) } else { pk };
    let fell = pk - after > 0.03 * pk;
    let reach = |x: f64| g.iter().position(|&v| v >= x);
    let beta_at = |i: Option<usize>| i.map(|i| trace.mean("beta", trace.t_run(i) - 0.125, trace.t_run(i) + 0.125));
    let steer_at = |i: Option<usize>| i.map(|i| run[i].steer);
    let idx04 = reach(0.4);
    let mut steers = Vec::new();
    for &f in &FRACTIONS {
        steers.push((f, steer_at(reach(f * pk))));
    }
    let dgdt = match (reach(0.2 * pk), reach(0.8 * pk)) {
        (Some(a), Some(b)) if trace.t_run(b) > trace.t_run(a) => {
            Some((g[b] - g[a]) / (trace.t_run(b) - trace.t_run(a)))
        }
        _ => None,
    };
    let peak_t = trace.t_run(ip);
    let beta_after = trace.peak_abs("beta", peak_t, peak_t + 3.0);
    // The handling verdict looks only three seconds past peak g. The speed controller
    // can still add enough power to spin the car much later in the ramp.
    let spin = run.iter().find(|s| s.spinning()).map(|s| RampSpin {
        t: s.t - run[0].t,
        v: s.v,
        steer: s.steer,
        throttle: s.thr,
    });
    Ok(Ramp {
        peak: pk,
        peak_t,
        fell,
        steer04: steer_at(idx04),
        steer09: steer_at(reach(0.9 * pk)),
        steer_peak: steer_at(Some(ip)),
        steers,
        beta04: beta_at(idx04),
        beta_peak: beta_at(Some(ip)).unwrap_or(f64::NAN),
        beta_after,
        dgdt,
        os: beta_after > OVERSTEER_DEG,
        spun: spin.is_some(),
        max_abs_beta: trace.peak_abs("beta", 0.0, f64::INFINITY).abs(),
        spin,
        v: trace.mean("v", 0.0, peak_t),
        gear: run[0].gear,
    })
}

impl Ramp {
    /// The steering at share `f` of the peak g.
    pub fn steer_at(&self, f: f64) -> Option<f64> {
        self.steers.iter().find(|(x, _)| (*x - f).abs() < 1e-9).and_then(|(_, s)| *s)
    }
}

/// The roll/pitch test's metrics from a ramp run: roll and pitch (rad, the trace's body columns)
/// and the strut travel changes (m) at the first rise through 0.4 g and 0.8 g, each a ±0.125 s
/// mean (the script's `beta_at` window). The note's circle at 0.4 g and 0.8 g, read off the ramp.
///
/// Travel is a change from the straight datum (the 0.5 s before the run, at the entry speed):
/// the two cars' absolute travels sit on different datums (NGP's recorded travel is a strut
/// length, the physical car's a compression from its init hub), so only the change compares.
/// `sign` makes compression positive (NGP's length falls in compression, sign −1; the physical
/// car's travel rises, sign +1).
#[derive(Clone, Copy, Debug, Default)]
pub struct Roll {
    pub roll04: Option<f64>,
    pub roll08: Option<f64>,
    pub pitch04: Option<f64>,
    pub pitch08: Option<f64>,
    /// Strut travel means (FL FR RL RR) at 0.4 g / 0.8 g.
    pub travel04: Option<[f64; 4]>,
    pub travel08: Option<[f64; 4]>,
}

/// `analyse_roll` over a ramp trace (its `g` is the 0.25 s trailing mean, as the ramp's peak is).
pub fn analyse_roll(trace: &Trace, sign: f64) -> Roll {
    let g = crate::trace::trailing_g(trace);
    let at = |want: f64| -> Option<usize> { g.iter().position(|&v| v >= want) };
    // The straight datum: the last 0.5 s before the run (the approach at the entry speed), else
    // the run's first 0.5 s.
    let datum: [f64; 4] = {
        let before = trace.before();
        if before.len() >= 2 {
            let dt = trace.dt();
            let n = if dt > 0.0 { ((0.5 / dt).round() as usize).max(1).min(before.len()) } else { before.len() };
            let slice = &before[before.len() - n..];
            std::array::from_fn(|k| slice.iter().map(|s| s.travel[k]).sum::<f64>() / slice.len() as f64)
        } else {
            std::array::from_fn(|k| trace.mean_run(0.0, 0.5, |s| s.travel[k]))
        }
    };
    let vals = |i: Option<usize>| -> (Option<f64>, Option<f64>, Option<[f64; 4]>) {
        let Some(i) = i else { return (None, None, None) };
        let (a, b) = (trace.t_run(i) - 0.125, trace.t_run(i) + 0.125);
        let roll = trace.mean_run(a, b, |s| Trace::roll_pitch(s).0);
        let pitch = trace.mean_run(a, b, |s| Trace::roll_pitch(s).1);
        let travel = std::array::from_fn(|k| sign * (trace.mean_run(a, b, |s| s.travel[k]) - datum[k]));
        (Some(roll), Some(pitch), Some(travel))
    };
    let (roll04, pitch04, travel04) = vals(at(0.4));
    let (roll08, pitch08, travel08) = vals(at(0.8));
    Roll { roll04, roll08, pitch04, pitch08, travel04, travel08 }
}

/// The step steer's metrics (`analyse_step`); `amp` is the steering the run was steered with.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub g: f64,
    /// Steady yaw rate, deg/s (3 to 4 s).
    pub r_ss: f64,
    /// Yaw gain: steady yaw rate per fraction of lock.
    pub yaw_gain: f64,
    pub t90: Option<f64>,
    pub overshoot: f64,
    pub beta: f64,
    pub t90g: Option<f64>,
    pub spun: bool,
}

/// `handling.analyse_step` (ISO 7401), with the ramp's middle at 0.075 s removed as the script does.
pub fn analyse_step(trace: &Trace, amp: f64) -> Result<Step, String> {
    if trace.run().is_empty() {
        return Err("the run never started".into());
    }
    let (r_ss, g_ss, b_ss) = (trace.mean("r", 3.0, 4.0), trace.mean("g", 3.0, 4.0), trace.mean("beta", 3.0, 4.0));
    let sign = if r_ss >= 0.0 { 1.0 } else { -1.0 };
    let t90 = trace
        .first(0.0, Some(4.5), |k, tr| sign * tr.mean("r", tr.t_run(k) - 0.02, tr.t_run(k) + 0.02) >= 0.9 * r_ss.abs())
        .map(|t| t - 0.075);
    let overshoot = (trace.peak("r", 0.0, 4.5, sign < 0.0) * sign - r_ss.abs()) / r_ss.abs() * 100.0;
    let t90g = trace
        .first(0.0, Some(4.5), |k, tr| sign * tr.mean("g", tr.t_run(k) - 0.05, tr.t_run(k) + 0.05) >= 0.9 * g_ss.abs())
        .map(|t| t - 0.075);
    Ok(Step {
        g: g_ss,
        r_ss,
        yaw_gain: if amp != 0.0 { r_ss / amp } else { f64::NAN },
        t90,
        overshoot,
        beta: b_ss,
        t90g,
        spun: trace.spun(0.0, None),
    })
}

/// The circle manoeuvres' metrics (`analyse_circle`: lift, brake and power in a turn).
#[derive(Clone, Copy, Debug)]
pub struct Circle {
    pub r0: f64,
    pub beta0: f64,
    pub g0: f64,
    pub v0: f64,
    /// A steady circle before the run: yaw within 10 % of 2 s before, sideslip under 20 deg, turning.
    pub steady: bool,
    /// Yaw rate and turn sideslip change at 1 s (0.1 s mean) from the 0.5 s before the run.
    pub dr1: f64,
    pub db1: f64,
    /// Change in ground velocity heading rate, deg/s, over the same windows as dr1. The difference
    /// dr1 − dpath1 measures the change in sideslip rate. Absent for a short run or near standstill.
    pub dpath1: Option<f64>,
    pub dr_peak: f64,
    pub db_peak: f64,
    pub d_r1: Option<f64>,
    pub ratio1: Option<f64>,
    pub beta1: f64,
    pub beta_peak: f64,
    pub spun: bool,
    /// The mean longitudinal deceleration over the run's first second, m/s² (positive slowing): what brake-in-turn
    /// matches between the cars (ISO 7975 compares at one deceleration, [`brake_pedal_toward`]).
    pub decel1: f64,
}

/// Mean turn rate from successive horizontal velocities. Cross and dot give the signed angle
/// even across the ±180° wrap. Heading is undefined at rest (same cutoff as trace sideslip).
fn path_rate(samples: &[crate::trace::Sample]) -> Option<f64> {
    let dt = samples.last()?.t - samples.first()?.t;
    if dt <= 0.0 {
        return None;
    }
    let mut angle = 0.0;
    let mut previous: Option<(f64, f64)> = None;
    for sample in samples {
        let [x, y, _] = sample.pose.velocity.map(f64::from);
        if x * x + y * y < 0.25 {
            return None;
        }
        if let Some((u, v)) = previous {
            angle += (u * y - v * x).atan2(u * x + v * y);
        }
        previous = Some((x, y));
    }
    Some(angle.to_degrees() / dt)
}

/// `handling.analyse_circle`: `before` is the 2.5 s before the run; the baseline is its last 0.5 s.
pub fn analyse_circle(trace: &Trace) -> Result<Circle, String> {
    let dt = trace.dt();
    if dt <= 0.0 {
        return Err("the run never started".into());
    }
    let run = trace.run();
    if run.is_empty() {
        return Err("the run never started".into());
    }
    let before = trace.before();
    let n = ((0.5 / dt).round() as usize).max(1);
    if before.len() < 2 * n {
        return Err("no steady circle before the run".into());
    }
    let mean = |xs: &[f64]| xs[xs.len() - n..].iter().sum::<f64>() / n as f64;
    let (r0, b0, v0, g0) = (
        mean(&before.iter().map(|s| s.r).collect::<Vec<_>>()),
        mean(&before.iter().map(|s| s.beta).collect::<Vec<_>>()),
        mean(&before.iter().map(|s| s.v).collect::<Vec<_>>()),
        mean(&before.iter().map(|s| s.g).collect::<Vec<_>>()),
    );
    let early = before[..n].iter().map(|s| s.r).sum::<f64>() / n as f64;
    let steady = (r0 - early).abs() <= 0.1 * r0.abs() && before.iter().all(|s| s.beta.abs() < 20.0) && r0.abs() > 5.0;
    let dr = |t: f64| trace.at("r", t, 0.05) - r0;
    let db = |t: f64| trace.at("beta", t, 0.05) - b0;
    let ext = |f: &dyn Fn(f64) -> f64| {
        (1..=80).map(|k| f(0.05 * k as f64)).max_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(0.0)
    };
    let (d_r1, ratio1) = if r0.abs() > 1.0 {
        let r1 = trace.at("r", 1.0, 0.05);
        (Some((trace.at("v", 1.0, 0.05) / r1.to_radians() / (v0 / r0.to_radians()) - 1.0) * 100.0), Some(r1 / r0))
    } else {
        (None, None)
    };
    let dpath1 = (|| {
        let lo = (0.95 / dt).round() as usize;
        let hi = (1.05 / dt).round() as usize;
        Some(path_rate(run.get(lo..=hi)?)? - path_rate(&before[before.len() - n..])?)
    })();
    Ok(Circle {
        dpath1,
        r0,
        beta0: b0,
        g0,
        v0,
        steady,
        dr1: dr(1.0),
        db1: db(1.0),
        dr_peak: ext(&dr),
        db_peak: ext(&db),
        d_r1,
        ratio1,
        beta1: trace.at("beta", 1.0, 0.05),
        beta_peak: trace.peak_abs("beta", 0.0, 4.0),
        spun: trace.spun(0.0, Some(4.0)),
        decel1: -trace.mean_run(0.0, 1.0, |s| s.gl) * G,
    })
}

/// The brake pedal for the next brake-in-turn run toward the deceleration `target` (m/s²), after runs at `tried`
/// (pedal, deceleration): through the last two (secant), or from the origin through one; within (0, 1].
pub fn brake_pedal_toward(tried: &[(f64, f64)], target: f64) -> f64 {
    let pedal = match tried {
        [.., (p0, d0), (p1, d1)] if (d1 - d0).abs() > 1e-6 => p1 + (target - d1) * (p1 - p0) / (d1 - d0),
        [.., (p, d)] if *d > 1e-6 => p * target / d,
        [.., (p, _)] => 2.0 * p,
        [] => 0.5,
    };
    pedal.clamp(0.02, 1.0)
}

// ---------- rest ----------

/// The rest test's metrics (the note's table): the centre of gravity's height, each corner's hub
/// height (its wheel centre above the ground plane, from the wheel pose's centre) and the static
/// loads, each a mean over the trace's last 0.5 s. NGP's cg read is 0 (no read gives it plainly),
/// so its height is its solid origin's — the comparison slice 1/2 measured CG height by.
#[derive(Clone, Copy, Debug)]
pub struct Rest {
    pub cg_height: f64,
    pub hub_height: [f64; 4],
    pub load: [f64; 4],
    pub load_sum: f64,
}

/// `analyse_rest` over a settle trace: the means over its last 0.5 s (all samples, not the run
/// trim: a rest trace has no pad run).
pub fn analyse_rest(trace: &Trace) -> Rest {
    let all = &trace.all;
    let end = all.last().map(|s| s.t).unwrap_or(0.0);
    let tail: Vec<&crate::trace::Sample> = all.iter().filter(|s| s.t >= end - 0.5).collect();
    fn mean_of(tail: &[&crate::trace::Sample], f: impl Fn(&crate::trace::Sample) -> f64) -> f64 {
        if tail.is_empty() {
            return f64::NAN;
        }
        tail.iter().map(|s| f(s)).sum::<f64>() / tail.len() as f64
    }
    Rest {
        cg_height: mean_of(&tail, |s| s.cg_height()),
        hub_height: std::array::from_fn(|k| mean_of(&tail, |s| s.wheel_centre_world(k))),
        load: std::array::from_fn(|k| mean_of(&tail, |s| s.load[k])),
        load_sum: mean_of(&tail, |s| s.load.iter().sum()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::{RawSample, Trace};
    use rerbr_car_contract::{CarControl, CarPose};

    fn trace_of(samples: Vec<RawSample>) -> Trace {
        Trace::new(samples)
    }

    #[test]
    fn corner_braking_separates_rotation_from_turning_the_velocity_vector() {
        // A 10 deg/s circle, then the path tightens by 5 deg/s and the nose rotates 20 deg/s faster
        // than the path. The velocity crosses the heading wrap during the measurement.
        let make = |i: i32| {
            let t = f64::from(i) * 0.01;
            let path = (165.0 + 10.0 * t + 5.0 * t.max(0.0)).to_radians();
            let yaw = path + (20.0 * t.max(0.0)).to_radians();
            let (s, c) = ((yaw - std::f64::consts::FRAC_PI_2) * 0.5).sin_cos();
            RawSample {
                t: t + 3.0,
                since: Some(t),
                pose: CarPose {
                    position: [0.0; 3],
                    orientation: [0.0, 0.0, s as f32, c as f32],
                    velocity: [(20.0 * path.cos()) as f32, (20.0 * path.sin()) as f32, 0.0],
                },
                control: CarControl::default(),
                gear: 2,
                engine: 400.0,
                rim: [20.0; 4],
                load: [3000.0; 4],
                travel: [0.0; 4],
                wheel_centre: [[0.0; 3]; 4],
                cg: [0.0; 3],
            }
        };
        let mut samples: Vec<_> = (-300..=400).map(make).collect();
        let circle = analyse_circle(&trace_of(samples.clone())).unwrap();
        assert!((circle.dr1 - 25.0).abs() < 0.2, "{circle:?}");
        assert!((circle.dpath1.unwrap() - 5.0).abs() < 0.001);
        samples[400].pose.velocity = [0.0; 3];
        assert!(analyse_circle(&trace_of(samples)).unwrap().dpath1.is_none());
    }

    #[test]
    fn the_brake_pedal_moves_toward_the_target_deceleration() {
        // Proportional from one run, secant through two, clamped to the pedal's range.
        assert!((brake_pedal_toward(&[(0.4, 4.0)], 5.0) - 0.5).abs() < 1e-12);
        assert!((brake_pedal_toward(&[(0.4, 4.0), (0.5, 4.5)], 5.0) - 0.6).abs() < 1e-12);
        assert_eq!(brake_pedal_toward(&[(0.4, 1.0)], 9.0), 1.0);
        assert_eq!(brake_pedal_toward(&[(0.4, 0.0)], 5.0), 0.8);
    }

    #[test]
    fn pace_of_a_constant_acceleration() {
        // v = 3 t m/s from rest (with the launch sustained-motion rule met from the first sample
        // over 0.5 m/s whose next second stays over 0.4).
        let samples: Vec<RawSample> = (0..3000)
            .map(|i| {
                let t = i as f64 * 0.01;
                let v = (3.0 * t) as f32;
                RawSample {
                    t,
                    since: None,
                    pose: CarPose {
                        position: [0.0, (1.5 * t * t) as f32, 0.0],
                        orientation: [0.0, 0.0, 1.0, 0.0],
                        velocity: [0.0, v, 0.0],
                    },
                    control: CarControl { throttle: 1.0, ..Default::default() },
                    gear: 2,
                    engine: 400.0,
                    rim: [v; 4],
                    load: [3000.0; 4],
                    travel: [0.0; 4],
                    wheel_centre: [[0.0; 3]; 4],
                    cg: [0.0; 3],
                }
            })
            .collect();
        let pace = analyse_pace(&trace_of(samples)).unwrap();
        // t100 = 100/3.6 / 3 = 9.26 s from the launch; the launch is the first sample over 0.5 m/s
        // (t = 0.17 s), so 9.09 s of crossing time.
        let t100 = pace.t100.unwrap();
        assert!((t100 - 9.09).abs() < 0.1, "t100 {t100}");
        assert!(pace.t400.is_some());
    }

    #[test]
    fn brake_bands_of_a_linear_stop() {
        // 27.78 m/s falling at 8 m/s² to rest, brake on from t = 5 s.
        let samples: Vec<RawSample> = (0..1000)
            .map(|i| {
                let t = i as f64 * 0.01;
                let v = if t < 5.0 { 27.78f32 } else { (27.78 - 8.0 * (t - 5.0)).max(0.0) as f32 };
                let brake = if t >= 5.0 { 1.0 } else { 0.0 };
                RawSample {
                    t,
                    since: None,
                    pose: CarPose {
                        position: [
                            0.0,
                            (27.78 * t.min(5.0)
                                + if t > 5.0 { 27.78 * (t - 5.0) - 4.0 * (t - 5.0) * (t - 5.0) } else { 0.0 })
                                as f32,
                            0.0,
                        ],
                        orientation: [0.0, 0.0, 1.0, 0.0],
                        velocity: [0.0, v, 0.0],
                    },
                    control: CarControl { brake, throttle: if t < 5.0 { 1.0 } else { 0.0 }, ..Default::default() },
                    gear: 2,
                    engine: 400.0,
                    rim: [0., v, if i >= 525 { 0. } else { v }, 0.],
                    load: [3000., 3000., if i == 540 { 2000. } else { 3000. }, 0.],
                    travel: [0.0; 4],
                    wheel_centre: [[0.0; 3]; 4],
                    cg: [0.0; 3],
                }
            })
            .collect();
        let brake = analyse_brake(&trace_of(samples), 100.0).unwrap();
        assert_eq!(brake.lock, [Some(0.), None, Some(0.25), None]);
        assert_eq!(brake.rear_min, 2000.);
        assert!((brake.dist - 48.2).abs() < 2.0, "dist {}", brake.dist);
        // The 100 km/h band starts inside the braking (onset at 100 km/h), so the script's band is
        // empty there; the 64 km/h band crosses at the stop's 8 m/s².
        assert!(brake.band100.is_none(), "band100 {:?}", brake.band100);
        assert!((brake.band64.unwrap() - 8.0).abs() < 0.5, "band64 {:?}", brake.band64);
    }
}

// ---------- stage runs (autopilot, closed loop) ----------

/// One sample of a stage drive (the autopilot's, either car): seconds since the go, distance along the
/// driveline (m, the stage's own values — the caller rebases it at the start), speed (m/s) and distance
/// off the driveline (m).
#[derive(Clone, Copy, Debug, Default)]
pub struct StageSample {
    pub t: f64,
    pub dist: f64,
    pub speed: f64,
    pub off: f64,
}

/// One closed-loop stage run measured (the note's stage row): the time to `target`, the distance reached,
/// the largest distance off the line, the minimum speed in each corner range and the speed profile against
/// distance (km/h in 1 m bins from the start).
#[derive(Clone, Debug, Default)]
pub struct StageRun {
    pub time_to: Option<f64>,
    pub reached: f64,
    pub off_max: f64,
    pub corner_min_kmh: Vec<Option<f64>>,
    pub profile_kmh: Vec<f64>,
}

/// Measure a stage run: `samples` in driveline distance, `corners` the corner ranges in the same distance
/// (both m, unrebased; `start_dist` is the driveline distance at the start line, so the run reads from 0).
/// The time to `target` (m from the start) is interpolated between the samples straddling it; a corner the
/// car never reached reads `None`; the 1 m profile bins average the samples in them, empty bins carrying
/// the last bin's speed (the car's, between samples).
pub fn analyse_stage(samples: &[StageSample], start_dist: f64, target: f64, corners: &[(f64, f64)]) -> StageRun {
    let rel = |d: f64| d - start_dist;
    let mut time_to = None;
    for w in samples.windows(2) {
        let (a, b) = (rel(w[0].dist), rel(w[1].dist));
        if a < target && b >= target {
            let f = if b > a { (target - a) / (b - a) } else { 0.0 };
            time_to = Some(w[0].t + f * (w[1].t - w[0].t));
            break;
        }
    }
    if time_to.is_none() && samples.first().is_some_and(|s| rel(s.dist) >= target) {
        time_to = samples.first().map(|s| s.t);
    }
    let reached = samples.iter().map(|s| rel(s.dist)).fold(0.0f64, f64::max);
    let upto = if reached >= target { target } else { f64::INFINITY };
    let off_max = samples.iter().filter(|s| rel(s.dist) <= upto).map(|s| s.off).fold(0.0f64, f64::max);
    let corner_min_kmh = corners
        .iter()
        .map(|&(a, b)| {
            let (a, b) = (rel(a), rel(b));
            samples
                .iter()
                .filter(|s| rel(s.dist) >= a && rel(s.dist) <= b)
                .map(|s| s.speed)
                .fold(f32::INFINITY as f64, f64::min)
        })
        .map(|v| if v.is_finite() { Some(v * 3.6) } else { None })
        .collect();
    let bins = target.ceil().max(0.0) as usize;
    let mut sums = vec![(0.0f64, 0usize); bins];
    for s in samples {
        let d = rel(s.dist);
        if (0.0..target).contains(&d) {
            let bin = &mut sums[d.floor() as usize];
            bin.0 += s.speed;
            bin.1 += 1;
        }
    }
    let mut profile_kmh = Vec::with_capacity(bins);
    let mut last = samples.first().map_or(0.0, |s| s.speed * 3.6);
    for (sum, n) in &sums {
        if *n > 0 {
            last = sum / *n as f64 * 3.6;
        }
        profile_kmh.push(last);
    }
    StageRun { time_to, reached, off_max, corner_min_kmh, profile_kmh }
}

/// The speed profiles' RMS difference (km/h) over the distance both cars reached (1 m bins).
pub fn stage_speed_rms(a: &StageRun, b: &StageRun) -> Option<f64> {
    let bins = a.reached.min(b.reached).floor().min(a.profile_kmh.len().min(b.profile_kmh.len()) as f64);
    if bins < 10.0 {
        return None;
    }
    let n = bins as usize;
    let sum: f64 = (0..n).map(|i| (a.profile_kmh[i] - b.profile_kmh[i]).powi(2)).sum();
    Some((sum / n as f64).sqrt())
}

#[cfg(test)]
mod stage_tests {
    use super::*;

    #[test]
    fn a_stage_run_measures_time_corners_and_profile() {
        // 20 km/h to 100 m, then 40 km/h to 200 m; a corner over 50..80 m.
        let v1 = 20.0 / 3.6;
        let v2 = 40.0 / 3.6;
        let samples: Vec<StageSample> = (0..=200)
            .map(|k| {
                let d = 1000.0 + k as f64;
                let (t, v) = if d < 1100.0 { ((d - 1000.0) / v1, v1) } else { (100.0 / v1 + (d - 1100.0) / v2, v2) };
                StageSample { t, dist: d, speed: v, off: if (1050.0..1060.0).contains(&d) { 0.7 } else { 0.1 } }
            })
            .collect();
        let run = analyse_stage(&samples, 1000.0, 200.0, &[(1050.0, 1080.0), (1300.0, 1400.0)]);
        assert!(run.time_to.is_some(), "reached: {:?}", run.reached);
        assert!((run.corner_min_kmh[0].unwrap() - 20.0).abs() < 1.0, "{:?}", run.corner_min_kmh);
        assert!(run.corner_min_kmh[1].is_none(), "unreached corner: {:?}", run.corner_min_kmh);
        assert!((run.off_max - 0.7).abs() < 1e-9, "off_max {}", run.off_max);
        assert_eq!(run.profile_kmh.len(), 200);
        assert!(stage_speed_rms(&run, &run).unwrap() < 1e-9);
    }
}
