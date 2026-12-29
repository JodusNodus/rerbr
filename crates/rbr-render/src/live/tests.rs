use super::*;
use rbr_recording::live::Records;
use rbr_recording::MAGIC;

#[test]
fn hud_labels_the_gears_and_converts_units() {
    let hud = |gear| Hud { gear, engine_speed: 100.0, speed: 10.0, ..Hud::default() };
    let labels: Vec<String> = (0..4).map(|g| hud(g).gear_label()).collect();
    assert_eq!(labels, ["R", "N", "1", "2"]);
    assert!((hud(2).rpm() - 954.93).abs() < 0.01);
    assert!((hud(2).kmh() - 36.0).abs() < 1e-4);
}

#[test]
fn the_hud_takes_its_records_where_an_answer_has_them() {
    let mut frame: Vec<u8> = [MAGIC, 1, 2, 1, 0].into_iter().flat_map(u32::to_le_bytes).collect();
    frame.resize(HEADER_BYTES + CONTROL_BYTES + WHEELS * rbr_recording::WHEEL_BYTES, 0);
    let race = RaceHud { time: 16.5, countdown: -3.0, penalties: 10.0, running: true, jump_start: false };
    let hud = rbr_recording::hud::Hud { gear: 2, engine_speed: 300.0, speed: 12.0, race: Some(race) };
    let mut answer = Answer { frame, hud, damage: Damage::default(), records: Records::default(), poses: Vec::new() };
    let bare = Hud { gear: 2, engine_speed: 300.0, speed: 12.0, race: Some(race), ..Hud::default() };
    assert_eq!(Hud::of(&answer), Ok(bare));

    let camera = Camera { mode: rbr_recording::camera::MODE_START_ORBIT, angle: 2.5 };
    let damage = CarriedDamage::default();
    answer.records.push(&Dash { battery: 12.5, ..Dash::default() });
    answer.records.push(&camera);
    answer.records.push(&Steering { force: 0.5, surface: None });
    answer.records.push(&Carried(damage.to_bytes()));
    let full = Hud {
        force: Some(0.5),
        camera: Some(camera),
        volts: Some(12.5),
        car: Some(CarStatus::of(&damage, Rules::Ngp)),
        ..bare
    };
    assert_eq!(Hud::of(&answer), Ok(full));
    let mut broken = Answer { records: Records::default(), ..answer };
    broken.records.push(&Carried(vec![0; 3]));
    assert!(Hud::of(&broken).is_err());
}
