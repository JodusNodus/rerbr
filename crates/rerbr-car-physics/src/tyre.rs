//! The tyre: `rerbr-tyre-model`'s brush, called directly with its own inputs and one documented default
//! parameter set ([`crate::defaults`]), at the friction the world surface gives. Sign mapping (ours, checked
//! by the manoeuvres): the brush's longitudinal velocity is forward-negative and its forces oppose sliding,
//! so with `v_fwd`/`v_left` the contact point's speed along the wheel's rolling and left directions and
//! `spin` positive rolling forward, the inputs are `vx = -v_fwd`, `vy = v_left`, spare `spin`, and the forces
//! on the car are `F_fwd = -fx`, `F_left = fy` (driving: `fx` negative, `F_fwd` positive; sliding left:
//! `fy` negative, `F_left` rightward). The aligning moment about the ground normal is `-trail · F_left` (the
//! lateral force acting at the trail behind the centre).

use crate::defaults;
use rerbr_tyre_model::brush::{self, Calibration, EvalInput, TransState};

/// The one default calibration (slice 2 derives per-compound sets; decision 2).
pub fn calibration() -> Calibration {
    Calibration {
        fz0: defaults::BRUSH_FZ0,
        cy0: defaults::BRUSH_CY0,
        cx0: brush::HARD_KX_OVER_KY * defaults::BRUSH_CY0,
        mu_ys: defaults::BRUSH_MU_STATIC,
        mu_yk: defaults::BRUSH_MU_KINETIC,
        mu_xs: defaults::BRUSH_MU_STATIC,
        mu_xk: defaults::BRUSH_MU_KINETIC,
        t_cal: 300.0,
        d_cal: 1.0,
        pf_cal: 1.0,
        w_cal: 0.0,
        surf_s_cal: defaults::BRUSH_MU_STATIC,
        surf_k_cal: defaults::BRUSH_MU_KINETIC,
        temp_grip_cal: 1.0,
    }
}

/// One wheel's brush state: its carcass deflection.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tyre {
    pub trans: TransState,
}

/// What one wheel's tyre gave this step, in the car's terms.
#[derive(Clone, Copy, Debug, Default)]
pub struct Contact {
    /// Longitudinal force on the car along the rolling direction, N (positive driving).
    pub forward: f32,
    /// Lateral force on the car along the wheel's left, N (positive leftward).
    pub left: f32,
    /// Aligning moment about the ground normal (body up), N·m.
    pub moment_up: f32,
    pub long_slip: f32,
    pub lat_slip: f32,
}

impl Tyre {
    /// Reset the carcass deflection (a wheel that left the ground, or a placement).
    pub fn reset(&mut self) {
        self.trans = TransState::default();
    }

    /// One step of the brush with carcass dynamics at the load `fz` (N), contact speeds `v_fwd`/`v_left`
    /// (m/s), wheel `spin` (rad/s, positive rolling forward), tyre `radius` (m), the surface's friction
    /// levels and wetness, and the camber slip velocity (m/s, the brush's own term, 0 without camber).
    #[allow(clippy::too_many_arguments)]
    pub fn contact(
        &mut self,
        cal: &Calibration,
        dt: f32,
        fz: f32,
        v_fwd: f32,
        v_left: f32,
        spin: f32,
        radius: f32,
        surf_static: f32,
        surf_kinetic: f32,
        wetness: f32,
        camber_slip_velocity: f64,
    ) -> Contact {
        if fz <= 1.0 || radius <= 0.0 {
            return Contact::default();
        }
        let fz64 = f64::from(fz);
        let x = EvalInput {
            fz: fz64,
            half_length: brush::trail_half_length(defaults::BRUSH_HALF_LENGTH, fz64, cal.fz0),
            vx: f64::from(-v_fwd),
            vy: f64::from(v_left) + camber_slip_velocity,
            spin: f64::from(spin),
            radius: f64::from(radius),
            bulk_temp: cal.t_cal,
            tread_remaining: 1.0,
            pressure: 0.0,
            pressure_factor: 1.0,
            wetness: f64::from(wetness),
            hydroplaning: true,
            temp_grip: 1.0,
            surf_static: f64::from(surf_static),
            surf_kinetic: f64::from(surf_kinetic),
        };
        let steady = brush::eval(&x, cal);
        let vr = f64::from(spin * radius);
        let limit = steady.mu * fz64;
        let (fx, fy) = brush::step_dynamic(
            &mut self.trans,
            &steady,
            vr,
            brush::carcass_x(cal, 1.0),
            defaults::CARCASS_Y,
            limit,
            f64::from(dt),
        );
        if !fx.is_finite() || !fy.is_finite() {
            self.reset();
            return Contact::default();
        }
        let forward = -fx as f32;
        let left = fy as f32;
        // Rolling resistance (the brush has none at zero slip): a smooth standstill-safe drag.
        let rr = defaults::ROLLING_RESISTANCE * fz * v_fwd / (v_fwd * v_fwd + 0.25).sqrt();
        let forward = forward - rr;
        Contact {
            forward,
            left,
            moment_up: (-steady.trail * f64::from(left)) as f32,
            long_slip: steady.sx as f32,
            lat_slip: steady.sy as f32,
        }
    }
}
