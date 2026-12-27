//! The cabin's own sound, synthesised (`crate::cabin`, ours): the gears' whine, the road and the air as noise shaped by
//! octave, stones as single hits on sheet metal, and the body's low thumps. The levels are
//! those of recorded rally cabins under their engines (`notes/sound.md` "Rally cabin").

use std::f32::consts::TAU;

use super::voices::Gain;
use super::{FULL_SCALE, HEADROOM};
use crate::cabin::{Mesh, Step, Wheel};
use crate::places::Source;

/// A level in the mix, dB under full scale, as a voice's RMS or peak.
fn level(db: f32) -> f32 {
    10f32.powf(db / 20.0) * FULL_SCALE / HEADROOM
}

/// Added to what rings, far under hearing, so it never decays into denormal numbers, which are slow.
const ALIVE: f32 = 1e-6;

/// Seconds the gains take to follow a step.
const FOLLOW: f32 = 0.03;

/// Uniform noise, -1 to 1 (xorshift).
#[derive(Debug, Clone)]
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as i32 as f32 / 2_147_483_648.0
    }

    /// 0 to 1, 0 left out.
    fn share(&mut self) -> f32 {
        (self.next() * 0.5 + 0.5).max(1e-6)
    }
}

/// A second-order filter (RBJ's band-pass and low-pass).
#[derive(Debug, Clone, Copy, Default)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    /// A band-pass at `hz` that brings [`Noise`] to an RMS of 1.
    fn noise_band(rate: f32, hz: f32, q: f32) -> Biquad {
        let (sin, cos) = (TAU * hz / rate).sin_cos();
        let alpha = sin / (2.0 * q);
        let norm = 1.0 / (1.0 + alpha);
        // Uniform noise has an RMS of 1/sqrt(3); the band passes pi/2 f/q of its rate/2.
        let gain = (3.0 * (rate / 2.0) / (std::f32::consts::FRAC_PI_2 * hz / q)).max(3.0).sqrt();
        let b = alpha * norm * gain;
        Biquad { b: [b, 0.0, -b], a: [-2.0 * cos * norm, (1.0 - alpha) * norm], z: [0.0; 2] }
    }

    /// A band-pass at `hz` that turns one sample of 1 into a click of about that peak.
    fn click(rate: f32, hz: f32) -> Biquad {
        let mut band = Biquad::noise_band(rate, hz, 0.6);
        let peak = band.b[0];
        band.b.iter_mut().for_each(|b| *b /= peak);
        band
    }

    fn low_pass(rate: f32, hz: f32, q: f32) -> Biquad {
        let (sin, cos) = (TAU * hz / rate).sin_cos();
        let alpha = sin / (2.0 * q);
        let norm = 1.0 / (1.0 + alpha);
        let b = (1.0 - cos) * 0.5 * norm;
        Biquad { b: [b, 2.0 * b, b], a: [-2.0 * cos * norm, (1.0 - alpha) * norm], z: [0.0; 2] }
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// A road's or the air's bands: where each sits, Hz, and its width.
const BANDS: [(f32, f32); 4] = [(75.0, 0.8), (220.0, 0.7), (700.0, 0.7), (2100.0, 0.8)];
/// The top falls off through the shell and the helmet.
const TOP: f32 = 4200.0;
/// The four wheels together at [`ROAD_SPEED`], by ground: dB in the mix per band.
const TARMAC: [f32; 4] = [-34.0, -35.0, -37.0, -47.0];
const LOOSE: [f32; 4] = [-31.0, -30.0, -25.5, -28.0];
const SNOW: [f32; 4] = [-34.0, -32.0, -33.0, -40.0];
const ROAD_SPEED: f32 = 28.0;
/// Each band rises with this power of the speed.
const ROAD_POWER: [f32; 4] = [1.0, 1.3, 1.5, 1.8];
/// A slide adds this much of a rolling road's level for each m/s, on tarmac and on loose ground.
const SCRUB: [f32; 2] = [0.05, 0.12];
/// The road's patches: how fast its level wanders, Hz, and how far (as an exponent).
const PATCH_HZ: f32 = 9.0;
const PATCH: f32 = 0.45;
/// The air round the car at [`AIR_SPEED`], as [`TARMAC`].
const AIR: [f32; 4] = [-44.0, -41.0, -43.0, -49.0];
const AIR_SPEED: f32 = 40.0;
const AIR_POWER: f32 = 2.2;

/// Noise in [`BANDS`], each at its own gain.
#[derive(Debug, Clone)]
struct Hiss {
    noise: Noise,
    bands: [Biquad; 4],
    top: Biquad,
    gains: [Gain; 4],
    /// The level's own wander.
    patch: f32,
}

impl Hiss {
    fn new(rate: f32, seed: u32) -> Hiss {
        Hiss {
            noise: Noise(seed),
            bands: BANDS.map(|(hz, q)| Biquad::noise_band(rate, hz, q)),
            top: Biquad::low_pass(rate, TOP, 0.7),
            gains: Default::default(),
            patch: 0.0,
        }
    }

    fn next(&mut self, k: f32, patch_k: f32) -> f32 {
        let x = self.noise.next();
        let sum: f32 = self.bands.iter_mut().zip(&mut self.gains).map(|(b, g)| b.run(x) * g.next(k)).sum();
        // A one-pole low-pass leaves noise at sqrt(k / 2) of its level.
        self.patch += (self.noise.next() * (6.0 / patch_k).sqrt() - self.patch) * patch_k;
        self.top.run(sum) * (PATCH * self.patch).exp()
    }
}

/// Something that rings when it is hit: too many modes to tell apart, so a hit is a click and noise that dies away in
/// bands.
#[derive(Debug)]
struct Metal {
    /// Each band's middle, Hz, the seconds it takes to a tenth of its power, and how loud it rings.
    rings: [(f32, f32, f32); 5],
    /// How narrow the bands are.
    q: f32,
    /// The click's own band, Hz, and its peak against the ringing's.
    click: (f32, f32),
    /// Where the top falls off on the way in, Hz.
    top: f32,
}

/// The floor and the arches round a wheel: a panel is too small to be loud low down, and the top is lost on the way in.
const PLATE: Metal = Metal {
    rings: [
        (300.0, 0.022, 0.35),
        (620.0, 0.016, 0.9),
        (1250.0, 0.011, 1.0),
        (2500.0, 0.008, 0.9),
        (4800.0, 0.005, 0.35),
    ],
    q: 1.1,
    click: (2300.0, 1.6),
    top: TOP,
};
/// The exhaust with a bang in it, through the floor: in the recorded cabins loudest at 500 Hz, little under 200 Hz, and
/// gone in 30 to 40 ms.
const EXHAUST: Metal = Metal {
    rings: [
        (250.0, 0.036, 0.35),
        (500.0, 0.036, 1.0),
        (1000.0, 0.034, 0.22),
        (2000.0, 0.026, 0.18),
        (4000.0, 0.014, 0.1),
    ],
    q: 2.5,
    click: (400.0, 0.3),
    top: 1900.0,
};
/// The gearbox as the dogs meet: a dull knock beside the driver.
const CASING: Metal = Metal {
    rings: [(160.0, 0.045, 0.6), (400.0, 0.03, 1.0), (900.0, 0.018, 0.7), (2100.0, 0.011, 0.45), (4200.0, 0.007, 0.2)],
    q: 1.5,
    click: (1200.0, 1.0),
    top: TOP,
};
/// The suspension and the floor as a wheel is thrown up: in the recorded cabins a big knock is loudest from 500 Hz to
/// 1 kHz (what their microphones lose under 120 Hz, [`BODY`] adds).
const UNDERBODY: Metal = Metal {
    rings: [(190.0, 0.05, 0.45), (400.0, 0.05, 1.0), (800.0, 0.04, 0.85), (1600.0, 0.028, 0.4), (3200.0, 0.016, 0.16)],
    q: 1.1,
    click: (900.0, 0.5),
    top: TOP,
};
/// Its peak, dB, at a strut's change of [`JOLT`] m/s in a step; smaller ones fall off by [`JOLTS`] and are soon silent,
/// bigger ones grow to [`JOLT_MOST`] times it.
const KNOCKS: f32 = -11.0;
const JOLT: f32 = 0.5;
const JOLTS: f32 = 2.2;
const JOLT_MOST: f32 = 1.8;

/// A hit on something by the mixer's one-shots ([`Cabin::knock`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Knock {
    /// A pop or a bang in the exhaust.
    Bang,
    /// A gear going in.
    Gear,
}
/// Their peaks at a gain of 1, dB in the mix; a bang's own size differs by up to [`BANG_SPREAD`] (as an exponent).
const BANG: f32 = -8.0;
const BANG_SPREAD: f32 = 0.45;
const GEAR: f32 = -17.0;
/// A gear's shunt through the body, as a strut's change, m/s.
const SHUNT: f32 = 0.08;

/// Hits a second at one wheel on loose ground at [`ROAD_SPEED`], from the smallest that count up; a slide throws more
/// ([`THROWN`] for each m/s), snow a few of its ice.
const STONES: f32 = 55.0;
const THROWN: f32 = 0.09;
const ICE: f32 = 0.12;
/// Over a stone's size its hits thin out by this power (the recordings': a hit 9 dB louder is ten times rarer), from
/// the smallest at [`STONE`] dB (its peak) up to [`BIGGEST`] times it.
const THINNING: f32 = 2.0;
const STONE: f32 = -30.5;
const BIGGEST: f32 = 20.0;
/// A stone touches the metal for this long, seconds: the smallest and the biggest.
const TOUCH: [f32; 2] = [0.00006, 0.00035];

/// A [`Metal`] and what still rings in it.
#[derive(Debug, Clone)]
struct Struck {
    metal: &'static Metal,
    noise: Noise,
    bands: [Biquad; 5],
    /// How loud each band rings now, and what is left of it a sample later.
    ringing: [f32; 5],
    fade: [f32; 5],
    click: Biquad,
    push: f32,
    top: Biquad,
    /// The seconds until it is silent ([`SILENT`]), and a sample's.
    left: f32,
    dt: f32,
}

/// A hit's peak that cannot be heard, dB, and the seconds in which any has rung out.
const SILENT: f32 = -65.0;
const RINGS: f32 = 0.25;

impl Struck {
    fn new(rate: f32, metal: &'static Metal, seed: u32) -> Struck {
        Struck {
            metal,
            noise: Noise(seed),
            bands: metal.rings.map(|(hz, ..)| Biquad::noise_band(rate, hz, metal.q)),
            ringing: [0.0; 5],
            // A tenth of the power is a time constant of ln(10) / 2.
            fade: metal.rings.map(|(_, ring, _)| (-std::f32::consts::LN_10 / 2.0 / (ring * rate)).exp()),
            click: Biquad::click(rate, metal.click.0),
            top: Biquad::low_pass(rate, metal.top, 0.7),
            push: 0.0,
            left: 0.0,
            dt: 1.0 / rate,
        }
    }

    /// Something hits it: `peak` as heard, `touch` seconds on it.
    fn hit(&mut self, peak: f32, touch: f32) {
        if peak < level(SILENT) {
            return;
        }
        self.left = RINGS;
        // The spectrum of a push this long.
        let push = |hz: f32| 1.0 / (1.0 + (2.5 * hz * touch).powi(2));
        for (ringing, (hz, _, share)) in self.ringing.iter_mut().zip(self.metal.rings) {
            let spot = 0.6 + 0.4 * self.noise.next();
            *ringing = (*ringing * *ringing + (peak * push(hz) * share * spot).powi(2)).sqrt();
        }
        let (hz, share) = self.metal.click;
        self.push += peak * push(hz) * share * self.noise.next().signum();
    }

    fn next(&mut self) -> f32 {
        if self.left <= 0.0 {
            return 0.0;
        }
        self.left -= self.dt;
        let x = self.noise.next();
        let mut sum = self.click.run(std::mem::take(&mut self.push) + ALIVE);
        for ((band, ringing), fade) in self.bands.iter_mut().zip(&mut self.ringing).zip(self.fade) {
            sum += band.run(x) * *ringing;
            *ringing = *ringing * fade + ALIVE;
        }
        self.top.run(sum)
    }
}

/// The body's low modes a wheel's strut shakes: Hz, seconds to a tenth of their power, and their share.
const BODY: [(f32, f32, f32); 5] =
    [(41.0, 0.07, 1.0), (58.0, 0.06, 1.0), (83.0, 0.05, 0.7), (121.0, 0.04, 0.3), (176.0, 0.03, 0.15)];
/// The thump a strut's change of 1 m/s in a step makes, dB at its peak, and the change past which it grows no more.
const THUMP: f32 = -15.0;
const THUMP_MOST: f32 = 1.5;
/// A step of the physics, seconds: the body takes a step's change over it, as all at once it would buzz at the steps' rate.
const STEP: f32 = 0.007;

/// The gears: their harmonics' levels, how much louder and how far ahead (radians) their teeth mesh at one side of the
/// shaft's turn, and the level at full load, dB, of the gearbox and the final drive. No two teeth are cut alike, so a
/// whine is never one clean line.
const HARMONICS: [f32; 3] = [1.0, 0.25, 0.08];
const SIDEBAND: f32 = 0.3;
const RUNOUT: f32 = 0.4;
/// How far its level wanders, as [`PATCH`].
const WANDER: f32 = 0.25;
const GEARS: [f32; 2] = [-36.0, -36.0];
/// The pitch below which the whine is only a rumble, Hz.
const WHINE: f32 = 350.0;

#[derive(Debug, Clone)]
struct Gears {
    /// Turns of the teeth and of the shaft.
    teeth: f32,
    shaft: f32,
    hz: [f32; 2],
    gain: Gain,
    /// The level's wander, as fast as a road's ([`PATCH_HZ`]).
    noise: Noise,
    patch: f32,
}

impl Gears {
    fn new(seed: u32) -> Gears {
        let noise = Noise(seed);
        Gears { teeth: 0.0, shaft: 0.0, hz: [0.0; 2], gain: Gain::default(), noise, patch: 0.0 }
    }

    fn aim(&mut self, mesh: &Mesh, loudest: f32) {
        self.hz = [mesh.teeth_hz, mesh.shaft_hz];
        let heard = (mesh.teeth_hz / WHINE).powi(2) / (1.0 + (mesh.teeth_hz / WHINE).powi(2));
        self.gain.target = level(loudest) * std::f32::consts::SQRT_2 * mesh.load.sqrt() * heard;
    }

    fn next(&mut self, k: f32, patch_k: f32, rate: f32) -> f32 {
        self.teeth = (self.teeth + self.hz[0] / rate).fract();
        self.shaft = (self.shaft + self.hz[1] / rate).fract();
        let gain = self.gain.next(k);
        if gain < 0.01 {
            return 0.0;
        }
        self.patch += (self.noise.next() * (6.0 / patch_k).sqrt() - self.patch) * patch_k;
        let side = (TAU * self.shaft).sin();
        let turn = TAU * self.teeth + RUNOUT * side;
        let top = rate * 0.4;
        let tone = |(n, share): (usize, &f32)| {
            let n = (n + 1) as f32;
            if n * self.hz[0] < top {
                share * (n * turn).sin()
            } else {
                0.0
            }
        };
        let sum: f32 = HARMONICS.iter().enumerate().map(tone).sum();
        gain * sum * (1.0 + SIDEBAND * side) * (WANDER * self.patch).exp()
    }
}

/// One wheel's part.
#[derive(Debug, Clone)]
struct Corner {
    road: Hiss,
    plate: Struck,
    noise: Noise,
    body: [Biquad; BODY.len()],
    underbody: Struck,
    /// Hits a second now, and samples to the next.
    rate: f32,
    wait: f32,
    /// The strut's last velocity, what the body has yet to take of its changes, and the samples it takes them in.
    strut: f32,
    push: f32,
    left: f32,
}

/// The side a part plays on without the mixer's stage: the recordings are close to mono, so a wheel is only a little to
/// its own.
pub(crate) fn side(source: Source) -> f32 {
    match source {
        Source::Wheel(k) if k % 2 == 0 => -0.35,
        Source::Wheel(_) => 0.35,
        _ => 0.0,
    }
}

/// Where each of [`Cabin::buses`] is made.
pub(crate) const PLACES: [Source; 6] =
    [Source::Wheel(0), Source::Wheel(1), Source::Wheel(2), Source::Wheel(3), Source::Gearbox, Source::Exhaust];

/// Which parts of it play ([`Cabin::render`]): the gears, the road and the air, the body, the stones and other hits.
pub(crate) type Parts = [bool; 4];

#[derive(Debug, Clone)]
pub(crate) struct Cabin {
    rate: f32,
    corners: [Corner; 4],
    wind: Hiss,
    gears: [Gears; 2],
    exhaust: Struck,
    casing: Struck,
    /// Heard in the car only.
    inside: Gain,
    /// The player's options for the engine and the tyres.
    volumes: [f32; 2],
    /// The last block, the wheels, the gears and the exhaust each their own ([`PLACES`]), and the air, which is all round
    /// the driver.
    pub buses: [Vec<f32>; PLACES.len()],
    pub air: Vec<f32>,
}

impl Cabin {
    pub(crate) fn new(rate: u32) -> Cabin {
        let rate = rate as f32;
        let corner = |k: u32| Corner {
            road: Hiss::new(rate, 0x1f2e_3d01 + 7919 * k),
            plate: Struck::new(rate, &PLATE, 0x51ab_3c01 + 977 * k),
            body: BODY.map(|(hz, ring, _)| {
                let q = std::f32::consts::PI * hz * ring * 2.0 / std::f32::consts::LN_10;
                Biquad::noise_band(rate, hz, q)
            }),
            underbody: Struck::new(rate, &UNDERBODY, 0x3ade_68b1 + 1213 * k),
            noise: Noise(0x2c1b_3c6d + 5077 * k),
            rate: 0.0,
            wait: 0.0,
            strut: 0.0,
            push: 0.0,
            left: 0.0,
        };
        Cabin {
            rate,
            corners: [0, 1, 2, 3].map(corner),
            wind: Hiss::new(rate, 0x6b8b_4567),
            gears: [0x7ab1_0c5d, 0x31d4_9e07].map(Gears::new),
            exhaust: Struck::new(rate, &EXHAUST, 0x0d15_ea5e),
            casing: Struck::new(rate, &CASING, 0x5eed_0cab),
            inside: Gain::default(),
            volumes: [1.0; 2],
            buses: Default::default(),
            air: Vec::new(),
        }
    }

    pub(crate) fn step(&mut self, step: Option<Step>, volumes: [f32; 2]) {
        self.volumes = volumes;
        self.inside.target = if step.is_some() { 1.0 } else { 0.0 };
        let Some(step) = step else { return };
        for (gears, (mesh, db)) in self.gears.iter_mut().zip(step.meshes.iter().zip(GEARS)) {
            gears.aim(mesh, db);
        }
        for (corner, wheel) in self.corners.iter_mut().zip(&step.wheels) {
            corner.aim(wheel, self.rate);
        }
        for (gain, db) in self.wind.gains.iter_mut().zip(AIR) {
            gain.target = level(db) * (step.speed / AIR_SPEED).min(1.6).powf(AIR_POWER);
        }
    }

    /// A one-shot of the mixer's, `gain` with its option in it.
    pub(crate) fn knock(&mut self, knock: Knock, gain: f32) {
        match knock {
            Knock::Bang => {
                let size = (BANG_SPREAD * self.exhaust.noise.next()).exp();
                self.exhaust.hit(level(BANG) * gain * size, 0.0);
            }
            Knock::Gear => {
                self.casing.hit(level(GEAR) * gain, TOUCH[1]);
                self.corners.iter_mut().for_each(|c| {
                    c.push += SHUNT * gain;
                    c.left = c.left.max(STEP * self.rate);
                });
            }
        }
    }

    /// The next `len` samples of its `parts` into [`Cabin::buses`] and [`Cabin::air`]; false when it is silent.
    pub(crate) fn render(&mut self, len: usize, [gears, road, body, hits]: Parts) -> bool {
        if self.inside.target == 0.0 && self.inside.now < 1e-4 {
            return false;
        }
        self.buses.iter_mut().for_each(|b| b.resize(len, 0.0));
        self.air.resize(len, 0.0);
        let of = |hz: f32| 1.0 - (-TAU * hz / self.rate).exp();
        let (k, patch) = (1.0 - (-1.0 / (FOLLOW * self.rate)).exp(), of(PATCH_HZ));
        let on = |on: bool| f32::from(u8::from(on));
        let [engine, tyres] = self.volumes;
        for i in 0..len {
            let inside = self.inside.next(k);
            for (corner, bus) in self.corners.iter_mut().zip(&mut self.buses) {
                let [r, b, s] = corner.next(k, patch, self.rate);
                bus[i] = (r * on(road) + b * on(body) + s * on(hits)) * inside * tyres;
            }
            let whine: f32 = self.gears.iter_mut().map(|g| g.next(k, patch, self.rate)).sum();
            self.buses[4][i] = (whine * on(gears) * engine + self.casing.next() * on(hits)) * inside;
            self.buses[5][i] = self.exhaust.next() * on(hits) * inside;
            self.air[i] = self.wind.next(k, patch) * on(road) * inside * tyres;
        }
        true
    }
}

impl Corner {
    fn aim(&mut self, wheel: &Wheel, rate: f32) {
        let Wheel { speed, slide, loose, snow, strut } = *wheel;
        let tarmac = (1.0 - loose - snow).max(0.0);
        let scrub = 1.0 + slide * (SCRUB[0] * tarmac + SCRUB[1] * (loose + snow));
        for (band, gain) in self.road.gains.iter_mut().enumerate() {
            let power = [(tarmac, TARMAC), (loose, LOOSE), (snow, SNOW)].map(|(s, l)| s * level(l[band]).powi(2));
            let ground = power.iter().sum::<f32>().sqrt() / 2.0;
            // The four wheels are apart, so each has half the level.
            gain.target = ground * (speed / ROAD_SPEED).min(1.8).powf(ROAD_POWER[band]) * scrub;
        }
        let thrown = (speed / ROAD_SPEED) * (1.0 + THROWN * slide);
        self.rate = STONES * thrown.min(3.0) * (loose + ICE * snow);
        let jolt = (strut - self.strut).clamp(-THUMP_MOST, THUMP_MOST);
        self.push += jolt;
        self.left = STEP * rate;
        self.underbody.hit(level(KNOCKS) * (jolt.abs() / JOLT).powf(JOLTS).min(JOLT_MOST), TOUCH[1]);
        self.strut = strut;
    }

    /// The road, the body and the stones.
    fn next(&mut self, k: f32, patch: f32, rate: f32) -> [f32; 3] {
        let road = self.road.next(k, patch);
        self.wait -= self.rate / rate;
        if self.wait <= 0.0 && self.rate > 0.0 {
            // Hits at random have an exponential wait between them.
            self.wait = -self.noise.share().ln();
            let size = self.noise.share().powf(-1.0 / THINNING).min(BIGGEST);
            let big = size.ln() / BIGGEST.ln();
            let touch = TOUCH[0] * (TOUCH[1] / TOUCH[0]).powf(big);
            self.plate.hit(level(STONE) * size, touch);
        }
        let share = self.push / self.left.max(1.0);
        self.push -= share;
        self.left -= 1.0;
        let push = share * level(THUMP) * rate.sqrt() * 0.1 + ALIVE;
        let body: f32 = self.body.iter_mut().zip(BODY).map(|(b, (_, _, share))| b.run(push) * share).sum();
        [road, body + self.underbody.next(), self.plate.next()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;
    const ALL: Parts = [true; 4];

    /// A second at `step`, after a tenth for the gains: the wheels' and the gears' sum.
    fn second(step: Step, parts: Parts) -> Vec<f32> {
        let mut cabin = Cabin::new(RATE);
        cabin.step(Some(step), [1.0; 2]);
        assert!(cabin.render(RATE as usize / 10, parts));
        assert!(cabin.render(RATE as usize, parts));
        (0..RATE as usize).map(|i| cabin.buses.iter().map(|b| b[i]).sum()).collect()
    }

    fn on(loose: f32) -> Step {
        let wheel = Wheel { speed: 25.0, loose, ..Wheel::default() };
        Step { speed: 25.0, wheels: [wheel; 4], ..Step::default() }
    }

    fn db(x: &[f32]) -> f32 {
        let power = x.iter().map(|s| (s / level(0.0)).powi(2)).sum::<f32>() / x.len() as f32;
        10.0 * (power + 1e-12).log10()
    }

    #[test]
    fn nothing_plays_outside_the_car() {
        let mut cabin = Cabin::new(RATE);
        cabin.step(None, [1.0; 2]);
        assert!(!cabin.render(441, ALL));
        // Left at speed it fades out and then stops.
        cabin.step(Some(on(1.0)), [1.0; 2]);
        assert!(cabin.render(4410, ALL));
        cabin.step(None, [1.0; 2]);
        cabin.render(RATE as usize, ALL);
        assert!(!cabin.render(441, ALL));
    }

    #[test]
    fn gravel_is_louder_than_tarmac_and_only_it_throws_stones() {
        let road = [false, true, false, false];
        let stones = [false, false, false, true];
        assert!(db(&second(on(1.0), road)) > db(&second(on(0.0), road)) + 4.0);
        let thrown = second(on(1.0), stones);
        assert!(db(&second(on(0.0), stones)) < -100.0 && (-30.0..-15.0).contains(&db(&thrown)), "{}", db(&thrown));
        // Single hits: the peaks stand far over the mean.
        let peak = thrown.iter().fold(0.0f32, |m, s| m.max(s.abs())) / level(0.0);
        assert!(20.0 * peak.log10() > db(&thrown) + 15.0);
        assert!(thrown.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn a_standing_car_is_silent() {
        assert!(db(&second(Step::default(), ALL)) < -100.0);
    }

    #[test]
    fn the_whine_is_at_the_teeth_s_pitch() {
        let mesh = Mesh { teeth_hz: 1500.0, shaft_hz: 75.0, load: 1.0 };
        let whine = second(Step { meshes: [mesh, Mesh::default()], ..Step::default() }, ALL);
        let rises = whine.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((1495..=1505).contains(&rises), "{rises}");
        assert!((db(&whine) - GEARS[0]).abs() < 1.5, "{}", db(&whine));
    }

    /// A bang rings at its place alone, is loudest round 500 Hz, and is gone in a tenth of a second.
    #[test]
    fn a_bang_rings_through_the_floor() {
        let mut cabin = Cabin::new(RATE);
        cabin.step(Some(Step::default()), [1.0; 2]);
        cabin.render(4410, ALL);
        cabin.knock(Knock::Bang, 1.0);
        cabin.render(RATE as usize / 5, ALL);
        let bang = &cabin.buses[5];
        assert!(db(&bang[..1323]) > -26.0, "{}", db(&bang[..1323]));
        assert!(db(&bang[4410..]) < db(&bang[..1323]) - 20.0);
        let octave = |hz: f32| {
            let mut band = Biquad::noise_band(RATE as f32, hz, 5.0);
            db(&bang[..2205].iter().map(|s| band.run(*s)).collect::<Vec<_>>())
        };
        let [low, middle, high] = [125.0, 500.0, 2000.0].map(octave);
        assert!(middle > low + 6.0 && middle > high + 6.0, "{low} {middle} {high}");
        assert!(cabin.buses[..5].iter().all(|b| db(b) < -60.0));
    }

    /// A gear going in knocks in its casing and shakes the body.
    #[test]
    fn a_gear_knocks_and_shunts() {
        let mut cabin = Cabin::new(RATE);
        cabin.step(Some(Step::default()), [1.0; 2]);
        cabin.render(4410, ALL);
        cabin.knock(Knock::Gear, 1.0);
        cabin.render(2205, ALL);
        assert!(db(&cabin.buses[4]) > -40.0 && db(&cabin.buses[0]) > -60.0);
        assert!(db(&cabin.buses[5]) < -100.0);
    }

    /// A strut's jolt thumps low and dies away.
    #[test]
    fn a_jolt_thumps_the_body() {
        let mut cabin = Cabin::new(RATE);
        cabin.step(Some(Step::default()), [1.0; 2]);
        cabin.render(4410, ALL);
        let wheel = Wheel { strut: 1.0, ..Wheel::default() };
        cabin.step(
            Some(Step { wheels: [wheel, Wheel::default(), Wheel::default(), Wheel::default()], ..Step::default() }),
            [1.0; 2],
        );
        cabin.render(RATE as usize, ALL);
        let bus = &cabin.buses[0];
        assert!(db(&bus[..4410]) > -40.0, "{}", db(&bus[..4410]));
        assert!(db(&bus[RATE as usize / 2..]) < db(&bus[..4410]) - 40.0);
    }

    /// A strut's small moves on a smooth road do not knock, a jolt does.
    #[test]
    fn only_a_jolt_knocks_under_the_floor() {
        let knock = |strut: f32| {
            let mut corner = Cabin::new(RATE).corners[0].clone();
            corner.aim(&Wheel { strut, ..Wheel::default() }, RATE as f32);
            db(&(0..2205).map(|_| corner.underbody.next()).collect::<Vec<_>>())
        };
        assert!(knock(0.05) < -50.0 && knock(0.6) > -20.0, "{} {}", knock(0.05), knock(0.6));
    }
}
