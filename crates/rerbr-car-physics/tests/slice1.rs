//! Slice 1's tests: a synthetic car always (so the logic is checked without game data), and every RSF
//! pack when `RBR_CAR_PACKS` or `RBR_RSF` names the packs — the namespace test, the rest settle, and the
//! acceleration/braking manoeuvres whose numbers the comparison example prints.

use rbr_car_spec::car::Car as SpecCar;
use rbr_car_spec::parts::DiffKind;
use rerbr_car_contract::{CarControl, CarPhysics};
use rerbr_car_physics::support::{accelerate, autoshift_control, brake_from_100, settle, FlatPlane, STEP};

mod common;
use common::{synthetic, value};

#[test]
fn synthetic_settles_and_loads_sum_to_weight() {
    let spec = synthetic();
    let mut car = rerbr_car_physics::build(&spec).unwrap();
    let mut world = FlatPlane;
    let rest = settle(&mut car, &mut world, 3.0);
    eprintln!("synthetic rest: origin {:.3} m, loads {:.0} N", rest.origin_height, rest.load_sum);
    assert!(rest.finite, "NaN at rest");
    let weight = car.total_mass() * 9.80665;
    assert!((rest.load_sum / weight - 1.0).abs() < 0.01, "loads {} against weight {}", rest.load_sum, weight);
    assert!(rest.origin_height > 0.0 && rest.origin_height < 0.25, "origin height {}", rest.origin_height);
}

/// The flat plane, but every ray cast from the left half (the car's +X side in the world) meets a vertical face: a
/// kerb's riser or a wall under the wheel.
struct WallLeft;
impl rerbr_car_contract::WorldQuery for WallLeft {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<rerbr_car_contract::GroundHit> {
        let mut hit = FlatPlane.ground(from, dir, len)?;
        if from[0] > 0.0 {
            // Nearly vertical, as RSF 504's face was (n . up 0.02): n . J clears the old 1e-3 gate.
            hit.normal = [-0.9998, 0.0, 0.02];
        }
        Some(hit)
    }
    fn surface(&self, tag: u32) -> rerbr_car_contract::SurfaceRead {
        FlatPlane.surface(tag)
    }
}

#[test]
fn a_wheel_over_a_vertical_face_hangs_instead_of_taking_a_huge_load() {
    // Settled on the plane, then one side's rays meet vertical faces: those wheels carry nothing (the virtual-work
    // load through a near-horizontal normal is unbounded) and the car does not jump.
    let spec = synthetic();
    let mut car = rerbr_car_physics::build(&spec).unwrap();
    settle(&mut car, &mut FlatPlane, 2.0);
    let before = car.pose().velocity;
    car.step(STEP, &CarControl::default(), &mut WallLeft);
    let after = car.pose().velocity;
    let dv = ((after[0] - before[0]).powi(2) + (after[1] - before[1]).powi(2) + (after[2] - before[2]).powi(2)).sqrt();
    let wheels = car.wheels();
    let hanging = wheels.iter().filter(|w| !w.on_ground).count();
    assert_eq!(hanging, 2, "one side hangs: {:?}", wheels.iter().map(|w| w.load).collect::<Vec<_>>());
    assert!(wheels.iter().all(|w| w.load < 2.0 * car.total_mass() * 9.80665), "loads bounded");
    assert!(dv < 0.2, "no kick: dv {dv} m/s in one step");
}

#[test]
fn test_driver_shifts_before_the_limiter_and_respects_earlier_race_points() {
    let flags = |gear, speed, point| autoshift_control(1.0, gear, speed, 900.0, point, 6, true).flags;
    assert_eq!(flags(2, 870.0, 900.0), 0);
    assert_eq!(flags(2, 880.0, 900.0), 0x01);
    assert_eq!(flags(2, 820.0, 810.0), 0x01);
    assert_eq!(flags(6, 880.0, 900.0), 0);
}

#[test]
fn synthetic_accelerates_and_brakes() {
    let spec = synthetic();
    let mut car = rerbr_car_physics::build(&spec).unwrap();
    let mut world = FlatPlane;
    let accel = accelerate(&mut car, &mut world, 25.0);
    eprintln!(
        "synthetic accel: 0-60 {:?} s, 0-100 {:?} s, top-in-run {:.0} km/h",
        accel.t60, accel.t100, accel.top_speed_kmh
    );
    assert!(accel.finite);
    assert!(accel.t100.is_some_and(|t| t > 2.0 && t < 15.0), "0-100 {:?}", accel.t100);

    let mut car = rerbr_car_physics::build(&spec).unwrap();
    let brake = brake_from_100(&mut car, &mut world);
    eprintln!("synthetic brake 100-0: {:?} m in {:?}", brake.distance, brake.time);
    assert!(brake.finite);
    assert!(brake.distance.is_some_and(|d| d > 20.0 && d < 80.0), "braking distance {:?}", brake.distance);
}

/// The diffs by kind (slice 2): the synthetic car with a locked centre and torque-biasing axle diffs
/// drives to 100 km/h finite alongside the open one. The slipping launch spins the wheels apart, so
/// the locks bite and the times may differ within a bound. What each kind passes is `driveline`'s
/// unit test.
#[test]
fn locking_diffs_drive_like_open_on_the_plane() {
    let run = |spec: &SpecCar| {
        let mut car = rerbr_car_physics::build(spec).unwrap();
        let mut world = FlatPlane;
        let a = accelerate(&mut car, &mut world, 25.0);
        assert!(a.finite, "NaN");
        a.t100.expect("reaches 100 km/h")
    };
    let mut open = synthetic();
    for d in [&mut open.driveline.diffs.centre, &mut open.driveline.diffs.front, &mut open.driveline.diffs.rear] {
        d.kind = Some(DiffKind::Open);
    }
    let mut locked = synthetic();
    locked.driveline.diffs.centre.kind = Some(DiffKind::Locked);
    for d in [&mut locked.driveline.diffs.front, &mut locked.driveline.diffs.rear] {
        d.kind = Some(DiffKind::TorqueBiasing);
        d.preload_torque = value(100.0);
        d.lock_power = value(0.5);
        d.lock_coast = value(0.4);
    }
    let (t_open, t_locked) = (run(&open), run(&locked));
    assert!((t_locked - t_open).abs() < 0.5, "locked {t_locked} s, open {t_open} s");
}

#[test]
fn synthetic_runs_on_the_realistic_engine_model() {
    let spec = synthetic();
    let options = rerbr_car_physics::BuildOptions { engine: "realistic".to_string(), ..Default::default() };
    let mut car = rerbr_car_physics::build_with(&spec, options).unwrap();
    let mut world = FlatPlane;
    let accel = accelerate(&mut car, &mut world, 25.0);
    eprintln!("synthetic realistic accel: 0-100 {:?} s", accel.t100);
    assert!(accel.finite);
    assert!(accel.t100.is_some_and(|t| t > 2.0 && t < 20.0), "0-100 {:?}", accel.t100);
    // `ngp` is NGP's port, not a model the physical car can run.
    let bad = rerbr_car_physics::BuildOptions { engine: "ngp".to_string(), ..Default::default() };
    assert!(rerbr_car_physics::build_with(&spec, bad).is_err());
}

#[test]
fn synthetic_steers_left_on_negative_control() {
    let spec = synthetic();
    let mut car = rerbr_car_physics::build(&spec).unwrap();
    let mut world = FlatPlane;
    settle(&mut car, &mut world, 1.0);
    // Accelerate straight for 2 s.
    let mut first = false;
    for _ in 0..(2.0 / STEP) as usize {
        let d = car.drive();
        if d.gear >= 1 {
            first = true;
        }
        let c =
            autoshift_control(1.0, d.gear, d.engine_speed, d.rev_limit, car.shift_rpm(d.gear), car.top_gear(), first);
        car.step(STEP, &c, &mut world);
    }
    // Then steer left (control -0.5) at part throttle.
    for _ in 0..(1.0 / STEP) as usize {
        let c = CarControl { throttle: 0.4, steering: -0.5, ..Default::default() };
        car.step(STEP, &c, &mut world);
    }
    let fwd = car.pose().forward();
    eprintln!("synthetic after left steer: forward {fwd:?}, speed {:.1} m/s", car.pose().speed());
    // Facing -Y at the start, a left turn rotates the nose toward +X.
    assert!(fwd[0] > 0.05, "forward {fwd:?}");
    assert!(car.pose().position.iter().all(|v| v.is_finite()));
}

#[test]
fn a_stated_road_wheel_lock_sets_the_straight_table_s_steering_arm() {
    let mut spec = synthetic();
    let rack_full = spec.steering.rack_travel_at_full_lock().unwrap() as f32;
    // Without the field: the documented 80 mm arm (44 mm of rack: about 0.55 rad).
    let car = rerbr_car_physics::build(&spec).unwrap();
    let angle = car.kinematics(0).steer_angle(-rack_full);
    assert!((angle - rack_full / 0.08).abs() < 1e-3, "{angle}");
    // With it: full rack gives the stated lock, on both front wheels; the rears do not steer.
    spec.steering.road_wheel_lock_rad = Some(0.6);
    let car = rerbr_car_physics::build(&spec).unwrap();
    for w in 0..2 {
        let angle = car.kinematics(w).steer_angle(-rack_full);
        assert!((angle - 0.6).abs() < 1e-3, "wheel {w}: {angle}");
    }
    assert!(car.kinematics(2).steer_angle(-rack_full).abs() < 1e-6);
}

/// Every pack folder under `RBR_CAR_PACKS` (`:` separated) or `RBR_RSF/rsfdata/cars` (folders only, the
/// zips beside them are the same packs): `(name, spec)`.
fn pack_specs() -> Option<Vec<(String, SpecCar)>> {
    let mut roots = Vec::new();
    if let Some(v) = std::env::var_os("RBR_CAR_PACKS") {
        roots.extend(std::env::split_paths(&v));
    }
    if roots.is_empty() {
        let rsf = std::env::var_os("RBR_RSF")?;
        roots.push(std::path::PathBuf::from(rsf).join("rsfdata/cars"));
    }
    let mut out = Vec::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        let mut paths: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir()).collect();
        paths.sort();
        for path in paths {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let files = rbr_ngp_car::read_dir(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
            let done = rbr_ngp_car::import(&name, &files).unwrap_or_else(|e| panic!("{name}: {e}"));
            out.push((name, done.car));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    (!out.is_empty()).then_some(out)
}

fn same_state(a: &mut rerbr_car_physics::Car, b: &mut rerbr_car_physics::Car, world: &mut FlatPlane) {
    use rerbr_car_contract::CarPhysics as _;
    // Both were placed alike by the caller.
    for _ in 0..1000 {
        a.step(STEP, &CarControl::default(), world);
        b.step(STEP, &CarControl::default(), world);
    }
    let (pa, pb) = (a.pose(), b.pose());
    for (x, y) in pa.position.iter().zip(pb.position.iter()) {
        assert_eq!(x.to_bits(), y.to_bits(), "position");
    }
    for (x, y) in pa.velocity.iter().zip(pb.velocity.iter()) {
        assert_eq!(x.to_bits(), y.to_bits(), "velocity");
    }
    for (x, y) in pa.orientation.iter().zip(pb.orientation.iter()) {
        assert_eq!(x.to_bits(), y.to_bits(), "orientation");
    }
    let (wa, wb) = (a.wheels(), b.wheels());
    for i in 0..4 {
        assert_eq!(wa[i].spin.to_bits(), wb[i].spin.to_bits(), "wheel {i} spin");
        assert_eq!(wa[i].pose.strut_travel.to_bits(), wb[i].pose.strut_travel.to_bits(), "wheel {i} travel");
        assert_eq!(wa[i].pose.roll.to_bits(), wb[i].pose.roll.to_bits(), "wheel {i} roll");
    }
    assert_eq!(a.drive().engine_speed.to_bits(), b.drive().engine_speed.to_bits(), "engine speed");
}

#[test]
fn every_pack_builds_identically_without_its_namespaces_and_settles() {
    let Some(packs) = pack_specs() else {
        eprintln!("RBR_CAR_PACKS/RBR_RSF unset: skipped");
        return;
    };
    eprintln!("{} packs", packs.len());
    for (name, spec) in &packs {
        let mut with = rerbr_car_physics::build(spec).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut bare_spec = spec.clone();
        bare_spec.namespaces.clear();
        let mut bare = rerbr_car_physics::build(&bare_spec).unwrap_or_else(|e| panic!("{name} bare: {e}"));
        let mut world = FlatPlane;
        with.place(rerbr_car_physics::support::placed_pose(&with));
        bare.place(rerbr_car_physics::support::placed_pose(&bare));
        same_state(&mut with, &mut bare, &mut world);

        // Rest settle on the with-namespaces car (already 1000 steps in, about 7 s), over two steps' mean: at this
        // 7 ms step a light wheel (under about 0.6 kg m^2) on the brush can keep a step-to-step spin and heave cycle
        // at rest (the Lada VFTS at the old 3 % rotating-mass default: loads 1-2 % either side of the weight; none at
        // the live 1/720 s); with the default wheel inertia and the diffs acting on the predicted difference every
        // pack is free of it (the largest step-to-step change in the last 40 steps 0.45 %, the Impreza 555 creeping).
        let wheels = with.wheels();
        with.step(STEP, &CarControl::default(), &mut world);
        let next = with.wheels();
        let load_sum: f32 = wheels.iter().zip(next.iter()).map(|(a, b)| (a.load + b.load) / 2.0).sum();
        let weight = with.total_mass() * 9.80665;
        let finite = with.pose().position.iter().all(|v| v.is_finite())
            && wheels.iter().chain(next.iter()).all(|w| w.load.is_finite() && w.spin.is_finite());
        assert!(finite, "{name}: NaN at rest");
        assert!(
            (load_sum / weight - 1.0).abs() < 0.01,
            "{name}: loads {load_sum:.0} N against weight {weight:.0} N ({:.3})",
            load_sum / weight
        );
    }
}

#[test]
fn every_pack_accelerates_and_brakes() {
    let Some(packs) = pack_specs() else {
        eprintln!("RBR_CAR_PACKS/RBR_RSF unset: skipped");
        return;
    };
    for (name, spec) in &packs {
        let mut world = FlatPlane;
        let mut car = rerbr_car_physics::build(spec).unwrap_or_else(|e| panic!("{name}: {e}"));
        let accel = accelerate(&mut car, &mut world, 30.0);
        eprintln!("{name}: 0-60 {:?}, 0-100 {:?}, top-in-run {:.0} km/h", accel.t60, accel.t100, accel.top_speed_kmh);
        assert!(accel.finite, "{name}: NaN accelerating");
        assert!(accel.t100.is_some(), "{name}: never reached 100 km/h");

        let mut car = rerbr_car_physics::build(spec).unwrap_or_else(|e| panic!("{name}: {e}"));
        let brake = brake_from_100(&mut car, &mut world);
        eprintln!("{name}: brake 100-0 {:?} m in {:?}", brake.distance, brake.time);
        assert!(brake.finite, "{name}: NaN braking");
        assert!(brake.distance.is_some(), "{name}: never stopped");
    }
}

/// Contract item 5: an impulse changes the body's momenta by exactly the impulse and its moment about the centre of
/// gravity (`Δp = J`, `I Δω = r × J`), the kinetic energy it gives a body at rest is `|J|²/2m + (r×J)·I⁻¹(r×J)/2`,
/// and the opposite impulse at the same point takes it all back.
#[test]
fn an_impulse_changes_momentum_and_energy_as_a_rigid_body() {
    use glam::{Mat3, Quat, Vec3};
    let spec = synthetic();
    let mut car = rerbr_car_physics::build(&spec).unwrap();
    let q = Quat::from_rotation_z(0.7) * Quat::from_rotation_x(0.2);
    car.place(rerbr_contract_pose(q));
    let body = car.collision_body();
    let pose = car.pose();
    let r = Mat3::from_quat(Quat::from_array(pose.orientation));
    let cg = Vec3::from_array(pose.to_world(body.cg));
    // Body-frame inertia diagonal: [about body x (left: pitch), body y (back: roll), body z (yaw)].
    let [roll, pitch, yaw] = body.inertia;
    let inertia = r * Mat3::from_diagonal(Vec3::new(pitch, roll, yaw)) * r.transpose();
    let state = |car: &rerbr_car_physics::Car| {
        let pose = car.pose();
        let w = r * Vec3::from_array(car.body().angular_velocity);
        let v = Vec3::from_array(pose.velocity) + w.cross(cg - Vec3::from_array(pose.position));
        (v, w)
    };
    let at = cg + Vec3::new(1.2, -0.4, 0.5);
    let j = Vec3::new(300.0, -1200.0, 450.0);
    car.apply_impulse(at.to_array(), j.to_array());
    let (v, w) = state(&car);
    let close =
        |a: Vec3, b: Vec3, what: &str| assert!((a - b).length() <= 1e-4 * b.length().max(1.0), "{what}: {a} vs {b}");
    close(v * body.mass, j, "linear momentum");
    close(inertia * w, (at - cg).cross(j), "angular momentum about the cg");
    let energy = 0.5 * body.mass * v.length_squared() + 0.5 * w.dot(inertia * w);
    let moment = (at - cg).cross(j);
    let expected = 0.5 * j.length_squared() / body.mass + 0.5 * moment.dot(inertia.inverse() * moment);
    assert!((energy - expected).abs() <= 1e-4 * expected, "energy {energy} vs {expected}");
    car.apply_impulse(at.to_array(), (-j).to_array());
    let (v, w) = state(&car);
    assert!(v.length() < 1e-4 && w.length() < 1e-5, "back at rest: {v} {w}");
}

/// A displacement moves the pose and turns it about the centre of gravity, and changes no velocity: the centre of
/// gravity moves by the shift, the body's turn is the rotation vector, the angular velocity is left as it was.
#[test]
fn a_displacement_moves_the_pose_and_not_the_velocity() {
    use glam::{Quat, Vec3};
    let spec = synthetic();
    let mut car = rerbr_car_physics::build(&spec).unwrap();
    let q = Quat::from_rotation_z(0.7) * Quat::from_rotation_x(0.2);
    car.place(rerbr_contract_pose(q));
    car.apply_impulse([0.5, 0.2, 10.4], [200.0, -900.0, 100.0]);
    let cg = |car: &rerbr_car_physics::Car| Vec3::from_array(car.pose().to_world(car.collision_body().cg));
    // The centre of gravity's velocity: the pose's is the origin's.
    let velocity = |car: &rerbr_car_physics::Car| {
        let pose = car.pose();
        let w =
            glam::Mat3::from_quat(Quat::from_array(pose.orientation)) * Vec3::from_array(car.body().angular_velocity);
        Vec3::from_array(pose.velocity) + w.cross(cg(car) - Vec3::from_array(pose.position))
    };
    let (pose, spin, v0) = (car.pose(), car.body().angular_velocity, velocity(&car));
    let (shift, turn) = (Vec3::new(0.001, -0.002, 0.004), Vec3::new(0.0, 0.0, 0.01));
    let before = cg(&car);
    car.displace(shift.to_array(), turn.to_array());
    let after = car.pose();
    assert!((cg(&car) - before - shift).length() < 1e-5, "{} vs {shift}", cg(&car) - before);
    let turned = Quat::from_array(after.orientation) * Quat::from_array(pose.orientation).inverse();
    let (axis, angle) = turned.to_axis_angle();
    assert!((axis * angle - turn).length() < 1e-5, "{axis} {angle}");
    assert!((velocity(&car) - v0).length() < 1e-4, "{} vs {v0}", velocity(&car));
    assert_eq!(car.body().angular_velocity, spin);
}

fn rerbr_contract_pose(q: glam::Quat) -> rerbr_car_contract::CarPose {
    rerbr_car_contract::CarPose { position: [0.0, 0.0, 10.0], orientation: q.to_array(), velocity: [0.0; 3] }
}

/// The kinematics on every pack: each corner is the core's strut linkage, solved over its whole travel, through its
/// init wheel centre (the hub point moved by the wheel's offset), and at init the wheel rises per metre of element
/// travel as NGP's pose does (`MR = f x c`, the import's strut-rate factor times the slide axis' vertical part): so
/// the converted rates (`k x f`) carry `k / c` at the wheel and its rate `k / (c MR)` there, NGP's own, which is the
/// rest height and wheel rate the linkage keeps at init.
#[test]
fn every_pack_runs_its_strut_linkage_with_ngp_s_rate_at_init() {
    let roots: Vec<std::path::PathBuf> = match std::env::var_os("RBR_CAR_PACKS") {
        Some(v) => std::env::split_paths(&v).collect(),
        None => match std::env::var_os("RBR_RSF") {
            Some(r) => vec![std::path::PathBuf::from(r).join("rsfdata/cars")],
            None => {
                eprintln!("RBR_CAR_PACKS/RBR_RSF unset: skipped");
                return;
            }
        },
    };
    let (mut worst, mut count) = (0.0f64, 0);
    // The linkage's own road-wheel lock (the inner wheel's at full rack), the check a stated `road_wheel_lock_rad`
    // would be held to on these cars: no pack states one.
    let mut locks = (f32::MAX, f32::MIN);
    for root in roots {
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        let mut paths: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir()).collect();
        paths.sort();
        for path in paths {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let files = rbr_ngp_car::read_dir(&path).unwrap();
            let spec = rbr_ngp_car::import(&name, &files).unwrap().car;
            let factors = rbr_ngp_car::strut_rates::factors(&files)["tarmac"];
            let car = rerbr_car_physics::build(&spec).unwrap_or_else(|e| panic!("{name}: {e}"));
            for (w, factor) in factors.iter().enumerate() {
                let k = car.kinematics(w);
                assert_eq!(k.source, rerbr_car_physics::kinematics::Source::Strut, "{name} {w}");
                assert!(k.extrapolated < 4, "{name} {w}: {} nodes past the linkage's reach", k.extrapolated);
                let pose = spec.suspension[w].at_init.as_ref().unwrap();
                let off = spec.tyres[w / 2].hub_offset.unwrap();
                let centre: Vec<f64> = (0..3).map(|i| pose.hub[i] + off * pose.spin_axis[i]).collect();
                let read = k.at(0.0, 0.0);
                for (i, c) in centre.iter().enumerate() {
                    assert!((f64::from(read.centre[i]) - c).abs() < 1e-5, "{name} {w}: centre");
                }
                let mr = factor * pose.strut_slide_axis.unwrap()[2];
                let rel = (f64::from(read.j.z) / mr - 1.0).abs();
                worst = worst.max(rel);
                count += 1;
                assert!(rel < 0.01, "{name} {w}: J_z {} against NGP's {mr}", read.j.z);
            }
            let rack_full = spec.steering.rack_travel_at_full_lock().unwrap().abs() as f32;
            let inner = car.kinematics(0).steer_angle(-rack_full).max(-car.kinematics(1).steer_angle(rack_full));
            assert!((0.3..1.0).contains(&inner), "{name}: inner lock {inner} rad");
            locks = (locks.0.min(inner), locks.1.max(inner));
            // Rates stated at the wheel (AC's element, ratio 1) on this strut: the travel is the wheel's at init.
            let mut at_wheel = spec.clone();
            for s in &mut at_wheel.suspension {
                s.motion_ratio_at_init = Some(1.0);
            }
            let car = rerbr_car_physics::build(&at_wheel).unwrap_or_else(|e| panic!("{name} at the wheel: {e}"));
            for w in 0..4 {
                let read = car.kinematics(w).at(0.0, 0.0);
                assert!((read.j.z - 1.0).abs() < 1e-4, "{name} {w} at the wheel: J_z {}", read.j.z);
            }
        }
    }
    eprintln!("{count} corners: J_z at init within {:.2e} of NGP's motion ratio", worst);
    eprintln!("inner road-wheel lock {:.3}..{:.3} rad", locks.0, locks.1);
}

/// A step that loses a hub's or a tyre's state puts it back and counts it, so a run on the car can say so.
#[test]
fn a_lost_state_is_counted() {
    use rerbr_car_contract::{GroundHit, SurfaceRead, WorldQuery};
    use rerbr_tyre_model::wheel::{Force, Input, Tyre};
    /// Ground too far up for a finite push on the hubs.
    struct Overhead;
    impl WorldQuery for Overhead {
        fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
            FlatPlane.ground(from, dir, len).map(|hit| GroundHit { point: [hit.point[0], hit.point[1], 1e38], ..hit })
        }
        fn surface(&self, tag: u32) -> SurfaceRead {
            FlatPlane.surface(tag)
        }
    }
    let mut car = common::build("curve");
    car.settle(STEP, &mut FlatPlane, 1.0);
    assert!(car.resets().none(), "{:?}", car.resets());
    car.step(STEP, &CarControl::default(), &mut Overhead);
    assert!(car.resets().hubs > 0, "{:?}", car.resets());

    struct Losing;
    impl Tyre for Losing {
        fn reset(&mut self) {}
        fn contact(&mut self, _: &Input) -> Force {
            Force { lost: true, ..Force::default() }
        }
    }
    let options = rerbr_car_physics::BuildOptions {
        tyres: std::array::from_fn(|_| Box::new(Losing) as Box<dyn Tyre>),
        ..Default::default()
    };
    let mut car = rerbr_car_physics::build_with(&synthetic(), options).unwrap();
    car.step(STEP, &CarControl::default(), &mut FlatPlane);
    assert_eq!((car.resets().hubs, car.resets().tyres), (0, 4));
}

/// The tyre sees one grip: the surface's static level, whatever its kinetic one is, in its own kinetic over static.
/// The brush's sliding friction is fitted to locked-wheel data, so the material's kinetic over static would count the
/// slide's loss twice; a tyre calibrated on a surface with a kinetic level under its static one (the catalogue's) is
/// given the same proportion on a hard class, not the whole grip as its kinetic level; on a loose class (a locked wheel's
/// wedge) it is the whole grip.
#[test]
fn the_tyres_get_the_surface_s_static_friction_as_their_grip() {
    use rerbr_tyre_model::wheel::{Force, Input, Tyre};
    use std::{cell::Cell, rc::Rc};
    struct Spy(Rc<Cell<(f32, f32)>>, f32);
    impl Tyre for Spy {
        fn kinetic_over_static(&self) -> f32 {
            self.1
        }
        fn reset(&mut self) {}
        fn contact(&mut self, x: &Input) -> Force {
            self.0.set((x.surface.friction_static, x.surface.friction_kinetic));
            Force::default()
        }
    }
    struct Kinetic(u32);
    impl rerbr_car_contract::WorldQuery for Kinetic {
        fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<rerbr_car_contract::GroundHit> {
            FlatPlane.ground(from, dir, len)
        }
        fn surface(&self, tag: u32) -> rerbr_car_contract::SurfaceRead {
            rerbr_car_contract::SurfaceRead {
                class: self.0,
                friction_static: 1.3,
                friction_kinetic: 0.4,
                ..FlatPlane.surface(tag)
            }
        }
    }
    let seen = Rc::new(Cell::new((0.0, 0.0)));
    let options = rerbr_car_physics::BuildOptions {
        tyres: std::array::from_fn(|_| Box::new(Spy(seen.clone(), 1.0)) as Box<dyn Tyre>),
        ..Default::default()
    };
    let mut car = rerbr_car_physics::build_with(&synthetic(), options).unwrap();
    car.step(STEP, &CarControl::default(), &mut Kinetic(2));
    assert_eq!(seen.get(), (1.3, 1.3));
    let options = rerbr_car_physics::BuildOptions {
        tyres: std::array::from_fn(|_| Box::new(Spy(seen.clone(), 0.8)) as Box<dyn Tyre>),
        ..Default::default()
    };
    let mut car = rerbr_car_physics::build_with(&synthetic(), options).unwrap();
    car.step(STEP, &CarControl::default(), &mut Kinetic(2));
    assert_eq!(seen.get(), (1.3, 1.3 * 0.8));
    // A loose class (gravel 1, snow 3, ice and grass 5) keeps the one grip as both levels, whatever the tyre's proportion.
    for class in [1, 3, 5] {
        car.step(STEP, &CarControl::default(), &mut Kinetic(class));
        assert_eq!(seen.get(), (1.3, 1.3), "class {class}");
    }
}
