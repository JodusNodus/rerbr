//! Building the car from a spec's core (the entry in [`crate`] has already dropped the spec's simulator
//! simulator-specific data). Everything here reads the core only; a value the core lacks takes its documented default in
//! [`crate::defaults`], never a per-car figure. The spec is resolved (variant, then setup) before this reads it.

use crate::aero::Aero;
use crate::car::Car;
use crate::defaults;
use crate::driveline::Driveline;
use crate::suspension::Corner;
use crate::BuildOptions;
use glam::Vec3;
use rbr_car_spec::car::Car as SpecCar;

fn plain(v: Option<f64>, default: f32) -> f32 {
    v.map(|x| x as f32).unwrap_or(default)
}

pub fn build_core(spec: &SpecCar, options: BuildOptions) -> Result<Car, String> {
    let BuildOptions { tyres, engine, .. } = options;
    let mass = spec.mass.filter(|m| *m > 0.0).ok_or("mass: the core gives none")? as f32;
    let inertia = spec.inertia.ok_or("inertia: the core gives none")?;
    let cg = spec.cg.ok_or("cg: the core gives none")?;
    let radius_any = spec.tyre_radius.filter(|r| *r > 0.0);
    let driveline = Driveline::build(spec)?;

    let mut corners = Vec::with_capacity(4);
    for i in 0..4 {
        let pose = spec.suspension[i]
            .at_init
            .as_ref()
            .ok_or_else(|| format!("suspension[{i}].at_init: the core gives no rest pose"))?;
        let front = i < 2;
        // The fitted wheel's outer (unloaded) radius: the per-axle size where the core states it, else the
        // car's stated radius. Deflection under load is the tyre model's (its loaded radius places the hub).
        let radius =
            spec.tyres[i / 2].radius.or(radius_any).filter(|r| *r > 0.0).ok_or("tyre_radius: the core gives none")?
                as f32;
        let width = spec.tyres[i / 2]
            .tread_width
            .or(spec.tyres[i / 2].width)
            .filter(|w| *w > 0.0)
            .map(|w| w as f32)
            .unwrap_or(defaults::TYRE_WIDTH);
        let corner = &spec.corners[i];
        let spring_rate = plain(corner.spring_rate, defaults::SPRING_RATE);
        // The strut terms as the core states them (tarmac): lengths along the strut from its foot, with the
        // documented fallbacks only where the core gives none. The rest length is the stops' blend the init
        // pose sits at (0.67 droop + 0.33 bump) plus the platform height; a fallback free length sits there,
        // just free at init.
        // The strut lengths relative to the rest length, differed in f64 from the core's own figures: the
        // corner works in those small differences (see `suspension::Corner`).
        let len64 = |v: Option<f64>, fallback: f64| v.unwrap_or(fallback);
        let platform_height = spec.suspension[i].platform_height.unwrap_or(0.0);
        let bump_len = len64(corner.bump_stop_length, f64::from(defaults::FALLBACK_BUMP_STOP_LENGTH));
        let droop_len = len64(corner.droop_stop_length, f64::from(defaults::FALLBACK_DROOP_STOP_LENGTH));
        let strut_length_rest = platform_height + 0.67 * droop_len + 0.33 * bump_len;
        let spring_zero_rel_rest =
            (len64(corner.spring_free_strut_length, strut_length_rest) - strut_length_rest) as f32;
        let bump_stop_rel_rest = (bump_len - strut_length_rest) as f32;
        let droop_stop_rel_rest = (droop_len - strut_length_rest) as f32;
        let helper_span = plain(corner.helper_spring_span, 0.0);
        let helper_rate = plain(corner.helper_spring_rate, 0.0);
        // The bump stop's effective figures, per corner as the core states them.
        let bump_stop_rate = plain(corner.bump_stop_rate, defaults::FALLBACK_BUMP_STOP_RATE);
        let bump_stop_damping = plain(corner.bump_stop_damping, 0.0);
        let bump_stop_damping_rebound = plain(corner.bump_stop_damping_rebound, bump_stop_damping);
        let motion_ratio = spec.suspension[i]
            .motion_ratio_at_init
            .filter(|r| *r > 0.2 && *r < 3.0)
            .map(|r| r as f32)
            .unwrap_or(defaults::FALLBACK_MOTION_RATIO);
        let strut_axis_z = (pose.strut_axis[2] as f32).clamp(0.05, 1.0);
        let unsprung = corner.unsprung_mass.map(|m| m as f32).unwrap_or(defaults::UNSPRUNG_MASS);
        let brake_max_torque = spec.brakes.max_torque(i).map(|t| t as f32).or_else(|| {
            // A source that states only the total: split it by the front share.
            let total = spec.brakes.total_torque?;
            let front_share = spec.brakes.front_share.unwrap_or(0.65);
            let axle = if front { total * front_share } else { total * (1.0 - front_share) };
            Some((axle / 2.0) as f32)
        });
        let brake_max_torque = brake_max_torque.ok_or("brakes: no per-wheel torque in the core")?;
        corners.push(Corner {
            mount_iso: Vec3::new(pose.hub[0] as f32, pose.hub[1] as f32, pose.hub[2] as f32),
            spin_axis_iso: Vec3::new(pose.spin_axis[0] as f32, pose.spin_axis[1] as f32, pose.spin_axis[2] as f32),
            camber: pose.camber as f32,
            toe: pose.toe as f32,
            side: if i % 2 == 0 { 1.0 } else { -1.0 },
            front,
            spring_rate,
            bump_damping: plain(corner.bump_damping, defaults::BUMP_DAMPING),
            rebound_damping: plain(corner.rebound_damping, defaults::REBOUND_DAMPING),
            fast_bump_damping: plain(corner.fast_bump_damping, 0.0),
            fast_bump_threshold: plain(corner.fast_bump_threshold, f32::INFINITY),
            spring_zero_rel_rest,
            helper_span,
            helper_rate,
            bump_stop_rel_rest,
            droop_stop_rel_rest,
            bump_stop_rate,
            bump_stop_damping,
            bump_stop_damping_rebound,
            strut_length_rest: strut_length_rest as f32,
            motion_ratio,
            strut_axis_z,
            unsprung_mass: unsprung,
            radius,
            width,
            brake_max_torque,
            wheel_inertia: spec.tyres[i / 2]
                .spin_inertia
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v as f32)
                .unwrap_or(defaults::WHEEL_ROTATING_MASS_SHARE / 4.0 * mass * radius * radius)
                .max(0.05),
        });
    }
    let corners: [Corner; 4] = corners.try_into().expect("four corners built");

    // Some packs state a signed rack ratio (the rack's own direction in the car frame); the travel's
    // magnitude is what the road wheels take.
    let rack_full = spec
        .steering
        .rack_travel_at_full_lock()
        .filter(|r| *r != 0.0)
        .ok_or("steering: the core gives no rack travel at full lock")? as f32;
    let rack_full = rack_full.abs();
    let rack_per_turn = spec.steering.rack_travel_per_turn.map(|v| v.abs() as f32).unwrap_or(0.0);

    // The handbrake's rear-axle torque: the core's where it states one, else (guess) the rear service
    // brakes' total at full pedal.
    let handbrake_rear = spec
        .brakes
        .handbrake_torque
        .map(|t| t as f32)
        .unwrap_or(corners[2].brake_max_torque + corners[3].brake_max_torque);

    // The anti-roll bars: the core's rate per axle (N per metre of element-travel difference along
    // the strut), 0 where the core states none.
    let anti_roll_bars = [plain(spec.axles[0].anti_roll_bar, 0.0), plain(spec.axles[1].anti_roll_bar, 0.0)];

    // The engine model the run chose, built from the driveline's params (the core's engine data).
    let engine_model = match rbr_engine::model(&engine, &driveline.engine_params) {
        Ok(Some(model)) => model,
        Ok(None) => {
            return Err(format!(
                "engine model {}: ngp is NGP's port, not the physical car's model (curve or realistic)",
                engine
            ))
        }
        Err(e) => return Err(e),
    };
    Ok(Car::from_parts(
        spec.name.clone(),
        mass,
        [inertia[0] as f32, inertia[1] as f32, inertia[2] as f32],
        Vec3::new(cg[0] as f32, cg[1] as f32, cg[2] as f32),
        corners,
        anti_roll_bars,
        driveline,
        Aero::build(spec),
        tyres,
        rack_full,
        rack_per_turn,
        handbrake_rear,
        engine_model,
    ))
}
