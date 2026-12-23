//! Steering input (ours, `notes/steering-input.md`): a gamepad stick and the keys, shaped beside the 1.02 filter.
//!
//! The device side ([`stick`]) reads a stick's round gate as square and takes its dead zone and saturation; the poll
//! then selects the filter's stick cell ([`STICK_CELL`]), which the 1.02 poll never selects. In the filter
//! the stick uses [`Stick::response`] or the legacy replay curve, then steps at our rates with optional speed fade.
//! The keys' cell steps at our rates with the grid's fade. Without [`Steering`]'s parts the grid steps as the 1.02's.

use crate::filter::Cell;

/// The filter's `STEER::STICK` cell: a gamepad stick ([`stick`]).
pub const STICK_CELL: u32 = 1;
/// The filter's `STEER::BUTTON_DIGITAL` cell: keys and buttons.
pub const BUTTON_CELL: u32 = 3;

/// The speed curve's `k` leaves 0 at this speed (m/s, the fade's speed: `crate::filter::notify_a`). Fitted on the
/// wheel drives (`harness/steer_fit.py`, `notes/steering-input.md`): a square from about 3.5 m/s, linear only at walking
/// pace. Slides release the curve independently of speed from v2 onward.
const CURVE_FROM: f32 = 1.5;
/// Its rise per m/s above [`CURVE_FROM`], up to 1 (a square).
const CURVE_SLOPE: f32 = 0.5;

/// A rate limit's rise and fall per second, against the output (`Cell::rise`, `Cell::fall`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    pub rise: f32,
    pub fall: f32,
}

impl Rates {
    /// `RISE,FALL` (`--key-steering`).
    pub fn parse(text: &str) -> Option<Rates> {
        let [rise, fall] = numbers(text)?;
        Some(Rates { rise, fall })
    }

    pub fn arg(&self) -> String {
        format!("{},{}", self.rise, self.fall)
    }
}

/// A replay's stepping command identifies the response used to record its stick inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StickModel {
    Legacy,
    /// v2 scales both rates with the current lock, including during a return from outside it.
    Progressive,
    /// v3 keeps the return time bounded when the available lock shrinks.
    BoundedReturn,
}

/// The stick's filtering: its rates, the speed curve's share of `k` (1 is [`k`] as fitted, 0 linear), and optional
/// speed fade (`fade` share at `fade_speed` m/s, releasing to full deflection by `slip_angle` degrees of car slip).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stick {
    pub model: StickModel,
    pub rates: Rates,
    pub curve: f32,
    pub fade: f32,
    pub fade_speed: f32,
    pub slip_angle: f32,
}

impl Default for Stick {
    fn default() -> Self {
        Self {
            model: StickModel::BoundedReturn,
            rates: Rates { rise: 20.0, fall: 20.0 },
            curve: 1.0,
            fade: 0.75,
            fade_speed: fade_speed_mps(DEFAULT_FADE_SPEED_KMH),
            slip_angle: DEFAULT_SLIP_ANGLE,
        }
    }
}

impl Stick {
    /// `RISE,FALL,CURVE[,FADE,FADE_SPEED_MPS,SLIP_ANGLE]`, curve and fade in percent, fade speed in m/s, slip angle in
    /// degrees. Unversioned commands in existing replays keep the original curve and fade order.
    /// Both v2 and v3 carry all six fields, even without fade, since slip also releases the curve.
    pub fn parse(text: &str) -> Option<Stick> {
        let (model, text) = match text.split_once(',') {
            Some(("v3", rest)) => (StickModel::BoundedReturn, rest),
            Some(("v2", rest)) => (StickModel::Progressive, rest),
            _ => (StickModel::Legacy, text),
        };
        let parts = parse_numbers(text)?;
        match *parts.as_slice() {
            [rise, fall, curve] if model == StickModel::Legacy => Some(Stick {
                model,
                rates: Rates { rise, fall },
                curve: curve / 100.0,
                fade: 0.0,
                fade_speed: fade_speed_mps(250.0),
                slip_angle: 60.0,
            }),
            [rise, fall, curve, fade, fade_speed, slip_angle]
                if FADE_RANGE.contains(&fade)
                    && (fade == 0.0 || fade_speed > 0.0)
                    && SLIP_ANGLE_RANGE.contains(&slip_angle) =>
            {
                Some(Stick {
                    model,
                    rates: Rates { rise, fall },
                    curve: curve / 100.0,
                    fade: fade / 100.0,
                    fade_speed,
                    slip_angle,
                })
            }
            _ => None,
        }
    }

    pub fn arg(&self) -> String {
        if self.model == StickModel::Legacy && self.fade == 0.0 {
            format!("{},{},{}", self.rates.rise, self.rates.fall, percent(self.curve))
        } else {
            format!(
                "{}{},{},{},{},{},{}",
                match self.model {
                    StickModel::BoundedReturn => "v3,",
                    StickModel::Progressive => "v2,",
                    StickModel::Legacy => "",
                },
                self.rates.rise,
                self.rates.fall,
                percent(self.curve),
                percent(self.fade),
                self.fade_speed,
                self.slip_angle
            )
        }
    }
}

/// Steady steering at a given speed and slip. The drive and launcher share this calculation.
#[derive(Clone, Copy, Debug)]
pub struct Response {
    pub lock: f32,
    bend: f32,
}

impl Response {
    /// Signed target after the stick gate and deadzones, before the turn and return rates.
    pub fn target(self, input: f32) -> f32 {
        shape(input, self.bend) * self.lock
    }
}

impl Stick {
    /// For the launcher, with forward speed in m/s and the simulated slip angle in degrees.
    pub fn preview(self, forward: f32, slip: f32) -> Response {
        self.response(forward, slip.to_radians().sin().abs())
    }

    /// Cap both speed effects first. Even a small slide then releases some steering at any speed.
    pub(crate) fn response(self, forward: f32, sideways: f32) -> Response {
        let remaining = 1.0 - (sideways / self.slip_angle.to_radians().sin()).min(1.0);
        let reduction = if self.fade == 0.0 { 0.0 } else { self.fade * (forward / self.fade_speed).clamp(0.0, 1.0) };
        Response { lock: 1.0 - reduction * remaining, bend: (k(forward) * self.curve).clamp(0.0, 1.0) * remaining }
    }
}

/// Finite numbers of at least 0, comma separated.
fn parse_numbers(text: &str) -> Option<Vec<f32>> {
    text.split(',').map(|v| v.trim().parse().ok().filter(|v: &f32| v.is_finite() && *v >= 0.0)).collect()
}

/// `N` finite numbers of at least 0, comma separated.
fn numbers<const N: usize>(text: &str) -> Option<[f32; N]> {
    parse_numbers(text)?.try_into().ok()
}

/// Express a share as a percentage without binary rounding noise for common tenths/hundredths (e.g. `0.6` -> `60`).
fn percent(share: f32) -> f32 {
    let pct = share * 100.0;
    let rounded = (pct * 100.0).round() / 100.0;
    if (pct - rounded).abs() <= 1e-4 {
        rounded
    } else {
        pct
    }
}

/// Ours in the filter, for the steering channel: the stick's cell and the keys' rates. `None` leaves the grid's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steering {
    pub stick: Option<Stick>,
    pub keys: Option<Rates>,
}

impl Steering {
    /// The grid and legacy steering path. The original curve uses the slip-adjusted speed.
    pub(crate) fn steer(&self, select: u32, grid: &Cell, a: f32, speed: f32) -> (Cell, f32) {
        match (select, self.stick, self.keys) {
            (STICK_CELL, Some(stick), _) => {
                let cell = Cell {
                    active: true,
                    nonlinear: false,
                    lin: 1.0,
                    c2: 0.0,
                    c3: 0.0,
                    rise: stick.rates.rise,
                    fall: stick.rates.fall,
                    fade: stick.fade,
                    fade_speed: if stick.fade > 0.0 { stick.fade_speed } else { 0.0 },
                };
                (cell, shaped(a, speed, stick.curve))
            }
            (BUTTON_CELL, _, Some(keys)) => (Cell { active: true, rise: keys.rise, fall: keys.fall, ..*grid }, a),
            _ => (*grid, a),
        }
    }

    /// With legacy commands only a stick with fade enabled recomputes the target for a held input.
    /// Without live motion, use the filter's usual speed.
    pub(crate) fn stick_fade_speed(&self, select: u32, speed: f32, motion: Option<(f32, [f32; 4])>) -> Option<f32> {
        let stick = self.stick?;
        if select != STICK_CELL || stick.fade == 0.0 {
            return None;
        }
        Some(match motion {
            Some((fwd, vector)) => crate::filter::notify_a_slip_angle(fwd, vector, stick.slip_angle),
            None => speed,
        })
    }
}

/// The speed curve's blend at `speed` (m/s): 0 (linear) to 1 (a square).
pub fn k(speed: f32) -> f32 {
    ((speed - CURVE_FROM) * CURVE_SLOPE).clamp(0.0, 1.0)
}

/// The stick's target `x` (-1..1) at `speed`: `m + (m^2 - m) k` of its size `m` with `k` the share `curve` of [`k`],
/// so more of the travel goes to small angles the faster the car, while the end of the travel gives full lock at
/// every speed (OpenCMR2's response, `notes/steering-input.md`).
pub fn shaped(x: f32, speed: f32, curve: f32) -> f32 {
    shape(x, (k(speed) * curve).clamp(0.0, 1.0))
}

fn shape(x: f32, k: f32) -> f32 {
    let m = x.abs().min(1.0);
    (m + (m * m - m) * k).copysign(x)
}

/// A stick's axis `x` (-1..1) with its partner `y`: the round gate read as square (pushed to the edge on a diagonal,
/// the axis nearer the push reads full; along the axes and towards the centre nothing changes), then the dead zone
/// and the saturation (shares of the travel: below the dead zone 0, from the saturation on full).
pub fn stick(x: f32, y: f32, dead_zone: f32, saturation: f32) -> f32 {
    deadzones(stick_travel(x, y), dead_zone, saturation)
}

/// Signed travel at the square gate, before either deadzone. Also drives the launcher marker.
pub fn stick_travel(x: f32, y: f32) -> f32 {
    let longest = x.abs().max(y.abs());
    if longest <= 0.0 {
        return 0.0;
    }
    (x * (x * x + y * y).sqrt() / longest).clamp(-1.0, 1.0)
}

/// Remap square-gate travel to the active part between the two deadzones.
pub fn deadzones(square: f32, dead_zone: f32, saturation: f32) -> f32 {
    let m = square.abs();
    let v = if m <= dead_zone {
        0.0
    } else if m >= saturation || saturation <= dead_zone {
        1.0
    } else {
        (m - dead_zone) / (saturation - dead_zone)
    };
    v.copysign(square)
}

/// The player's steering settings (the launcher's `[steering]` in the bindings file): the stick's dead zone and
/// saturation (percent, the viewer's), its filtering and the keys' rates (the stepping process's flags).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub stick_dead_zone: f32,
    pub stick_saturation: f32,
    pub stick: Stick,
    pub keys: Rates,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            stick_dead_zone: 5.0,
            stick_saturation: 95.0,
            stick: Stick::default(),
            keys: Rates { rise: 2.5, fall: 5.0 },
        }
    }
}

/// The settings' section in the bindings file.
pub const SECTION: &str = "steering";
/// The rates' range, per second.
pub const RATE_RANGE: std::ops::RangeInclusive<f32> = 0.5..=20.0;
/// The curve's range, percent of the fitted `k`.
pub const CURVE_RANGE: std::ops::RangeInclusive<f32> = 0.0..=200.0;
/// The speed fade's range, percent reduction at saturation speed.
pub const FADE_RANGE: std::ops::RangeInclusive<f32> = 0.0..=95.0;
/// The fade saturation speed's range, km/h.
pub const FADE_SPEED_KMH_RANGE: std::ops::RangeInclusive<f32> = 30.0..=350.0;
/// The full-deflection slip angle's range, degrees.
pub const SLIP_ANGLE_RANGE: std::ops::RangeInclusive<f32> = 1.0..=90.0;
/// The default fade saturation speed, km/h.
pub const DEFAULT_FADE_SPEED_KMH: f32 = 180.0;
/// The default full-deflection slip angle, degrees.
pub const DEFAULT_SLIP_ANGLE: f32 = 40.0;

pub fn fade_speed_mps(kmh: f32) -> f32 {
    kmh / 3.6
}

pub fn fade_speed_kmh(mps: f32) -> f32 {
    (mps * 36.0).round() / 10.0
}

impl Settings {
    /// `[steering]` of the bindings file; a key missing or out of range keeps its default.
    pub fn parse(text: &str) -> Settings {
        let mut out = Settings::default();
        let sections = rbr_formats::ini::parse(text).unwrap_or_default();
        let Some(section) = sections.iter().find(|s| s.name == SECTION) else {
            return out;
        };
        let number = |key: &str, range: std::ops::RangeInclusive<f32>, default: f32| {
            section.get(key).and_then(|v| v.parse().ok()).filter(|v| range.contains(v)).unwrap_or(default)
        };
        out.stick_dead_zone = number("stick_dead_zone", 0.0..=50.0, out.stick_dead_zone);
        out.stick_saturation = number("stick_saturation", 50.0..=100.0, out.stick_saturation);
        out.stick.rates.rise = number("stick_rise", RATE_RANGE, out.stick.rates.rise);
        out.stick.rates.fall = number("stick_fall", RATE_RANGE, out.stick.rates.fall);
        out.stick.curve = number("stick_curve", CURVE_RANGE, out.stick.curve * 100.0) / 100.0;
        out.stick.fade = number("stick_fade", FADE_RANGE, out.stick.fade * 100.0) / 100.0;
        out.stick.fade_speed =
            fade_speed_mps(number("stick_fade_speed", FADE_SPEED_KMH_RANGE, fade_speed_kmh(out.stick.fade_speed)));
        out.stick.slip_angle = number("stick_slip_angle", SLIP_ANGLE_RANGE, out.stick.slip_angle);
        out.keys.rise = number("key_rise", RATE_RANGE, out.keys.rise);
        out.keys.fall = number("key_fall", RATE_RANGE, out.keys.fall);
        out
    }

    /// The `[steering]` keys and values [`Settings::parse`] reads.
    pub fn entries(&self) -> [(&'static str, String); 10] {
        [
            ("stick_dead_zone", self.stick_dead_zone.to_string()),
            ("stick_saturation", self.stick_saturation.to_string()),
            ("stick_rise", self.stick.rates.rise.to_string()),
            ("stick_fall", self.stick.rates.fall.to_string()),
            ("stick_curve", percent(self.stick.curve).to_string()),
            ("stick_fade", percent(self.stick.fade).to_string()),
            ("stick_fade_speed", fade_speed_kmh(self.stick.fade_speed).to_string()),
            ("stick_slip_angle", self.stick.slip_angle.to_string()),
            ("key_rise", self.keys.rise.to_string()),
            ("key_fall", self.keys.fall.to_string()),
        ]
    }

    /// The `[steering]` section [`Settings::parse`] reads.
    pub fn to_text(&self) -> String {
        self.entries().iter().fold(format!("[{SECTION}]\n"), |text, (key, value)| text + &format!("{key} = {value}\n"))
    }

    /// The stepping process's flags (`--stick-steering`, `--key-steering`), which a replay's header keeps.
    pub fn stepping_args(&self) -> [String; 4] {
        ["--stick-steering".into(), self.stick.arg(), "--key-steering".into(), self.keys.arg()]
    }

    /// The stick's dead zone and saturation as shares of the travel ([`stick`]).
    pub fn stick_shares(&self) -> (f32, f32) {
        (self.stick_dead_zone / 100.0, self.stick_saturation / 100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::step;

    const DT: f32 = 0.007;

    #[test]
    fn only_unversioned_fade_can_replay_the_held_stick_shortcut() {
        use crate::filter::{Filter, Grid, Raw};
        let filter = |arg| {
            Filter::new(Grid::from_settings(&crate::ini::Ini::default()))
                .with_steering(Steering { stick: Some(Stick::parse(arg).unwrap()), keys: None })
        };
        for arg in ["3,5,100", "3,5,100,0,50,40", "v2,3,5,100,50,50,40", "v3,3,5,100,50,50,40"] {
            assert!(!filter(arg).try_early_stick_fade(), "{arg}");
        }
        let mut later = filter("3,5,100,50,50,40");
        let mut early = later.clone();
        assert!(early.try_early_stick_fade());
        assert!(!early.try_early_stick_fade());
        let mut raw = Raw::default();
        (raw.channels[0], raw.select[0]) = (1.0, STICK_CELL);
        for f in [&mut early, &mut later] {
            f.notify(&raw);
            for _ in 0..60 {
                f.tic(DT);
            }
            assert_eq!(f.tic(DT).channels[0], 1.0);
            f.set_motion(Some((1.0, [0.0, -1.0, 0.0, 0.0])));
        }
        assert_eq!(early.tic(DT).channels[0], 1.0);
        assert_eq!(later.tic(DT).channels[0], 0.99);
    }

    #[test]
    fn replay_headers_keep_the_original_filter_or_the_progressive_one() {
        use crate::filter::{Filter, Grid, Raw};
        use rbr_recording::replay::{header, read_args};
        // Half stick, 300 km/h and 10 degrees slip. The legacy six-field command is still
        // saturated here, while v2 and v3 have already released some of both the curve and the lock.
        for (arg, expected) in [
            ("3,5,100", 0.25),
            ("3,5,100,50,50,40", 0.125),
            ("v2,3,5,100,50,50,40", 0.20166),
            ("v3,3,5,100,50,50,40", 0.20166),
        ] {
            let args = vec!["--stick-steering".to_string(), arg.to_string()];
            let saved = read_args(header(&args).as_slice()).unwrap();
            let stick = Stick::parse(&saved[1]).unwrap();
            assert_eq!(stick.arg(), arg);
            let mut filter = Filter::new(Grid::from_settings(&crate::ini::Ini::parse("")))
                .with_steering(Steering { stick: Some(stick), keys: None });
            let mut raw = Raw::default();
            (raw.channels[0], raw.select[0]) = (0.5, STICK_CELL);
            filter.notify(&raw);
            let forward = 300.0 / 3.6;
            let vector = [forward * 10.0_f32.to_radians().tan(), -forward, 0.0, 0.0];
            filter.set_motion(Some((forward, vector)));
            filter.set_speed(crate::filter::notify_a(forward, vector));
            let out = (0..100).map(|_| filter.tic(DT).channels[0]).last().unwrap();
            assert!((out - expected).abs() < 0.0001, "{arg}: {out}");
        }
    }

    #[test]
    fn zero_fade_still_records_the_shared_release_angle() {
        let mut settings = Settings::default();
        settings.stick.fade = 0.0;
        settings.stick.slip_angle = 30.0;
        let [_, arg, _, _] = settings.stepping_args();
        assert_eq!(arg, "v3,20,20,100,0,50,30");
        let stick = Stick::parse(&arg).unwrap();
        assert_eq!(stick, settings.stick);
        assert_eq!(stick.preview(50.0, 0.0).target(0.5), 0.25);
        assert_eq!(stick.preview(50.0, 30.0).target(-0.5), -0.5);
    }

    #[test]
    fn slip_releases_both_capped_speed_effects_even_above_saturation() {
        let stick = Stick { fade: 0.5, ..Stick::default() };
        assert_eq!(stick.preview(0.0, 0.0).target(0.5), 0.5);
        assert_eq!(stick.preview(25.0, 0.0).lock, 0.75);
        assert_eq!(stick.preview(50.0, 0.0).target(0.5), 0.125);
        let mut last = 0.125;
        for angle in 1..=40 {
            let now = stick.preview(100.0, angle as f32);
            assert_eq!(now.lock, stick.preview(50.0, -(angle as f32)).lock);
            let half = now.target(0.5);
            assert!(half > last && half - last < 0.03);
            last = half;
        }
        assert_eq!(last, 0.5);
        assert_eq!(stick.preview(100.0, 40.0).lock, 1.0);
        let strong = Stick { curve: 2.0, ..stick };
        assert_eq!(stick.preview(50.0, 20.0).target(0.5), strong.preview(50.0, 20.0).target(0.5));
    }

    #[test]
    fn a_slide_ending_at_high_fade_does_not_trap_countersteering() {
        use crate::filter::{Filter, Grid, Raw};
        let forward = fade_speed_mps(120.0);
        let motion = |angle: f32| Some((forward, [forward * angle.to_radians().tan(), -forward, 0.0, 0.0]));
        for dt in [DT, 1.0 / 720.0] {
            for fall in [0.5, 5.0] {
                for (direction, opposite) in [(1.0, -1.0), (-1.0, 1.0), (1.0, 0.0)] {
                    let stick = Stick {
                        rates: Rates { rise: 3.0, fall },
                        fade: 0.95,
                        fade_speed: fade_speed_mps(100.0),
                        slip_angle: 10.0,
                        ..Stick::default()
                    };
                    let mut filter = Filter::new(Grid::from_settings(&crate::ini::Ini::parse("")))
                        .with_steering(Steering { stick: Some(stick), keys: None });
                    let mut raw = Raw::default();
                    (raw.channels[0], raw.select[0]) = (direction, STICK_CELL);
                    filter.notify(&raw);
                    filter.set_motion(motion(11.0));
                    for _ in 0..(0.4 / dt) as usize {
                        filter.tic(dt);
                    }
                    assert_eq!(filter.tic(dt).channels[0], direction);
                    // Recover over 140 ms while holding full stick, then release it or reverse it.
                    let steps = (0.14 / dt).round() as usize;
                    for i in (0..steps).rev() {
                        filter.set_motion(motion(10.0 * i as f32 / steps as f32));
                        filter.tic(dt);
                    }
                    raw.channels[0] = opposite;
                    filter.notify(&raw);
                    let mut ticks = 0;
                    loop {
                        let out = filter.tic(dt).channels[0];
                        ticks += 1;
                        assert!(ticks <= (1.0 / (fall * dt)).ceil() as usize + 1);
                        if out == 0.0 {
                            break;
                        }
                        assert_eq!(out.signum(), direction);
                    }
                    // The first tick on the opposite side uses the reduced lock, without the return boost.
                    let next = filter.tic(dt).channels[0];
                    assert!((next - opposite * stick.rates.rise * (1.0 - stick.fade) * dt).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn v2_replays_keep_the_original_return_rate_after_lock_shrinks() {
        use crate::filter::{Filter, Grid, Raw};
        for (version, scale) in [("v2", 0.05), ("v3", 1.0)] {
            let stick = Stick::parse(&format!("{version},3,5,100,95,50,40")).unwrap();
            let mut filter = Filter::new(Grid::from_settings(&crate::ini::Ini::parse("")))
                .with_steering(Steering { stick: Some(stick), keys: None });
            let mut raw = Raw::default();
            (raw.channels[0], raw.select[0]) = (1.0, STICK_CELL);
            filter.notify(&raw);
            filter.set_motion(Some((50.0, [50.0, -50.0, 0.0, 0.0])));
            for _ in 0..60 {
                filter.tic(DT);
            }
            filter.set_motion(Some((50.0, [0.0, -50.0, 0.0, 0.0])));
            let first = filter.tic(DT).channels[0];
            assert!((first - (1.0 - 5.0 * scale * DT)).abs() < 1e-6);
            // Holding to the new limit must clear any extra rate before the next release.
            for _ in 0..600 {
                filter.tic(DT);
            }
            raw.channels[0] = 0.0;
            filter.notify(&raw);
            assert!((filter.tic(DT).channels[0] - 0.05 * (1.0 - 5.0 * DT)).abs() < 1e-6);
        }
    }

    #[test]
    fn held_stick_uses_the_preview_and_scales_both_rates() {
        use crate::filter::{Filter, Grid, Raw};
        let stick = Stick::default();
        let mut filter = Filter::new(Grid::from_settings(&crate::ini::Ini::parse("")))
            .with_steering(Steering { stick: Some(stick), keys: None });
        let mut raw = Raw::default();
        (raw.channels[0], raw.select[0]) = (-0.5, STICK_CELL);
        filter.notify(&raw);
        for slip in [0.0_f32, 12.0, -25.0, 42.0, 0.0] {
            let vector = [80.0 * slip.to_radians().tan(), -80.0, 0.0, 0.0];
            filter.set_motion(Some((80.0, vector)));
            filter.set_speed(crate::filter::notify_a(80.0, vector));
            let response = stick.preview(80.0, slip);
            let out = (0..100).map(|_| filter.tic(DT).channels[0]).last().unwrap();
            assert!((out - response.target(-0.5)).abs() < 1e-6);
        }
    }

    #[test]
    fn the_curve_is_linear_when_slow_and_keeps_full_lock_at_every_speed() {
        for x in [0.0, 0.25, 0.5, 0.75] {
            assert_eq!(shaped(x, 0.0, 1.0), x);
            assert_eq!(shaped(-x, CURVE_FROM, 1.0), -x);
        }
        for speed in [0.0, 10.0, 20.0, 30.0, 60.0] {
            assert_eq!(shaped(1.0, speed, 1.0), 1.0);
            assert_eq!(shaped(-1.0, speed, 2.0), -1.0);
        }
        assert_eq!(shaped(0.5, 60.0, 1.0), 0.25, "a square at top speed");
        assert_eq!(shaped(0.5, 60.0, 0.0), 0.5, "no curve at 0 %");
        let mid = shaped(0.5, CURVE_FROM + 1.0, 1.0);
        assert!(0.25 < mid && mid < 0.5, "{mid}");
    }

    #[test]
    fn the_curve_never_turns_back() {
        for speed in [0.0, 15.0, 40.0] {
            let mut last = 0.0;
            for i in 1..=100 {
                let y = shaped(i as f32 / 100.0, speed, 2.0);
                assert!(y >= last, "{speed} {i}");
                last = y;
            }
        }
    }

    #[test]
    fn a_round_gate_reads_square() {
        let d = std::f32::consts::FRAC_1_SQRT_2;
        assert!(stick(d, d, 0.0, 1.0) > 0.9999, "the diagonal's edge is full");
        assert_eq!(stick(d, d, 0.05, 0.95), 1.0);
        assert_eq!(stick(-0.5, 0.0, 0.0, 1.0), -0.5, "along the axis nothing changes");
        assert!((stick(0.05, 1.0, 0.0, 1.0) - 0.05).abs() < 1e-3, "pushed up, the side stays small");
        assert_eq!(stick(0.0, 0.0, 0.05, 0.95), 0.0);
    }

    #[test]
    fn the_dead_zone_and_saturation_span_the_travel() {
        assert_eq!(stick(0.04, 0.0, 0.05, 0.95), 0.0);
        assert_eq!(stick(-0.96, 0.0, 0.05, 0.95), -1.0);
        assert!((stick(0.5, 0.0, 0.05, 0.95) - 0.5).abs() < 1e-6);
        assert_eq!(stick(0.6, 0.0, 0.5, 0.4), 1.0, "a saturation inside the dead zone is a switch");
    }

    /// Steps from `from` towards `to` until it is reached; the seconds it took.
    fn seconds(cell: &Cell, from: f32, to: f32) -> f32 {
        let (mut b, mut steps) = (from, 0);
        while b != to {
            b = step(cell, to, b, DT, 0.0);
            steps += 1;
            assert!(steps < 10_000);
        }
        steps as f32 * DT
    }

    #[test]
    fn the_stick_steps_at_its_rates_with_no_fade() {
        let steering = Steering { stick: Stick::parse("3,5,100"), keys: None };
        let grid = Cell { fade: 0.5, fade_speed: 27.0, ..Cell::INITIAL };
        let (cell, a) = steering.steer(STICK_CELL, &grid, 1.0, 40.0);
        assert_eq!((cell.fade, a), (0.0, 1.0));
        let up = seconds(&cell, 0.0, 1.0);
        assert!((up - 1.0 / 3.0).abs() < 2.0 * DT, "{up}");
        let across = seconds(&cell, 1.0, -1.0);
        assert!((across - (1.0 / 5.0 + 1.0 / 3.0)).abs() < 3.0 * DT, "{across}");
    }

    #[test]
    fn the_keys_take_our_rates_and_keep_the_grid_s_fade() {
        let steering = Steering { stick: None, keys: Some(Rates { rise: 2.5, fall: 5.0 }) };
        let grid = Cell { rise: 0.3, fall: 0.5, fade: 0.5, fade_speed: 27.0, ..Cell::INITIAL };
        let (cell, _) = steering.steer(BUTTON_CELL, &grid, 1.0, 0.0);
        assert_eq!((cell.rise, cell.fall, cell.fade, cell.fade_speed), (2.5, 5.0, 0.5, 27.0));
        assert!(cell.active);
    }

    #[test]
    fn without_ours_the_grid_steps() {
        let grid = Cell { rise: 0.3, ..Cell::INITIAL };
        for select in [0, STICK_CELL, BUTTON_CELL] {
            assert_eq!(Steering::default().steer(select, &grid, 0.7, 30.0), (grid, 0.7));
        }
        let keys_only = Steering { stick: None, keys: Some(Rates { rise: 1.0, fall: 1.0 }) };
        assert_eq!(keys_only.steer(0, &grid, 0.7, 30.0), (grid, 0.7), "the axis cell is the grid's");
    }

    #[test]
    fn the_filter_steps_the_stick_with_ours() {
        use crate::filter::{Filter, Grid, Raw};
        let grid = Grid::from_settings(&crate::ini::Ini::parse(""));
        let mut raw = Raw::default();
        (raw.channels[0], raw.select[0]) = (0.5, STICK_CELL);
        let ours = Steering { stick: Stick::parse("3,5,100"), keys: None };
        let mut filter = Filter::new(grid.clone()).with_steering(ours);
        filter.notify(&raw);
        filter.set_speed(60.0);
        let first = filter.tic(DT).channels[0];
        assert!((first - 3.0 * DT).abs() < 1e-6, "eased at the rise: {first}");
        let last = (0..200).map(|_| filter.tic(DT).channels[0]).last();
        assert_eq!(last, Some(0.25), "the square at top speed");
        let mut theirs = Filter::new(grid);
        theirs.notify(&raw);
        assert_eq!(theirs.tic(DT).channels[0], 0.5, "the grid's stick cell has no rates");
    }

    #[test]
    fn settings_round_trip_through_the_file_and_the_flags() {
        let defaults = Settings::default();
        assert_eq!(Settings::parse(""), defaults);
        let text = "[steering]\nstick_dead_zone = 8\nstick_curve = 150\nstick_fade = 55\nstick_fade_speed = 180\nstick_slip_angle = 25\nkey_rise = 99\n";
        let read = Settings::parse(text);
        assert_eq!(
            (
                read.stick_dead_zone,
                read.stick.curve,
                read.stick.fade,
                fade_speed_kmh(read.stick.fade_speed),
                read.stick.slip_angle,
                read.keys.rise,
            ),
            (8.0, 1.5, 0.55, 180.0, 25.0, defaults.keys.rise)
        );
        assert_eq!(Settings::parse(&read.to_text()), read);
        let [_, stick, _, keys] = read.stepping_args();
        assert_eq!((Stick::parse(&stick), Rates::parse(&keys)), (Some(read.stick), Some(read.keys)));
        assert_eq!(stick, "v3,20,20,150,55,50,25", "180 km/h is 50 m/s on the command line");
        assert_eq!(Stick::parse("3,5,100").unwrap().fade, 0.0);
        assert!(Stick::parse("v2,3,5,100").is_none());
        assert!(Stick::parse("v3,3,5,100").is_none());
        assert!(Stick::parse("v4,3,5,100,50,50,40").is_none());
        assert_eq!(Stick::parse("1,2"), None);
        assert_eq!(Stick::parse("3,5,100,99,50,30"), None);
        assert_eq!(Stick::parse("3,5,100,50,50,0"), None);
        assert_eq!(Rates::parse("1,-2"), None);
    }

    #[test]
    fn preview_clamps_negative_speed_and_curve_and_percent_avoids_round_trip_noise() {
        let stick = Stick { curve: -1.0, ..Stick::default() };
        let neg = stick.preview(-10.0, 0.0);
        assert_eq!(neg.lock, 1.0);
        assert_eq!(neg.target(0.5), 0.5);
        for v in [15, 27, 30, 53, 54, 59, 60] {
            let share = v as f32 / 100.0;
            assert_eq!(percent(share).to_string(), v.to_string(), "{v}");
        }
        for i in 0..=2000 {
            let expected = i as f32 / 10.0;
            let share = expected / 100.0;
            assert_eq!(percent(share), expected, "{expected}");
        }
        assert_eq!(percent(1.0 / 3.0), (1.0_f32 / 3.0) * 100.0);
        let noisy = Stick { fade: 0.6, curve: 0.59, ..Stick::default() };
        assert_eq!(noisy.arg(), "v3,20,20,59,60,50,40");
        assert_eq!(Settings { stick: noisy, ..Settings::default() }.entries()[4].1, "59");
        assert_eq!(Settings { stick: noisy, ..Settings::default() }.entries()[5].1, "60");
    }

    #[test]
    fn speed_fade_caps_straight_steering_and_releases_by_slip_angle() {
        use crate::filter::{Filter, Grid, Raw};
        let grid = Grid::from_settings(&crate::ini::Ini::parse(""));
        let mut raw = Raw::default();
        (raw.channels[0], raw.select[0]) = (1.0, STICK_CELL);
        let stick = Stick {
            model: StickModel::Legacy,
            rates: Rates { rise: 20.0, fall: 20.0 },
            curve: 1.0,
            fade: 0.5,
            fade_speed: 50.0,
            slip_angle: 30.0,
        };
        let mut filter = Filter::new(grid).with_steering(Steering { stick: Some(stick), keys: None });
        filter.notify(&raw);
        // Straight ahead at 50 m/s: full 50 % fade -> 0.50 max deflection.
        filter.set_speed(50.0);
        filter.set_motion(Some((50.0, [0.0, -50.0, 0.0, 0.0])));
        let straight = (0..100).map(|_| filter.tic(DT).channels[0]).last().unwrap();
        assert!((straight - 0.5).abs() < 1e-5, "{straight}");
        // Sliding at 15 degrees (sin 15 / sin 30 is ~0.518): partial release.
        let angle_15 = 15.0_f32.to_radians();
        let vec_15 = [50.0 * angle_15.sin(), -50.0 * angle_15.cos(), 0.0, 0.0];
        filter.set_speed(crate::filter::notify_a(50.0, vec_15));
        filter.set_motion(Some((50.0, vec_15)));
        let half_slide = (0..100).map(|_| filter.tic(DT).channels[0]).last().unwrap();
        assert!(half_slide > 0.7 && half_slide < 0.8, "{half_slide}");
        // Sliding at 30 degrees: full 100 % deflection retained.
        let angle_30 = 30.0_f32.to_radians();
        let vec_30 = [50.0 * angle_30.sin(), -50.0 * angle_30.cos(), 0.0, 0.0];
        filter.set_speed(crate::filter::notify_a(50.0, vec_30));
        filter.set_motion(Some((50.0, vec_30)));
        let full_slide = (0..100).map(|_| filter.tic(DT).channels[0]).last().unwrap();
        assert_eq!(full_slide, 1.0);
        // Hold the stick at the stop while the car straightens. Fade must take effect again at the fall rate.
        filter.set_speed(50.0);
        filter.set_motion(Some((50.0, [0.0, -50.0, 0.0, 0.0])));
        let first = filter.tic(DT).channels[0];
        assert_eq!(first, 1.0 - stick.rates.fall * 0.5 * DT);
        assert_eq!((0..100).map(|_| filter.tic(DT).channels[0]).last(), Some(0.5));
    }

    #[test]
    fn speed_fade_engages_when_accelerating_with_the_stick_held() {
        use crate::filter::{Filter, Grid, Raw};
        let grid = Grid::from_settings(&crate::ini::Ini::default());
        let stick = Stick { fade: 0.5, fade_speed: 50.0, ..Stick::default() };
        let mut filter = Filter::new(grid).with_steering(Steering { stick: Some(stick), keys: None });
        let mut raw = Raw::default();
        (raw.channels[0], raw.select[0]) = (-1.0, STICK_CELL);
        filter.notify(&raw);
        for (speed, expected) in [(0.0, -1.0), (25.0, -0.75), (50.0, -0.5)] {
            filter.set_speed(speed);
            filter.set_motion(Some((speed, [0.0, -speed, 0.0, 0.0])));
            assert_eq!((0..100).map(|_| filter.tic(DT).channels[0]).last(), Some(expected));
        }
    }
}
