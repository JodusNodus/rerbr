use super::*;
use rbr_recording::car::{Driveline, Engine};
use rbr_recording::live::Records;

#[test]
fn hud_labels_the_gears_and_converts_units() {
    let hud = |gear| Hud {
        car: CarState {
            speed: 10.0,
            engine: Engine { speed: 100.0, ..Engine::default() },
            driveline: Driveline { gear, ..Driveline::default() },
            ..CarState::default()
        },
        ..Hud::default()
    };
    let labels: Vec<String> = (0..4).map(|g| hud(g).gear_label()).collect();
    assert_eq!(labels, ["R", "N", "1", "2"]);
    assert!((hud(2).rpm() - 954.93).abs() < 0.01);
    assert!((hud(2).kmh() - 36.0).abs() < 1e-4);
}

#[test]
fn the_hud_takes_its_records_where_an_answer_has_them() {
    let mut answer =
        Answer { pre: 1, substeps: 1, payload: [0; CONTROL_BYTES], records: Records::default(), poses: Vec::new() };
    assert!(Hud::of(&answer).is_err(), "no car");
    let car = CarState { speed: 12.0, ..CarState::default() };
    answer.records.push(&car);
    let bare = Hud { car, ..Hud::default() };
    assert_eq!(Hud::of(&answer), Ok(bare));

    let race = RaceHud { time: 16.5, countdown: -3.0, penalties: 10.0, running: true, jump_start: false };
    let camera = Camera { mode: rbr_recording::camera::MODE_START_ORBIT, angle: 2.5 };
    let damage = CarriedDamage::default();
    answer.records.push(&race);
    answer.records.push(&camera);
    answer.records.push(&Steering { force: 0.5, surface: None });
    let mut broken = answer.clone();
    answer.records.push(&Carried(damage.to_bytes()));
    let status = Some(CarStatus::of(&damage, Rules::Ngp));
    let full = Hud { force: Some(0.5), race: Some(race), camera: Some(camera), status, ..bare };
    assert_eq!(Hud::of(&answer), Ok(full));
    broken.records.push(&Carried(vec![0; 3]));
    assert!(Hud::of(&broken).is_err());
}
