//! `RBR_DATA` (and `RBR_RSF`, `RBR_RECORDINGS`): our in-car crew sits in every retail car and every car model of an
//! RSF install, the steering wheel is found, the driver's arms are told from the rest of him, his hands reach the
//! car's wheel, the crew keeps the stage characters' textures, and the tanner drive's gear changes move the driver's
//! hand to the stick and back.

use rbr_formats::data::Data;
use rbr_render::car;
use rbr_render::characters::crew::Move;
use rbr_render::characters::incar::{Crew, Drawn};
use rbr_render::characters::Characters;
use rbr_render::playback::Drive;
use rbr_render::stage::{self, Selection};
use std::path::PathBuf;

const CARS: [&str; 8] = ["ACCENT", "COROLLA", "IMPREZA00", "IMPREZA03", "LANCER_EVO_VII", "PEUGEOT_206", "XSARA", "ZR"];

#[test]
fn the_crew_sits_in_every_retail_car_and_its_wheel_is_found() {
    let Some(data) = Data::from_env() else { return };
    let mut stage = stage::load(&data.install().join("Maps"), "track-54_E", Selection::default()).expect("stage");
    for name in CARS {
        let crew = Crew::load(&data, name, &mut stage).unwrap_or_else(|e| panic!("{name}: {e}"));
        let node = car::node_place(&data, name, "i_steeringwheel")
            .expect("node place")
            .unwrap_or_else(|| panic!("{name}: no i_steeringwheel"));
        let turn = crew.wheel_turn().unwrap_or_else(|| panic!("{name}: no i_steeringwheel"));
        // The wheel turns about its node: the node stays where it is (steer 0, so the turn is the identity).
        assert!((turn.transform_point3(node) - node).length() < 1e-4, "{name}: the wheel leaves its node");
        let interior = car::load(&data, name, glam::Mat4::IDENTITY, car::Set::Interior, false).expect("interior");
        let wheels: Vec<_> = interior
            .meshes
            .iter()
            .zip(&interior.damage)
            .filter(|(_, effect)| effect.steering)
            .filter_map(|(m, _)| m.bounds.map(|b| (b.half_extent, m.vertices.len())))
            .collect();
        eprintln!("{name}: gear stick {}, wheel meshes {wheels:?}", crew.has_stick());
        // The cockpit's driver is his arms alone: some of his faces, the co-driver whole.
        let [whole, codriver] = crew.triangles([Drawn::Whole; 2]);
        let [arms, same] = crew.triangles([Drawn::Arms, Drawn::Whole]);
        assert!(arms > 100 && arms < whole / 2, "{name}: {arms} of the driver's {whole} triangles are his arms");
        assert_eq!((same, crew.triangles([Drawn::Hidden; 2])), (codriver, [0, 0]));
        // Every 1.02 car is left-hand drive: the right hand changes gear.
        assert_eq!(crew.stick_hand(), 1, "{name}");
        reaches(name, &crew);
        clears(name, crew);
        assert!(wheels.iter().any(|(half, _)| (half.x - 0.18).abs() < 0.01), "{name}: no rim at the wheel");
    }
}

/// The driver's arms keep clear of the rim (6 cm between the centre lines: the tube and the sleeve) at every turn
/// of a 540-degree wheel, the hands carried round to 50 degrees and the rim sliding under them past it.
fn clears(name: &str, mut crew: Crew) {
    crew.set_wheel_lock(540);
    let turns = [-1.0, -0.4, -0.185, -0.11, 0.0, 0.11, 0.185, 0.4, 1.0];
    let least = turns.map(|steer| crew.rim_clearance(steer, 0.06));
    eprintln!("{name}: arms from the rim at {turns:?} of 270 degrees: {least:.3?} m");
    assert!(least.iter().all(|&d| d > 0.06), "{name}: an arm meets the rim: {least:?}");
}

/// The driver's hands reach the car's wheel (within 2 cm of his arm's length); reported either way.
fn reaches(name: &str, crew: &Crew) {
    let (hands, reach) = crew.reach();
    eprintln!(
        "{name}: hands from the shoulders at rest {:.3} {:.3}, on this wheel {:.3} {:.3}, reach {reach:.3}",
        hands[0].0, hands[1].0, hands[0].1, hands[1].1
    );
    for (_, wanted) in hands {
        assert!(wanted < reach + 0.02, "{name}: the wheel is {wanted:.3} m from the shoulder, the arm {reach:.3}");
    }
}

/// Every car model in an RSF install's `Cars` folder (`RBR_RSF`): the crew loads and the driver reaches the wheel
/// (108 installed here, 2026-12-03, one right-hand drive: MAZDA_323_BFMR).
#[test]
fn the_crew_sits_in_every_rsf_car_model() {
    let (Some(data), Some(root)) = (Data::from_env(), std::env::var_os("RBR_RSF").map(PathBuf::from)) else { return };
    let rsf = Data::new(root.clone(), None);
    let mut stage = stage::load(&data.install().join("Maps"), "track-54_E", Selection::default()).expect("stage");
    let mut folders: Vec<String> = std::fs::read_dir(root.join("Cars"))
        .expect("Cars")
        .filter_map(Result::ok)
        // A folder without a model is an RSF car not installed.
        .filter(|e| {
            std::fs::read_dir(e.path()).is_ok_and(|mut d| {
                d.any(|f| f.is_ok_and(|f| f.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("sgc"))))
            })
        })
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    folders.sort();
    let (mut sat, mut right) = (0, Vec::new());
    for name in &folders {
        match Crew::load(&rsf, name, &mut stage) {
            Ok(crew) => {
                reaches(name, &crew);
                sat += 1;
                if crew.stick_hand() == 0 {
                    right.push(name.clone());
                }
            }
            Err(e) => eprintln!("{name}: no crew: {e}"),
        }
    }
    eprintln!("{sat} of {} cars seat the crew; right-hand drive (left hand on the stick): {right:?}", folders.len());
    assert_eq!(sat, folders.len());
}

#[test]
fn the_crew_keeps_the_stage_characters_textures() {
    let Some(data) = Data::from_env() else { return };
    let mut stage = stage::load(&data.install().join("Maps"), "track-54_E", Selection::default()).expect("stage");
    Characters::load(&data, "track-54_E", &mut stage).expect("characters");
    let before = stage.textures.clone();
    Crew::load(&data, "COROLLA", &mut stage).expect("crew");
    for (key, texture) in &before {
        assert_eq!(stage.textures[key].request, texture.request, "{key:?}");
    }
    assert!(stage.textures.len() > before.len());
}

#[test]
fn tanner_gear_changes_move_the_hand_to_the_stick_and_back() {
    let (Some(data), Ok(recordings)) = (Data::from_env(), std::env::var("RBR_RECORDINGS")) else { return };
    let mut stage = stage::load(&data.install().join("Maps"), "track-54_E", Selection::default()).expect("stage");
    let mut crew = Crew::load(&data, "COROLLA", &mut stage).expect("crew");
    assert!(crew.has_stick());
    assert_eq!((crew.settings().to_gear, crew.settings().to_gear_pushed), (0.28, 0.14));
    let drive = Drive::parse(&std::fs::read(format!("{recordings}/drive-tanner-corolla.bin")).unwrap()).unwrap();
    let (mut flagged, mut pushes, mut was_pushing) = (0, 0, false);
    let mut moves = std::collections::BTreeSet::new();
    for (end, sample) in drive.frames() {
        flagged += usize::from(sample.control[5].to_bits() & 3 != 0);
        crew.step(end, sample);
        let playing = crew.playing();
        if let Some((entry, _)) = playing {
            moves.insert(format!("{:?}", entry.mv));
        }
        let pushing = playing.is_some_and(|(e, _)| e.mv == Move::GearPush);
        pushes += usize::from(pushing && !was_pushing);
        was_pushing = pushing;
    }
    // 17 flagged steps; changes less than a move apart share one trip to the stick.
    assert_eq!(flagged, 17);
    assert!((10..=17).contains(&pushes), "{pushes} pushes");
    assert!(crew.playing().is_none(), "the hand ends on the wheel");
    // No handbrake on this drive.
    assert_eq!(moves.into_iter().collect::<Vec<_>>(), ["GearPush", "WheelToGear"]);
}
