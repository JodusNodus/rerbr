//! `geometry_check AC_CAR_DIR NGP_PACK_DIR`: the keys `geometry::wheel_geometry` makes of an AC car against the keys of
//! an NGP pack of the same real car (a research comparison; the pack is only read). Prints, per axle, the wheel centre,
//! camber, toe and track at rest and their change over +-80 mm of travel for both.
use rbr_ac_cars::{
    car::AcCar,
    source::{CarData, Prefer},
};
use rbr_ngp_car::{
    geometry::{pose, wheel_geometry, WheelGeometry, V3},
    lsp_patch::Lsp,
};
use std::path::Path;

fn num(l: &Lsp, path: &[&str], key: &str) -> Result<f64, String> {
    l.get(path, key)?.split_whitespace().next().and_then(|t| t.parse().ok()).ok_or_else(|| key.to_string())
}
fn vec3(l: &Lsp, path: &[&str], key: &str) -> Result<V3, String> {
    let v: Vec<f64> = l.get(path, key)?.split_whitespace().filter_map(|t| t.parse().ok()).collect();
    <V3>::try_from(v).map_err(|_| key.to_owned())
}

/// The pack's wheel geometry and its static travel by the spring's balance of the wheel's share of the weight.
fn pack(dir: &Path) -> Result<([WheelGeometry; 4], [f64; 2], f64), String> {
    let rd = |f: &str| std::fs::read_to_string(dir.join(f)).map(Lsp::new).map_err(|e| format!("{f}: {e}"));
    let (common, tarmac, setup, opts) =
        (rd("common.lsp")?, rd("tarmac.lsp")?, rd("setups/d_tarmac.lsp")?, rd("r_tarmac.lsp")?);
    let mut out = Vec::new();
    let mut statics = [0.0; 2];
    let mass = 1.0 / num(&common, &[], "InverseMass")?;
    let cg_y = vec3(&common, &[], "vecCenterOfGravity")?[1];
    let wb = vec3(&tarmac, &["CAR_WHEEL_LB"], "vecDriveAxleJointPos_VF")?[1]
        - vec3(&tarmac, &["CAR_WHEEL_LF"], "vecDriveAxleJointPos_VF")?[1];
    let front = (vec3(&tarmac, &["CAR_WHEEL_LB"], "vecDriveAxleJointPos_VF")?[1] - cg_y) / wb;
    let hub_offset = num(&tarmac, &["CAR_WHEEL_LF", "Tyre"], "HubOffset_NGP")?;
    for (i, (w, s, sd, o)) in [
        ("CAR_WHEEL_LF", "WheelLF", "SpringDamperLF", "WheelOptionsLF"),
        ("CAR_WHEEL_RF", "WheelRF", "SpringDamperRF", "WheelOptionsRF"),
        ("CAR_WHEEL_LB", "WheelLB", "SpringDamperLB", "WheelOptionsLB"),
        ("CAR_WHEEL_RB", "WheelRB", "SpringDamperRB", "WheelOptionsRB"),
    ]
    .into_iter()
    .enumerate()
    {
        let slot = num(&setup, &[s], "TopMountSlot")? as u32;
        let wp = [w];
        let g = WheelGeometry {
            side: if i % 2 == 0 { 1.0 } else { -1.0 },
            drive_axle_joint_pos: vec3(&tarmac, &wp, "vecDriveAxleJointPos_VF")?,
            drive_axle_mount_offset: num(&tarmac, &wp, "DriveAxleMountOffset")?,
            steering_axis: vec3(&tarmac, &wp, "vecSteeringAxis_VF")?,
            wishbone_length: num(&tarmac, &wp, "WishboneLength")?,
            joint_mount: vec3(&tarmac, &wp, "vecJointMount_VF")?,
            joint_axis: vec3(&tarmac, &wp, "vecJointAxis_VF")?,
            steering_mount: vec3(&tarmac, &wp, "vecSteeringMount_VF")?,
            strut_rod_mount: vec3(&tarmac, &wp, "vecStrutRodMount_SF")?,
            strut_hub_point: vec3(&tarmac, &wp, "vecStrutHubPoint_SF")?,
            strut_hub_axis: vec3(&tarmac, &wp, "vecStrutHubAxis_SF")?,
            strut_dim_x: num(&tarmac, &wp, "StrutDimX")?,
            strut_dim_z: num(&tarmac, &wp, "StrutDimZ")?,
            wishbone_sign: num(&tarmac, &wp, "WishboneSign")?,
            steering_sign: num(&tarmac, &wp, "SteeringSign")?,
            pos_offset: [0.0; 3],
            top_mount_deform_up_axis: [0.0, 0.0, 1.0],
            top_mount_deform_side_axis: [0.0; 3],
            top_mount_max_deform_side: 0.05,
            top_mount_max_deform_up: 0.05,
            top_mount_slot: slot,
            steering_rod_length: num(&setup, &[s], "SteeringRodLength")?,
            strut_platform_height: num(&setup, &[s], "StrutPlatformHeight")?,
            wheel_axis_inclination: num(&setup, &[s], "WheelAxisInclination")?,
            top_mount: vec3(&opts, &[o], &format!("vecTopMount{slot:02}"))?,
            hub_offset,
            static_travel: 0.0,
            fit: Default::default(),
        };
        // The balance: `rate x (free - (travel - helper_min)) = load x (dtravel/dz)`, helper spring in series below its span.
        if i % 2 == 0 {
            let share = if i < 2 { front } else { 1.0 - front };
            let load = mass * 9.81 * share / 2.0;
            let (k, free, hmin, hl, hr) = (
                num(&setup, &[sd], "SpringStiffness")?,
                num(&setup, &[sd], "SpringLength")?,
                num(&setup, &[sd], "HelperSpringMinLength")?,
                num(&setup, &[sd], "HelperSpringLength")?,
                num(&setup, &[sd], "HelperSpringStiffness")?,
            );
            let spring = |t: f64| {
                let s = (free - (t - hmin)) * k;
                if (hl - hmin) * hr <= s {
                    s
                } else {
                    k * hr / (k + hr) * ((hl + free) - t)
                }
            };
            let mut t = 0.0;
            for n in 0..1000 {
                t = -0.1 + 0.001 * n as f64;
                let dz = (pose(&g, t + 1e-4, 0.0).wheel_centre[2] - pose(&g, t - 1e-4, 0.0).wheel_centre[2]) / 2e-4;
                if spring(t) <= load * -dz {
                    break;
                }
            }
            statics[i / 2] = t;
        }
        out.push(g);
    }
    let radius = num(&common, &[], "EffWheelRadius")?;
    Ok((<[WheelGeometry; 4]>::try_from(out).unwrap(), statics, radius))
}

/// One summary line: rest camber, toe, track, then the change of camber, toe-out and track for 40 mm of bump and droop,
/// and the steering gain.
fn sum(label: &str, g: &WheelGeometry, t0: f64) -> String {
    let b = pose(g, t0, 0.0);
    let d = |bump: f64| pose(g, t0 - bump, 0.0);
    let (up, down) = (d(0.04), d(-0.04));
    format!(
        "SUM {label:<7} rest cam {:+.2} toe {:+.2} track {:.3} | 40 mm bump: dcam {:+.2} dtoe {:+.2} dtrack {:+.1} mm | 40 mm droop: dcam {:+.2} dtoe {:+.2} dtrack {:+.1} mm | steer {:+.3} deg/mm",
        b.camber_deg(),
        b.toe_out_deg(),
        2.0 * b.wheel_centre[0].abs(),
        up.camber_deg() - b.camber_deg(),
        up.toe_out_deg() - b.toe_out_deg(),
        2000.0 * (up.wheel_centre[0].abs() - b.wheel_centre[0].abs()),
        down.camber_deg() - b.camber_deg(),
        down.toe_out_deg() - b.toe_out_deg(),
        2000.0 * (down.wheel_centre[0].abs() - b.wheel_centre[0].abs()),
        rbr_ngp_car::geometry::steering_gain(g) / 1000.0
    )
}

fn row(name: &str, g: &WheelGeometry, t0: f64, ground: f64) {
    println!(
        "  {name:<4} steering gain {:+.3} deg/mm (left, per +x rack)",
        rbr_ngp_car::geometry::steering_gain(g) / 1000.0
    );
    let base = pose(g, t0, 0.0);
    println!(
        "  {name:<4} t0 {t0:.3} centre {:+.3} {:+.3} {:+.3} (height {:.3}) camber {:+.2} toe-out {:+.2} track {:.3}",
        base.wheel_centre[0],
        base.wheel_centre[1],
        base.wheel_centre[2],
        base.wheel_centre[2] - ground,
        base.camber_deg(),
        base.toe_out_deg(),
        2.0 * base.wheel_centre[0].abs()
    );
    let mut line = String::from("       bump mm:   ");
    for d in [-80, -40, 0, 40, 80] {
        line += &format!("{d:>+7}");
    }
    println!("{line}");
    for (label, f) in [
        ("dcamber deg ", (|p: &rbr_ngp_car::geometry::Pose| p.camber_deg()) as fn(&_) -> f64),
        ("dtoe-out deg", |p| p.toe_out_deg()),
        ("dtrack mm   ", |p| 2000.0 * p.wheel_centre[0].abs()),
        ("dheight mm  ", |p| 1000.0 * p.wheel_centre[2]),
    ] {
        let b = f(&base);
        let mut line = format!("       {label}");
        for d in [-80, -40, 0, 40, 80] {
            // Bump (positive mm) shortens the strut.
            let p = pose(g, t0 - d as f64 / 1000.0, 0.0);
            line += &format!("{:>+7.2}", f(&p) - b);
        }
        println!("{line}");
    }
}

/// The converted keys against AC's linkage solved as rigid bodies, at wheel-centre heights `bump` mm from rest.
fn truth(car: &AcCar, rear: bool, g: &WheelGeometry) {
    let rest = rbr_ngp_car::geometry::ac_rest(&rbr_ac_cars::spec::to_core(car), rear, g.side, &Default::default());
    let cam = |w: V3| -w[2].asin().to_degrees();
    let toe = |w: V3| w[1].asin().to_degrees();
    println!("       vs AC's linkage solved as rigid bodies (keys - AC):");
    println!(
        "       bump mm        {:>8}{:>8}{:>8}{:>8}{:>8}   [AC: camber / toe-out / track mm at each]",
        -80, -40, 0, 40, 80
    );
    let mut rows = [String::new(), String::new(), String::new()];
    let mut ac = String::new();
    for d in [-80, -40, 0, 40, 80] {
        let Some((c, w)) = rbr_ngp_car::linkage::solve(&rest, d as f64 / 1000.0) else {
            ac += "   (no solve)";
            continue;
        };
        // The travel that puts the keys' wheel at that height.
        let target = c[2];
        let (mut lo, mut hi) = (g.static_travel - 0.2, g.static_travel + 0.2);
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            if pose(g, mid, 0.0).wheel_centre[2] > target {
                lo = mid
            } else {
                hi = mid
            }
        }
        let p = pose(g, lo, 0.0);
        rows[0] += &format!("{:>+8.2}", p.camber_deg() - cam(w));
        rows[1] += &format!("{:>+8.2}", p.toe_out_deg() - toe(w));
        rows[2] += &format!(
            "{:>+8.1}",
            1000.0 * (p.wheel_centre[0] - c[0]).abs() * g.side.signum() * 0.0
                + 1000.0 * (p.wheel_centre[0].abs() - c[0].abs())
        );
        ac += &format!(" [{:+.2} / {:+.2} / {:.0}]", cam(w), toe(w), 2000.0 * c[0].abs());
    }
    println!(
        "       dcamber deg    {}\n       dtoe-out deg   {}\n       dhalf-track mm {}\n      {ac}",
        rows[0], rows[1], rows[2]
    );
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let (car_dir, pack_dir) = (Path::new(&args[1]), Path::new(&args[2]));
    let name = car_dir.file_name().unwrap().to_string_lossy().into_owned();
    let car = AcCar::read(&name, &CarData::open(car_dir, Prefer::Archive)?)?;
    let (ngp, statics, radius) = pack(pack_dir)?;
    let ac = [("front", false), ("rear", true)].map(|(n, rear)| {
        (n, rbr_ngp_car::geometry::axle_geometry(&rbr_ac_cars::spec::to_core(&car), rear, &Default::default()))
    });
    println!(
        "AC {name}: wheelbase {} track {} / {}, static camber {} / {}",
        car.wheelbase, car.front.track, car.rear.track, car.front.static_camber_deg, car.rear.static_camber_deg
    );
    let _ = wheel_geometry;
    for (i, (axle, res)) in ac.iter().enumerate() {
        println!("{axle} axle ({:?})", if i == 0 { car.front.kind } else { car.rear.kind });
        let ng = &ngp[i * 2];
        let ground = pose(ng, statics[i], 0.0).wheel_centre[2] - radius;
        println!(
            " NGP pack (ground z {ground:+.3} by its spring balance; keys: {})",
            rbr_ngp_car::geometry::describe(ng)
        );
        row("NGP", ng, statics[i], ground);
        println!("{}", sum("NGP", ng, statics[i]));
        if let Ok([l, _]) = res {
            println!("{}", sum("AC", l, l.static_travel));
            println!(
                "SUM fit vs AC linkage: camber {:.2} toe {:.2} track {:.1} mm steer {:.3} deg/mm miss {:.2} mm",
                l.fit.camber_deg,
                l.fit.toe_deg,
                l.fit.track_mm,
                l.fit.steer_deg_per_mm,
                1000.0 * l.fit.rest_miss
            );
            println!("SUM travel vs wheel: {:.1} mm", l.fit.travel_mm);
        }
        match res {
            Ok([l, r]) => {
                println!(" AC converted (left; keys: {})", rbr_ngp_car::geometry::describe(l));
                row("AC L", l, l.static_travel, -0.12);
                row("AC R", r, r.static_travel, -0.12);
                truth(&car, i == 1, l);
                truth(&car, i == 1, r);
            }
            Err(e) => println!(" AC: {e}"),
        }
    }
    Ok(())
}
