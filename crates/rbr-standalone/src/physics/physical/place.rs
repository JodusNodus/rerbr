//! Placement geometry for the physical car: the stage's drive line, the start pose, the lane test, the ground
//! under a placement and the pose at the centre of gravity the game reads.

use rbr_formats::trk::DriveLineRecord;
use rbr_world::drive_line::DriveLinePoint;
use rbr_world::line_search::hermite_point_f32;
use rbr_world::stage::typed::DriveLine;
use rbr_world::StageWorld;
use rbr_world::WorldHandle;
use rerbr_car_contract::{CarPhysics, CarPose, WorldQuery};

/// The typed drive line of the booted stage: the world's held stage line where it holds one, else the line built
/// from the stage's `.trk` records (the same entries).
pub fn drive_line(world: &WorldHandle, track: &[DriveLineRecord]) -> DriveLine {
    let held = world.stage.as_ref().and_then(|s| s.line.as_ref().map(|(_, l)| l.clone()));
    held.unwrap_or_else(|| {
        // The `.trk` records as drive-line entries (`stage::drive_line_entries`, over the records directly).
        let points: Vec<DriveLinePoint> = track
            .iter()
            .map(|r| {
                let v = |k: usize| rbr_world::math::vec::Vec4 {
                    x: r.vectors[k].x,
                    y: r.vectors[k].y,
                    z: r.vectors[k].z,
                    w: 0.0,
                };
                DriveLinePoint {
                    position: v(0),
                    tangent: v(1),
                    distance: r.value,
                    tag: u32::from(r.unknown_u16[0]) << 16 | u32::from(r.unknown_u16[1]),
                }
            })
            .collect();
        rbr_world::stage::typed::Stage::build_drive_line(&points)
    })
}

/// The start pose for `car` on `world` from its boot pose (the stage's start location on a world boot, NGP's car's
/// at the boot otherwise): its position x/y for our centre of gravity (the placement's position is the centre
/// of gravity, ours is the spec's origin on the rear axle), at the car's own init height over the ground
/// sampled under its origin (the pad tests' placement), at rest.
pub fn start_pose(car: &rerbr_car_physics::Car, world: &WorldHandle) -> CarPose {
    let boot = world.start_pose().or(world.car_pose).expect("a booted stage holds its start or NGP's car");
    let cg = boot.rotate(car.body().cg);
    let at = [boot.position[0] - cg[0], boot.position[1] - cg[1], boot.position[2] - cg[2]];
    let world = StageWorld::new(world);
    let ground = world.ground([at[0], at[1], at[2] + 5.0], [0.0, 0.0, -1.0], 10.0);
    let z = ground.map_or(at[2], |hit| hit.point[2] + car.origin_height_at_init());
    CarPose { position: [at[0], at[1], z], orientation: boot.orientation, velocity: [0.0; 3] }
}

/// NGP's lane test on the car at `pose` (at its centre of gravity) whose progress is `hint` on `line`: the lane
/// verdict ([`rbr_world::drive_line::lane_verdict`]) on its offset from the line's point there.
pub(super) fn lane_test(line: &DriveLine, hint: f32, pose: &CarPose) -> u32 {
    let (index, t) = (hint.max(0.0).trunc(), hint.max(0.0).fract());
    let point = hermite_point_f32(line, index as i32, t);
    let v = |a: [f32; 3]| rbr_world::math::vec::Vec3 { x: a[0], y: a[1], z: a[2] };
    let d = v(std::array::from_fn(|i| pose.position[i] - point[i]));
    rbr_world::drive_line::lane_verdict(d, |u| v(pose.rotate([u.x, u.y, u.z])))
}

/// The pose (at the body origin) of `car` standing at rest with its centre of gravity over `centre` (x, y), on the
/// ground found within 10 m above or below it (NGP's vote), facing along `forward`, at the car's own init height (the
/// start's placement). Tilted to the plane fitted through the ground under its four wheels (the face under the centre
/// alone can be a crest's, leaving a wheel hanging and the body on the ground), or to the face under the centre where
/// a wheel has no ground; upright where that is steeper than 60°. `None` without ground under the centre.
pub(super) fn on_ground(
    car: &rerbr_car_physics::Car,
    world: &dyn WorldQuery,
    centre: [f32; 3],
    forward: [f32; 3],
) -> Option<CarPose> {
    use glam::{DQuat, Mat3, Vec3};
    let down = |p: Vec3| world.ground([p.x, p.y, p.z + 10.0], [0.0, 0.0, -1.0], 20.0);
    let hit = down(Vec3::from_array(centre))?;
    let frame = |n: Vec3| {
        let n = if n.z > 0.5 { n } else { Vec3::Z };
        let f = Vec3::from_array(forward);
        let f = (f - n * f.dot(n)).try_normalize()?;
        let (y, z) = (-f, n);
        Some((n, Mat3::from_cols(y.cross(z), y, z)))
    };
    let (n, r) = frame(Vec3::from_array(hit.normal).normalize_or(Vec3::Z))?;
    let at = Vec3::from_array(hit.point);
    let under: Option<Vec<Vec3>> = car
        .wheels()
        .iter()
        .map(|w| down(at + r * Vec3::from_array(w.pose.centre())).map(|h| Vec3::from_array(h.point)))
        .collect();
    let (n, r, at) = match under.and_then(|g| plane(&g)) {
        Some((m, fitted)) => {
            let (n, r) = frame(fitted)?;
            // The fitted plane's point under the centre.
            let d = Vec3::new(at.x - m.x, at.y - m.y, 0.0);
            (n, r, Vec3::new(at.x, at.y, m.z - (fitted.x * d.x + fitted.y * d.y) / fitted.z))
        }
        None => (n, r, at),
    };
    let cg = r * Vec3::from_array(car.body().cg);
    let origin = at + n * car.origin_height_at_init() - Vec3::new(cg.x, cg.y, 0.0);
    let orientation = DQuat::from_mat3(&r.as_dmat3()).to_array().map(|x| x as f32);
    Some(CarPose { position: origin.to_array(), orientation, velocity: [0.0; 3] })
}

/// The least-squares plane `z = m.z + a (x - m.x) + b (y - m.y)` through `points` (their mean `m`) as `m` and its
/// upward unit normal; `None` when the points do not span one.
fn plane(points: &[glam::Vec3]) -> Option<(glam::Vec3, glam::Vec3)> {
    let m = points.iter().sum::<glam::Vec3>() / points.len() as f32;
    let (mut xx, mut xy, mut yy, mut xz, mut yz) = (0.0f32, 0.0, 0.0, 0.0, 0.0);
    for p in points {
        let d = *p - m;
        (xx, xy, yy, xz, yz) = (xx + d.x * d.x, xy + d.x * d.y, yy + d.y * d.y, xz + d.x * d.z, yz + d.y * d.z);
    }
    let det = xx * yy - xy * xy;
    if det.abs() < 1e-6 {
        return None;
    }
    let (a, b) = ((xz * yy - yz * xy) / det, (yz * xx - xz * xy) / det);
    Some((m, glam::Vec3::new(-a, -b, 1.0).normalize()))
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    #[test]
    fn the_rescue_tilts_to_the_plane_under_the_wheels() {
        // Four wheel contacts on a 10 % slope up +x, one 2 cm off it: the plane's normal leans back along -x.
        let g = [
            Vec3::new(1.3, 0.8, 0.13),
            Vec3::new(1.3, -0.8, 0.15),
            Vec3::new(-1.3, 0.8, -0.13),
            Vec3::new(-1.3, -0.8, -0.13),
        ];
        let (m, n) = super::plane(&g).unwrap();
        assert!((m.z - 0.005).abs() < 1e-6, "{m}");
        assert!((n.x / n.z + 0.1038).abs() < 1e-3 && n.y.abs() < 0.01 && n.z > 0.99, "{n}");
        // In a line (no plane): none.
        assert!(super::plane(&[Vec3::ZERO, Vec3::X, Vec3::X * 2.0]).is_none());
    }
}
