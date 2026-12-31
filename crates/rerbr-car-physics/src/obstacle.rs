//! A wheel against what stands beside the ground under it (`notes/physical-damage.md` "Wheels against rocks and kerbs"): the
//! tyre's own vertical curve pushes it off the obstacle, and the suspension's arms hold the wheel against that push up to
//! their strength. Past it they give, and the wheel moves back in the body.

use glam::Vec3;
use rerbr_car_contract::WheelObstacle;

/// The most an arm carries across the car before it bends, N per kg of the car's mass (40 kN on 1250 kg). A guess: two
/// Group A arms are calculated to yield first at 11 to 20 pushed back and at 25 to 50 sideways
/// (`vsb-2015-favorit-gra-front-suspension`), and to bend by centimetres takes more. One value stands for both ways.
pub const ARM_STRENGTH: f32 = 32.0;
/// How far the wheel moves back in the body before it is against it and the body takes the push, m. A guess: behind a
/// front tyre are 0.05 to 0.13 m to the arch (photos of seven rally cars), and the tyre and the sheet there give some
/// more. Under 0.12 m no single hit would break an arm (`ARM_BREAKS`, where the damage is kept).
pub const GIVE_MAX: f32 = 0.15;
/// How fast a wheel nothing pushes comes back from its give, m/s. A setting of ours: what a bent arm keeps of the give
/// is its damage, and this only takes the wheel there without a jump.
pub const GIVE_RETURN: f32 = 1.0;
/// The tyre's and the rim's sliding friction on rock, kerb and wood. A guess: tyres slide at 0.55 to 0.75 on crushed
/// rock and at 0.45 to 0.9 on wet to dry concrete and asphalt (`marks-2008-skid-uncertainty`), a car's body on concrete
/// at 0.3 to 0.4 (`warner-1983-sae830612`).
const FRICTION: f32 = 0.6;

/// Where a wheel presses on an obstacle: the point, the direction it pushes the wheel and the tyre's deflection there.
/// Along the axle an edge's point is the pressure's middle ([`middle`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Press {
    pub point: Vec3,
    pub normal: Vec3,
    pub deflection: f32,
}

/// `obstacle` about the sprung centre `origin`, world axes.
pub(crate) fn about(obstacle: WheelObstacle, origin: glam::DVec3) -> WheelObstacle {
    let shift = |p: [f32; 3]| (Vec3::from_array(p).as_dvec3() - origin).as_vec3().to_array();
    match obstacle {
        WheelObstacle::Tread(line) => WheelObstacle::Tread(line.map(shift)),
        WheelObstacle::Side { at, outer } => WheelObstacle::Side { at: shift(at), outer },
        WheelObstacle::Face { at, normal, reach } => WheelObstacle::Face { at: shift(at), normal, reach },
        WheelObstacle::Ground { at, normal, reach, under } => {
            WheelObstacle::Ground { at: shift(at), normal, reach, under }
        }
    }
}

/// How `obstacle` presses on the wheel at `centre` with its unit `axle` out of the car; none while it does not touch.
pub(crate) fn press(obstacle: &WheelObstacle, centre: Vec3, axle: Vec3, radius: f32, half_width: f32) -> Option<Press> {
    let (point, normal, deflection) = match *obstacle {
        WheelObstacle::Tread(line) => {
            let [a, b] = line.map(Vec3::from_array);
            let across = |v: Vec3| v - axle * axle.dot(v);
            let (from, along) = (across(a - centre), across(b - a));
            let t = (-from.dot(along) / along.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let near = from + along * t;
            let distance = near.length();
            let point = a.lerp(b, t);
            let spread = a.lerp(b, middle(from, along, axle, radius)) - point;
            (point + axle * axle.dot(spread), -near.try_normalize()?, radius - distance)
        }
        WheelObstacle::Side { at, outer } => {
            let at = Vec3::from_array(at);
            let out = if outer { axle } else { -axle };
            (at, -out, half_width - out.dot(at - centre))
        }
        WheelObstacle::Face { at, normal, reach } | WheelObstacle::Ground { at, normal, reach, .. } => {
            let (at, normal) = (Vec3::from_array(at), Vec3::from_array(normal));
            (at, normal, reach - normal.dot(centre - at))
        }
    };
    (deflection > 0.0).then_some(Press { point, normal, deflection })
}

/// Where along the edge `from + along t` (`t` 0 to 1, across the axle, from it) the push of a tread of `radius` has its
/// middle: the mean of the part inside the tread by its depth. An edge along the axle presses the whole width alike,
/// where no point of it is nearer the axle than another.
fn middle(from: Vec3, along: Vec3, axle: Vec3, radius: f32) -> f32 {
    let u = axle.any_orthonormal_vector();
    let seen = |v: Vec3| [u.dot(v), axle.cross(u).dot(v)];
    let [start, end] = WheelObstacle::pressed(seen(from), seen(along), radius);
    let mid = 0.5 * (start + end);
    let depth = |t: f32| (radius - (from + along * t).length()).max(0.0);
    // Simpson's rule for the depth and its moment.
    let [first, most, last] = [depth(start), 4.0 * depth(mid), depth(end)];
    let whole = first + most + last;
    if whole > 0.0 {
        (start * first + mid * most + end * last) / whole
    } else {
        mid
    }
}

/// The friction (N) on a wheel pressed with `force` whose surface slides over the obstacle at `slip` (m/s): against the
/// slide, and never more than stops it in the step `dt` (`mass`, the wheel's at its rim).
pub(crate) fn friction(slip: Vec3, force: f32, mass: f32, dt: f32) -> Vec3 {
    let speed = slip.length();
    if speed < 1e-4 {
        return Vec3::ZERO;
    }
    slip * (-(FRICTION * force).min(speed * mass / dt) / speed)
}

/// The wheel's give after the arm yielded under a push along the unit `push` (body axes) that the tyre has to be `over`
/// metres less deflected along to carry no more than the arm.
pub(crate) fn yielded(give: Vec3, push: Vec3, over: f32) -> Vec3 {
    let level = push.with_z(0.0);
    (give + level * (over / level.length_squared().max(0.01))).clamp_length_max(GIVE_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edge_presses_from_its_nearest_point_and_a_face_along_the_axle() {
        let line = WheelObstacle::Tread([[0.0, -0.24, -0.9], [0.0, -0.24, -0.18]]);
        let p = press(&line, Vec3::ZERO, Vec3::X, 0.32, 0.1).unwrap();
        assert!((p.deflection - 0.02).abs() < 1e-5 && (p.point - Vec3::new(0.0, -0.24, -0.18)).length() < 1e-5);
        assert!((p.normal - Vec3::new(0.0, 0.8, 0.6)).length() < 1e-5);
        assert!(press(&line, Vec3::new(0.0, 0.1, 0.0), Vec3::X, 0.32, 0.1).is_none());
        let side = WheelObstacle::Side { at: [0.07, 0.0, -0.3], outer: true };
        let p = press(&side, Vec3::ZERO, Vec3::X, 0.32, 0.1).unwrap();
        assert!((p.deflection - 0.03).abs() < 1e-6 && p.normal == -Vec3::X);
        let normal = Vec3::new(-0.8, 0.6, 0.0);
        let wall = WheelObstacle::Face { at: [0.1, -0.2, 0.1], normal: normal.to_array(), reach: 0.25 };
        let p = press(&wall, Vec3::ZERO, Vec3::X, 0.32, 0.1).unwrap();
        assert!((p.deflection - 0.05).abs() < 1e-6 && p.normal == normal);
        assert!(press(&wall, normal * 0.06, Vec3::X, 0.32, 0.1).is_none());
    }

    #[test]
    fn an_edge_along_the_axle_presses_in_its_middle_whichever_way_it_runs() {
        let at = |a: f32, b: f32, tilt: f32| {
            let line = WheelObstacle::Tread([[a, tilt * a, -0.3], [b, tilt * b, -0.3]]);
            press(&line, Vec3::ZERO, Vec3::X, 0.32, 0.1).unwrap().point.x
        };
        assert!(at(-0.1, 0.1, 0.0).abs() < 1e-5 && at(0.1, -0.1, 0.0).abs() < 1e-5);
        // Half under the tread: the middle of that half. Leaning a little: a little off the middle, no jump.
        assert!((at(0.0, 0.1, 0.0) - 0.05).abs() < 1e-5);
        assert!(at(-0.1, 0.1, 0.01).abs() < 0.01);
        // Its corner alone in the tread: near the corner.
        let corner = WheelObstacle::Tread([[0.02, 0.0, -0.31], [0.1, 0.0, -0.4]]);
        let x = press(&corner, Vec3::ZERO, Vec3::X, 0.32, 0.1).unwrap().point.x;
        assert!(x > 0.02 && x < 0.025, "{x}");
    }

    #[test]
    fn friction_opposes_the_slide_and_at_most_stops_it() {
        assert_eq!(friction(Vec3::Y * 10.0, 1000.0, 10.0, 0.001), Vec3::Y * -600.0);
        assert!((friction(Vec3::Y * 0.01, 1000.0, 10.0, 0.001) - Vec3::Y * -100.0).length() < 1e-3);
    }

    #[test]
    fn a_yielding_arm_takes_the_tyre_s_deflection_back_and_ends_at_the_body() {
        let push = Vec3::new(-0.8, 0.0, 0.6);
        let give = yielded(Vec3::ZERO, push, 0.04);
        assert!((give.dot(push) - 0.04).abs() < 1e-6 && give.z == 0.0);
        assert!((yielded(give, push, 1.0).length() - GIVE_MAX).abs() < 1e-6);
    }
}
