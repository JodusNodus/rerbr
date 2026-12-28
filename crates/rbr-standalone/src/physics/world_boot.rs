//! A stage booted without a car answers the world's queries as the boot with NGP's car does.
use rbr_world::StageWorld;
use rerbr_car_contract::WorldQuery;

use crate::test_boots::{on_rsf, Ready, FIESTA};

/// RSF 504, 345 and 615 booted both ways: the ground under a grid of rays round the start (the points, normals, tags,
/// blends, wetness and soil depth), the scenery's objects and the surfaces' values are equal, the stage's start is the
/// held car's boot position (before its settle), and along the whole drive line the line itself, the ground's rays,
/// its triangles and the brake walls answer alike.
#[test]
fn a_stage_without_a_car_answers_as_the_boot_with_one() {
    for stage in [504, 345, 615] {
        stage_both_ways(stage);
    }
}

fn stage_both_ways(rsf_stage: u32) {
    let args = format!("--autopilot /tmp/x --boot --rsf-stage {rsf_stage} --physics physical");
    on_rsf(FIESTA, &args, |Ready { data, name, stage, race }| {
        let (held, _) = crate::physics::boot_playback(&data, &stage, &name, &race, false).unwrap();
        let (handle, image) = crate::physics::boot_world(&data, &stage, &name, &race).unwrap();
        let held_handle = held.runner.world_handle();
        let (a, b) = (StageWorld::new(&held_handle), StageWorld::new(&handle));
        let pose = held_handle.car_pose.expect("the held boot's car pose");
        // The car's boot position is the start location's, until its settle moves it a few centimetres.
        assert!(
            (0..3).all(|k| (pose.position[k] - image.start.0[k]).abs() < 0.2),
            "start {:?} against the boot's car at {:?}",
            image.start,
            pose.position
        );
        let (mut hits, mut differ) = (0, Vec::new());
        for i in -20..20 {
            for j in -20..20 {
                let from =
                    [pose.position[0] + i as f32 * 3.0, pose.position[1] + j as f32 * 3.0, pose.position[2] + 5.0];
                let (x, y) = (a.ground(from, [0.0, 0.0, -1.0], 20.0), b.ground(from, [0.0, 0.0, -1.0], 20.0));
                hits += x.is_some() as u32;
                if x != y {
                    differ.push(format!("{from:?}: {x:?} against {y:?}"));
                }
            }
        }
        assert!(hits > 1000, "{hits} rays hit the ground");
        assert!(differ.is_empty(), "{} of {hits} rays differ, the first: {}", differ.len(), differ[0]);
        let (held_objects, objects) = (held_handle.scenery(), handle.scenery());
        assert!(held_objects.len() > 1000, "{} objects", held_objects.len());
        assert_eq!(held_objects, objects);
        for tag in 0..=255u32 {
            assert_eq!(a.surface(tag), b.surface(tag), "{rsf_stage}: surface {tag}");
        }
        // Along the whole drive line, every 20 m to its end (where its point stops moving).
        let (mut last, mut points, mut triangles) = (None, 0, (Vec::new(), Vec::new()));
        for k in 0..2500 {
            let at = k as f32 * 20.0;
            let p = held_handle.drive_line_point(at);
            assert_eq!(p, handle.drive_line_point(at), "{rsf_stage}: line at {at} m");
            if last == Some(p) {
                break;
            }
            last = Some(p);
            points += 1;
            for i in -1..=1 {
                for j in -1..=1 {
                    let (x, y) = (p[0] + i as f32 * 4.0, p[1] + j as f32 * 4.0);
                    let from = [x, y, p[2] + 5.0];
                    let down = [0.0, 0.0, -1.0];
                    assert_eq!(
                        a.ground(from, down, 20.0),
                        b.ground(from, down, 20.0),
                        "{rsf_stage}: ground at {from:?}"
                    );
                    assert_eq!(a.brake_wall([x, y]), b.brake_wall([x, y]), "{rsf_stage}: brake wall at {x}, {y}");
                }
            }
            let (low, high) = ([p[0] - 3.0, p[1] - 3.0, p[2] - 3.0], [p[0] + 3.0, p[1] + 3.0, p[2] + 3.0]);
            a.ground_triangles(low, high, &mut triangles.0);
            b.ground_triangles(low, high, &mut triangles.1);
            assert_eq!(triangles.0, triangles.1, "{rsf_stage}: ground triangles at {p:?}");
        }
        assert!(points > 100, "{rsf_stage}: {points} drive line points");
    });
}
