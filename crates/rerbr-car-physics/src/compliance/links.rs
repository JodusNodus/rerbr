//! Small motions of the upright at design ride height with the rack fixed. The five link lengths and
//! the height of the spring seat constrain its pose. The rod ends move in translation only. Bush
//! torsion, arm flex and changes of the leverage with travel or steer are omitted.

use super::Mode;
use crate::kinematics::constraint_row;
use glam::DVec3;
use rbr_car_spec::{linkage::eliminate, TrackRod};

fn directions(links: &[TrackRod; 5]) -> Result<[DVec3; 5], String> {
    let mut along = [DVec3::ZERO; 5];
    for (i, link) in links.iter().enumerate() {
        along[i] = (DVec3::from_array(link.outer) - DVec3::from_array(link.inner))
            .try_normalize()
            .ok_or_else(|| format!("bush {i} has no link direction"))?;
    }
    Ok(along)
}

/// Independent links. A unit pull along the rod moves its inner end by `n_i / k_i` on each compliant
/// ISO axis. Only displacement along the rod changes the position of the upright to first order.
pub(super) fn modes(links: [TrackRod; 5], centre: DVec3, stiffness: [[f64; 3]; 5]) -> Result<[Mode; 5], String> {
    let n = directions(&links)?;
    let mut compliance = [0.0; 5];
    for (i, rates) in stiffness.into_iter().enumerate() {
        for (axis, k) in n[i].to_array().into_iter().zip(rates) {
            if !k.is_finite() || k < 0.0 {
                return Err(format!("bush {i} needs finite nonnegative stiffness"));
            }
            // A zero entry denotes a rigid direction.
            if k > 0.0 {
                compliance[i] += axis * axis / k;
            }
        }
    }
    solve(links, centre, n, compliance, [0.0; 2])
}

/// A rigid arm keeps its two pivot centres a fixed distance apart. The bushes move independently
/// across the pivot axis, but share one axial displacement with both axial springs in parallel.
/// Both legs also pull on the same isotropic ball joint. Each tie rod end has one such joint.
pub(super) fn wishbone_modes(
    links: [TrackRod; 5],
    centre: DVec3,
    arms: [[f64; 2]; 2],
    ball_stiffness: f64,
) -> Result<[Mode; 5], String> {
    if !ball_stiffness.is_finite() || ball_stiffness < 0.0 {
        return Err("ball joint stiffness must be finite and nonnegative".into());
    }
    let ball = if ball_stiffness == 0.0 { 0.0 } else { ball_stiffness.recip() };
    let n = directions(&links)?;
    let mut compliance = [0.0; 5];
    let mut coupled = [0.0; 2];
    for (arm, [axial, radial]) in arms.into_iter().enumerate() {
        if !axial.is_finite() || !radial.is_finite() || axial <= 0.0 || radial <= 0.0 {
            return Err("wishbone bushes need finite positive axial and radial stiffness".into());
        }
        let (a, b) = (2 * arm, 2 * arm + 1);
        if links[a].outer != links[b].outer {
            return Err("a wishbone's two legs must share a ball joint".into());
        }
        let h = (DVec3::from_array(links[b].inner) - DVec3::from_array(links[a].inner))
            .try_normalize()
            .ok_or("wishbone bushes have no pivot axis")?;
        for i in [a, b] {
            compliance[i] = n[i].cross(h).length_squared() / radial + n[i].dot(h).powi(2) / (2.0 * axial) + ball;
        }
        coupled[arm] = n[a].dot(h) * n[b].dot(h) / (2.0 * axial) + n[a].dot(n[b]) * ball;
    }
    compliance[4] = 2.0 * ball;
    solve(links, centre, n, compliance, coupled)
}

/// Decompose the compliance between link forces and extensions into independent springs. In each
/// coupled pair the first spring changes both lengths. The second takes the remaining compliance
/// of the second leg (LDLᵀ). Each column of L gives the length changes for a unit spring extension.
fn solve(
    links: [TrackRod; 5],
    centre: DVec3,
    n: [DVec3; 5],
    mut compliance: [f64; 5],
    coupled: [f64; 2],
) -> Result<[Mode; 5], String> {
    let mut rows = [[0.0; 7]; 6];
    for (i, link) in links.iter().enumerate() {
        rows[i] = constraint_row(DVec3::from_array(link.outer) - centre, n[i], 0.0);
    }
    rows[5] = constraint_row(DVec3::from_array(links[0].outer) - centre, DVec3::Z, 0.0);
    let mut modes = [Mode::default(); 5];
    for (i, mode) in modes.iter_mut().enumerate() {
        let mut system = rows;
        system[i][6] = 1.0;
        if i < 4 && i.is_multiple_of(2) && coupled[i / 2] != 0.0 {
            let cross = coupled[i / 2];
            system[i + 1][6] = cross / compliance[i];
            compliance[i + 1] -= cross * system[i + 1][6];
        }
        // By virtual work the dot product of this hub motion with the applied force and moment
        // gives the load on this spring. Hold the spring seat as in the rigid steering solve.
        mode.motion = eliminate(&mut system).ok_or("the bushes' links do not locate the wheel")?;
        mode.compliance = compliance[i];
        if !mode.compliance.is_finite() || mode.compliance < 0.0 {
            return Err(format!("bush {i} gives an invalid deflection"));
        }
    }
    Ok(modes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compliance::{Compliance, Deflection, Load};
    use glam::Vec3;

    fn response(modes: &[Mode; 5], force: Vec3, moment: Vec3) -> Deflection {
        Deflection::from_components(Compliance::new(modes).unwrap().response(Load { force, moment }))
    }

    // Synthetic five-link, with a diagonal first link and a tie rod behind the axle.
    const CENTRE: DVec3 = DVec3::new(2.6, 0.8, 0.31);
    const LINKS: [TrackRod; 5] = [
        TrackRod { inner: [2.30, 0.35, 0.21], outer: [2.60, 0.75, 0.21] },
        TrackRod { inner: [2.78, 0.31, 0.19], outer: [2.56, 0.76, 0.18] },
        TrackRod { inner: [2.75, 0.41, 0.46], outer: [2.64, 0.70, 0.43] },
        TrackRod { inner: [2.46, 0.42, 0.42], outer: [2.58, 0.77, 0.45] },
        TrackRod { inner: [2.47, 0.35, 0.22], outer: [2.50, 0.76, 0.31] },
    ];

    // Apply the force at one joint and measure that joint's displacement.
    fn pull(modes: &[Mode; 5], joint: [f64; 3], force: Vec3) -> Vec3 {
        let r = (DVec3::from_array(joint) - CENTRE).as_vec3();
        let d = response(modes, force, r.cross(force));
        d.translation + d.rotation.cross(r)
    }

    #[test]
    fn a_diagonal_pull_moves_only_the_soft_axis_of_the_inner_joint() {
        // The pull through the first rod has 300 N along X. That moves the bush 1 mm forward,
        // of which the 3-4-5 rod sees 0.6 mm. Its other two axes and the other links are rigid.
        let mut rates = [[0.0; 3]; 5];
        rates[0][0] = 300_000.0;
        let modes = modes(LINKS, CENTRE, rates).unwrap();
        let force = Vec3::new(300.0, 400.0, 0.0);
        let moved = pull(&modes, LINKS[0].outer, force);
        assert!((force.normalize().dot(moved) - 0.0006).abs() < 1e-8);
    }

    #[test]
    fn the_lower_arm_shares_axial_load_and_turns_against_its_radial_bushes() {
        let mut links = LINKS;
        // Horizontal lower arm. From the midpoint of the two pivots to the ball joint and to
        // each pivot are equal lever arms. The pivot axis is X.
        links[0].inner = [2.4, 0.55, 0.21];
        links[1].inner = [2.8, 0.55, 0.21];
        links[1].outer = links[0].outer;
        links[3].outer = links[2].outer;
        let seat = links[0].outer;
        for (ball, extra) in [(0.0, 0.0), (10e6, 0.0001)] {
            let modes = wishbone_modes(links, CENTRE, [[1e6, 2e6]; 2], ball).unwrap();
            // A lateral pull loads both radial springs equally. A longitudinal pull gives
            // 500 N axial at each pivot plus an opposing pair of 500 N radial for its torque.
            let side = pull(&modes, seat, 1000.0 * Vec3::Y);
            let ahead = pull(&modes, seat, 1000.0 * Vec3::X);
            assert!(side.abs_diff_eq(Vec3::Y * (0.00025 + extra), 1e-8));
            assert!(ahead.abs_diff_eq(Vec3::X * (0.00075 + extra), 1e-8));
            let tie = links[4];
            let along = (DVec3::from_array(tie.outer) - DVec3::from_array(tie.inner)).normalize().as_vec3();
            let moved = pull(&modes, tie.outer, 1000.0 * along);
            assert!((moved.dot(along) - 2.0 * extra).abs() < 1e-8);
        }
    }

    #[test]
    fn bad_stiffness_and_unlocated_uprights_fail_the_build() {
        for k in [-1.0, f64::NAN, f64::INFINITY] {
            let mut rates = [[1e6; 3]; 5];
            rates[3][2] = k;
            assert!(modes(LINKS, CENTRE, rates).is_err());
        }
        let mut links = LINKS;
        links[2] = links[1];
        assert!(modes(links, CENTRE, [[1e6; 3]; 5]).is_err());
        links[2].inner = links[2].outer;
        assert!(modes(links, CENTRE, [[1e6; 3]; 5]).is_err());
    }
}
