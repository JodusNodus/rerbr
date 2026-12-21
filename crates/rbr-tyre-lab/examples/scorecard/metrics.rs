//! Same slip grids, fits and interpolations for both contact APIs.
#[path = "../../src/grid.rs"]
mod grid;
use grid::{grid, peak, slope};

pub trait Wheel {
    fn speed(&mut self, v: f32);
    fn half(&self, load: f32) -> f32;
    fn at_slip(&mut self, fz: f32, deg: f32, kappa: f32) -> (f32, f32);
    fn mz(&mut self, fz: f32, deg: f32, kappa: f32) -> f32;
    fn x63_y(&mut self, fz: f32, deg: f32) -> f32;
    fn camber_per_fz(&mut self, fz: f32) -> f32;
    fn mu_x(&mut self, fz: f32, k: f32) -> f32 {
        self.at_slip(fz, 0., k).0 / fz
    }
    fn mu_y(&mut self, fz: f32, a: f32) -> f32 {
        self.at_slip(fz, a, 0.).1 / fz
    }
    fn locked(&mut self, fz: f32, a: f32) -> (f32, f32) {
        let (x, y) = self.at_slip(fz, a, -1.);
        (x / fz, y / fz)
    }
    fn combined(&mut self, fz: f32, a: f32, k: f32) -> f32 {
        self.at_slip(fz, a, k).1 / self.at_slip(fz, a, 0.).1
    }
    fn calpha_per_fz(&mut self, fz: f32) -> f32 {
        let angles: Vec<f32> = grid(0.25, 2.0, 0.25).map(f32::to_radians).collect();
        slope(&angles, |a| self.mu_y(fz, a.to_degrees()))
    }
    fn kx_per_fz(&mut self, fz: f32) -> f32 {
        slope(&[0.02, 0.04], |k| (self.mu_x(fz, k) + self.mu_x(fz, -k)) / 2.0)
    }
}

/// The loads of the load exponents, N, and the curves' loads (4 kN, and 6.7 kN of SAE 2010-01-0374).
const LOADS: [f32; 5] = [2000.0, 3000.0, 4000.0, 5000.0, 6000.0];
const CURVES: [(f32, &str); 2] = [(4000.0, "4k"), (6700.0, "6k7")];

/// Exponent n of `ys ∝ xs^n` (log-log least squares).
fn exponent(xs: &[f32], ys: &[f32]) -> f32 {
    let lx: Vec<f64> = xs.iter().map(|x| f64::from(*x).ln()).collect();
    let ly: Vec<f64> = ys.iter().map(|y| f64::from(*y).ln()).collect();
    let n = lx.len() as f64;
    let (mx, my) = (lx.iter().sum::<f64>() / n, ly.iter().sum::<f64>() / n);
    let sxy: f64 = lx.iter().zip(&ly).map(|(x, y)| (x - mx) * (y - my)).sum();
    let sxx: f64 = lx.iter().map(|x| (x - mx).powi(2)).sum();
    (sxy / sxx) as f32
}

pub fn measure<T: Wheel>(mut t: T, mut tq: T, speed: f32, water: f32) {
    let out = |k: &str, v: f32| println!("{k} {v:.4}");
    let angles = || grid(0.0, 40.0, 0.25);
    let kappas = || grid(0.0, 1.0, 0.01);
    // Braking peaks are taken over the braking slip 0 to loose-v1's `BERM_FROM` (0.8): the free rolling side's peak,
    // before the berm, so under loose-v1 they are not the lock (that is `mu_x_locked_*`, κ -1). NGP's and the brush's
    // braking peaks lie below 0.8 on every probed surface.
    let brake_kappas = || grid(0.0, rbr_tyre::loose::BERM_FROM as f32, 0.01);
    let fit_angles: Vec<f32> = grid(0.25, 2.0, 0.25).map(f32::to_radians).collect();
    let fit_kappas = [0.02f32, 0.04];
    let (mut lat_peaks, mut lon_peaks, mut calphas, mut kxs) = (vec![], vec![], vec![], vec![]);
    for &fz in &LOADS {
        lat_peaks.push(peak(angles(), |a| t.mu_y(fz, a)).0 * fz);
        lon_peaks.push(peak(brake_kappas(), |k| t.mu_x(fz, -k)).0.max(peak(kappas(), |k| t.mu_x(fz, k)).0) * fz);
        calphas.push(slope(&fit_angles, |a| t.mu_y(fz, a.to_degrees()) * fz));
        kxs.push(slope(&fit_kappas, |k| (t.mu_x(fz, k) + t.mu_x(fz, -k)) / 2.0 * fz));
    }
    out("n_mu_y", exponent(&LOADS, &lat_peaks));
    out("n_mu_x", exponent(&LOADS, &lon_peaks));
    out("m_calpha", exponent(&LOADS, &calphas));
    out("m_kx", exponent(&LOADS, &kxs));
    for (k, name) in [(0, "2k"), (2, "4k"), (4, "6k")] {
        out(&format!("peak_mu_y_{name}"), lat_peaks[k] / LOADS[k]);
    }
    out("peak_mu_x_6k_over_2k", lon_peaks[4] / LOADS[4] / (lon_peaks[0] / LOADS[0]));
    out("kx_per_fz_4k", kxs[2] / LOADS[2]);
    out("kx_over_ky_4k", kxs[2] / calphas[2]);
    out("comb_a2_4k", t.combined(4000.0, 2.0, -0.25));
    out("comb_a4_4k", t.combined(4000.0, 4.0, -0.25));
    // Braking in a turn at a measured road tyre's load (SAE 2020-01-0896, 4.8 kN, slip ratio to -0.3): the side force
    // left at a half and three quarters of the pure braking peak, the largest braking force over that peak, and the
    // force's direction Fy/Fx at the end.
    let brake = peak(brake_kappas(), |k| t.mu_x(4800.0, -k)).0 * 4800.0;
    for deg in [2.0f32, 5.0, 8.0] {
        let curve: Vec<(f32, f32)> = grid(0.0, 0.3, 0.005).map(|k| t.at_slip(4800.0, deg, -k)).collect();
        for (share, name) in [(0.5f32, "50"), (0.75, "75")] {
            // The crossing, linear between the grid's points.
            let fy = curve
                .windows(2)
                .find(|w| w[1].0 >= share * brake)
                .map_or(f32::NAN, |w| w[0].1 + (w[1].1 - w[0].1) * (share * brake - w[0].0) / (w[1].0 - w[0].0));
            out(&format!("comb_fy_a{deg}_fx{name}_4k8"), fy / curve[0].1);
        }
        out(&format!("comb_fx_max_a{deg}_4k8"), curve.iter().fold(0.0f32, |m, c| m.max(c.0)) / brake);
        let (fx, fy) = curve[curve.len() - 1];
        out(&format!("comb_fy_over_fx_a{deg}_k0.3_4k8"), fy / fx);
    }
    // Combined slip on loose ground (Janosi 1981 via El-Razaz 1988 Fig 6.40): the path-normal turning force retained at
    // 6 deg when the braking force first reaches 57% of the free-rolling side force there, 4 kN (`gravel-combined-turn-fx57`).
    {
        let a = 6.0f32.to_radians();
        let curve: Vec<(f32, f32)> = grid(0.0, 0.5, 0.005).map(|k| t.at_slip(4000.0, 6.0, -k)).collect();
        let fy_free = curve[0].1;
        let ret = curve.windows(2).find(|w| w[1].0 >= 0.57 * fy_free).map(|w| {
            let fr = (0.57 * fy_free - w[0].0) / (w[1].0 - w[0].0);
            let fy = w[0].1 + fr * (w[1].1 - w[0].1);
            (fy * a.cos() - 0.57 * fy_free * a.sin()) / (fy_free * a.cos())
        });
        out("comb_turn_fx57_a6_4k", ret.unwrap_or(f32::NAN));
    }
    // Camber: the camber stiffness at 4 kN, and over the cornering stiffness.
    let camber = t.camber_per_fz(4000.0);
    out("camber_per_fz_4k", camber);
    out("camber_over_calpha_4k", camber / t.calpha_per_fz(4000.0));
    // A wet stop from the speed: the braked peak at eight speeds up to it, μ at the lowest held below it.
    if water > 0.0 {
        let n = 8;
        let peaks: Vec<(f32, f32)> = (1..=n)
            .map(|i| {
                let v = speed * i as f32 / n as f32;
                t.speed(v);
                (v, peak(brake_kappas(), |k| t.mu_x(4000.0, -k)).0)
            })
            .collect();
        t.speed(speed);
        // ∫ v / μ dv by trapezoids from 0 (the integrand 0 there).
        let mut prev = (0.0f32, 0.0f32);
        let mut integral = 0.0f32;
        for &(v, mu) in &peaks {
            let g = v / mu;
            integral += (v - prev.0) * (g + prev.1) / 2.0;
            prev = (v, g);
        }
        out("stop_mu_x_4k", speed * speed / (2.0 * integral));
    }
    let pct = |a: f32, b: f32| (b / a - 1.0) * 100.0;
    out("calpha_dp05_4k", pct(t.calpha_per_fz(4000.0), tq.calpha_per_fz(4000.0)));
    out("calpha_dp05_6k3", pct(t.calpha_per_fz(6300.0), tq.calpha_per_fz(6300.0)));
    out("kx_dp05_4k", pct(t.kx_per_fz(4000.0), tq.kx_per_fz(4000.0)));
    out("sigma_y_4k", t.x63_y(4000.0, 1.0));
    out("sigma_y_dp05_4k", pct(t.x63_y(4000.0, 1.0), tq.x63_y(4000.0, 1.0)));
    let peak_y = |t: &mut T| peak(angles(), |a| t.mu_y(4000.0, a)).0;
    out("peak_mu_y_dp05_4k", pct(peak_y(&mut t), peak_y(&mut tq)));

    // The aligning moment the game applies (trail torque less the carcass offset; `Tyre::aligning`), 4 kN.
    let fz = 4000.0;
    let a = t.half(fz);
    let mzs: Vec<(f32, f32)> = angles().map(|d| (d, t.mz(fz, d, 0.0))).collect();
    let (mz_pk, mz_at) = mzs.iter().fold((0.0, 0.0), |b, &(d, m)| if m > b.0 { (m, d) } else { b });
    let (fy_pk, fy_at) = peak(angles(), |d| t.mu_y(fz, d));
    let small = 0.5f32;
    let trail0 = t.mz(fz, small, 0.0) / (t.mu_y(fz, small) * fz);
    out("trail0_4k", trail0);
    out("trail0_over_a_4k", trail0 / a);
    out("mz_peak_alpha_4k", mz_at);
    out("mz_peak_alpha_over_fy_4k", mz_at / fy_at);
    out("mz_peak_per_mu_fz_a_4k", mz_pk / (fy_pk * fz * a));
    let zero = mzs.iter().find(|(d, m)| *d > mz_at && *m <= 0.0).map_or(f32::NAN, |x| x.0);
    out("mz_zero_alpha_over_fy_4k", zero / fy_at);
    let mz_peaks: Vec<f32> = LOADS.iter().map(|&l| peak(grid(0.0, 15.0, 0.25), |d| t.mz(l, d, 0.0)).0).collect();
    out("n_mz_peak", exponent(&LOADS, &mz_peaks));
    let trails: Vec<f32> = LOADS.iter().map(|&l| t.mz(l, small, 0.0) / (t.mu_y(l, small) * l)).collect();
    out("n_trail0", exponent(&LOADS, &trails));
    let halves: Vec<f32> = LOADS.iter().map(|&l| t.half(l)).collect();
    out("n_half_length", exponent(&LOADS, &halves));
    for deg in [2.0f32, 4.0] {
        let runner = t.mz(fz, deg, 0.0);
        for (k, name) in [(-0.05f32, "brake"), (0.05, "drive")] {
            out(&format!("mz_comb_a{deg}_{name}_k0.05_4k"), t.mz(fz, deg, k) / runner);
        }
    }

    for (fz, name) in CURVES {
        let lat: Vec<(f32, f32)> = angles().map(|a| (a, t.mu_y(fz, a))).collect();
        let (pk, at) = lat.iter().fold((0.0, 0.0), |b, &(a, m)| if m > b.0 { (m, a) } else { b });
        out(&format!("peak_mu_y_{name}"), pk);
        out(&format!("peak_alpha_{name}"), at);
        let a95 = lat.iter().find(|(_, m)| *m >= 0.95 * pk).map_or(f32::NAN, |x| x.0);
        out(&format!("alpha95_{name}"), a95);
        let a90 = lat.iter().find(|(_, m)| *m >= 0.9 * pk).map_or(f32::NAN, |x| x.0);
        out(&format!("alpha90_{name}"), a90);
        out(&format!("calpha_per_fz_{name}"), slope(&fit_angles, |a| t.mu_y(fz, a.to_degrees())));
        for (deg, m) in &lat {
            if [2.5, 5.0, 10.0, 10.5, 14.0, 15.0, 16.0, 17.0, 20.0, 25.0, 30.0, 40.0].contains(deg) {
                out(&format!("mu_y_rel_a{deg}_{name}"), m / pk);
            }
        }
        let (drive, kd) = peak(kappas(), |k| t.mu_x(fz, k));
        let (brake, kb) = peak(brake_kappas(), |k| t.mu_x(fz, -k));
        out(&format!("peak_mu_x_drive_{name}"), drive);
        out(&format!("peak_kappa_drive_{name}"), kd);
        out(&format!("peak_mu_x_brake_{name}"), brake);
        out(&format!("peak_kappa_brake_{name}"), kb);
        out(&format!("peak_kappa_{name}"), if drive >= brake { kd } else { kb });
        for k in [0.3f32, 0.45, 0.5] {
            out(&format!("mu_x_rel_k{k}_brake_{name}"), t.mu_x(fz, -k) / brake);
        }
        out(&format!("mu_x_k0.4_over_k0.1_brake_{name}"), t.mu_x(fz, -0.4) / t.mu_x(fz, -0.1));
        out(&format!("mu_x_rel_k0.5_drive_{name}"), t.mu_x(fz, 0.5) / drive);
        out(&format!("mu_x_rel_k1_drive_{name}"), t.mu_x(fz, 1.0) / drive);
        let (locked_x, _) = t.locked(fz, 0.0);
        out(&format!("mu_x_locked_{name}"), locked_x);
        out(&format!("mu_x_locked_rel_{name}"), locked_x / brake);
        out(&format!("mu_x_locked_over_drive_peak_{name}"), locked_x / drive);
        out(&format!("mu_x_locked_over_peak_mu_y_{name}"), locked_x / pk);
        // The locked tyre's side force against the free rolling one's, 1-40° of slip angle.
        let worst = lat
            .iter()
            .filter(|(a, _)| *a >= 1.0)
            .step_by(4)
            .map(|&(a, m)| t.locked(fz, a).1 / m)
            .fold(0.0f32, f32::max);
        out(&format!("locked_mu_y_over_free_max_{name}"), worst);
        out(&format!("locked_mu_y_a35_over_peak_{name}"), t.locked(fz, 35.0).1 / pk);
        let (l20, l30) = (t.locked(fz, 20.0).1, t.locked(fz, 30.0).1);
        out(&format!("locked_mu_y_a20_{name}"), l20);
        out(&format!("locked_mu_y_a30_{name}"), l30);
        // The mean over 20° and 30° of the locked side force over the free rolling one's.
        let free = |deg: f32| lat.iter().find(|(a, _)| *a == deg).map_or(f32::NAN, |x| x.1);
        out(&format!("locked_mu_y_over_free_a20_30_{name}"), (l20 / free(20.0) + l30 / free(30.0)) / 2.0);
    }
}
