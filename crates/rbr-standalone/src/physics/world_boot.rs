//! A stage booted without a car answers the world's queries as the boot with NGP's car does.
use std::path::PathBuf;

use rbr_formats::car_pack;
use rbr_physics::step::read::StageWorld;
use rerbr_car_contract::WorldQuery;

use super::on_big_stack;
use crate::stage::stage_data;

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
    let (Some(_), Some(root), Some(ngp)) = (
        rbr_formats::data::Data::from_env().filter(|d| d.patch().is_some()),
        std::env::var_os("RBR_RSF").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("skipping: RBR_DATA, RBR_PATCH, RBR_RSF or RBR_NGP_PHYSICS not set");
        return;
    };
    let argv = format!(
        "--autopilot /tmp/x --boot --rsf-stage {rsf_stage} --rsf-car Ford_Fiesta_Rally2_ngp7 --physics physical --ngp-physics {}",
        ngp.display()
    );
    let env = |name| std::env::var_os(name).map(PathBuf::from);
    let mut args = crate::args::parse(argv.split(' ').map(str::to_owned), env("RBR_DATA"), Some(root)).unwrap();
    on_big_stack(move || {
        let data = rbr_formats::data::Data::new(args.data.clone(), env("RBR_PATCH"));
        let rsf = args.rsf.clone().unwrap();
        let (_, weather) = crate::race::race_weather(&args, rsf.id).unwrap();
        args.stage = rsf.stage(weather.letter_char());
        let stage = stage_data(&data, &args.stage, car_pack::SLOT).unwrap();
        let (data, race) = crate::race::race(&args, data, &stage, car_pack::SLOT).unwrap();
        let (held, _) = crate::physics::boot_playback(&data, &stage, &args.stage, &race, false).unwrap();
        let (unheld, image) = crate::physics::boot_world(&data, &stage, &args.stage, &race).unwrap();
        let (a, b) = (StageWorld::new(&held.runner), StageWorld::new(&unheld.runner));
        let pose = rbr_physics::step::read::car_pose(&held.runner);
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
        let (held_objects, objects) =
            (rbr_physics::step::read::scenery(&held.runner), rbr_physics::step::read::scenery(&unheld.runner));
        assert!(held_objects.len() > 1000, "{} objects", held_objects.len());
        assert_eq!(held_objects, objects);
        for tag in 0..=255u32 {
            assert_eq!(a.surface(tag), b.surface(tag), "{rsf_stage}: surface {tag}");
        }
        // Along the whole drive line, every 20 m to its end (where its point stops moving).
        let (mut last, mut points, mut triangles) = (None, 0, (Vec::new(), Vec::new()));
        for k in 0..2500 {
            let at = k as f32 * 20.0;
            let p = rbr_physics::step::read::drive_line_point(&held.runner, at);
            assert_eq!(p, rbr_physics::step::read::drive_line_point(&unheld.runner, at), "{rsf_stage}: line at {at} m");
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
    })
    .unwrap();
}
