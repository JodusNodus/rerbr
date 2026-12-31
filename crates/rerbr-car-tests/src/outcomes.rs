//! Locked outcomes (`notes/verification.md`): a list of what the physics gives, each beside the value it gave before, the
//! decision it is held to and what the real thing does. [`hold`] fails on any difference from the file until it is written
//! on purpose, and writes nothing that breaks a decision or leaves the real range further behind.
//!
//! One line an outcome: `outcome,value` and what is held of it, `low,high,decided,real low,real high,evidence,role,source`.
//! An outcome of several values parts them with `; `, and its real range the same way, a place left empty where nothing
//! is known. The held part is written by hand and kept as it stands.

use std::path::Path;

use rerbr_car_contract::{CarControl, CarPhysics, CarPose, WorldQuery};

use crate::metrics::{analyse_circle, G};
use crate::{schedules::run_pad, Kind, Manoeuvre};

pub const HEAD: &str = "outcome,value,low,high,decided,real low,real high,evidence,role,source";
/// What evidence can be to an outcome: a test of it, or what a number behind it was chosen on, which then tests nothing.
const ROLES: [&str; 2] = ["tested against", "set from"];
/// Set to write the file.
pub const BLESS: &str = "RERBR_OUTCOMES_BLESS";
/// The physics gives the same bits everywhere; the file holds four decimals.
const ROUNDING: f64 = 1.0e-4;
/// A value outside its real range may drift this share of the range's width before it counts as further off: less than
/// anyone can read off the figures the ranges come from.
const DRIFT: f64 = 0.02;

/// An outcome's name, without a comma, and its values.
pub type Row = (String, Vec<f32>);

pub fn row(name: impl Into<String>, values: impl Into<Vec<f32>>) -> Row {
    (name.into(), values.into())
}

/// The fields of a line of CSV; a quoted one may hold commas, and quotes doubled.
fn fields(line: &str) -> Vec<String> {
    let (mut all, mut quoted) = (vec![String::new()], false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => all.last_mut().unwrap().extend(chars.next()),
            '"' => quoted = !quoted,
            ',' if !quoted => all.push(String::new()),
            c => all.last_mut().unwrap().push(c),
        }
    }
    all
}

/// The numbers of a field, `None` for a place left empty.
fn numbers(field: &str) -> Vec<Option<f64>> {
    let number = |v: &str| (!v.is_empty()).then(|| v.parse().unwrap_or_else(|_| panic!("not a number: {field}")));
    field.split(';').map(|v| number(v.trim())).collect()
}

/// What the file says of one outcome.
#[derive(Default)]
struct Held {
    was: Vec<f64>,
    /// The bounds of its first value, and who decided them, when and why.
    decided: Option<(f64, f64, String)>,
    real: [Vec<Option<f64>>; 2],
    /// Everything after the value, as it stands in the file.
    text: String,
}

fn parse(line: &str) -> (String, Held) {
    let mut parts = line.splitn(3, ',');
    let mut next = || parts.next().unwrap_or_else(|| panic!("not `{HEAD}`: {line}"));
    let (name, was, text) = (next().to_owned(), numbers(next()), next().to_owned());
    let [low, high, decided, real_low, real_high, evidence, role, source] = <[String; 8]>::try_from(fields(&text))
        .unwrap_or_else(|f| panic!("{} fields after the value, not `{HEAD}`: {line}", f.len()));
    let decided = match (numbers(&low)[..].first(), numbers(&high)[..].first()) {
        (Some(Some(low)), Some(Some(high))) if !decided.is_empty() => Some((*low, *high, decided)),
        _ if [&low, &high, &decided].iter().all(|f| f.is_empty()) => None,
        _ => panic!("a decision states both bounds and its reason: {line}"),
    };
    let ranged = !(real_low.is_empty() && real_high.is_empty());
    let real = [real_low, real_high].map(|f| numbers(&f));
    let told = !evidence.is_empty() && !source.is_empty() && ROLES.contains(&&*role);
    let silent = [&evidence, &role, &source].iter().all(|f| f.is_empty());
    assert!(
        if ranged { told } else { silent },
        "a real range states its evidence, role ({ROLES:?}) and source: {line}"
    );
    let was: Vec<f64> = was.into_iter().map(|v| v.expect(line)).collect();
    let fits = |ends: &Vec<Option<f64>>| ends.len() == was.len() || ends.iter().all(Option::is_none);
    assert!(real.iter().all(fits), "a real range has a place for each value: {line}");
    (name, Held { was, decided, real, text })
}

impl Held {
    /// How far `v`, the value in place `i`, lies outside its real range, and what may pass for no change there.
    fn miss(&self, i: usize, v: f64) -> (f64, f64) {
        let [low, high] = [0, 1].map(|end| self.real[end].get(i).copied().flatten());
        let miss = low.map_or(0.0, |low| low - v).max(high.map_or(0.0, |high| v - high)).max(0.0);
        let width = match (low, high) {
            (Some(low), Some(high)) => high - low,
            (end, other) => end.or(other).unwrap_or(0.0).abs(),
        };
        (miss, DRIFT * width + ROUNDING)
    }

    /// The places of `now` further outside the real range than the file's.
    fn worse(&self, now: &[f32]) -> Vec<usize> {
        let same = self.was.len() == now.len();
        let further = |i: &usize| {
            let (miss, drift) = self.miss(*i, now[*i].into());
            miss > self.miss(*i, self.was[*i]).0 + drift
        };
        (0..now.len()).filter(|_| same).filter(further).collect()
    }
}

fn print(values: &[f32]) -> String {
    values.iter().map(|v| format!("{v:.4}")).collect::<Vec<_>>().join("; ")
}

/// What `measured` changes of the `file`'s text: the outcomes that moved, the decisions it breaks, the values it takes
/// further from the real ones, and the text with the new values in it.
struct Verdict {
    moved: Vec<String>,
    broken: Vec<String>,
    worse: Vec<String>,
    text: String,
}

fn judge(file: &str, measured: &[Row]) -> Verdict {
    let mut lines = file.lines();
    assert!(lines.next().is_none_or(|head| head == HEAD), "the file's head is not `{HEAD}`");
    let locked: Vec<(String, Held)> = lines.map(parse).collect();
    let (mut moved, mut broken, mut worse) = (Vec::new(), Vec::new(), Vec::new());
    let mut text = format!("{HEAD}\n");
    for (name, values) in measured {
        assert!(!name.contains([',', '"']), "a name without commas: {name}");
        assert!(values.iter().all(|v| v.is_finite()), "{name}: {values:?}");
        let Some((_, held)) = locked.iter().find(|(n, _)| n == name) else {
            text += &format!("{name},{},,,,,,,,\n", print(values));
            moved.push(format!("{name}: new -> {}", print(values)));
            continue;
        };
        text += &format!("{name},{},{}\n", print(values), held.text);
        let near = |(a, b): (&f64, &f32)| (a - f64::from(*b)).abs() <= ROUNDING;
        if held.was.len() != values.len() || !held.was.iter().zip(values).all(near) {
            let was: Vec<f32> = held.was.iter().map(|v| *v as f32).collect();
            moved.push(format!("{name}: {} -> {}", print(&was), print(values)));
        }
        if let Some((low, high, why)) = &held.decided {
            if !(*low..=*high).contains(&f64::from(values[0])) {
                broken.push(format!("{name}: {:.4}, held to {low}-{high}: {why}", values[0]));
            }
        } else {
            for i in held.worse(values) {
                let end = |e: usize| held.real[e][i].map_or(String::new(), |v| v.to_string());
                worse.push(format!("{name}: {:.4} -> {:.4}, really {}..{}", held.was[i], values[i], end(0), end(1)));
            }
        }
    }
    for (name, held) in locked.iter().filter(|(n, _)| !measured.iter().any(|(m, _)| m == n)) {
        moved.push(format!("{name}: gone"));
        if let Some((low, high, why)) = &held.decided {
            broken.push(format!("{name}: no longer measured, held to {low}-{high}: {why}"));
        }
    }
    Verdict { moved, broken, worse, text }
}

/// Holds `measured` to the file, or writes it there when [`BLESS`] is set; `how` is the command that measures them.
pub fn hold(file: &Path, measured: &[Row], how: &str) {
    let Verdict { moved, broken, worse, text } = judge(&std::fs::read_to_string(file).unwrap_or_default(), measured);
    let name = file.display();
    assert!(
        broken.is_empty(),
        "DECIDED, and no longer so. Ask who decided it; only then change its bounds in {name}:\n{}",
        broken.join("\n")
    );
    assert!(
        worse.is_empty(),
        "FURTHER FROM THE REAL THING than before. Mend it, or ask the owner: a loss taken on purpose is a decision, \
         stated in the row's low, high and decided in {name}:\n{}",
        worse.join("\n")
    );
    if std::env::var_os(BLESS).is_some() {
        std::fs::write(file, text).unwrap();
        eprintln!("{} outcomes written:\n{}", moved.len(), moved.join("\n"));
        return;
    }
    assert!(
        moved.is_empty(),
        "{} of {} physics outcomes moved. If that is meant, write them ({BLESS}=1 {how}), under a new PHYSICAL_VERSION \
         when Physical changed; if not, something changed the physics:\n{}",
        moved.len(),
        measured.len(),
        moved.join("\n")
    );
}

/// The yaw rate a car gains in the second after its driver, on a steady circle at 80 km/h, lifts off, or lifts and brakes
/// with 0.4 of the pedal: deg/s, positive into the turn. `steering` is the circle's, as a share of the lock. An error when
/// the car does not hold that circle, whose reading would tell of the slide before.
pub fn yaw_gained(
    car: &mut dyn CarPhysics,
    world: &mut dyn WorldQuery,
    dt: f32,
    kind: Kind,
    steering: f32,
) -> Result<f32, String> {
    let man = Manoeuvre { kind, speed: 80.0 / 3.6, amp: steering, extra: 0.4 };
    let circle = analyse_circle(&run_pad(car, world, dt, man, 0.0))?;
    if !circle.steady {
        return Err(format!("{kind:?} at {steering} of the lock from no steady circle: {circle:?}"));
    }
    Ok(circle.dr1 as f32)
}

/// A standing `car` put on its way at `speed`, m/s, `height` m over where it stands.
fn send(car: &mut dyn CarPhysics, speed: f32, height: f32) {
    let CarPose { position: [x, y, z], .. } = car.pose();
    let pose = CarPose { position: [x, y, z + height], ..car.pose() };
    car.place(CarPose { velocity: pose.forward().map(|f| f * speed), ..pose });
}

/// How far the load of a front and of a rear wheel swings about its mean, rms, as a share of it, while the car rolls over
/// a road's bumps in neutral from 90 km/h: what its dampers, its tyres' stiffness and its hubs' mass do, which no run on
/// a flat road shows. `car` stands on the road.
pub fn load_swing(car: &mut dyn CarPhysics, world: &mut dyn WorldQuery, dt: f32) -> [f32; 2] {
    send(car, 25.0, 0.0);
    let mut loads = Vec::new();
    for step in 0..(6.0 / dt) as usize {
        car.step(dt, &CarControl { clutch: 1.0, ..Default::default() }, world);
        // The first second goes to the car settling into the bumps.
        if step as f32 * dt >= 1.0 {
            loads.push(car.wheels().map(|w| f64::from(w.load)));
        }
    }
    let mean = |of: &dyn Fn(&[f64; 4]) -> f64| loads.iter().map(of).sum::<f64>() / loads.len() as f64;
    let swing = |w: usize| {
        let load = mean(&|l| l[w]);
        mean(&|l| (l[w] / load - 1.0).powi(2)).sqrt() as f32
    };
    [0, 2].map(|w| 0.5 * (swing(w) + swing(w + 1)))
}

/// How a car lands on a flat road at 90 km/h after a fall of 0.4 m: the most it is thrown up with, g over 20 ms, and how
/// far over its rest height it springs back, m: its springs', dampers' and travel stops' work. `car` stands on the road.
pub fn landing(car: &mut dyn CarPhysics, world: &mut dyn WorldQuery, dt: f32) -> [f32; 2] {
    let rest = car.pose().position[2];
    send(car, 25.0, 0.4);
    let (mut push, mut hardest, mut top, mut landed) = (0.0f32, 0.0f32, 0.0f32, false);
    for _ in 0..(3.0 / dt) as usize {
        let was = car.pose().velocity[2];
        car.step(dt, &CarControl { clutch: 1.0, ..Default::default() }, world);
        let CarPose { position, velocity, .. } = car.pose();
        push += ((velocity[2] - was) / dt / G as f32 - push) * dt / 0.02;
        hardest = hardest.max(push);
        landed |= velocity[2] > 0.0;
        if landed {
            top = top.max(position[2] - rest);
        }
    }
    [hardest, top]
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOSS: &str = "loss,1.5000,,,,0.8,1.2,proxy,tested against,\"a rig, 1990\"";

    fn told(lines: &[&str], measured: &[Row]) -> Verdict {
        judge(&format!("{HEAD}\n{}\n", lines.join("\n")), measured)
    }

    #[test]
    fn a_known_miss_may_shrink_or_stand_but_not_grow() {
        for (now, worse) in [(1.5, 0), (1.3, 0), (1.0, 0), (1.505, 0), (1.52, 1), (0.6, 0), (0.4, 1)] {
            assert_eq!(told(&[LOSS], &[row("loss", [now])]).worse.len(), worse, "{now}");
        }
    }

    #[test]
    fn a_value_leaving_its_real_range_is_a_loss_and_a_decision_takes_it() {
        let inside = "grip; locked,1.0000; 0.7000,,,,; 0.6,; 0.8,proxy,set from,a rig";
        assert!(told(&[inside], &[row("grip; locked", [5.0, 0.75])]).worse.is_empty());
        assert_eq!(told(&[inside], &[row("grip; locked", [1.0, 0.9])]).worse.len(), 1);
        let decided = "grip,1.0000,0.9,1.1,\"2026-12-31, owner: it drives better\",1.2,1.4,proxy,set from,a rig";
        assert!(told(&[decided], &[row("grip", [0.95])]).worse.is_empty());
        assert_eq!(told(&[decided], &[row("grip", [0.8])]).broken.len(), 1);
    }

    #[test]
    fn a_decision_cannot_be_dropped_with_its_outcome() {
        let gone = told(&["grip,1.0000,0.9,1.1,an owner,,,,,", LOSS], &[row("other", [1.0])]);
        assert_eq!((gone.broken.len(), gone.moved.len()), (1, 3));
    }

    #[test]
    fn writing_keeps_what_was_written_by_hand() {
        let new = told(&[LOSS], &[row("loss", [1.25]), row("more", [2.0, 3.0])]).text;
        assert_eq!(
            new,
            format!(
                "{HEAD}\nloss,1.2500,,,,0.8,1.2,proxy,tested against,\"a rig, 1990\"\nmore,2.0000; 3.0000,,,,,,,,\n"
            )
        );
        assert!(judge(&new, &[row("loss", [1.25]), row("more", [2.0, 3.0])]).moved.is_empty());
    }

    #[test]
    #[should_panic(expected = "a place for each value")]
    fn a_range_for_other_values_is_refused() {
        told(&["grip,1.0000; 2.0000,,,,0.8,1.2,proxy,set from,a rig"], &[]);
    }

    #[test]
    #[should_panic(expected = "states its evidence, role")]
    fn a_range_that_hides_whether_we_were_set_from_it_is_refused() {
        told(&["grip,1.0000,,,,0.8,1.2,proxy,,a rig"], &[]);
    }
}
