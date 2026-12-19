//! Launch, shift and engine-response measurements in live play, NGP's car against ours (`--physics physical`), driven
//! through the viewer's input payload (`rbr_recording::input::Input`, the path a controller takes) as a player would:
//! clutch pedal up, full throttle, sequential shifts at the shift lights. Ignored (a measurement, several boots):
//! `cargo test -p rbr-standalone --release -- --ignored live_launch --nocapture` with `RBR_DATA`, `RBR_PATCH`,
//! `RBR_RSF`, `RBR_NGP_PHYSICS` set. Prints a table; `notes/physical-car.md` "Live launch" keeps the numbers.

use super::*;
use rbr_recording::input::Input;

/// How the player drives the run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Plan {
    /// Neutral through the countdown; at the go a gear up into first and full throttle together.
    FirstAtGo,
    /// First gear put in during the countdown at idle (the foot off the throttle), full throttle at the go.
    FirstBeforeGo,
    /// Neutral: full throttle 2.5 s from the go, then lifted 2.5 s (the free-revving engine).
    FreeRev,
    /// Full throttle from the go and no gear key: a player on the automatic gears, whose car shifts itself.
    Auto,
    /// Neutral through the countdown; first at the go and full throttle, never shifted up (the limiter's speed).
    FirstOnly,
    /// A driver's clutch launch (`rerbr_car_physics::support::Launch`'s law on the pedal), our car only.
    ClutchLaunch,
}

/// One step after the go: time (s), speed (km/h), engine (rpm), HUD gear (1 neutral, 2 first), the control's
/// throttle and clutch the car got, our car's clutch engagement (NaN for NGP's).
#[derive(Clone, Copy, Debug)]
pub(super) struct Sample {
    pub t: f32,
    pub kmh: f32,
    pub rpm: f32,
    pub gear: u32,
    pub throttle: f32,
    pub clutch: f32,
    pub engagement: f32,
    /// The dash's boost (Pa) and the sound record's boost over the air (SND1 engine word 3).
    pub boost: f32,
    pub boost_ratio: f32,
}

/// A run's trace from the go, and the upshift requests' times.
pub(super) struct Trace {
    pub samples: Vec<Sample>,
    pub shifts: Vec<f32>,
    pub idle_rpm: f32,
    pub limit_rpm: f32,
}

const RPM: f32 = 30.0 / std::f32::consts::PI;
/// The payload periods a gear key press stands for: one frame of a 60 Hz window (12 of the 1/720 s periods). A
/// one-period press does not reach NGP's gear logic.
const PRESS: u8 = 12;

/// Boots `car` on RSF `stage` live (ours with `physical`), the race's clutch help `clutch_help`, and drives `plan`
/// from the go for at most `seconds`, or to 125 km/h.
pub(super) fn drive(
    stage: u32,
    car: &str,
    physical: bool,
    aids: (bool, bool),
    plan: Plan,
    seconds: f32,
) -> Option<Trace> {
    let (Some(_), Some(root), Some(ngp)) = (
        Data::from_env().filter(|d| d.patch().is_some()),
        std::env::var_os("RBR_RSF").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH, RBR_RSF or RBR_NGP_PHYSICS unset; skipped");
        return None;
    };
    if !root.join("rsfdata/cars").join(car).is_dir() {
        eprintln!("{car} not installed; skipped");
        return None;
    }
    let physics = if physical { " --physics physical" } else { "" };
    let argv = format!("--live --boot --rsf-stage {stage} --rsf-car {car}{physics} --ngp-physics {}", ngp.display());
    let env = |name| std::env::var_os(name).map(PathBuf::from);
    let mut args = crate::args::parse(argv.split(' ').map(str::to_owned), env("RBR_DATA"), Some(root)).unwrap();
    on_big_stack(move || {
        let data = Data::new(args.data.clone(), env("RBR_PATCH"));
        let rsf = args.rsf.clone().unwrap();
        let (_, weather) = crate::race::race_weather(&args, rsf.id).unwrap();
        args.stage = rsf.stage(weather.letter_char());
        let stage = stage_data(&data, &args.stage, car_pack::SLOT).unwrap();
        let (data, mut race) = crate::race::race(&args, data, &stage, car_pack::SLOT).unwrap();
        (race.options.aids.clutch_help, race.options.aids.auto_gears) = aids;
        let mut live = Live::boot(&data, &args.stage, &race, &stage, MarkerSettings::default(), false).unwrap();
        if physical {
            let chosen = crate::physics::physical::race_car(&race, None).unwrap();
            let built =
                crate::physics::physical::build(&race, &chosen, crate::profile::Profile::PHYSICAL.engine).unwrap();
            live.set_physical_car(
                built,
                &chosen.spec,
                None,
                crate::physics::physical::aids(&race),
                crate::physics::physical::Rest::of(&chosen.spec, race.surface, race.ffb_sensitivity),
            );
        }
        let points = match live.physical() {
            Some(car) => car.shift_points(),
            None => rbr_physics::step::read::shift_points(live.runner()),
        };
        let dt = live.step_clock().step;
        let mut samples = Vec::new();
        let mut shifts = Vec::new();
        let (mut go, mut countdown, mut last_shift, mut elapsed) = (None::<usize>, 0usize, -1.0f32, 0u32);
        let mut launch = rerbr_car_physics::support::Launch::new();
        let mut hud = Hud::default();
        for k in 0..200_000usize {
            let pending = live.game().race_clock().start_pending(live.game().assist_settings());
            let t = elapsed as f32 * dt;
            let mut input = Input::default();
            let rpm = hud.engine_speed * RPM;
            match go {
                None => {
                    if plan == Plan::FirstBeforeGo && countdown == 720 {
                        input.flags = 0x01;
                        input.frames = PRESS;
                    }
                    if plan == Plan::ClutchLaunch {
                        input.clutch = 1.0;
                    }
                }
                Some(_) => match plan {
                    Plan::FreeRev => input.throttle = if t < 2.5 { 1.0 } else { 0.0 },
                    Plan::ClutchLaunch => {
                        let c = &live.physical().expect("our car").car;
                        let drive = rerbr_car_contract::CarPhysics::drive(c);
                        let v = rerbr_car_contract::CarPhysics::pose(c).speed();
                        let slip = rerbr_car_contract::CarPhysics::wheels(c)
                            .iter()
                            .map(|w| (w.rim_speed.abs() - v).max(0.0) / w.rim_speed.abs().max(2.0))
                            .fold(0.0f32, f32::max);
                        let (throttle, clutch) = if hud.gear < 2 {
                            (0.0, 1.0)
                        } else {
                            launch.control(drive.engine_speed, drive.rev_limit, slip, dt)
                        };
                        input.throttle = throttle;
                        input.clutch = clutch;
                    }
                    _ => input.throttle = 1.0,
                },
            }
            if let Some(g) = go {
                let first = matches!(plan, Plan::FirstAtGo | Plan::FirstOnly | Plan::ClutchLaunch) && k == g + 1;
                // The shift lights, never above where a limiter holds the engine (the realistic one never reaches the limit itself).
                let up = points.up.get(hud.gear as usize).copied().filter(|u| *u > 0.0).unwrap_or(0.95 * points.limit);
                let up = up.min(0.97 * points.limit);
                let top =
                    hud.gear as usize + 1 >= points.up.len() || points.up[hud.gear as usize + 1] == 0.0 && hud.gear > 2;
                let launched = plan != Plan::ClutchLaunch || launch.is_done();
                let shift = !matches!(plan, Plan::FreeRev | Plan::Auto | Plan::FirstOnly)
                    && hud.gear >= 2
                    && !top
                    && rpm >= up
                    && t - last_shift > 0.4
                    && launched;
                if first || shift {
                    input.flags = 0x01;
                    input.frames = PRESS;
                    last_shift = t;
                    if !first {
                        shifts.push(t);
                    }
                }
            }
            let answer = live.answer(&input.to_bytes()).unwrap();
            let substeps = u32::from_le_bytes(answer[12..16].try_into().unwrap());
            hud = Hud::read(&mut &answer[FRAME_BYTES..]).unwrap();
            if substeps == 0 {
                continue;
            }
            if go.is_none() {
                if pending {
                    countdown += 1;
                    continue;
                }
                go = Some(k);
            }
            elapsed += substeps;
            let control = &live.control;
            let word = |i: usize| f32::from_le_bytes(control[4 * i..4 * i + 4].try_into().unwrap());
            let engagement = live.physical().map_or(f32::NAN, |c| rerbr_car_contract::CarPhysics::drive(&c.car).clutch);
            let s = Sample {
                t: elapsed as f32 * dt,
                kmh: hud.speed * 3.6,
                rpm: hud.engine_speed * RPM,
                gear: hud.gear,
                throttle: word(0),
                clutch: word(3),
                engagement,
                boost: rbr_recording::dash::Dash::from_bytes(&live.last.dash).map_or(0.0, |d| d.boost),
                boost_ratio: rbr_recording::sound::Sound::from_bytes(&live.last.sound)
                    .map_or(0.0, |s| f32::from_bits(s.engine[3])),
            };
            samples.push(s);
            if s.t > seconds || s.kmh > 125.0 {
                break;
            }
        }
        let idle_rpm = samples.first().map_or(0.0, |s| s.rpm);
        Trace { samples, shifts, idle_rpm, limit_rpm: points.limit }
    })
    .ok()
}

/// The first time the trace reaches `kmh`.
fn time_to(s: &[Sample], kmh: f32) -> Option<f32> {
    s.iter().find(|s| s.kmh >= kmh).map(|s| s.t)
}

fn fmt(v: Option<f32>) -> String {
    v.map_or("-".into(), |v| format!("{v:.2}"))
}

/// The run's launch and acceleration figures: 0-60, 0-100, 60-100, 80-120 (s from the go), the lowest engine speed
/// after the go before 20 km/h (a stall reads 0), and the mean time per upshift without drive (the speed's rise
/// over 20 ms under a quarter of its rise just before the request).
pub(super) fn accel_row(tr: &Trace) -> String {
    let s = &tr.samples;
    let t60 = time_to(s, 60.0);
    let t100 = time_to(s, 100.0);
    let d = |a: Option<f32>, b: Option<f32>| a.zip(b).map(|(a, b)| b - a);
    let t80 = time_to(s, 80.0);
    let t120 = time_to(s, 120.0);
    let low = s.iter().take_while(|s| s.kmh < 20.0).map(|s| s.rpm).fold(f32::INFINITY, f32::min);
    let rise = |i: usize| {
        let to = s[i].t + 0.02;
        s[i..].iter().find(|b| b.t >= to).map_or(0.0, |b| b.kmh - s[i].kmh)
    };
    let mut gaps = Vec::new();
    for &at in &tr.shifts {
        let Some(i) = s.iter().position(|x| x.t >= at) else { continue };
        let before = rise(s.iter().position(|x| x.t >= at - 0.04).unwrap_or(0));
        // From the request the old gear drives on through a latency (at most 0.3 s here), then the drop.
        let mut k = i;
        while k < s.len() && rise(k) >= 0.25 * before && s[k].t - at < 0.3 {
            k += 1;
        }
        let mut end = k;
        while end < s.len() && rise(end) < 0.25 * before && s[end].t - at < 1.5 {
            end += 1;
        }
        if let (Some(a), Some(b)) = (s.get(k), s.get(end)) {
            gaps.push(b.t - a.t);
        }
    }
    let gap = if gaps.is_empty() { None } else { Some(gaps.iter().sum::<f32>() / gaps.len() as f32) };
    format!(
        "0-60 {} | 0-100 {} | 60-100 {} | 80-120 {} | low rpm {:.0} | upshifts {} no drive {} s each",
        fmt(t60),
        fmt(t100),
        fmt(d(t60, t100)),
        fmt(d(t80, t120)),
        low,
        tr.shifts.len(),
        fmt(gap)
    )
}

/// The free-revving figures: idle to 90 % of the limit at full throttle (s), and from the lift to 1.2 x idle (s).
pub(super) fn rev_row(tr: &Trace) -> String {
    let s = &tr.samples;
    let up = s.iter().find(|x| x.rpm >= 0.9 * tr.limit_rpm).map(|x| x.t);
    let down = s.iter().find(|x| x.t >= 2.5 && x.rpm <= 1.2 * tr.idle_rpm).map(|x| x.t - 2.5);
    let start = s.first().map_or(0.0, |x| x.rpm);
    format!("idle {:.0} rpm, limit {:.0}; idle->90% {} s; lift->1.2 idle {} s", start, tr.limit_rpm, fmt(up), fmt(down))
}

#[test]
#[ignore]
fn live_launch_measurements() {
    let only = std::env::var("RERBR_LAUNCH_ONLY").ok();
    let runs: [(u32, &str); 2] = [(504, "Ford_Fiesta_Rally2_ngp7"), (345, "Citroen_C2_GT_S1600_ngp6")];
    for (stage, car) in runs {
        let cases: [(&str, bool, (bool, bool), Plan); 11] = [
            ("NGP clutch help, first at go", false, (true, false), Plan::FirstAtGo),
            ("NGP clutch help, first before go", false, (true, false), Plan::FirstBeforeGo),
            ("NGP auto gears + clutch help", false, (true, true), Plan::Auto),
            ("NGP clutch help, first only", false, (true, false), Plan::FirstOnly),
            ("NGP free rev", false, (true, false), Plan::FreeRev),
            ("ours, first at go", true, (true, false), Plan::FirstAtGo),
            ("ours, first before go", true, (true, false), Plan::FirstBeforeGo),
            ("ours, auto gears on (no key)", true, (true, true), Plan::Auto),
            ("ours, first only", true, (true, false), Plan::FirstOnly),
            ("ours, clutch launch", true, (true, false), Plan::ClutchLaunch),
            ("ours free rev", true, (true, false), Plan::FreeRev),
        ];
        for (name, physical, help, plan) in cases {
            if only.as_deref().is_some_and(|o| !name.contains(o)) {
                continue;
            }
            let Some(tr) = drive(stage, car, physical, help, plan, 12.0) else { return };
            let row = if plan == Plan::FreeRev { rev_row(&tr) } else { accel_row(&tr) };
            eprintln!("LAUNCH {stage} {car} | {name} | {row}");
            if let Ok(dir) = std::env::var("RERBR_LAUNCH_TRACE") {
                let path = format!("{dir}/{stage}-{}-{plan:?}.csv", if physical { "ours" } else { "ngp" });
                let mut f = std::fs::File::create(path).unwrap();
                writeln!(f, "t,kmh,rpm,gear,throttle,clutch,engagement").unwrap();
                for s in &tr.samples {
                    writeln!(f, "{},{},{},{},{},{},{}", s.t, s.kmh, s.rpm, s.gear, s.throttle, s.clutch, s.engagement)
                        .unwrap();
                }
            }
        }
    }
}

/// The player's settings reach our car live: automatic gears with no gear key take first at the go and shift
/// themselves through the gears; without them the same payloads leave the car in neutral, revving, at a standstill.
/// The clutch help keeps first at idle against the held wheels of the countdown (the bare car's engine stalled there).
#[test]
fn the_players_aids_reach_the_physical_car_live() {
    let car = "Ford_Fiesta_Rally2_ngp7";
    let Some(auto) = drive(504, car, true, (true, true), Plan::Auto, 4.5) else { return };
    let last = auto.samples.last().unwrap();
    assert!(last.kmh > 60.0 && last.gear > 3, "automatic gears: {} km/h in gear {} after 4.5 s", last.kmh, last.gear);
    assert!(
        auto.samples.iter().all(|s| s.rpm > 0.8 * auto.idle_rpm),
        "the engine fell under idle: {:.0} rpm, idle {:.0}",
        auto.samples.iter().map(|s| s.rpm).fold(f32::INFINITY, f32::min),
        auto.idle_rpm
    );
    // The Fiesta Rally2 is a turbo car: its dash shows the engine model's charge pressure over the air's, and the
    // sound's boost word the ratio.
    let most = auto.samples.iter().fold((0.0f32, 0.0f32), |m, s| (m.0.max(s.boost), m.1.max(s.boost_ratio)));
    assert!(
        most.0 > 1.2 * 101_325.0 && most.1 > 1.2,
        "no boost read-out at full throttle: dash {} Pa, sound {}",
        most.0,
        most.1
    );
    let manual = drive(504, car, true, (false, false), Plan::Auto, 3.0).unwrap();
    let last = manual.samples.last().unwrap();
    // (RSF 504's start slope rolls a car in neutral at a few km/h in 3 s.)
    assert!(last.kmh < 10.0 && last.gear == 1, "no aids, no gear key: {} km/h in gear {}", last.kmh, last.gear);
    // First put in during the countdown (the wheels held), the foot off the throttle.
    let help = drive(504, car, true, (true, false), Plan::FirstBeforeGo, 3.0).unwrap();
    let bare = drive(504, car, true, (false, false), Plan::FirstBeforeGo, 3.0).unwrap();
    let engine = |t: &Trace| t.samples.first().map_or(0.0, |s| s.rpm);
    assert!(engine(&help) > 0.8 * help.idle_rpm, "the clutch help: {:.0} rpm at the go", engine(&help));
    assert!(engine(&bare) < 0.4 * help.idle_rpm, "the bare car: {:.0} rpm at the go", engine(&bare));
}
