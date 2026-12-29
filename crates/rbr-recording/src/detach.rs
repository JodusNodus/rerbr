//! The detached car parts a live stepping process writes after each damage record (`rbr-standalone --live`), which the
//! viewer draws at their physics poses (rbr-recomp `notes/car-damage-visuals.md`, section 8). Little-endian:
//!
//! ```text
//! u32 tag       'DET1'
//! u32 len       the entries' bytes
//! per entry (32 bytes):
//! u32 part      the index into PARTS
//! f32 position[3]     the body's world position, the physics frame (m)
//! f32 orientation[4]  its world orientation, [x, y, z, w]
//! ```
//!
//! An entry is a detached part whose body is awake: in the physics awake list (`+0x450`) with its parent cleared by the
//! detach. A part that falls asleep is left out, and the viewer keeps its last pose. A reader skips a tag it does not
//! know by its length.

use crate::live::{put, put_pose, Fields, Record};

/// The detachable parts, by their exterior node names (`CAR_PARTS` in `rbr-standalone`): the doors and bonnet (hinged
/// bodies), the exhaust, the bumpers and the wing (mounted bodies). The index is the record's `part`.
pub const PARTS: [&str; 7] = ["e_door_l", "e_door_r", "e_bonnet", "e_exhaust", "e_bumper_f", "e_bumper_b", "e_wing"];

/// The index in [`PARTS`] of the node `name`.
pub fn part_index(name: &str) -> Option<u32> {
    PARTS.iter().position(|&part| part == name).map(|i| i as u32)
}

/// One detached part's body pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartPose {
    pub part: u32,
    pub position: [f32; 3],
    pub orientation: [f32; 4],
}

/// The hinge angle of a door at rest, rad: the angle `rbr_render`'s `HINGE_DEFAULT_ANGLE` hangs a door by when no
/// entry names it, and what a parked car's attached doors read.
pub const DOOR_REST_ANGLE: f32 = 0.01;

/// One attached door's hinge angle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DoorAngle {
    pub part: u32,
    pub angle: f32,
}

/// The part an entry names, where there is one.
fn part(entry: &mut Fields) -> Option<u32> {
    entry.u32().filter(|&part| (part as usize) < PARTS.len())
}

impl Record for Vec<PartPose> {
    const TAG: [u8; 4] = *b"DET1";

    fn write(&self, out: &mut Vec<u8>) {
        for pose in self {
            put_pose(out, pose.part, pose.position, pose.orientation);
        }
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        payload.rest(|entry| Some(PartPose { part: part(entry)?, position: entry.f32s()?, orientation: entry.f32s()? }))
    }
}

/// The attached doors' hinge angles a live stepping process writes after each DET1 record
/// (`rbr-standalone --live`), which the viewer hangs the doors by. Little-endian:
///
/// ```text
/// u32 tag       'DOR1'
/// u32 len       the entries' bytes
/// per entry (8 bytes):
/// u32 part      the index into PARTS (0 or 1, the doors)
/// f32 angle     the hinge angle, rad (the hinged body's +0x3FC)
/// ```
///
/// An entry is an attached door: its hinged body's slot (`CCar` +0x480 + 4 i) is still set. A detached door
/// leaves the record, and the viewer keeps drawing it by its DET1 body.
impl Record for Vec<DoorAngle> {
    const TAG: [u8; 4] = *b"DOR1";

    fn write(&self, out: &mut Vec<u8>) {
        put(out, self.iter().flat_map(|door| [door.part, door.angle.to_bits()]));
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        payload.rest(|entry| Some(DoorAngle { part: part(entry)?, angle: entry.f32()? }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::{from_payload, tests::round_trip};

    #[test]
    fn the_records_round_trip() {
        let poses = vec![
            PartPose { part: 4, position: [1.0, -2.5, 0.25], orientation: [0.0, 0.0, 0.0, 1.0] },
            PartPose { part: 0, position: [0.0; 3], orientation: [0.5, 0.5, 0.5, 0.5] },
        ];
        assert_eq!(round_trip(&poses).len(), 2 * 32);
        round_trip(&Vec::<PartPose>::new());
        let angles = vec![DoorAngle { part: 0, angle: 0.01 }, DoorAngle { part: 1, angle: -0.3957 }];
        assert_eq!(round_trip(&angles).len(), 2 * 8);
        round_trip(&Vec::<DoorAngle>::new());
    }

    #[test]
    fn an_unknown_part_is_refused() {
        let unknown = [PARTS.len() as u8].into_iter().chain([0; 31]).collect::<Vec<u8>>();
        assert!(from_payload::<Vec<PartPose>>(&unknown).is_err());
        assert!(from_payload::<Vec<DoorAngle>>(&unknown[..8]).is_err());
    }

    #[test]
    fn part_names_index_the_record() {
        assert_eq!(part_index("e_bumper_f"), Some(4));
        assert_eq!(part_index("e_body"), None);
    }
}
