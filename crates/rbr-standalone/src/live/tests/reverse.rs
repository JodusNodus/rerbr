//! Reverse from a standstill in live play, through the viewer's input payload: the clutch in, the gear word 0
//! selected, the clutch out with throttle. The car must back up (against where first gear takes it), and the gearbox
//! record the advanced H-shifter reads (GBX1) must offer reverse at rest. And how long that shifter's shifts take.

use super::*;
use rbr_input::shifter::{CarBox, Engagement, Inputs, Shifter, DEFAULT_CLUTCH_THRESHOLD, NEUTRAL};
use rbr_recording::gearbox::Gearbox;
use rbr_recording::input::Input;

/// One step's HUD, its gearbox record and the car's position.
struct Seen {
    hud: Hud,
    gearbox: Gearbox,
    position: [f32; 3],
}

fn step(live: &mut Live, input: Input) -> Seen {
    let answer = live.answer(&input.to_bytes()).unwrap();
    let hud = Hud::read(&mut &answer[FRAME_BYTES..]).unwrap();
    // The record's tag and its length, then its payload (no other record of the answer starts so).
    let tag = [b"GBX1".as_slice(), &44u32.to_le_bytes()].concat();
    let at = answer.windows(8).position(|w| w == tag).expect("a GBX1 record");
    let gearbox = Gearbox::from_payload(&answer[at + 8..at + 52]).unwrap();
    let pose = pose::car_pose(&answer[HEADER_BYTES + CONTROL_BYTES..]).unwrap();
    Seen { hud, gearbox, position: pose.position }
}

/// The car at rest (the countdown's idle), its last step.
fn at_rest(live: &mut Live) -> Seen {
    (0..2600).fold(step(live, Input::default()), |_, _| step(live, Input::default()))
}

/// From a standstill: the clutch in, gear word `gear` selected, the throttle up, then the clutch out over 2 s. How far
/// the car went and which way (its displacement), the HUD gear it held and the GBX1 reverse speed at rest. GBX1's drive
/// speed must carry the direction (the advanced H-shifter lets reverse in while the car rolls backwards).
fn launch(live: &mut Live, gear: u8) -> ([f32; 3], u32, Option<f32>) {
    let idle = Input::default();
    let rest = at_rest(live);
    let (start, reverse_speed) = (rest.position, rest.gearbox.engine_speed(0));
    let clutch = Input { clutch: 1.0, ..idle };
    step(live, Input { flags: 0x04, gear, ..clutch });
    let mut seen = step(live, clutch);
    let mut engaged = 0;
    for k in 0..1000 {
        let clutch = if k < 150 { 1.0 } else { (1.0 - (k - 150) as f32 / 300.0).max(0.0) };
        seen = step(live, Input { clutch, throttle: if k < 150 { 0.7 } else { 0.5 }, ..idle });
        if k == 100 {
            engaged = seen.hud.gear;
        }
    }
    let speed = seen.gearbox.drive_speed;
    assert!(if gear == 0 { speed < -0.5 } else { speed > 0.5 }, "gear word {gear}: drive speed {speed}");
    (std::array::from_fn(|i| seen.position[i] - start[i]), engaged, reverse_speed)
}

/// Reverse goes in, GBX1 offers it, and the car backs up: against first gear's direction, about as far.
fn reverse_backs_up(fiesta: Fiesta) {
    with_fiesta_lives(fiesta, 2, None, None, |mut lives| {
        let (forward, engaged, _) = launch(&mut lives[1], 2);
        assert_eq!(engaged, 2, "first did not go in");
        let (back, engaged, rest) = launch(&mut lives[0], 0);
        assert_eq!(engaged, 0, "reverse did not go in");
        assert!(rest.is_some_and(|speed| speed < 1.0), "GBX1's reverse speed at rest: {rest:?}");
        let along: f32 = (0..3).map(|i| back[i] * forward[i]).sum();
        let (f, b) =
            (forward.map(|v| v * v).iter().sum::<f32>().sqrt(), back.map(|v| v * v).iter().sum::<f32>().sqrt());
        eprintln!("first moved {f:.2} m, reverse {b:.2} m, cosine {:.2}", along / (f * b));
        assert!(f > 0.1 && b > 0.1, "first went {f} m, reverse {b} m");
        assert!(along < 0.0, "reverse drives the way first does: first {forward:?}, reverse {back:?}");
    });
}

/// The advanced H-shifter (the launcher's `h-shifter = advanced`, neutral unbound) takes the car from gear word `from`
/// to `to` at a standstill with the clutch in, as the viewer's frame runs it over the live answer's HUD and GBX1
/// records. The seconds it took.
fn advanced(live: &mut Live, engagement: Engagement, from: u8, to: u8) -> Option<f32> {
    let idle = Input::default();
    let mut seen = at_rest(live);
    if from != NEUTRAL {
        step(live, Input { clutch: 1.0, flags: 0x04, gear: from, ..idle });
        for _ in 0..100 {
            seen = step(live, Input { clutch: 1.0, ..idle });
        }
        assert_eq!(seen.hud.gear, u32::from(from));
    }
    let mut shifter = Shifter::new(CarBox { engagement, sequential: false }, DEFAULT_CLUTCH_THRESHOLD, true);
    let inputs = |seen: &Seen, lever, clutch| Inputs {
        lever,
        engaged: seen.hud.gear as u8,
        clutch,
        throttle: 0.0,
        engine_speed: seen.hud.engine_speed,
        gearbox: Some(seen.gearbox),
    };
    // The clutch out and the lever out of gear for a moment: the shaft turns at the engine's speed.
    for k in 0..50 {
        shifter.update(-1.0 + k as f32 * rbr_recording::STEP_SECONDS, inputs(&seen, None, 0.0));
        seen = step(live, idle);
    }
    // The driver presses the clutch and moves the lever to `to`, and waits.
    for k in 0..1500 {
        let now = k as f32 * rbr_recording::STEP_SECONDS;
        let select = shifter.update(now, inputs(&seen, Some(to), 1.0));
        let control = Input { clutch: 1.0, ..idle };
        seen = step(live, select.map_or(control, |gear| Input { flags: 0x04, gear, ..control }));
        if seen.hud.gear == u32::from(to) {
            return Some(now);
        }
    }
    None
}

/// A synchro box takes reverse once the shaft has spun down, or at once from first; a dog box at once.
fn advanced_reverse(fiesta: Fiesta) {
    with_fiesta_lives(fiesta, 3, None, None, |mut lives| {
        let synchro = advanced(&mut lives[0], Engagement::Synchro, NEUTRAL, 0);
        let from_first = advanced(&mut lives[1], Engagement::Synchro, 2, 0);
        let dog = advanced(&mut lives[2], Engagement::Dog, NEUTRAL, 0);
        eprintln!(
            "reverse in after {synchro:?} s in a synchro box, {from_first:?} s from first, {dog:?} s in a dog box"
        );
        assert!(synchro.is_some_and(|s| (1.0..3.0).contains(&s)), "synchro: {synchro:?}");
        assert!(from_first.is_some_and(|s| s < 1.0), "from first: {from_first:?}");
        assert!(dog.is_some_and(|s| s < 0.5), "dog: {dog:?}");
    });
}

#[test]
fn a_pack_car_backs_up_in_reverse_under_ngp() {
    reverse_backs_up(Fiesta { ngp: true, ..Fiesta::default() });
}

/// Our Golf, a spec car NGP drives through the fill's pack (its reverse row was written positive: NGP drove forward in
/// reverse). Ignored: the installed Golf's `car.json` carries the namespace an older fill wrote, so it needs
/// `RBR_GOLF_CAR` at a folder with the repo's `data/cars/vw-golf-ii-gti-16v-gra/car.json` (no namespace: filled at the
/// boot) and the installed car's `Cars` beside it.
#[test]
#[ignore]
fn a_spec_car_s_reverse_backs_up_under_ngp() {
    reverse_backs_up(Fiesta { ngp: true, golf: true, ..Fiesta::default() });
}

#[test]
fn the_physical_car_backs_up_in_reverse() {
    reverse_backs_up(Fiesta::default());
}

#[test]
fn the_advanced_shifter_puts_reverse_in_under_ngp() {
    advanced_reverse(Fiesta { ngp: true, ..Fiesta::default() });
}

/// The driver's own hand and foot time a lever shift: our car adds none of the simulated driver's.
#[test]
fn a_lever_shift_takes_the_physical_car_no_time() {
    with_fiesta_lives(Fiesta::default(), 1, None, None, |mut lives| {
        let shift = advanced(&mut lives[0], Engagement::Dog, 2, 3);
        eprintln!("first to second by the lever in {shift:?} s");
        assert!(shift.is_some_and(|s| s < 0.05), "first to second: {shift:?}");
    });
}
