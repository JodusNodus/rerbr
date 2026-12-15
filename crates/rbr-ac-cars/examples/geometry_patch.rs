//! `geometry_patch AC_CAR_DIR PACK_DIR front|rear|both [HUB_OFFSET]`: writes the converted suspension keys of an AC car
//! into a copy of an NGP pack (all three surfaces), for running them in the physics next to the pack's own geometry.
//! Never point it at a player's folder: it edits in place.
use rbr_ac_cars::{
    car::AcCar,
    source::{CarData, Prefer},
};
use rbr_ngp_car::{
    geometry::{axle_geometry, pose, spring_free_length, Params, WheelGeometry, V3},
    lsp_patch::Lsp,
};
use std::path::Path;

fn v(a: V3) -> String {
    format!("{:+.6} {:+.6} {:+.6}", a[0], a[1], a[2])
}

fn edit(path: &Path, f: impl FnOnce(&mut Lsp) -> Result<(), String>) -> Result<(), String> {
    let mut l = Lsp::new(std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?);
    f(&mut l).map_err(|e| format!("{}: {e}", path.display()))?;
    std::fs::write(path, l.text).map_err(|e| e.to_string())
}

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    let (car_dir, pack, which) = (Path::new(&a[1]), Path::new(&a[2]), a[3].as_str());
    let hub_offset: f64 = a.get(4).map_or(Ok(-0.045), |s| s.parse().map_err(|_| "hub offset"))?;
    let name = car_dir.file_name().unwrap().to_string_lossy().into_owned();
    let car = AcCar::read(&name, &CarData::open(car_dir, Prefer::Archive)?)?;
    let params = Params { hub_offset, ..Params::default() };
    let mut g = Vec::new();
    for rear in [false, true] {
        let wanted = which == "both" || (which == "rear") == rear;
        match axle_geometry(&rbr_ac_cars::spec::to_core(&car), rear, &params) {
            Ok(pair) => g.extend(pair),
            Err(e) if wanted => return Err(e),
            Err(_) => g.extend(std::iter::empty()),
        }
    }
    let names = [
        ("CAR_WHEEL_LF", "WheelLF", "WheelOptionsLF"),
        ("CAR_WHEEL_RF", "WheelRF", "WheelOptionsRF"),
        ("CAR_WHEEL_LB", "WheelLB", "WheelOptionsLB"),
        ("CAR_WHEEL_RB", "WheelRB", "WheelOptionsRB"),
    ];
    for (i, (w, s, o)) in names.iter().enumerate() {
        if (which == "front" && i >= 2) || (which == "rear" && i < 2) {
            continue;
        }
        let g: &WheelGeometry = &g[i];
        // The spring's free length that rests the wheel at the geometry's static travel (its share of the weight, over the
        // wheel's rise per metre of travel).
        let spring_key = format!("SpringDamper{}", &s[5..]);
        let dz = (pose(g, g.static_travel + 1e-4, 0.0).wheel_centre[2]
            - pose(g, g.static_travel - 1e-4, 0.0).wheel_centre[2])
            / 2e-4;
        let share = if i < 2 { car.front_weight } else { 1.0 - car.front_weight };
        let force = car.mass * 9.81 * share / 2.0 / -dz;
        for surf in ["tarmac", "gravel", "snow"] {
            edit(&pack.join(format!("{surf}.lsp")), |l| {
                let p = [*w];
                l.set(&p, "vecDriveAxleJointPos_VF", &v(g.drive_axle_joint_pos))?;
                l.set(&p, "WishboneLength", &format!("{:+.6}", g.wishbone_length))?;
                l.set(&p, "vecJointMount_VF", &v(g.joint_mount))?;
                l.set(&p, "vecJointAxis_VF", &v(g.joint_axis))?;
                l.set(&p, "vecSteeringMount_VF", &v(g.steering_mount))?;
                l.set(&p, "vecStrutRodMount_SF", &v(g.strut_rod_mount))?;
                l.set(&p, "vecStrutHubPoint_SF", &v(g.strut_hub_point))?;
                l.set(&p, "StrutDimX", &format!("{:+.6}", g.strut_dim_x))?;
                l.set(&p, "StrutDimZ", &format!("{:+.6}", g.strut_dim_z))?;
                l.set(&p, "WishboneSign", &format!("{:+}", g.wishbone_sign))?;
                l.set(&p, "SteeringSign", &format!("{:+}", g.steering_sign))
            })?;
            edit(&pack.join(format!("setups/d_{surf}.lsp")), |l| {
                let k: f64 = l
                    .get(&[&spring_key], "SpringStiffness")?
                    .split_whitespace()
                    .next()
                    .unwrap()
                    .parse()
                    .map_err(|_| "k")?;
                let hmin: f64 = l
                    .get(&[&spring_key], "HelperSpringMinLength")?
                    .split_whitespace()
                    .next()
                    .unwrap()
                    .parse()
                    .map_err(|_| "h")?;
                l.set(
                    &[&spring_key],
                    "SpringLength",
                    &format!("{:.4}", spring_free_length(force, k, g.static_travel, hmin)),
                )?;
                l.set(&[*s], "TopMountSlot", "0")?;
                l.set(&[*s], "SteeringRodLength", &format!("{:+.6}", g.steering_rod_length))?;
                l.set(&[*s], "StrutPlatformHeight", &format!("{:.6}", g.strut_platform_height))?;
                l.set(&[*s], "WheelAxisInclination", &format!("{:+.6}", g.wheel_axis_inclination))
            })?;
            edit(&pack.join(format!("r_{surf}.lsp")), |l| {
                let p = [*o];
                l.set(&p, "nTopMountPositions", "0")?;
                l.set(&p, "vecTopMount00", &v(g.top_mount))?;
                l.set(&p, "SteeringRodMin", &format!("{:.5}", g.steering_rod_length - 0.01))?;
                l.set(&p, "SteeringRodMax", &format!("{:.5}", g.steering_rod_length + 0.01))?;
                l.set(&p, "WheelAxisInclMin", &format!("{:+.4}", g.wheel_axis_inclination - 0.15))?;
                l.set(&p, "WheelAxisInclMax", &format!("{:+.4}", g.wheel_axis_inclination + 0.15))
            })?;
        }
    }
    Ok(())
}
