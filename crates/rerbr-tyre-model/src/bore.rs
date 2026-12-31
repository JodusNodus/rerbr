//! The contact patch's twist about the ground's normal (bore-v1, ours, experimental): the torque a tyre gives against
//! turning on the spot (the parking torque) and while rolling slowly (turn slip), which the brush, whose forces act at
//! one point, does not have. It takes the place of NGP's low-speed hold on hard surfaces (`ForceOutput::normal_torque`).
//!
//! Rill's bore torque (Vehicle Dynamics, lecture notes, Hochschule Regensburg 2009, §3.3.6 and §3.4.3; TMeasy): a ring
//! of the contact at the bore radius R_B = 2/3 R_P, R_P = (L/2 + B/2)/2 (eqs. 3.94, 3.98), tied to the rim by a torsional
//! spring c_φ and damper d_φ = d R_B² (eq. 3.179), twisted by the wheel's rotation about the normal ω_n and carried out
//! of the patch by rolling. With the brush's slip stiffness in place of TMeasy's initial slope (as the TMeasy 6 form
//! takes the force curve's own derivative, Bünte, Rill et al., IAVSD 2021, LNME 2022, eq. 2), the twist φ follows
//!
//!   (v d_φ + R_B² k) φ' = R_B² k ω_n - v c_φ φ,   T = -(c_φ φ + d_φ φ'),
//!
//! with v the rolling speed itself (the transport speed, as [`crate::brush::step_dynamic`] takes it: at standstill the
//! twist follows the wheel, φ' = ω_n, and holds). Steady while rolling, T = -R_B² k ω_n / v: the turn slip's moment
//! (Rill's eq. 3.108). Its relaxation length is R_B² k / c_φ + v d_φ / c_φ (eq. 3.181).
//!
//! Ours:
//! - c_φ from the measured relaxation length in place of Rill's c R_B² (which with the brush's carcass gives about
//!   1.35 kN·m/rad and 0.19 m, three times the measured length): R_B² C̄₀ over [`RELAXATION_OVER_HALF_LENGTH`] times
//!   the patch's half length, C̄₀ the mean of the brush's slip stiffnesses at zero slip. About 4.1 kN·m/rad at 4 kN,
//!   where the measured parking loop's slope is 3.5-4 kN·m/rad (P205/65R15 at 4.8 kN, Pacejka, Tire and Vehicle
//!   Dynamics, ch. 9, van der Jagt's data, as plotted by Prakash et al., arXiv 2303.03018, Fig. 6).
//! - k the mean of the brush's secant slip stiffnesses at the step: C̄₀ at zero slip, falling as the patch slides.
//! - The slide: Rill's limit T_max = R_B F_S (eq. 3.97) with the friction the forces leave, R_B μ Fz √(1 - (F/μFz)²)
//!   (TMeasy takes the bore slip into one combined slip; this ellipse is ours), reached smoothly as van der Jagt's
//!   parking model does (PhD, TU Eindhoven 2000, as quoted from Pacejka ch. 9 by Prakash et al.): while the twist
//!   grows, its rate times 1 - (T/T_max)², so the measured loop's rounded corners (Rill's two-state stick-slip gives
//!   sharp ones, his Fig. 3.48). It is a parking law: Pacejka blends it out with speed, w = (1 + cos(π v/V_low))/2
//!   below V_low, here [`PARKING_SPEED`]; rolling, the twist slides at T_max alone.
//! - The torque handed back is the mean of the step's and the last step's (a notch at half the step rate, half a step
//!   late). In game a steady torque about the normal on the wheels holds the car's pose in a two-step cycle at rest
//!   (Fiesta Rally2 stopped on RSF 568: its yaw ±0.015° each step, 360 Hz), which the twist, read off the pose, carried
//!   into the steering torque (±0.5 each step); the mean leaves ±0.03, as without the twist.

/// The bore radius over the contact radius (Rill, eq. 3.98).
pub const BORE_RADIUS_SHARE: f64 = 2.0 / 3.0;

/// The twist's relaxation length over the patch's half length at zero slip: 5/6 (Prakash et al., arXiv 2303.03018, the
/// decay over 5a/6). About 62 mm at 4 kN; measured 50 mm at 3 kN and 80 mm at 5 kN (van der Jagt's tyre, Rill's
/// Fig. 3.47, fig ±10 %).
pub const RELAXATION_OVER_HALF_LENGTH: f64 = 5.0 / 6.0;

/// The rolling speed, m/s, by which van der Jagt's rounding of the slide has faded out. A guess: Pacejka's example
/// takes 1 m/s (V_low, Table 9.2), assumed, not measured. A turn slip's steady torque does not depend on it, for the
/// rounding only slows the twist's growth.
pub const PARKING_SPEED: f64 = 0.1;

/// The bore radius, m, of a patch of half length `half_length` and width `width`, m (Rill, eqs. 3.94, 3.98).
pub fn bore_radius(half_length: f64, width: f64) -> f64 {
    BORE_RADIUS_SHARE * (2.0 * half_length + width) / 4.0
}

/// The twist's law at one step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    /// The torsional stiffness c_φ, N·m/rad, and damping d_φ, N·m·s/rad.
    pub stiffness: f64,
    pub damping: f64,
    /// R_B² k, N·m per (rad/m) of turn slip: the steady moment of a rolling tyre per unit ω_n / v.
    pub turn: f64,
    /// The torque at which the patch slides, N·m.
    pub cap: f64,
}

/// What [`Patch::new`] reads.
#[derive(Clone, Copy, Debug)]
pub struct PatchInput {
    /// The patch's half length and width, m.
    pub half_length: f64,
    pub width: f64,
    /// The friction limit μ Fz, N, and the force the tyre holds at the step, N.
    pub limit: f64,
    pub force: f64,
    /// The slip stiffnesses at zero slip (Cx, Cy) and the secant ones at the step (kx, ky), N per unit slip.
    pub zero_slip: (f64, f64),
    pub secant: (f64, f64),
    /// The carcass damping, N/(m/s): the mean of the brush's.
    pub damping: f64,
}

impl Patch {
    /// The twist's law of a patch: `None` without a patch, a load or a stiffness.
    pub fn new(x: &PatchInput) -> Option<Patch> {
        let rb = bore_radius(x.half_length, x.width);
        let c0 = 0.5 * (x.zero_slip.0 + x.zero_slip.1);
        let length = RELAXATION_OVER_HALF_LENGTH * x.half_length;
        if !(rb > 0.0 && c0 > 0.0 && length > 0.0 && x.limit > 0.0) {
            return None;
        }
        let left = 1.0 - (x.force / x.limit).powi(2);
        Some(Patch {
            stiffness: rb * rb * c0 / length,
            damping: x.damping * rb * rb,
            turn: rb * rb * 0.5 * (x.secant.0 + x.secant.1).max(0.0),
            cap: rb * x.limit * left.max(0.0).sqrt(),
        })
    }
}

/// A patch's twist: its angle, rad, and its own torque at the last step, N·m.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Twist {
    pub angle: f64,
    pub torque: f64,
}

/// The signed angle, rad, from `prev` to `cur` about `normal` (both projected into its plane): the wheel's rotation
/// about the ground's normal between two steps.
pub fn turn_angle(prev: [f64; 3], cur: [f64; 3], normal: [f64; 3]) -> f64 {
    let cross =
        [prev[1] * cur[2] - prev[2] * cur[1], prev[2] * cur[0] - prev[0] * cur[2], prev[0] * cur[1] - prev[1] * cur[0]];
    let along = |v: [f64; 3]| v[0] * normal[0] + v[1] * normal[1] + v[2] * normal[2];
    let dot = prev[0] * cur[0] + prev[1] * cur[1] + prev[2] * cur[2];
    libm::atan2(along(cross), dot - along(prev) * along(cur))
}

/// One step of the twist `t` over `dt`, s, with the rolling speed `vr`, m/s, and the wheel's turn about the normal over
/// the step `turned`, rad: the torque on the wheel about the normal, N·m, the mean of the step's own and the last's
/// (module comment). The linear part is integrated with its exact exponential (stable for any length), as the brush's
/// force dynamics are.
pub fn step(t: &mut Twist, p: &Patch, vr: f64, turned: f64, dt: f64) -> f64 {
    if !(p.cap > 0.0 && p.stiffness > 0.0 && dt > 0.0) {
        *t = Twist::default();
        return 0.0;
    }
    let torque = twist(&mut t.angle, p, vr, turned, dt);
    let mean = 0.5 * (torque + t.torque);
    t.torque = torque;
    mean
}

/// The step of the twist's angle `phi`, rad: its own torque, N·m.
fn twist(phi: &mut f64, p: &Patch, vr: f64, turned: f64, dt: f64) -> f64 {
    let (c, d, g) = (p.stiffness, p.damping, p.turn);
    let v = vr.abs();
    let den = v * d + g;
    let (rate, drive) = if den > 0.0 { (v * c / den, g * turned / dt / den) } else { (0.0, 0.0) };
    let x = rate * dt;
    let held = if x > 1e-12 { -libm::expm1(-x) / rate } else { dt };
    let linear = *phi * libm::exp(-x) + drive * held;
    let mut delta = linear - *phi;
    if delta * *phi > 0.0 && v < PARKING_SPEED {
        // Growing at parking speed: slowed as the twist's torque nears the slide (van der Jagt), by Pacejka's weight.
        let w = 0.5 * (1.0 + libm::cos(std::f64::consts::PI * v / PARKING_SPEED));
        let share = c * *phi / p.cap;
        delta *= 1.0 - w * (share * share).min(1.0);
    }
    let next = *phi + delta;
    let limit = p.cap / c;
    if next.abs() >= limit {
        // Sliding: the patch turns on the ground at the limit.
        *phi = limit.copysign(next);
        return -p.cap.copysign(next);
    }
    *phi = next;
    let torque = -(c * next + d * delta / dt);
    torque.clamp(-p.cap, p.cap)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / 720.0;

    /// A 4 kN tyre on dry tarmac: NGP's half length 74 mm, 0.2 m wide, μ 1, the brush's Cy 70.4 kN and Cx 1.17 times it
    /// (`notes/tyre-evidence.md`), the force it holds `force`, its secant stiffnesses at the zero slip's.
    fn patch(force: f64) -> Patch {
        let c = (1.17 * 70_400.0, 70_400.0);
        let x = PatchInput {
            half_length: 0.074,
            width: 0.2,
            limit: 4000.0,
            force,
            zero_slip: c,
            secant: c,
            damping: 0.5 * (crate::brush::DAMPING_X + crate::brush::DAMPING_Y),
        };
        Patch::new(&x).unwrap()
    }

    /// The twist's own torque after turning the wheel at rest from `from` to `to`, rad, at 0.5 rad/s.
    fn turn_at_rest(p: &Patch, t: &mut Twist, to: f64, from: f64) -> f64 {
        let steps = ((to - from).abs() / (0.5 * DT)).round() as usize;
        let per = (to - from) / steps as f64;
        (0..steps).for_each(|_| _ = step(t, p, 0.0, per, DT));
        t.torque
    }

    #[test]
    fn its_numbers_sit_on_the_measured_tyre() {
        let p = patch(0.0);
        // R_B 58 mm: the slide 232 N·m (measured 200-260 N·m at 4-4.8 kN), the loop's slope 4.1 kN·m/rad (3.5-4),
        // the relaxation length 62 mm (50-80), the turn slip's 256 N·m per rad/m.
        assert!((bore_radius(0.074, 0.2) - 0.058).abs() < 1e-3);
        assert!((200.0..260.0).contains(&p.cap), "{p:?}");
        assert!((3500.0..4500.0).contains(&p.stiffness), "{p:?}");
        assert!((p.turn / p.stiffness - 0.0617).abs() < 1e-3, "{p:?}");
    }

    #[test]
    fn at_rest_it_twists_then_slides_with_rounded_corners_and_holds() {
        let p = patch(0.0);
        let mut phi = Twist::default();
        // From rest, the loop's slope at first (the damper's share at 0.5 rad/s off), past 90 % of the slide by 8°
        // (measured: saturated at 5-8°).
        let first = turn_at_rest(&p, &mut phi, 0.2f64.to_radians(), 0.0);
        let spring = -first - p.damping * 0.5;
        assert!((spring / 0.2f64.to_radians() / p.stiffness - 1.0).abs() < 0.02, "{first}");
        let at_8 = turn_at_rest(&p, &mut phi, 8f64.to_radians(), 0.2f64.to_radians());
        assert!(-at_8 > 0.9 * p.cap && -at_8 <= p.cap, "{at_8}");
        let at_20 = turn_at_rest(&p, &mut phi, 20f64.to_radians(), 8f64.to_radians());
        assert!((-at_20 / p.cap - 1.0).abs() < 0.01, "{at_20}");
        // Back the other way: unloading at the full slope, then the slide again, about three times the angle from
        // rest's to it (measured 12-15° after a reversal against 5-8°).
        let before = phi.angle;
        turn_at_rest(&p, &mut phi, 19.8f64.to_radians(), 20f64.to_radians());
        assert!(((before - phi.angle) / 0.2f64.to_radians() - 1.0).abs() < 0.02, "{before} {phi:?}");
        let reversed = turn_at_rest(&p, &mut phi, 8f64.to_radians(), 19.8f64.to_radians());
        assert!(reversed > 0.9 * p.cap, "{reversed}");
        // Held still at rest, it stays.
        step(&mut phi, &p, 0.0, 0.0, DT);
        let held = step(&mut phi, &p, 0.0, 0.0, DT);
        let later = (0..720).map(|_| step(&mut phi, &p, 0.0, 0.0, DT)).last().unwrap();
        assert!((later - held).abs() < 1e-9 && held > 0.9 * p.cap, "{held} {later}");
    }

    #[test]
    fn rolling_carries_the_twist_out_over_its_relaxation_length() {
        let p = patch(0.0);
        let mut phi = Twist::default();
        turn_at_rest(&p, &mut phi, 0.5f64.to_radians(), 0.0);
        let start = phi.angle;
        // Rolling at 1 m/s, the wheel held straight: down to 1/e after the relaxation length (with the damping's v d/c,
        // 0.6 mm here), 62 mm at 4 kN.
        let length = p.turn / p.stiffness + p.damping / p.stiffness;
        assert!((0.05..0.08).contains(&length), "{length}");
        let steps = (length / (1.0 * DT)).round() as usize;
        (0..steps).for_each(|_| _ = step(&mut phi, &p, 1.0, 0.0, DT));
        assert!((phi.angle / start - (-1f64).exp()).abs() < 0.01, "{start} {phi:?}");
    }

    #[test]
    fn rolling_slowly_it_gives_the_turn_slip_moment() {
        let p = patch(0.0);
        // At 0.2 m/s, turning 25°/m, 50°/m and 100°/m: measured about 130, 195 and 240 N·m (4.2 kN, dry asphalt, Beal &
        // Brennan, Vehicle System Dynamics 2019, Fig. 11, fig ±10 %); within 20 % of each (ours 112, 223, 232).
        let steady = |deg_per_m: f64| {
            let mut phi = Twist::default();
            let per = deg_per_m.to_radians() * 0.2 * DT;
            -(0..7200).map(|_| step(&mut phi, &p, 0.2, per, DT)).last().unwrap()
        };
        for (deg_per_m, measured) in [(25.0, 130.0), (50.0, 195.0), (100.0, 240.0)] {
            let t = steady(deg_per_m);
            assert!((t / measured - 1.0).abs() < 0.2, "{deg_per_m}°/m: {t}");
        }
    }

    #[test]
    fn the_force_the_tyre_holds_takes_its_friction_and_a_sliding_patch_none() {
        assert!((patch(0.6 * 4000.0).cap / patch(0.0).cap - 0.8).abs() < 1e-9);
        assert_eq!(patch(4000.0).cap, 0.0);
        let mut phi = Twist { angle: 0.3, torque: -50.0 };
        assert_eq!(step(&mut phi, &patch(4000.0), 5.0, 0.01, DT), 0.0);
        assert_eq!(phi, Twist::default());
    }

    #[test]
    fn a_turn_flipping_each_step_leaves_no_torque_flipping() {
        // The car's pose in a two-step cycle at rest (module comment): the twist follows it, the torque handed back not.
        let p = patch(0.0);
        let mut phi = Twist::default();
        turn_at_rest(&p, &mut phi, 1f64.to_radians(), 0.0);
        let flip = |i: usize| if i.is_multiple_of(2) { 2.6e-4 } else { -2.6e-4 };
        let (out, own): (Vec<f64>, Vec<f64>) =
            (0..8).map(|i| (step(&mut phi, &p, 0.0, flip(i), DT), phi.torque)).unzip();
        // Its own torque flips by about c times the turn; the mean moves by the rounding's slow drift alone.
        let most = |v: &[f64]| v.windows(2).skip(1).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
        assert!(most(&own) > 0.9 * p.stiffness * 2.6e-4, "{own:?}");
        assert!(most(&out) < 0.1 * most(&own), "{out:?}");
    }

    #[test]
    fn its_turn_angle_is_the_rotation_about_the_normal() {
        let n = [0.0, 0.0, 1.0];
        let a = 0.01f64;
        assert!((turn_angle([1.0, 0.0, 0.0], [a.cos(), a.sin(), 0.0], n) - a).abs() < 1e-12);
        assert!((turn_angle([a.cos(), a.sin(), 0.0], [1.0, 0.0, 0.0], n) + a).abs() < 1e-12);
        // A tilt out of the plane adds no turn.
        assert!(turn_angle([1.0, 0.0, 0.0], [a.cos(), 0.0, a.sin()], n).abs() < 1e-12);
    }
}
