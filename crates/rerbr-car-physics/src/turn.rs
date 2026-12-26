//! Turns by an angle, the same on every system: `libm`'s sine and cosine (glam's are the system's own), in `DQuat`, which
//! is plain arithmetic everywhere (glam's `Quat` rounds one way on x86 and another on ARM).

use glam::{DQuat, DVec3};

/// The turn by `angle` (rad) about the unit `axis`.
pub(crate) fn about(axis: DVec3, angle: f64) -> DQuat {
    let (s, c) = libm::sincos(0.5 * angle);
    DQuat::from_vec4((axis * s).extend(c))
}

/// The turn by the vector `v`: its length (rad) about its direction.
pub(crate) fn by(v: DVec3) -> DQuat {
    let angle = v.length();
    if angle == 0.0 {
        return DQuat::IDENTITY;
    }
    about(v / angle, angle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_is_glam_s() {
        let v = DVec3::new(0.3, -1.2, 0.7);
        assert!(by(v).abs_diff_eq(DQuat::from_scaled_axis(v), 1e-15));
        assert!(about(DVec3::Z, 0.4).abs_diff_eq(DQuat::from_rotation_z(0.4), 1e-15));
        assert_eq!(by(DVec3::ZERO), DQuat::IDENTITY);
    }
}
