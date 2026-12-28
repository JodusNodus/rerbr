use super::frames::{model_to_body, WHEEL_ROLL_AXIS};
use super::*;
use crate::coords::physics_to_stage;
use crate::damage::{self, Cracks};
use crate::game_camera::Follow;
use crate::views::{CarView, Mount, Mounts};
use glam::{Mat4, Vec3};
use rbr_recording::detach;
use rbr_recording::WHEELS;

#[test]
fn chase_look_default_keeps_the_chase_view_and_turns_around_the_target() {
    let offset = Vec3::new(0.0, 2.0, -6.0);
    assert!((ChaseLook::default().apply(offset) - offset).length() < 1e-5);
    let half_turn = ChaseLook { yaw: std::f32::consts::PI, ..ChaseLook::default() };
    assert!((half_turn.apply(offset) - Vec3::new(0.0, 2.0, 6.0)).length() < 1e-4);
    let mut far = ChaseLook::default();
    far.zoom_by(100.0);
    assert!((far.apply(offset).length() - offset.length() * LOOK_ZOOM_MAX).abs() < 1e-3);
}

const CAR_BYTES: usize = 0x1700;
const WHEEL_BYTES: usize = 0xa00;
/// The car block offsets of the position and the orientation (`rbr_recording::pose`).
const CAR_POSITION: usize = 0x140;
const CAR_ORIENTATION: usize = 0x100;

/// One recorded frame at `x` metres with `substeps` substeps, as `rbr_recording` reads it.
fn frame(post: u32, substeps: u32, x: f32) -> Vec<u8> {
    let mut bytes = Vec::new();
    for word in [rbr_recording::MAGIC, 0, post, substeps, CAR_BYTES as u32] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend(std::iter::repeat_n(0, rbr_recording::CONTROL_BYTES));
    let mut car = vec![0u8; CAR_BYTES];
    car[CAR_POSITION..CAR_POSITION + 4].copy_from_slice(&x.to_le_bytes());
    car[CAR_ORIENTATION + 12..CAR_ORIENTATION + 16].copy_from_slice(&1.0f32.to_le_bytes());
    bytes.extend(car);
    bytes.extend(std::iter::repeat_n(0, WHEELS * WHEEL_BYTES));
    bytes
}

fn playback(frames: &[Vec<u8>]) -> Playback {
    let bytes: Vec<u8> = frames.concat();
    Playback {
        wheels: crate::dirt::Wheels::of([Vec3::ZERO; WHEELS], 0.3),
        drive: Drive::parse(&bytes).unwrap(),
        parts: Vec::new(),
        offset: Vec3::ZERO,
        wheel_shift: [Vec3::ZERO; WHEELS],
        wheel_ride: [Vec3::ZERO; WHEELS],
        clock: 0.0,
        paused: false,
        rate: 1.0,
        interior: false,
        zones: [0.0; damage::ZONES],
        cracks: Cracks::default(),
        lamp_points: Vec::new(),
        reverse: false,
        lamps: Default::default(),
        headlights: lights::Headlights::Main,
        detached: [None; detach::PARTS.len()],
        door_angles: [HINGE_DEFAULT_ANGLE; DOORS],
        turn: None,
        hide_wheel: false,
        cockpit: Default::default(),
        game_chase: Follow::new(crate::game_camera::Settings::default()),
        chase_fov: CHASE_FOV_DEGREES.to_radians(),
        head: crate::head::Head::new(crate::head::DEFAULT_LOCK),
        probe: None,
        mirrors: Vec::new(),
        lead: None,
        staged: None,
    }
}

#[test]
fn model_front_and_up_map_to_the_body_frame() {
    let m = model_to_body();
    assert!(m.transform_vector3(Vec3::NEG_Z).abs_diff_eq(Vec3::NEG_Y, 1e-6));
    assert!(m.transform_vector3(Vec3::Y).abs_diff_eq(Vec3::Z, 1e-6));
    // The model to the stage is a proper rotation, as the static placement is, so the outer faces stay front faces.
    let to_stage = physics_to_stage() * m;
    assert!(!crate::coords::is_mirror(to_stage));
    assert!(!crate::coords::is_mirror(crate::coords::car_to_stage(Vec3::ZERO, Vec3::Z)));
}

#[test]
fn a_live_frame_of_several_periods_says_so() {
    let mut late = frame(2, 3, 0.0);
    let input = rbr_recording::input::Input { frames: 3, ..Default::default() }.to_bytes();
    late[rbr_recording::HEADER_BYTES..rbr_recording::HEADER_BYTES + rbr_recording::CONTROL_BYTES]
        .copy_from_slice(&input);
    let playback = playback(&[frame(1, 1, 0.0), late]);
    assert_eq!((playback.periods(0), playback.periods(1)), (1, 3), "a recording's frame is one period");
}

#[test]
fn physics_frame_maps_to_stage_by_swapping_y_and_z() {
    let p = physics_to_stage().transform_point3(Vec3::new(1.0, 2.0, 3.0));
    assert_eq!(p, Vec3::new(1.0, 3.0, 2.0));
}

#[test]
fn hubs_steer_together_and_lean_in_on_both_sides() {
    // A left turn, with both tops tilted towards the car. The two outward axles have the same Z.
    let forward = Vec3::new(0.6, -0.8, 0.0);
    for (k, side) in [(0, 1.0), (1, -1.0), (2, 1.0), (3, -1.0)] {
        let axle = Vec3::new(0.8 * side, 0.6 * side, 0.1).normalize();
        let hub = wheel_to_body(k, axle);
        assert!(hub.transform_vector3(Vec3::X * side).abs_diff_eq(axle, 1e-6));
        assert!(hub.transform_vector3(Vec3::NEG_Z).abs_diff_eq(forward, 1e-6));
        let top = hub.transform_vector3(Vec3::Y);
        assert!(top.x * side < 0.0 && top.z > 0.99);
        let rolled = hub * Mat4::from_axis_angle(WHEEL_ROLL_AXIS, std::f32::consts::FRAC_PI_2);
        assert!(rolled.transform_vector3(Vec3::Y).abs_diff_eq(forward, 1e-6));
        assert_eq!(wheel_to_body(k, Vec3::X * side), model_to_body());
        assert_eq!(wheel_to_body(k, Vec3::ZERO), model_to_body());
    }
}

#[test]
fn the_body_rides_at_the_physics_height_and_the_wheels_at_theirs() {
    // The Fiesta WRC 2014 on gravel: NGP's tyre centres, its model's (tarmac) nodes and its centre of gravity.
    let centres =
        [(0.8, -1.242, -0.177), (-0.8, -1.242, -0.177), (0.802, 1.24, -0.166), (-0.802, 1.24, -0.166)].map(Vec3::from);
    let nodes =
        [(0.78, 0.196, -2.471), (-0.78, 0.196, -2.471), (0.78, 0.196, 0.016), (-0.78, 0.196, 0.016)].map(Vec3::from);
    let (offset, places) = rest_places(centres, nodes, Some(Vec3::new(0.0, 1.24, -0.31)));
    assert_eq!(offset.z, -0.31);
    for k in 0..WHEELS {
        assert_eq!((places[k].x, places[k].z), (nodes[k].x, centres[k].z));
    }
    // A recording has no root: the wheels keep their nodes, which put the body 5 cm lower over them.
    let (mean, at_nodes) = rest_places(centres, nodes, None);
    assert!((mean.z + 0.3675).abs() < 1e-4 && mean.truncate() == offset.truncate());
    assert!((at_nodes[0].z - (mean.z + 0.196)).abs() < 1e-6);
}

#[test]
fn a_wheel_roll_turns_the_top_forward() {
    // The top of the tyre (model +Y) moves toward the front (model -Z) for a small positive roll.
    let eps = 1e-3;
    let top = Mat4::from_axis_angle(WHEEL_ROLL_AXIS, eps).transform_point3(Vec3::Y);
    assert!(top.z < 0.0, "{top:?}");
}

#[test]
fn chase_has_its_own_field_of_view_and_the_views_the_setting() {
    let mut p = playback(&[frame(10, 1, 0.0)]);
    p.follow_cameras(None, false);
    let mount = |eye: Vec3, near| Mount { eye, target: eye + Vec3::NEG_Z, up: Vec3::Y, near };
    let mounts = Mounts {
        bonnet: mount(Vec3::new(0.0, 0.8, -2.8), 0.08),
        bumper: mount(Vec3::new(0.0, 0.2, -3.4), 0.05),
        cockpit: mount(Vec3::new(0.3, 1.0, -1.2), 0.19),
        rear: 0.9,
        nudges: Default::default(),
    };
    let fov = 50.0f32.to_radians();
    for view in CarView::ALL {
        let lens = p.lens(&mounts, view, ChaseLook::default(), fov);
        let expected = match view {
            CarView::Chase => CHASE_FOV_DEGREES.to_radians(),
            _ => fov,
        };
        assert_eq!(lens.fov, expected, "{view:?}");
        // The horizontal scale is the field of view's at any aspect; the vertical one follows the aspect.
        for aspect in [16.0 / 9.0, 4.0 / 3.0] {
            let projection = lens.projection(aspect);
            assert!((projection.x_axis.x - 1.0 / (expected * 0.5).tan()).abs() < 1e-5, "{view:?}");
            assert!((projection.y_axis.y - aspect * projection.x_axis.x).abs() < 1e-4, "{view:?}");
        }
    }
}

#[test]
fn the_chase_field_of_view_is_a_setting() {
    let mut p = playback(&[frame(10, 1, 0.0)]);
    p.follow_cameras(None, false);
    let mounts = Mounts {
        bonnet: Mount { eye: Vec3::ZERO, target: Vec3::NEG_Z, up: Vec3::Y, near: 0.1 },
        bumper: Mount { eye: Vec3::ZERO, target: Vec3::NEG_Z, up: Vec3::Y, near: 0.1 },
        cockpit: Mount { eye: Vec3::ZERO, target: Vec3::NEG_Z, up: Vec3::Y, near: 0.1 },
        rear: 0.9,
        nudges: Default::default(),
    };
    let fov = |p: &Playback| p.lens(&mounts, CarView::Chase, ChaseLook::default(), 0.5).fov;
    assert_eq!(fov(&p), 65.0f32.to_radians(), "the default is the old fixed one");
    p.chase_fov = 90.0f32.to_radians();
    assert_eq!(fov(&p), 90.0f32.to_radians());
}

#[test]
fn frames_are_read_with_their_drive_time() {
    let p = playback(&[frame(10, 1, 0.0), frame(30, 2, 1.0), frame(31, 1, 2.0)]);
    assert_eq!(p.drive.ends, [1.0, 3.0, 4.0].map(|n| n * f64::from(rbr_recording::STEP_SECONDS)));
    assert_eq!(p.duration(), 4.0 * f64::from(rbr_recording::STEP_SECONDS));
    assert_eq!(p.sample().step, 10);
}

#[test]
fn stepping_and_seeking_move_whole_frames() {
    let mut p = playback(&[frame(10, 1, 0.0), frame(30, 2, 1.0), frame(31, 1, 2.0)]);
    p.step(1);
    assert!(p.paused);
    assert_eq!(p.index(), 1);
    p.step(5);
    assert_eq!(p.index(), 2);
    p.step(-9);
    assert_eq!(p.index(), 0);
    p.seek_to_step(30);
    assert_eq!(p.sample().step, 30);
    p.seek_to_step(999);
    assert_eq!(p.sample().step, 31);
}

#[test]
fn advance_follows_the_rate_and_stops_when_paused() {
    let mut p = playback(&[frame(10, 1, 0.0), frame(30, 2, 1.0), frame(31, 1, 2.0)]);
    p.rate = 2.0;
    p.advance(0.02);
    assert_eq!(p.index(), 2);
    p.restart();
    p.paused = true;
    p.advance(1.0);
    assert_eq!(p.index(), 0);
}

#[test]
fn the_car_is_drawn_at_the_newest_step_until_the_frame_changes() {
    let mut p = playback(&[frame(10, 1, 0.0), frame(15, 1, 1.0)]);
    p.drive.samples[1].car.velocity = [10.0, 0.0, 0.0];
    p.step(1);
    p.lead_to(Some(16));
    assert_eq!(p.shown_step(), 16);
    assert!((p.position().x - (1.0 + 10.0 * p.step_clock().step)).abs() < 1e-5, "{}", p.position());
    p.step(-1);
    assert_eq!((p.shown_step(), p.position().x), (10, 0.0));
    p.lead_to(Some(9));
    assert_eq!(p.shown_step(), 10);
}

#[test]
fn the_position_is_the_body_in_stage_space() {
    let p = playback(&[frame(10, 1, 5.0)]);
    assert_eq!(p.position(), Vec3::new(5.0, 0.0, 0.0));
}

#[test]
fn door_angles_hang_and_reset() {
    let frames = [frame(1, 1, 0.0)];
    let mut p = playback(&frames);
    assert_eq!(p.door_angles, [HINGE_DEFAULT_ANGLE; DOORS]);
    p.set_door_angles(&[detach::DoorAngle { part: 0, angle: 0.5 }]);
    assert_eq!(p.door_angles, [0.5, HINGE_DEFAULT_ANGLE]);
    // A part the car has no door for is ignored.
    p.set_door_angles(&[detach::DoorAngle { part: 9, angle: 1.0 }]);
    assert_eq!(p.door_angles, [0.5, HINGE_DEFAULT_ANGLE]);
    // Without hinged parts the doors sit at the body placement.
    assert_eq!(p.door_placement(0), p.body());
    p.reset(Drive::parse(&frames.concat()).unwrap());
    assert_eq!(p.door_angles, [HINGE_DEFAULT_ANGLE; DOORS]);
}

#[test]
fn a_tyres_round_box_holds_it_however_it_rolls() {
    let centre = Vec3::new(0.8, 0.3, -1.2);
    let vertex = |p: Vec3| Vertex { position: (centre + p).to_array(), ..bytemuck::Zeroable::zeroed() };
    let tyre: Vec<Vertex> = (0..64)
        .flat_map(|k| {
            let a = k as f32 / 64.0 * std::f32::consts::TAU;
            [-0.1, 0.12].map(|x| vertex(Vec3::new(x, 0.3 * a.cos(), 0.25 * a.sin())))
        })
        .collect();
    let round = round_bounds(&tyre, centre).expect("a box");
    assert!((round.center - Vec3::new(0.01, 0.0, 0.0)).length() < 1e-5, "{round:?}");
    assert!((round.half_extent - Vec3::new(0.11, 0.3, 0.3)).length() < 1e-5, "{round:?}");
    for roll in [0.0f32, 0.4, 0.785, 2.0, 5.5] {
        let turn = Mat4::from_axis_angle(WHEEL_ROLL_AXIS, roll) * Mat4::from_translation(-centre);
        for v in &tyre {
            let p = turn.transform_point3(Vec3::from(v.position)) - round.center;
            assert!(p.abs().cmple(round.half_extent + 1e-5).all(), "{roll} {p}");
        }
    }
    assert_eq!(round_bounds(&[], centre), None);
}
