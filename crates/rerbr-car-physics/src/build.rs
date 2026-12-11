//! Building the car from a spec's core (the entry in [`crate`] has already dropped the spec's simulator
//! simulator-specific data). Everything here reads the core only; a value the core lacks takes its documented default in
//! [`crate::defaults`], never a per-car figure. Layered values are taken on tarmac (slice 1's plane).

use crate::aero::Aero;
use crate::car::Car;
use crate::defaults;
use crate::driveline::Driveline;
use crate::suspension::Corner;
use crate::BuildOptions;
use glam::Vec3;
use rbr_car_spec::car::Car as SpecCar;
use rerbr_tyre_model::wheel::Tyre;

fn layered(v: &rbr_car_spec::car::Layered, default: f32) -> f32 {
    v.on("tarmac").map(|x| x as f32).unwrap_or(default)
}

pub fn build_core(spec: &SpecCar, tyres: [Box<dyn Tyre>; 4], options: &BuildOptions) -> Result<Car, String> {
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
        let spring_rate = layered(&corner.spring_rate, defaults::SPRING_RATE);
        // The strut terms as the core states them (tarmac), with the documented fallbacks only where the
        // core gives none. The rest travel is the stops' blend the init pose sits at (0.67 droop + 0.33
        // bump, NGP's rest travel); a fallback free length sits there, just free at init.
        let bump_stop_pos = layered(&corner.bump_stop_pos, defaults::FALLBACK_BUMP_STOP_POS);
        let droop_stop_pos = layered(&corner.droop_stop_pos, defaults::FALLBACK_DROOP_STOP_POS);
        let travel_rest = 0.67 * droop_stop_pos + 0.33 * bump_stop_pos;
        let spring_free_length = layered(&corner.spring_free_length, travel_rest);
        let helper_min_length = layered(&corner.helper_spring_min_length, 0.0);
        let helper_length = layered(&corner.helper_spring_length, 0.0);
        let helper_rate = layered(&corner.helper_spring_rate, 0.0);
        // The bump rubber's effective rate and damping: the axle setup's where it gives one (NGP's init
        // writes it over the definition), else the corner's own rubber values.
        let axle = &spec.axles[i / 2];
        let bump_stop_rate = axle
            .bump_stop_rate
            .on("tarmac")
            .or_else(|| corner.bump_stop_rate.on("tarmac"))
            .map(|v| v as f32)
            .unwrap_or(defaults::FALLBACK_BUMP_STOP_RATE);
        let bump_stop_damping = axle
            .bump_stop_damping
            .on("tarmac")
            .or_else(|| corner.bump_stop_damping.on("tarmac"))
            .map(|v| v as f32)
            .unwrap_or(0.0);
        let bump_stop_damping_rebound = layered(&axle.bump_stop_damping_rebound, bump_stop_damping);
        let motion_ratio = spec.suspension[i]
            .motion_ratio_at_init
            .filter(|r| *r > 0.2 && *r < 3.0)
            .map(|r| r as f32)
            .unwrap_or(defaults::FALLBACK_MOTION_RATIO);
        let platform_height = spec.suspension[i].platform_height.on("tarmac").map(|v| v as f32).unwrap_or(0.0);
        let strut_axis_z = (pose.strut_axis[2] as f32).clamp(0.05, 1.0);
        let unsprung = corner.unsprung_mass.map(|m| m as f32).unwrap_or(defaults::UNSPRUNG_MASS);
        let brake_max_torque = spec.brakes.max_torque(i, "tarmac").map(|t| t as f32).or_else(|| {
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
            bump_damping: layered(&corner.bump_damping, defaults::BUMP_DAMPING),
            rebound_damping: layered(&corner.rebound_damping, defaults::REBOUND_DAMPING),
            fast_bump_damping: layered(&corner.fast_bump_damping, 0.0),
            fast_bump_threshold: layered(&corner.fast_bump_threshold, f32::INFINITY),
            spring_free_length,
            helper_min_length,
            helper_length,
            helper_rate,
            bump_stop_pos,
            droop_stop_pos,
            bump_stop_rate,
            bump_stop_damping,
            bump_stop_damping_rebound,
            platform_height,
            travel_rest,
            motion_ratio,
            strut_axis_z,
            unsprung_mass: unsprung,
            radius,
            width,
            brake_max_torque,
            wheel_inertia: (unsprung * radius * radius * defaults::WHEEL_INERTIA_SHARE).max(0.05),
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

    // The engine model the run chose, built from the driveline's params (the core's engine data).
    let engine_model = match rbr_engine::model(&options.engine, &driveline.engine_params) {
        Ok(Some(model)) => model,
        Ok(None) => {
            return Err(format!(
                "engine model {}: ngp is NGP's port, not the physical car's model (curve or realistic)",
                options.engine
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
        driveline,
        Aero::build(spec),
        tyres,
        rack_full,
        rack_per_turn,
        handbrake_rear,
        engine_model,
    ))
}
