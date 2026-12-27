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

/// The sheet metal under and round a wheel: too many modes to tell apart, so a hit on it is a click and noise that dies
/// away, faster the higher it is. The bands it rings in, Hz, and the seconds each takes to a tenth of its power.
const PLATE: [(f32, f32); 5] = [(300.0, 0.022), (620.0, 0.016), (1250.0, 0.011), (2500.0, 0.008), (4800.0, 0.005)];
const PLATE_Q: f32 = 1.1;
/// How loud each rings: a floor panel is too small to be loud low down, and the top is lost on the way in.
const PLATE_SHARE: [f32; 5] = [0.35, 0.9, 1.0, 0.9, 0.35];
/// The click's own band, Hz, and its peak against the ringing's.
const CLICK: f32 = 2300.0;
const CLICK_SHARE: f32 = 1.6;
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

/// A wheel's sheet metal ([`PLATE`]).
#[derive(Debug, Clone)]
struct Plate {
    noise: Noise,
    bands: [Biquad; PLATE.len()],
    /// How loud each band rings now, and what is left of it a sample later.
    ringing: [f32; PLATE.len()],
    fade: [f32; PLATE.len()],
    click: Biquad,
    push: f32,
    top: Biquad,
}

impl Plate {
    fn new(rate: f32, seed: u32) -> Plate {
        Plate {
            noise: Noise(seed),
            bands: PLATE.map(|(hz, _)| Biquad::noise_band(rate, hz, PLATE_Q)),
            ringing: [0.0; PLATE.len()],
            // A tenth of the power is a time constant of ln(10) / 2.
            fade: PLATE.map(|(_, ring)| (-std::f32::consts::LN_10 / 2.0 / (ring * rate)).exp()),
            click: Biquad::click(rate, CLICK),
            top: Biquad::low_pass(rate, TOP, 0.7),
            push: 0.0,
        }
    }

    /// A stone hits it: `peak` as heard, `touch` seconds on it.
    fn hit(&mut self, peak: f32, touch: f32) {
        // The spectrum of a push this long.
        let push = |hz: f32| 1.0 / (1.0 + (2.5 * hz * touch).powi(2));
        for ((ringing, (hz, _)), share) in self.ringing.iter_mut().zip(PLATE).zip(PLATE_SHARE) {
            let spot = 0.6 + 0.4 * self.noise.next();
            *ringing = (*ringing * *ringing + (peak * push(hz) * share * spot).powi(2)).sqrt();
        }
        self.push += peak * push(CLICK) * CLICK_SHARE * self.noise.next().signum();
    }

    fn next(&mut self) -> f32 {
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

/// The gears: their harmonics' levels, the sideband their shaft puts on them, and the level at full load, dB, of the
/// gearbox and the final drive.
const HARMONICS: [f32; 3] = [1.0, 0.3, 0.08];
const SIDEBAND: f32 = 0.22;
const GEARS: [f32; 2] = [-36.0, -36.0];
/// The pitch below which the whine is only a rumble, Hz.
const WHINE: f32 = 350.0;

#[derive(Debug, Clone, Default)]
struct Gears {
    /// Turns of the teeth and of the shaft.
    teeth: f32,
    shaft: f32,
    hz: [f32; 2],
    gain: Gain,
}

impl Gears {
    fn aim(&mut self, mesh: &Mesh, loudest: f32) {
        self.hz = [mesh.teeth_hz, mesh.shaft_hz];
        let heard = (mesh.teeth_hz / WHINE).powi(2) / (1.0 + (mesh.teeth_hz / WHINE).powi(2));
        self.gain.target = level(loudest) * std::f32::consts::SQRT_2 * mesh.load.sqrt() * heard;
    }

    fn next(&mut self, k: f32, rate: f32) -> f32 {
        self.teeth = (self.teeth + self.hz[0] / rate).fract();
        self.shaft = (self.shaft + self.hz[1] / rate).fract();
        let gain = self.gain.next(k);
        if gain < 0.01 {
            return 0.0;
        }
        let top = rate * 0.4;
        let tone = |(n, share): (usize, &f32)| {
            let n = (n + 1) as f32;
            if n * self.hz[0] < top {
                share * (TAU * n * self.teeth).sin()
            } else {
                0.0
            }
        };
        let sum: f32 = HARMONICS.iter().enumerate().map(tone).sum();
        gain * sum * (1.0 + SIDEBAND * (TAU * self.shaft).sin())
    }
}

/// One wheel's part.
#[derive(Debug, Clone)]
struct Corner {
    road: Hiss,
    plate: Plate,
    noise: Noise,
    body: [Biquad; BODY.len()],
    /// Hits a second now, samples to the next, and the strut's last velocity and the push waiting.
    rate: f32,
    wait: f32,
    strut: f32,
    push: f32,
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

/// Which parts of it play ([`Cabin::render`]): the gears, the road and the air, the body, the stones.
pub(crate) type Parts = [bool; 4];

#[derive(Debug, Clone)]
pub(crate) struct Cabin {
    rate: f32,
    corners: [Corner; 4],
    wind: Hiss,
    gears: [Gears; 2],
    /// Heard in the car only.
    inside: Gain,
    /// The player's options for the engine and the tyres.
    volumes: [f32; 2],
    /// The last block, a wheel and then the gears each their own, and the air, which is all round the driver.
    pub buses: [Vec<f32>; 5],
    pub air: Vec<f32>,
}

impl Cabin {
    pub(crate) fn new(rate: u32) -> Cabin {
        let rate = rate as f32;
        let corner = |k: u32| Corner {
            road: Hiss::new(rate, 0x1f2e_3d01 + 7919 * k),
            plate: Plate::new(rate, 0x51ab_3c01 + 977 * k),
            body: BODY.map(|(hz, ring, _)| {
                let q = std::f32::consts::PI * hz * ring * 2.0 / std::f32::consts::LN_10;
                Biquad::noise_band(rate, hz, q)
            }),
            noise: Noise(0x2c1b_3c6d + 5077 * k),
            rate: 0.0,
            wait: 0.0,
            strut: 0.0,
            push: 0.0,
        };
        Cabin {
            rate,
            corners: [0, 1, 2, 3].map(corner),
            wind: Hiss::new(rate, 0x6b8b_4567),
            gears: Default::default(),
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
            corner.aim(wheel);
        }
        for (gain, db) in self.wind.gains.iter_mut().zip(AIR) {
            gain.target = level(db) * (step.speed / AIR_SPEED).min(1.6).powf(AIR_POWER);
        }
    }

    /// The next `len` samples of its `parts` into [`Cabin::buses`] and [`Cabin::air`]; false when it is silent.
    pub(crate) fn render(&mut self, len: usize, [gears, road, body, stones]: Parts) -> bool {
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
                bus[i] = (r * on(road) + b * on(body) + s * on(stones)) * inside * tyres;
            }
            let whine: f32 = self.gears.iter_mut().map(|g| g.next(k, self.rate)).sum();
            self.buses[4][i] = whine * on(gears) * inside * engine;
            self.air[i] = self.wind.next(k, patch) * on(road) * inside * tyres;
        }
        true
    }
}

impl Corner {
    fn aim(&mut self, wheel: &Wheel) {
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
        self.push += (strut - self.strut).clamp(-THUMP_MOST, THUMP_MOST);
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
        let push = std::mem::take(&mut self.push) * level(THUMP) * rate.sqrt() * 0.1 + ALIVE;
        let body = self.body.iter_mut().zip(BODY).map(|(b, (_, _, share))| b.run(push) * share).sum();
        [road, body, self.plate.next()]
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
}
