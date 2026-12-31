//! What damaged parts do to the car's physics (`docs/physical-reference.md` "Damage"): each a physical change of the part,
//! set as [`Effects`] by whatever keeps the car's damage ([`crate::Car::set_damage_effects`]). The game's rules say which
//! part is damaged and by how much (`rerbr-car-damage`); this module says what that does to a car: a top mount moved on the
//! body (the strut's camber follows from the linkage), a tie rod shortened (toe), a hub bent (the wheel wobbles), a
//! driveshaft gone (its wheel off the drive), a differential open, the clutch and the gearbox worn, the gear actuator, the
//! front brake circuit and the starter gone. No effects, no change: an undamaged car steps as it was built, to the bit.

use crate::driveline::DriveFx;
use crate::kinematics::StrutDamage;
use glam::Vec3;

/// How far a top mount moves along each of its two axes at full damage, m: the game's `TopMountMaxDeformUp` and
/// `TopMountMaxDeformSide`, 0.05 of every wheel of the 1.02 cars and the 102 installed RSF packs. The up axis is the car's
/// up; the side axis points inboard (the pack's `vecTopMountDeformSideAxis_RF` points at the car's centre line on all four
/// wheels).
pub const TOP_MOUNT_DEFORM: f64 = 0.05;
/// How much a steering rod shortens at full damage, m (the game's: `rbr-physics` `wheel::refresh`,
/// `STEERING_DAMAGE_SCALE`: 0.015 of the damage word shortens the rod).
pub const STEERING_ROD_SHORTENING: f64 = 0.015;
/// The largest tilt of a wobbling axle, rad, at a hub damage of one half or more (the game's: `rbr-physics`
/// `wheel::axes`, `WOBBLE_TILT`: `0.07 x clamp(2 x damage, -1, 1)`).
pub const WOBBLE_TILT: f32 = 0.07;
/// How far a bent control arm leaves the lower ball joint from its place at full damage, m, back and inboard. A guess:
/// the wheel still turns, and behind a front tyre are 0.05 to 0.13 m to the arch (photos of seven rally cars).
pub const CONTROL_ARM_BEND: [f64; 2] = [0.06, 0.02];
/// How far the wheel of a broken control arm folds, rad: its front out, and its top in. A guess: 0.25 rad puts the
/// front edge of a 0.3 m wheel some 7 cm out and its rear edge as far in.
pub const FOLD: [f64; 2] = [0.25, 0.2];
/// The torque a gearbox holds a gear against when it is whole, N·m (the game's gear band, `+-10000` by the constructor's
/// default, which the gearbox's factor scales: `rbr-physics` `engine_driveline::drive_worker::gear_band_guard`).
pub const GEARBOX_BAND: f32 = 10_000.0;

/// The damage of a car's parts as the physics reads it. Wheels are `[LF, RF, LR, RR]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effects {
    /// Each wheel's top mount, 0 (whole) to 1 (moved the full [`TOP_MOUNT_DEFORM`]), along the up axis and the side axis.
    pub top_mount: [[f32; 2]; 4],
    /// Each wheel's steering rod, 0 to 1 of [`STEERING_ROD_SHORTENING`] shorter.
    pub steering_rod: [f32; 4],
    /// Each wheel's control arm, 0 (whole) to 1 (broken): the ball joint moves back and in by [`CONTROL_ARM_BEND`]; at 1 the
    /// wheel folds ([`FOLD`]), rubs in its arch and is off the drive.
    pub control_arm: [f32; 4],
    /// Each wheel's hub, -1 to 1: the axle wobbles by [`WOBBLE_TILT`] times twice this (to one).
    pub hub: [f32; 4],
    /// A driveshaft is gone.
    pub driveshaft_gone: [bool; 4],
    /// A differential is open (centre, front, rear), whatever it was built as but locked.
    pub diff_open: [bool; 3],
    /// The clutch's capacity as a fraction of the built one.
    pub clutch: f32,
    /// The gearbox's factor, 1 whole to 0 gone: it holds a gear against [`GEARBOX_BAND`] times this.
    pub gearbox: f32,
    /// The gear actuator is gone: no gear is selected from here on.
    pub gear_actuator_gone: bool,
    /// The front brake circuit is gone: the front wheels have no brakes.
    pub front_brake_circuit_gone: bool,
    /// The starter is gone: a stalled engine is not turned over.
    pub starter_gone: bool,
}

impl Effects {
    /// A car with no damage.
    pub const NONE: Effects = Effects {
        top_mount: [[0.0; 2]; 4],
        steering_rod: [0.0; 4],
        control_arm: [0.0; 4],
        hub: [0.0; 4],
        driveshaft_gone: [false; 4],
        diff_open: [false; 3],
        clutch: 1.0,
        gearbox: 1.0,
        gear_actuator_gone: false,
        front_brake_circuit_gone: false,
        starter_gone: false,
    };

    pub fn is_none(&self) -> bool {
        *self == Effects::NONE
    }

    /// Whether each wheel's control arm is broken.
    pub fn broken_arm(&self) -> [bool; 4] {
        self.control_arm.map(|a| a >= 1.0)
    }

    /// Corner `corner`'s strut parts as damage left them: the top mount moved up and inboard (`side` +1 for a left wheel),
    /// the rod shorter, the ball joint back and in.
    pub(crate) fn strut(&self, corner: usize, side: f32) -> StrutDamage {
        let unit = |x: f32| f64::from(x.clamp(0.0, 1.0));
        let [up, across] = self.top_mount[corner];
        let arm = unit(self.control_arm[corner]);
        let [back, inboard] = CONTROL_ARM_BEND.map(|d| d * arm);
        StrutDamage {
            ball_joint_move: [-back, -f64::from(side) * inboard, 0.0],
            fold: if arm >= 1.0 { FOLD } else { [0.0; 2] },
            top_mount_move: [0.0, -f64::from(side) * unit(across) * TOP_MOUNT_DEFORM, unit(up) * TOP_MOUNT_DEFORM],
            rod_shorter: unit(self.steering_rod[corner]) * STEERING_ROD_SHORTENING,
            other_mount_rise: 0.0,
        }
    }

    /// The drive's part ([`DriveFx`]).
    pub(crate) fn drive(&self) -> DriveFx {
        DriveFx {
            shaft_gone: std::array::from_fn(|i| self.driveshaft_gone[i] || self.broken_arm()[i]),
            rubs: self.broken_arm(),
            diff_open: self.diff_open,
            clutch: self.clutch.clamp(0.0, 1.0),
            gearbox_limit: if self.gearbox >= 1.0 { f32::INFINITY } else { GEARBOX_BAND * self.gearbox.max(0.0) },
            actuator_gone: self.gear_actuator_gone,
            starter_gone: self.starter_gone,
        }
    }
}

impl Default for Effects {
    fn default() -> Self {
        Effects::NONE
    }
}

/// A bent hub's spin axis: `spin` (unit, out of the car) tilted by [`WOBBLE_TILT`] times `clamp(2 x hub, -1, 1)` in a
/// direction that turns with the wheel's roll angle `roll`, so the wheel's axle sweeps a cone as it turns. A whole hub
/// (0) leaves it.
pub(crate) fn wobbled(spin: Vec3, hub: f32, roll: f32) -> Vec3 {
    if hub == 0.0 {
        return spin;
    }
    let tilt = WOBBLE_TILT * (2.0 * hub).clamp(-1.0, 1.0);
    // Two unit directions across the axle: the one level with the ground and the one that is up-ish.
    let level = Vec3::Z.cross(spin).normalize_or_zero();
    let up = spin.cross(level);
    (spin + (level * libm::cosf(roll) + up * libm::sinf(roll)) * tilt).normalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_damage_is_no_effect() {
        let fx = Effects::NONE;
        assert!(fx.is_none() && fx == Effects::default());
        assert_eq!(fx.drive(), DriveFx::NONE);
        assert_eq!(fx.strut(0, 1.0), StrutDamage::default());
        let spin = Vec3::new(0.01, 1.0, -0.03).normalize();
        assert_eq!(wobbled(spin, 0.0, 1.3), spin);
    }

    #[test]
    fn a_top_mount_moves_inboard_and_up_and_a_rod_shortens() {
        let fx = Effects {
            top_mount: [[1.0, 1.0], [0.0, 0.5], [0.0; 2], [0.0; 2]],
            steering_rod: [1.0; 4],
            ..Effects::NONE
        };
        let left = fx.strut(0, 1.0);
        assert_eq!(left.top_mount_move, [0.0, -TOP_MOUNT_DEFORM, TOP_MOUNT_DEFORM]);
        assert_eq!(left.rod_shorter, STEERING_ROD_SHORTENING);
        // The right wheel's inboard is +y.
        assert_eq!(fx.strut(1, -1.0).top_mount_move, [0.0, 0.5 * TOP_MOUNT_DEFORM, 0.0]);
    }

    #[test]
    fn a_worn_gearbox_holds_a_gear_against_its_factor_of_the_band() {
        assert_eq!(Effects { gearbox: 0.4, ..Effects::NONE }.drive().gearbox_limit, 0.4 * GEARBOX_BAND);
        assert_eq!(Effects { gearbox: 0.0, ..Effects::NONE }.drive().gearbox_limit, 0.0);
        assert!(Effects::NONE.drive().gearbox_limit.is_infinite());
    }

    #[test]
    fn the_wobble_tilts_the_axle_by_its_amplitude_and_sweeps_with_the_roll() {
        let spin = Vec3::Y;
        for hub in [0.5, 1.0, -0.5] {
            let angle = |roll: f32| wobbled(spin, hub, roll).angle_between(spin);
            for roll in [0.0f32, 1.0, 2.5, 4.0] {
                assert!((angle(roll) - WOBBLE_TILT).abs() < 2e-3, "hub {hub} roll {roll}: {}", angle(roll));
            }
            assert!(wobbled(spin, hub, 0.0).distance(wobbled(spin, hub, std::f32::consts::PI)) > 0.1);
        }
        // Under a half of damage the tilt is the proportion.
        assert!((wobbled(spin, 0.25, 0.0).angle_between(spin) - 0.5 * WOBBLE_TILT).abs() < 2e-3);
    }
}
