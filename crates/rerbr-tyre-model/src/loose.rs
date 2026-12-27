//! Loose surfaces, loose-v1 (ours): the brush's patch ([`brush::patch`]) on soil (gravel and snow), with
//! a flat friction and a ploughing berm in place of the hard surface's friction against sliding speed. The
//! physical car's wheel takes it on soil (`crate::wheel::Tyre`'s loose tyre, [`physical`]).
//!
//! - Level: the tyre's grip on the ground ([`Grip`], from its table) at its reference load, over the load by the
//!   free rolling peaks' own curve ([`Levels`]). With a flat friction the brush's peak is μ Fz exactly, so no solve is needed.
//! - Shape below the level, gravel: Janosi-Hanamoto's shear law of soil (τ = τ_max (1 - exp(-j/K)); Wong, Theory of
//!   Ground Vehicles, not read: secondary via Senatore & Sandu, J. Terramech. 48, 2011) with the shear displacement
//!   taken as the theoretical slip times a fixed length: μ Fz (1 - exp(-u)) along the slip, u the slip over
//!   tan [`GRAVEL_ALPHA0_DEG`] ([`shear`]). Coutermarsh & Shoop (SAE 2010-01-0374, CRREL CIV, LT235/75R15, 241 kPa,
//!   6.7 kN, 1-1.5 m/s, Fig. 15, fig ±0.004): pea stone over its maximum 0.33/0.55/0.80/0.91 at 2.5/5/10/15°, still
//!   rising to 38°, fits it with α0 6.28° (rms 0.0012; the brush's cubic 0.0165, the law integrated over a uniform
//!   patch 0.0098); wet gravel fits 9.7° (0.23/0.40/0.65/0.79). That is NGP's deeper gravel (25-30 mm); a shallower
//!   loose layer builds force faster, dry α0 3.4° at 9 mm and 4.8° at 17.5 mm ([`GRAVEL_DEPTH_ALPHA0_DEG`]), and
//!   NGP's WaterFactor scales it by up to 9.7 / 6.3, linear (ours; [`gravel_alpha0_deg`]). No peak, no fall; the
//!   level is approached (0.995 at 30°, 0.973 wet). At stage speed the one curve, Croft-White's WRC telemetry on wet
//!   loose gravel (PhD, Cranfield 2006, Figs 4.32-4.33, digitised: fig ±0.05, inferred), saturates by 9-22° (90 %) and
//!   does not fall to 32° (0.96-1.06 of the 10-24° maximum; his tarmac curves fall to 0.71-0.83 by the same method, the
//!   bench data's 0.73-0.90), so the law takes no speed. The slope at the calibration load follows
//!   the level, μ Fz / tan α0 (6.0 per rad at 6.7 kN against NGP's 6.6), not NGP's stiffness; away from it the physical car's
//!   shear scales take the brush's load laws (Cy ∝ Fz^[`M_CY`], Cx ∝ Fz^[`M_CX`]; [`physical`]), so the slope's
//!   load exponent is the brush's (0.6 lateral, a loose-limestone tyre's measured ~0.65) and not the level's
//!   ~0.87, which made a front-heavy car understeer too little and a rear-heavy one too much (0.1.11 pad,
//!   gravel). The longitudinal side
//!   takes the same law with the brush's Cx/Cy ([`KX_OVER_KY`]) at the axes' levels, so the braking force keeps
//!   rising past NGP's peak slip (peak κ 0.58 on the 0-0.8 grid). Only NGP's gravel materials (surface class
//!   [`GRAVEL_CLASS`], `Gravel_*`), by their share in the wheel's material blend ([`class_share`]).
//! - Shape, snow and the other soils: the brush's patch with a flat friction: the brush's peak is the level times Fz
//!   exactly. Packed snow rises faster (Coutermarsh Fig. 8: 90 % by 7-9°; α0 3.6° at a slope NGP's level doubles) and
//!   the brush at NGP's slope gives it (α90 9°). The cornering slope stays NGP's (about twice that road tyre's 3-5 per
//!   rad): the stiffness is solved for it under the flat friction (the catalogue's loose calibration).
//! - Snow along the wheel builds its force in two stages ([`SNOW_HELD_LEVEL`]): the tread on the snow, and the snow
//!   held in the tread shearing on the road's, softer. Two patches side by side, each with its share of the load, so
//!   the side force alone stays the one patch's.
//! - Longitudinal: past the free rolling peak the braking force goes on to the locked wheel's ([`Grip::locked`]). On gravel
//!   it rises: the material builds up ahead of a locked tyre (a berm) and stops it harder than rolling (NHTSA DOT HS 808 875 /
//!   SAE 1999-01-1287, 9 cars, 56 km/h, 5 cm crushed limestone: locked over ABS decel 1.25 laden, 1.30 light, per car
//!   1.12-1.42; Macnabb ESV 98 1.21-1.59; Coutermarsh: locked fronts on pea stone Fx/Fz 0.85 against a free rolling
//!   lateral peak 0.54-0.57 and a traction coefficient 0.58-0.68). The berm grows with the braking slip
//!   ([`braking_slip`]) from [`BERM_FROM`] (or the patch's full slide, if later) to lock, a smoothstep; between the
//!   full slide and there the force stays at the peak. No intermediate points are published; NHTSA's mechanism is the
//!   locked tyre's berm, and a berm that grows from the full slide holds the wheels off lock at the Fiesta's full-pedal
//!   brake torque (note, "Loose surfaces: loose-v1"). Driving
//!   slip builds no berm here: the data are braked, and the motion resistance of a spinning tyre's sinkage is not.
//! - Snow: no berm.
//!   Ichihara & Mizoguchi (HRB SR 115, 1969-70, Fig. 3, fig ±0.02): studded snow tyres on normal compacted snow at 20
//!   km/h hold 0.36-0.42 at 15-20 % slip, peak 0.42-0.445 at 40-60 % and lock at 0.40-0.43: locked over the 15-20 %
//!   slip 1.02-1.08, over the peak 0.95-0.97 ("small" differences, their text); snow tyres 0.74-0.95 of the 20 % value.
//!   NHTSA's berm is graded gravel; compacted snow shears off rather than heaping. A rally tyre on snow is studded.
//! - Combined: the berm acts against the sliding velocity, with the friction (Svendenius's collinear slide), so a
//!   locked tyre's side force is its locked level times sin α, linear in the slip angle and below free rolling at every angle
//!   (Coutermarsh, Fig. 16, fig ±0.02: 0.72 sin α against a free rolling 0.55, 1.31 sin α of it; here 1.3 sin α).
//!
//! Ours: the smoothstep and its start at a braking slip of 0.8, no berm when driving, and the berm independent of speed
//! (no speed trend in the locked-wheel data, 40-80 km/h).

use crate::brush::{self, Calibration, EvalInput, EvalOutput, KX_OVER_KY, M_CX, M_CY, V_MIN};
use crate::grip::Grip;
use crate::wheel::Surface;

/// What shapes the force on soil: gravel's and snow's shares of the patch's soil (the other soils take the plain patch) and
/// the loose layer's depth (m).
#[derive(Clone, Copy, Debug, Default)]
pub struct Soil {
    pub gravel: f64,
    pub snow: f64,
    pub depth: f64,
}

impl Soil {
    /// The soil under a wheel: its share of a blend with hard ground alone, at its own depth there.
    pub fn under(s: &Surface) -> Soil {
        let depth = s.layer_depth();
        match s.hard {
            [true, false] => Soil::new([s.class[1]; 2], 0.0, depth),
            [false, true] => Soil::new([s.class[0]; 2], 0.0, depth),
            _ => Soil::new(s.class, s.blend, depth),
        }
    }

    /// The soil of a hit's two material classes, the second weighted `blend`, `depth` m deep.
    pub fn new(classes: [u32; 2], blend: f32, depth: f64) -> Soil {
        let share = |class| class_share(classes, blend, class);
        Soil { gravel: share(GRAVEL_CLASS), snow: share(SNOW_CLASS), depth }
    }
}

/// The braking slip the berm starts to grow from (ours: near lock, where the tread stops rolling over the material).
pub const BERM_FROM: f64 = 0.8;

/// The free rolling peak friction at each load over the reference load's: lateral and longitudinal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Levels {
    /// The loads, N, rising.
    pub load: Vec<f64>,
    pub lateral: Vec<f64>,
    pub longitudinal: Vec<f64>,
}

impl Levels {
    /// The lateral and longitudinal peak friction at `fz`: linear between the loads, the ends held.
    pub fn at(&self, fz: f64) -> (f64, f64) {
        let (l, y, x) = (&self.load, &self.lateral, &self.longitudinal);
        let n = l.len();
        if n == 0 {
            return (0.0, 0.0);
        }
        if fz <= l[0] {
            return (y[0], x[0]);
        }
        if fz >= l[n - 1] {
            return (y[n - 1], x[n - 1]);
        }
        let k = (0..n - 1).find(|&k| fz <= l[k + 1]).unwrap_or(n - 2);
        let f = (fz - l[k]) / (l[k + 1] - l[k]);
        (y[k] + (y[k + 1] - y[k]) * f, x[k] + (x[k + 1] - x[k]) * f)
    }
}

/// One wheel's loose-surface tyre: the brush's stiffness and factors (its friction levels unused) and the load's.
#[derive(Clone, Debug)]
pub struct Loose {
    pub cal: Calibration,
    pub levels: Levels,
}

/// The braking slip, 0 to 1: the share of the contact point's longitudinal speed the patch slides along it (1 locked
/// or turning backwards), 0 when the slip drives. The speed is floored at [`V_MIN`], so it fades to 0 at standstill.
pub fn braking_slip(vsx: f64, vx: f64) -> f64 {
    if vsx * vx > 0.0 {
        (vsx.abs() / vx.abs().max(V_MIN)).min(1.0)
    } else {
        0.0
    }
}

/// The driving slip, 0 to 1: the share of the rolling speed `vr` (floored, [`brush::slip_velocities`]) the patch
/// slides back along it (1 spinning at standstill), 0 when the slip brakes.
pub fn driving_slip(vsx: f64, vx: f64, vr: f64) -> f64 {
    if vsx * vx < 0.0 || (vx == 0.0 && vsx != 0.0) {
        (vsx.abs() / vr).min(1.0)
    } else {
        0.0
    }
}

/// Gravel's shear law reaches 1 - 1/e of the friction at this slip angle on dry deep gravel, degrees ([`shear`]):
/// Coutermarsh & Shoop's pea stone (Fig. 15; 0.64 cm stone on recycled asphalt, the loose depth under the test not
/// stated, hard turns built it up to 10 cm, TR-10-11 p. 18) fitted: 6.28° (rms 0.0012 μ/max over 1-38°), rounded.
/// NGP's deeper gravel (25-30 mm) takes it ([`GRAVEL_DEPTH_ALPHA0_DEG`]).
pub const GRAVEL_ALPHA0_DEG: f64 = 6.3;
/// The same on wet gravel (NGP's WaterFactor 1): Coutermarsh & Shoop's wet gravel (Fig. 15) fitted: 9.7° (rms 0.0015).
/// Its ratio to [`GRAVEL_ALPHA0_DEG`] scales every depth's dry α0.
pub const GRAVEL_WET_ALPHA0_DEG: f64 = 9.7;
/// Dry gravel's α0, degrees, at NGP's loose layer depths, m (`SoilThickness`; shallow 9-15, deep 17.5-22.5, deeper
/// 25-30 mm): linear between, the ends held. A thin layer on a packed base builds force faster than a deep one (ours,
/// the size; the direction: the initial slope rises with the soil's strength, Gee-Clough & Sommer 1981 via El-Razaz
/// 1988; gravel's exponential rate 2.7 times a ploughed field's, Metz 1993; a firm gravel lot over asphalt at α90
/// 2.6-3.3°, Hindiyeh 2013). The anchors are fitted to the α90 at 4 kN, 15 m/s, dry (`force_sweep` on RSF 345's
/// gravel probe): 9 mm 8° (between the firm lot and Croft-White's WRC on a stage road, ~12°), 17.5 mm 11° (that
/// road), 25 mm 14.25° (pea stone).
pub const GRAVEL_DEPTH_ALPHA0_DEG: [(f64, f64); 3] = [(0.009, 3.4), (0.0175, 4.8), (0.025, GRAVEL_ALPHA0_DEG)];

/// Gravel's α0, degrees ([`shear`]), at the loose layer's `depth` (m, NGP's blended `SoilThickness`,
/// [`GRAVEL_DEPTH_ALPHA0_DEG`]) and the surface's `wetness` (NGP's WaterFactor, 0 dry, 0.25 damp, 1 wet): the depth's
/// dry α0 times 1 to [`GRAVEL_WET_ALPHA0_DEG`] / [`GRAVEL_ALPHA0_DEG`], linear in the wetness (ours: the damp point is
/// unmeasured).
pub fn gravel_alpha0_deg(depth: f64, wetness: f64) -> f64 {
    let a = &GRAVEL_DEPTH_ALPHA0_DEG;
    let dry = match a.iter().position(|&(d, _)| depth < d) {
        Some(0) => a[0].1,
        Some(k) => a[k - 1].1 + (a[k].1 - a[k - 1].1) * (depth - a[k - 1].0) / (a[k].0 - a[k - 1].0),
        None => a[a.len() - 1].1,
    };
    dry * (1.0 + (GRAVEL_WET_ALPHA0_DEG / GRAVEL_ALPHA0_DEG - 1.0) * wetness.clamp(0.0, 1.0))
}

/// The share of snow's level the snow held in the tread carries. Along the wheel snow builds its force in two stages,
/// the tread on the snow and the held snow shearing on the road's, softer: VTI's trailer (BV12) on hard packed snow at
/// 30 km/h, a Nordic winter tyre's braking fitted as two brushes (Baliga & Hiregoudar, Chalmers MSc 2018:16, Tables
/// 5.1-5.2: friction 0.3105 + 0.2103, stiffness over the load 9.28 + 1.46; a European one 0.3095 + 0.185, 12.61 +
/// 1.29). Measured there (Figs 6.2-6.3, fig ±0.01): 0.80 of the peak at 10 % slip, 0.95 at 20 %, the peak at 40-50 %;
/// the same trailer elsewhere 0.84 / 0.97 of the 30 % value (Albinsson et al., AVEC'16, Fig. 7) and peaks at 28-31 %
/// (Hjort et al., AVEC'24, Fig. 2b); a driven tyre at 8 km/h 0.81-0.86 of its maximum at 12 % (Shoop, CRREL 93-9,
/// Table 3). The one patch held 0.99 at 10 % and peaked at 13 % (4 kN, 15 m/s); the two 0.85 and 29 %. The i20 Coupe
/// WRC 2020 on RSF 531's material (117), its wheels 5 / 11 / 16 / 26 / 47 % under it near 115 km/h, brakes at 0.48 /
/// 0.67 / 0.73 / 0.80 / 0.80 g (the one patch 0.51 / 0.77 / 0.80 / 0.80 / 0.80), where the Arctic's crews of 2021
/// read 0.53 / 0.61 / 0.68 / 0.74 / 0.80 / 0.82 over 3-6 / 6-10 / 10-15 / 15-22 / 22-32 / 32-50 %. Sideways one stage:
/// the same thesis fits two there as well (8.20 + 0.97), and its measured curve (Figs 6.5-6.6: 90 % of the value at
/// 11° by 6°) is the one patch's at NGP's slope (90 % by 7.5°, the peak at 12°). Ours: the Nordic tyre's shares on a
/// studded rally tyre (road studs read as studless on snow there, Hjort), the same driving as braking.
pub const SNOW_HELD_LEVEL: f64 = 0.40;
/// The held snow's share of the longitudinal slip stiffness: the Nordic tyre's 1.46 of 10.74 ([`SNOW_HELD_LEVEL`]).
pub const SNOW_HELD_STIFFNESS: f64 = 0.14;

/// NGP's surface class of its gravel materials (`Gravel_*`, ids 1-51; snow is 3, grass 5, rock 4, rough 0).
pub const GRAVEL_CLASS: u32 = 1;
/// NGP's surface class of its snow materials (SnowOnGravel/SnowOnIce 101-103, 117-119, snowwalls).
pub const SNOW_CLASS: u32 = 3;

/// NGP's surface class of its ice (material 116, hard); its soil materials of the class are grass.
pub const ICE_CLASS: u32 = 5;

/// The share of surface class `class` in the wheel's blend of two materials of `classes`, the second weighted `blend`.
pub fn class_share(classes: [u32; 2], blend: f32, class: u32) -> f64 {
    let is = |c: u32| if c == class { 1.0 } else { 0.0 };
    let z = f64::from(blend).clamp(0.0, 1.0);
    is(classes[0]) * (1.0 - z) + is(classes[1]) * z
}

/// The secant slip stiffness, N per unit slip, of gravel's shear law (Janosi-Hanamoto's form): the force μ Fz (1 -
/// exp(-u)) along the theoretical slip `s`, u = |(sx/s0x, sy/s0y)| with `s0x`, `s0y` the axes' shear displacement
/// scales at this load ([`physical`]: tan [`gravel_alpha0_deg`], scaled to the brush's load laws
/// from the calibration load); `mu` the friction along `s`. Both axes take it as their secant (-F_i/s_i).
fn shear_at_scales(fz: f64, mu: f64, sx: f64, sy: f64, s0x: f64, s0y: f64) -> f64 {
    let s_abs = libm::hypot(sx, sy);
    if s_abs <= 0.0 {
        return 0.0;
    }
    mu * fz * -libm::expm1(-libm::hypot(sx / s0x, sy / s0y)) / s_abs
}

/// The steady loose-surface tyre (see the module): the brush's patch at the ground's `grip`, plus the berm.
/// The soil's gravel share takes gravel's shear law at the loose layer's depth; the rest takes the brush's.
/// `mu` is the directional friction including the berm (the force's limit).
pub(crate) fn physical(x: &EvalInput, c: &Loose, soil: &Soil, grip: &Grip) -> EvalOutput {
    let &Soil { gravel, snow, depth } = soil;
    let (vsx, vsy, vr) = brush::slip_velocities(x);
    let (sx, sy) = (vsx / vr, vsy / vr);
    let cal = &c.cal;
    let cy = brush::stiffness_at(x.fz, x.bulk_temp, x.tread_remaining, x.pressure_factor, cal.cy0, M_CY, cal);
    let cx = brush::stiffness_at(x.fz, x.bulk_temp, x.tread_remaining, x.pressure_factor, cal.cx0, M_CX, cal);
    let (ly, lx) = c.levels.at(x.fz);
    let temp_grip = x.temp_grip / cal.temp_grip_cal;
    let along = if driving_slip(vsx, x.vx, vr) > 0.0 { grip.brake * grip.drive } else { grip.brake };
    let (mu_y, mu_x) = (ly * temp_grip * grip.side, lx * temp_grip * along);
    let mut out = brush::patch(x.fz, x.half_length, cx, cy, mu_x, mu_y, sx, sy);
    if snow > 0.0 && gravel < 1.0 {
        // Snow's two stages along the wheel: two patches side by side, the tread's and the held snow's, each with its
        // share of the load, so of the level and of the cornering stiffness (the side force alone is the one patch's).
        // By snow's share of the soil gravel's shear law leaves, which takes its own share below.
        let part = |w: f64, k: f64| brush::patch(w * x.fz, x.half_length, k * cx, w * cy, mu_x, mu_y, sx, sy);
        let tread = part(1.0 - SNOW_HELD_LEVEL, 1.0 - SNOW_HELD_STIFFNESS);
        let held = part(SNOW_HELD_LEVEL, SNOW_HELD_STIFFNESS);
        let w = (snow / (1.0 - gravel)).min(1.0);
        out.kx += (tread.kx + held.kx - out.kx) * w;
        out.ky += (tread.ky + held.ky - out.ky) * w;
        out.mz += (tread.mz + held.mz - out.mz) * w;
        // The phase (NGP's slip phase: its tyre noise and its wear past the peak) is the later part's: the force
        // reaches its level when the held snow slides too.
        out.psi += (tread.psi.min(held.psi) - out.psi) * w;
        out.fx = -out.kx * sx;
        out.fy = -out.ky * sy;
        out.trail = if out.fy != 0.0 { -out.mz / out.fy } else { 0.0 };
    }
    if gravel > 0.0 {
        let alpha = gravel_alpha0_deg(depth, x.wetness);
        // Both scales take the lateral level ratio. The longitudinal scale already carries
        // mu_x / mu_y. This leaves the small-slip slopes proportional to Fz^M_CY and Fz^M_CX.
        let k = {
            let (ly0, _) = c.levels.at(cal.fz0);
            let scaled = |m: f64| -> f64 {
                if x.fz > 0.0 && cal.fz0 > 0.0 && ly > 0.0 && ly0 > 0.0 {
                    (ly / ly0) * libm::pow(x.fz / cal.fz0, 1.0 - m)
                } else {
                    1.0
                }
            };
            let s0 = libm::tan(alpha.to_radians());
            let s0y = s0 * scaled(M_CY);
            let s0x = s0 * (mu_x / (KX_OVER_KY * mu_y)) * scaled(M_CX);
            shear_at_scales(x.fz, out.mu, sx, sy, s0x, s0y)
        };
        out.kx += (k - out.kx) * gravel;
        out.ky += (k - out.ky) * gravel;
        out.fx = -out.kx * sx;
        out.fy = -out.ky * sy;
        out.trail = if out.fy != 0.0 { -out.mz / out.fy } else { 0.0 };
    }
    // The berm: from BERM_FROM, or the braking slip of the longitudinal full slide (|sx| = 3 mu_x Fz / Cx) if later, to
    // lock.
    let s_abs = libm::hypot(sx, sy);
    let full = 3.0 * mu_x * x.fz / cx;
    let start = (full / (1.0 + full)).max(BERM_FROM);
    let b = braking_slip(vsx, x.vx);
    let t = if start < 1.0 { ((b - start) / (1.0 - start)).clamp(0.0, 1.0) } else { 0.0 };
    let berm = (grip.locked - 1.0) * t * t * (3.0 - 2.0 * t);
    if berm != 0.0 && s_abs > 0.0 {
        let per_s = berm * out.mu * x.fz / s_abs;
        out.kx += per_s;
        out.ky += per_s;
        out.fx = -out.kx * sx;
        out.fy = -out.ky * sy;
        out.mu *= 1.0 + berm;
        out.trail = if out.fy != 0.0 { -out.mz / out.fy } else { 0.0 };
    }
    out
}

/// The input at the calibration point: load `cal.fz0`, speed `v`, slip angle `alpha` (rad), free rolling, unit radius,
/// the stiffness factors at 1 and a unit surface.
#[cfg(test)]
fn cal_input(cal: &Calibration, v: f64, alpha: f64) -> EvalInput {
    EvalInput {
        fz: cal.fz0,
        half_length: 0.07,
        vx: -v * libm::cos(alpha),
        vy: v * libm::sin(alpha),
        spin: v * libm::cos(alpha),
        radius: 1.0,
        bulk_temp: cal.t_cal,
        tread_remaining: cal.d_cal,
        groove_remaining: 1.0,
        pressure: 0.0,
        pressure_factor: cal.pf_cal,
        wetness: cal.w_cal,
        water_depth: None,
        hydroplaning: false,
        temp_grip: cal.temp_grip_cal,
        surf_static: cal.surf_s_cal,
        surf_kinetic: cal.surf_k_cal,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A layer of `depth` m with these shares of gravel and snow, the rest neither.
    pub(crate) fn soil(gravel: f64, snow: f64, depth: f64) -> Soil {
        Soil { gravel, snow, depth }
    }

    /// A ground of friction 1 both ways, where a locked wheel heaps up a twentieth more.
    const GROUND: Grip = Grip { side: 1.0, brake: 1.0, drive: 1.0, locked: 1.05 };

    /// A loose tyre with round numbers (not NGP's): peaks 0.9 / 0.85 at 2 kN, 0.85 / 0.84 at 4 kN, 0.8 / 0.83 at 6 kN,
    /// cornering stiffness 9 per rad of load at 4 kN.
    pub(crate) fn loose() -> Loose {
        let cal = Calibration {
            fz0: 4000.0,
            cy0: 36000.0,
            cx0: KX_OVER_KY * 36000.0,
            mu_ys: 1.0,
            mu_yk: 0.5,
            mu_xs: 1.0,
            mu_xk: 0.5,
            slide_slip: 0.2,
            t_cal: 350.0,
            d_cal: 1.0,
            pf_cal: 1.0,
            w_cal: 0.0,
            surf_s_cal: 1.0,
            surf_k_cal: 1.0,
            temp_grip_cal: 1.0,
            thin_film_loss: brush::THIN_FILM_LOSS,
        };
        let levels = Levels {
            load: vec![2000.0, 4000.0, 6000.0],
            lateral: vec![0.9, 0.85, 0.8],
            longitudinal: vec![0.85, 0.84, 0.83],
        };
        Loose { cal, levels }
    }

    /// At load `fz`, speed `v`, slip angle `alpha` (deg) and slip ratio `kappa` (-1 locked), on a surface of grip
    /// `grip`, under the brush's law.
    fn at(c: &Loose, fz: f64, v: f64, alpha: f64, kappa: f64, grip: f64) -> EvalOutput {
        on(c, fz, v, alpha, kappa, grip, 0.0)
    }

    /// The loose layer's depth of NGP's deeper gravel, m: pea stone's α0 ([`GRAVEL_ALPHA0_DEG`]).
    const DEEP: f64 = 0.025;

    /// As [`at`], with a share `gravel` of gravel's shear law on deeper gravel.
    fn on(c: &Loose, fz: f64, v: f64, alpha: f64, kappa: f64, grip: f64, gravel: f64) -> EvalOutput {
        let a = alpha.to_radians();
        let vx = -v * a.cos();
        let x = EvalInput {
            fz,
            vx,
            vy: v * a.sin(),
            spin: (1.0 + kappa) * -vx / 0.3,
            radius: 0.3,
            ..cal_input(&c.cal, v, a)
        };
        physical(&x, c, &soil(gravel, 0.0, DEEP), &GROUND.times(grip))
    }

    #[test]
    fn the_free_rolling_peaks_are_the_levels_times_the_grip_at_each_load() {
        let c = loose();
        for (fz, grip) in [(2000.0, 0.9), (3000.0, 0.9), (4000.0, 0.9), (6000.0, 0.7), (7000.0, 1.0)] {
            let (ly, lx) = c.levels.at(fz);
            let lat = (0..=400).map(|k| at(&c, fz, 15.0, f64::from(k) * 0.1, 0.0, grip).fy.abs()).fold(0.0, f64::max);
            let lon = (0..=100).map(|k| at(&c, fz, 15.0, 0.0, f64::from(k) * 0.01, grip).fx.abs()).fold(0.0, f64::max);
            assert!((lat / (ly * grip * fz) - 1.0).abs() < 1e-6, "{fz} {lat}");
            assert!((lon / (lx * grip * fz) - 1.0).abs() < 1e-6, "{fz} {lon}");
        }
        assert_eq!(c.levels.at(3000.0), (0.875, 0.845));
    }

    #[test]
    fn the_side_force_saturates_without_falling() {
        let c = loose();
        let fy = |a: f64| at(&c, 4000.0, 15.0, a, 0.0, 1.0).fy.abs();
        let peak = 0.85 * 4000.0;
        let mut last = 0.0;
        for k in 0..=400 {
            let f = fy(f64::from(k) * 0.1);
            assert!(f >= last - 1e-9, "{k}");
            last = f;
        }
        assert!((fy(40.0) / peak - 1.0).abs() < 1e-9);
        // Normalised by the peak at 2.5/5/10/15°, at a stiffness of 9 per rad (NGP's gravel tyre's); Coutermarsh's
        // softer road tyre (3-5 per rad) has pea stone 0.56/0.81 of its peak at 5/10°.
        let shape: Vec<f64> = [2.5, 5.0, 10.0, 15.0].iter().map(|&a| fy(a) / peak).collect();
        assert!(shape[0] > 0.35 && shape[0] < 0.5 && shape[2] > 0.85 && shape[3] > 0.95, "{shape:?}");
    }

    #[test]
    fn gravel_rises_by_the_shear_law_to_the_level() {
        let c = loose();
        let peak = 0.85 * 4000.0;
        let fy = |a: f64| on(&c, 4000.0, 15.0, a, 0.0, 1.0, 1.0).fy.abs() / peak;
        // Coutermarsh & Shoop's pea stone over its maximum at 2.5/5/10/15° (Fig. 15): 0.33/0.55/0.80/0.91.
        for (a, pea) in [(2.5, 0.33), (5.0, 0.55), (10.0, 0.80), (15.0, 0.91)] {
            let law = -libm::expm1(-libm::tan(f64::to_radians(a)) / libm::tan(GRAVEL_ALPHA0_DEG.to_radians()));
            assert!((fy(a) - law).abs() < 1e-9 && (fy(a) - pea).abs() < 0.01, "{a}: {}", fy(a));
        }
        let mut last = 0.0;
        for k in 0..=400 {
            let f = fy(f64::from(k) * 0.1);
            assert!(f > last || k == 0, "{k}");
            last = f;
        }
        assert!(last > 0.999 && last < 1.0, "{last}");
        // The longitudinal side takes the same law at its own level; half a share is between the laws.
        let fx = |k: f64, g: f64| on(&c, 4000.0, 15.0, 0.0, k, 1.0, g).fx.abs();
        let level_x = 0.84;
        let s0x = libm::tan(GRAVEL_ALPHA0_DEG.to_radians()) * level_x / (KX_OVER_KY * 0.85);
        let law = -libm::expm1(-(0.5 / 1.5) / s0x) * level_x * 4000.0;
        assert!((fx(0.5, 1.0) - law).abs() < 1e-5, "{} {law}", fx(0.5, 1.0));
        assert!(fx(0.05, 0.5) > fx(0.05, 1.0) && fx(0.05, 0.5) < fx(0.05, 0.0));
        assert_eq!(class_share([GRAVEL_CLASS, SNOW_CLASS], 0.25, GRAVEL_CLASS), 0.75);
        assert_eq!(class_share([SNOW_CLASS, SNOW_CLASS], 0.5, GRAVEL_CLASS), 0.0);
        assert_eq!(class_share([GRAVEL_CLASS, SNOW_CLASS], 0.25, SNOW_CLASS), 0.25);
    }

    #[test]
    fn wet_gravel_rises_slower_by_the_water_factor() {
        let c = loose();
        let peak = 0.85 * 4000.0;
        let fy = |a: f64, w: f64| {
            let r = a.to_radians();
            let x = EvalInput {
                vy: 15.0 * r.sin(),
                vx: -15.0 * r.cos(),
                spin: 15.0 * r.cos() / 0.3,
                radius: 0.3,
                wetness: w,
                ..cal_input(&c.cal, 15.0, r)
            };
            physical(&x, &c, &soil(1.0, 0.0, DEEP), &GROUND).fy.abs() / peak
        };
        // Coutermarsh & Shoop's wet gravel over its maximum at 2.5/5/10/15° (Fig. 15): 0.23/0.40/0.65/0.79.
        for (a, wet) in [(2.5, 0.23), (5.0, 0.40), (10.0, 0.65), (15.0, 0.79)] {
            assert!((fy(a, 1.0) - wet).abs() < 0.01, "{a}: {}", fy(a, 1.0));
        }
        assert_eq!(fy(10.0, 0.0), on(&c, 4000.0, 15.0, 10.0, 0.0, 1.0, 1.0).fy.abs() / peak);
        assert!(fy(10.0, 0.25) < fy(10.0, 0.0) && fy(10.0, 0.25) > fy(10.0, 1.0));
        assert!((gravel_alpha0_deg(DEEP, 0.25) - (6.3 + 3.4 * 0.25)).abs() < 1e-12);
        assert!((gravel_alpha0_deg(0.03, 2.0) - GRAVEL_WET_ALPHA0_DEG).abs() < 1e-12);
    }

    #[test]
    fn a_shallow_layer_builds_force_faster() {
        // The law alone, α90 = atan(ln 10 tan α0): 7.8° at 9 mm (8° in the patch with its carcass), 11° at 17.5 mm,
        // 14.25° from 25 mm, dry.
        let alpha90 = |depth: f64| (std::f64::consts::LN_10 * gravel_alpha0_deg(depth, 0.0).to_radians().tan()).atan();
        for (depth, target) in [(0.0, 7.8), (0.009, 7.8), (0.0175, 11.0), (0.025, 14.25), (0.03, 14.25)] {
            assert!((alpha90(depth).to_degrees() - target).abs() < 0.1, "{depth}: {}", alpha90(depth).to_degrees());
        }
        // Linear between the anchors: Coarse Shallow (15 mm) and Coarse Deep (22.5 mm).
        assert!((gravel_alpha0_deg(0.015, 0.0) - (3.4 + 1.4 * 6.0 / 8.5)).abs() < 1e-12);
        assert!((gravel_alpha0_deg(0.0225, 0.0) - (4.8 + 1.5 * 5.0 / 7.5)).abs() < 1e-12);
        // The wet ratio on top of each depth's dry α0.
        for depth in [0.009, 0.0175, 0.025] {
            let r = gravel_alpha0_deg(depth, 1.0) / gravel_alpha0_deg(depth, 0.0);
            assert!((r - GRAVEL_WET_ALPHA0_DEG / GRAVEL_ALPHA0_DEG).abs() < 1e-12);
        }
        // In the patch: the shallow layer's force at 5° is above the deep one's, both reach the level.
        let c = loose();
        let x = |a: f64| {
            let r = f64::to_radians(a);
            EvalInput {
                vy: 15.0 * r.sin(),
                vx: -15.0 * r.cos(),
                spin: 15.0 * r.cos() / 0.3,
                radius: 0.3,
                ..cal_input(&c.cal, 15.0, r)
            }
        };
        let fy = |a: f64, depth: f64| physical(&x(a), &c, &soil(1.0, 0.0, depth), &GROUND).fy.abs() / (0.85 * 4000.0);
        assert!(fy(5.0, 0.009) > fy(5.0, 0.0175) && fy(5.0, 0.0175) > fy(5.0, DEEP));
        assert!(fy(40.0, 0.009) > 0.999 && fy(40.0, DEEP) > 0.999);
    }

    /// The physical car's gravel shear scales ([`physical`]) put the small-slip slopes on the brush load laws
    /// (lateral exponent [`M_CY`]), where the NGP hook's fixed scales ([`eval`]) leave them on the level's exponent:
    /// At 6 kN against 2 kN the slope rises by 3^0.6 (Fz^M_CY), not by the levels' ratio.
    /// The exponents' evidence is `notes/tyre-evidence.md` (Krueger 2007's measured slopes on loose limestone, about
    /// 0.65; the scorecard row `gravel-calpha-load-exponent`).
    #[test]
    fn physical_gravel_slopes_follow_the_load_laws() {
        let c = loose();
        let input = |fz: f64, deg: f64| {
            let r = deg.to_radians();
            EvalInput {
                fz,
                vx: -15.0 * r.cos(),
                vy: 15.0 * r.sin(),
                spin: 15.0 * r.cos() / 0.3,
                radius: 0.3,
                ..cal_input(&c.cal, 15.0, r)
            }
        };
        // The small-slip secant at 0.5 deg (deep gravel: u under 0.1, within 5% of the initial slope) follows
        // the brush load law, Fz^M_CY between loads.
        let slope = |fz: f64| {
            let x = input(fz, 0.5);
            physical(&x, &c, &soil(1.0, 0.0, DEEP), &GROUND).fy.abs() / 0.5f64.to_radians()
        };
        let ratio = slope(6000.0) / slope(2000.0);
        let want = libm::pow(3.0, M_CY);
        assert!((ratio / want - 1.0).abs() < 0.06, "{ratio} want {want}");
    }

    #[test]
    fn the_braking_force_rises_past_the_peak_to_the_berm_at_lock() {
        let c = loose();
        for v in [5.0, 15.0, 25.0] {
            let fx = |kappa: f64| at(&c, 4000.0, v, 0.0, kappa, 0.9).fx;
            let peak = 0.84 * 0.9 * 4000.0;
            let mut last = 0.0;
            for k in 0..=1000 {
                let f = fx(-f64::from(k) * 0.001);
                assert!(f >= last - 1e-9, "{v} {k}: {f} after {last}");
                // Continuous: no step larger than the slope allows.
                assert!(f - last < 0.025 * peak, "{v} {k}");
                last = f;
            }
            assert!((fx(-1.0) / peak - GROUND.locked).abs() < 1e-9, "{v}");
            // Flat at the peak from the full slide to BERM_FROM.
            assert!((fx(-0.5) / peak - 1.0).abs() < 1e-9 && (fx(-BERM_FROM) / peak - 1.0).abs() < 1e-9, "{v}");
            // Driving: flat at the peak, no berm.
            assert!((fx(1.0) / -peak - 1.0).abs() < 1e-9, "{v}");
            assert!((fx(0.3) / -peak - 1.0).abs() < 1e-9, "{v}");
        }
    }

    #[test]
    fn snow_builds_its_force_along_the_wheel_in_two_stages_and_sideways_in_one() {
        let c = loose();
        let at = |kappa: f64, alpha: f64, snow: f64| {
            let free = cal_input(&c.cal, 15.0, alpha);
            physical(
                &EvalInput { spin: (1.0 - kappa) * free.spin, ..free },
                &c,
                &soil(0.0, snow, 0.0),
                &GROUND.times(0.8),
            )
        };
        // The slip stiffness at no slip is the one patch's; the force at 10 % of braking slip is not.
        assert!((at(1e-6, 0.0, 1.0).kx / at(1e-6, 0.0, 0.0).kx - 1.0).abs() < 1e-4);
        let rise = |snow: f64| at(0.1, 0.0, snow).fx / at(0.4, 0.0, snow).fx;
        assert!((0.80..0.88).contains(&rise(1.0)) && rise(0.0) > 0.9, "{} {}", rise(1.0), rise(0.0));
        // Sideways alone it is the one patch.
        let alpha = 4.0f64.to_radians();
        let (two, one) = (at(0.0, alpha, 1.0), at(0.0, alpha, 0.0));
        assert!((two.fy / one.fy - 1.0).abs() < 1e-12 && (two.mz / one.mz - 1.0).abs() < 1e-12);
        // The phase: the one patch's sideways; along the wheel the held snow's, past the peak only once it slides too.
        assert!((two.psi / one.psi - 1.0).abs() < 1e-12);
        let (one_patch, both) = (at(0.2, 0.0, 0.0).psi, at(0.2, 0.0, 1.0).psi);
        assert!(one_patch > 1.0 && both < 1.0 && at(0.6, 0.0, 1.0).psi > 1.0, "{one_patch} {both}");
    }

    #[test]
    fn the_force_driving_is_its_share_of_the_braking_level() {
        let c = loose();
        // Both slides whole (the held snow's patch too) and short of the berm: the force is the level along the wheel.
        let at = |spin_over_v: f64, snow: f64| {
            let free = cal_input(&c.cal, 15.0, 0.0);
            let x = EvalInput { spin: spin_over_v * free.spin, ..free };
            physical(&x, &c, &soil(0.0, snow, 0.0), &Grip { drive: 0.85, ..GROUND }).fx.abs()
        };
        for snow in [0.0, 1.0] {
            assert!((at(2.0, snow) / at(0.5, snow) - 0.85).abs() < 1e-9, "{snow}");
        }
    }

    #[test]
    fn a_locked_tyre_side_force_follows_the_sliding_velocity_below_free_rolling() {
        let c = loose();
        let peak = 0.85 * 4000.0;
        for (a, gravel) in [5.0, 10.0, 20.0, 35.0].into_iter().flat_map(|a| [(a, 0.0), (a, 1.0)]) {
            let locked = on(&c, 4000.0, 15.0, a, -1.0, 1.0, gravel);
            let free = on(&c, 4000.0, 15.0, a, 0.0, 1.0, gravel);
            assert!(locked.fy.abs() < free.fy.abs(), "{a}");
            // The locked level times sin(alpha), mu along the sliding velocity between the axes' peaks.
            let share = locked.fy.abs() / locked.fx.hypot(locked.fy);
            assert!((share - a.to_radians().sin()).abs() < 1e-9, "{a}");
            assert!((locked.fx.hypot(locked.fy) / (locked.mu * 4000.0) - 1.0).abs() < 1e-9, "{a}");
        }
        let ratio = at(&c, 4000.0, 15.0, 35.0, -1.0, 1.0).fy.abs() / peak;
        assert!((ratio - GROUND.locked * 35f64.to_radians().sin()).abs() < 0.01, "{ratio}");
    }

    #[test]
    fn it_fades_to_nothing_at_standstill() {
        let c = loose();
        // Locked, the berm fades out over the last V_MIN of speed; stopped, nothing.
        let locked = |v: f64| at(&c, 4000.0, v, 0.0, -1.0, 1.0).fx / (0.84 * 4000.0);
        assert!((locked(0.5) - GROUND.locked).abs() < 1e-9);
        assert!(locked(0.45) < GROUND.locked && locked(0.45) > 1.0);
        assert_eq!(locked(0.25), 1.0);
        assert!(locked(0.01) < 0.3 && locked(0.01) > 0.0);
        let stopped = at(&c, 4000.0, 0.0, 0.0, 0.0, 1.0);
        assert_eq!((stopped.fx, stopped.fy), (0.0, 0.0));
        assert_eq!(braking_slip(0.0, 0.0), 0.0);
        assert_eq!(braking_slip(-0.2, -0.1), 0.4);
        assert_eq!(braking_slip(0.2, -10.0), 0.0);
        assert_eq!(driving_slip(0.2, -10.0, 10.2), 0.2 / 10.2);
        assert_eq!(driving_slip(1.0, 0.0, 1.0), 1.0);
        assert_eq!(driving_slip(-0.2, -0.1, 0.5), 0.0);
    }

    #[test]
    fn gravel_slopes_follow_the_brush_load_laws_and_keep_the_peak_at_every_load() {
        let c = loose();
        // The initial slopes (the secant at a slip of 0.01 deg / kappa 0.0001, where the exponential is still
        // linear to 0.1 %): Cy follows Fz^M_CY and Cx Fz^M_CX from the calibration load, not the levels' exponent.
        let ky = |fz: f64| on(&c, fz, 15.0, 0.01, 0.0, 1.0, 1.0).ky;
        let kx = |fz: f64| on(&c, fz, 15.0, 0.0, 0.0001, 1.0, 1.0).kx;
        for (fz, y, x) in
            [(2000.0, 0.5f64.powf(M_CY), 0.5f64.powf(M_CX)), (8000.0, 2.0f64.powf(M_CY), 2.0f64.powf(M_CX))]
        {
            assert!((ky(fz) / ky(4000.0) / y - 1.0).abs() < 0.005, "Cy {fz}: {} want {y}", ky(fz) / ky(4000.0));
            assert!((kx(fz) / kx(4000.0) / x - 1.0).abs() < 0.005, "Cx {fz}: {} want {x}", kx(fz) / kx(4000.0));
        }
        // At the calibration load the slope is the depth law's own, unchanged.
        let mu_y = 0.85;
        let want = mu_y * 4000.0 / libm::tan(GRAVEL_ALPHA0_DEG.to_radians());
        assert!((ky(4000.0) / want - 1.0).abs() < 0.002, "{} want {want}", ky(4000.0));
        // The peak is the level at every load, whatever the scale.
        for fz in [2000.0, 4000.0, 8000.0] {
            let (ly, _) = c.levels.at(fz);
            let peak = ly * fz;
            let fy = on(&c, fz, 15.0, 40.0, 0.0, 1.0, 1.0).fy.abs();
            assert!((fy / peak - 1.0).abs() < 0.005, "{fz}: {fy} want {peak}");
        }
    }
}
