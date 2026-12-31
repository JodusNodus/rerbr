//! The tyre sounds from each wheel on the ground (`rbr_recording::sound::Contact`): the surface loops of
//! `CTireSnd::M5fd0` (0x4d5fd0, read in the disassembly) and the off-road rattles of `CCarSound::Mce10` (0x4ace10).
//! Pure: gains, pitches and the samples to play per step. rbr-recomp `notes/sound.md` section 6.
//!
//! The road under a rolling wheel is the cabin's and the open air's own sound (`crate::cabin`, from [`ground`]). What is
//! sampled per wheel: the squeal of tarmac under a sliding tyre, by the sliding power ([`SQUEAL_POWER`]), and the
//! wetness (`TIRE::SURFACES SkidWater` at the `CSigTireParticles` splash that `M6560` 0x4d6560 keeps). Per frame,
//! `M7330` (0x4d7330) plays the gravel hits (`IMPACT::GRUS`) off tarmac at a rate from the tyre's force. The original's
//! frame-rate updates run here once per physics step (ours).

use rbr_formats::exe_data;
use rbr_formats::world_tables::ROAD_SURFACES;
use rbr_math::math::smoothstep;
use rbr_recording::car::{Contact, Wheel};

use crate::voice::{Command, Shot, WheelLoop};

/// The 1.02 exe's surface table (`E31Tire::M5f80`, `exe_data`), one row of six words per surface id: the gain bits
/// (f32), the first and second material (0 gravel, 1 tarmac, 2 snow), the pitch and the second material's share
/// (16.16), and a variant word (0, 0x400 or 0x800) the handler reads and then discards.
const SURFACE_TABLE: u32 = 0x0073_5C80;

/// Surface `id`'s row of [`SURFACE_TABLE`].
fn surface_row(id: u32) -> [u32; 6] {
    std::array::from_fn(|k| exe_data::u32(SURFACE_TABLE + 0x18 * (id & 0xff) + 4 * k as u32).unwrap_or_default())
}

/// The slide ([`Contact::slide`]) from which a tyre skids under NGP, and the one at which all of it slides. The exe measures
/// the slide by a grip word, `0.75 * slide + 0.5`: full at 2 (0x72ad94), from a threshold of 1.25 (0x7344d8), in place of which
/// NGP's patch of `M5fd0` (0x4d6197, 0x4d62a2) reads one from NGP.dll (`10173478` on a tarmac-first surface,
/// `1017347c` on the others): NGP's settings `tarmacSkidSoundThreshold` and `skidSoundThreshold` in percent (10 to
/// 200), whose default 100 is 1 (both 1 in every NGP snapshot).
const SKID: f32 = 2.0 / 3.0;
const SKID_FULL: f32 = 2.0;
/// Ours (`notes/sound.md` "Tyres and surfaces"): the squeal fades in from half way to the peak of the grip to the
/// peak, as more of the contact patch slides, instead of 1.02's switch at [`SKID`].
const SKID_FADE: [f32; 2] = [0.5, 1.0];
/// Ours: the squeal follows the power the sliding rubber dissipates, the normal force times a slide
/// speed: the contact's speed (near the peak the lateral slide is a share of it, folded in here) plus the spin
/// slip times a nominal radius. Full at [`SQUEAL_POWER`] W, the 90th percentile while squealing on an
/// NGP tarmac drive (RSF 1654149, median a third of it). Its gain goes with the square root, so its level in dB
/// follows the power's.
const SQUEAL_POWER: f32 = 150_000.0;
/// The squeal at full power (ours): the recordings of cabins have it in a full slide only, and quiet.
const SQUEAL_GAIN: f32 = 0.354;
const SQUEAL_RADIUS: f32 = 0.315;
/// Ours: past the peak the squeal's pitch falls to this factor at a full slide, the rougher scrub of the whole patch.
const SQUEAL_SLIDE_PITCH: f32 = 0.9;
/// 16.16 to a float (0x7319f4).
const FIXED: f32 = 1.0 / 65536.0;

/// The wetness voice decays by 0.95 (0x7355d4) a frame, to 0 below 0.001 (0x795e94); the splash sets it, at most 1.
const WET_DECAY: f32 = 0.95;
const QUIET: f32 = 0.001;

/// Ours: each wheel's water as the renderer sees it ([`Tyres::set_water`]; its wheel spray's), in place of 1.02's
/// splash, 0 in every drive: in a puddle, a swish on the wetness voice (`TIRE::SURFACES SkidWater`)
/// by its depth and the speed ([`SWISH_GAIN`]), darker on loose ground ([`LOOSE_PITCH`]), brighter with
/// speed ([`WATER_PITCH`]); it plays at the tyres' distance and, in the car, through the cabin low-pass
/// (`crate::mixer`). A wet road has no loop of its own (the owner's choice); its wetness only stops the squeal.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Water {
    /// How much of a puddle the standing water is, 0 to 1 (the spray's plume depth: 0 under a wet rut's film).
    pub puddle: f32,
    /// The ground's wetness: 0 dry, 0.5 damp, 1 wet.
    pub wet: f32,
    /// Gravel, dirt or grass rather than tarmac.
    pub loose: bool,
}

/// The wheel speeds, m/s, over which a puddle's swish rises from nothing to full (the spray's).
const PUDDLE_SPEED: [f32; 2] = [2.0, 15.0];
const SWISH_GAIN: f32 = 0.35;
const LOOSE_PITCH: f32 = 0.78;
/// The water's pitch from standstill to [`WATER_PITCH_TOP`] m/s; the swish's times 0.85 at full puddle depth.
const WATER_PITCH: [f32; 2] = [0.85, 1.1];
const WATER_PITCH_TOP: f32 = 40.0;
const DEEP_PITCH: f32 = 0.85;

/// A puddle's swish pitch in `water` at wheel speed `speed`, lower the deeper (ours, [`Water`]).
fn water_pitch(water: &Water, speed: f32) -> f32 {
    let base = if water.loose { LOOSE_PITCH } else { 1.0 };
    let pace = WATER_PITCH[0] + (WATER_PITCH[1] - WATER_PITCH[0]) * (speed / WATER_PITCH_TOP).clamp(0.0, 1.0);
    base * pace * (1.0 - (1.0 - DEEP_PITCH) * water.puddle)
}

/// The gravel hits: off a tarmac-first surface a hit is due every `trunc(50 / (soil + 0.01))` frames (0x7304a0,
/// 0x72f440), from 1 to 999, while the wheel touches the ground and the car is within 20 m (0x72f614) of the
/// listener. The pitch is the surface table's word 0 plus `(rand() % 10) * 0.02 - 0.1` (0x72fcb4, 0x72b068).
const GRUS_RATE: f32 = 50.0;
const GRUS_FORCE: f32 = 0.01;
const GRUS_FRAMES: u32 = 1000;
const GRUS_NEAR: f32 = 20.0;
const GRUS_PITCH_STEP: f32 = 0.02;
const GRUS_PITCH_OFFSET: f32 = 0.1;
/// Ours: a wheel's hits come at most every [`GRUS_MIN_FRAMES`] frames, and those due more often than every
/// [`GRUS_DENSE`] frames play at `sqrt(frames / GRUS_DENSE)`, so that dense gravel keeps the loudness of 10 hits a
/// second a wheel instead of a constant crackle (1.02: up to 60 at full volume).
const GRUS_MIN_FRAMES: u32 = 3;
const GRUS_DENSE: u32 = 6;
/// The game's frames, which the gravel hits' counter and the wetness decay run on (`Vf0c` 0x4d8290 from the
/// frame update, no time step): 60 a second of the drive's time here, as 1.02 runs with `WaitRetrace = true` (the
/// retail `RichardBurnsRally.ini`) on a 60 Hz display (ours: the original's rate follows its frame rate).
pub(crate) const FRAME_RATE: f32 = 60.0;

/// The off-road rattles: at or above 5 km/h (0x72ae44) with all four wheels off the road, one plays each
/// `10 / speed` seconds (0x72b154).
const OFFROAD_SPEED: f32 = 5.0;
const OFFROAD_PERIOD: f32 = 10.0;
/// The off-road samples (`CAR::OTHER Offroad1-7`).
pub const OFFROAD_SAMPLES: usize = 7;

/// The slides over which a wheel goes from rolling to sliding, and the share of its speed it slides at then
/// ([`ground`]).
const CABIN_SLIDE: [f32; 2] = [SKID, SKID_FULL];
const CABIN_SLIDE_SHARE: f32 = 0.3;
/// Guesses for the scrub's power: fade out at walking pace and cap each wheel near a loaded outside tyre
/// so a big compression in a slide cannot drown the rest of the car.
const SCRUB_SPEED: [f32; 2] = [2.0, 22.0];
const SCRUB_LOAD: f32 = 4000.0;
const FEW_STONES: f32 = 0.35;

/// Bare ice, the one surface of its kind (`rbr_formats::world_tables`), and how hard a stud taps it against tarmac, a guess: it
/// bites into the softer ice.
const ICE: u32 = 116;
const ICE_TAPS: f32 = 0.5;

/// The surface materials of the table (`TIRE::SURFACES`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Material {
    Gravel,
    Tarmac,
    Snow,
}

/// The surface [`wheel`] takes of the contact's two.
fn surface(on: &Contact) -> u32 {
    on.surfaces[usize::from(on.share > 0.5)]
}

/// Whether the ground's first material is tarmac, for the cues (`crate::cues`).
pub(crate) fn on_tarmac(on: &Contact) -> bool {
    material(surface_row(on.surfaces[0])[1]) == Material::Tarmac
}

/// How far beyond peak grip the tyre has gone. This catches sideways slip even without wheelspin.
fn past_peak(on: &Contact) -> f32 {
    smoothstep([SKID_FADE[1], SKID_FULL], on.slide.max(0.0))
}

/// A wheel on the ground for the cabin's own sound (`crate::cabin`, but for its strut and what a flat tyre left of it).
pub(crate) fn ground(on: &Contact, studded: bool) -> crate::cabin::Wheel {
    let sound = wheel(on);
    let of = |m: Material| sound.share_of(m);
    let speed = on.speed.abs();
    // Past the friction peak the tread slides over the ground by a share of its speed.
    let past = smoothstep(CABIN_SLIDE, on.slide.max(0.0)) * CABIN_SLIDE_SHARE;
    let slide = SQUEAL_RADIUS * on.spin_slip + speed * past;
    // Tarmac is tarmac: 1.02's table mixes its gravel loop into all but the finest and cleanest for a coarser roll, and
    // stages lay `Medium_Clean`, `Fine_Covered` and the like over whole clean roads for their grip. The soft ground
    // beside the road throws far fewer stones than a gravel road.
    let few = if sound.tarmac {
        0.0
    } else if sound.off_road {
        FEW_STONES
    } else {
        1.0
    };
    // 1.02 plays its snow roads as an eighth of snow and the rest gravel; this sound has a snow of its own.
    let snowy = sound.materials[0].0 == Material::Snow;
    let hard = if surface(on) == ICE {
        ICE_TAPS
    } else if sound.tarmac {
        1.0 - of(Material::Snow)
    } else {
        0.0
    };
    crate::cabin::Wheel {
        speed,
        slide,
        scrub: past_peak(on) * smoothstep(SCRUB_SPEED, speed) * (on.load / SCRUB_LOAD).clamp(0.0, 1.0),
        loose: if snowy { 0.0 } else { of(Material::Gravel) * few },
        snow: if snowy { 1.0 } else { of(Material::Snow) },
        studs: if studded { hard } else { 0.0 },
        ..crate::cabin::Wheel::default()
    }
}

/// The ground under one wheel for a step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelSound {
    /// The surface's two materials and their shares of it.
    pub materials: [(Material, f32); 2],
    /// The squeal's power, 0 to 1 ([`SQUEAL_POWER`]), fading in with the slide ([`SKID_FADE`]); 0 off tarmac.
    pub squeal: f32,
    /// The squeal's pitch: the surface table's, lower as the patch slides past the peak ([`SQUEAL_SLIDE_PITCH`]).
    pub pitch: f32,
    /// The surface is not one of the road surfaces (`E31_5fa0` gives 1).
    pub off_road: bool,
    /// The surface's first material is tarmac (`+0x278`: no gravel hits).
    pub tarmac: bool,
    /// The gravel hits' period in frames (`+0x280`; 0 on tarmac) and their base pitch (the table's word 0, `+0x2a0`).
    pub grus_frames: u32,
    pub grus_pitch: f32,
}

impl WheelSound {
    /// How much of the surface is `material`.
    fn share_of(&self, material: Material) -> f32 {
        self.materials.iter().filter(|(m, _)| *m == material).map(|(_, share)| share).sum()
    }
}

fn material(word: u32) -> Material {
    match word {
        1 => Material::Tarmac,
        2 => Material::Snow,
        _ => Material::Gravel,
    }
}

/// `M5fd0` on one wheel's contact. NGP's patch
/// (0x4d60ab) takes the pair's second surface when its share is above 0.5 (0x795e18), its own road list
/// (`10171280`, called at 0x4d60df) and its skid threshold ([`SKID`]).
pub fn wheel(on: &Contact) -> WheelSound {
    let surface = surface(on);
    let row = surface_row(surface);
    let tarmac = material(row[1]) == Material::Tarmac;
    let share = row[4] as f32 * FIXED;
    let mut sound = WheelSound {
        materials: [(material(row[1]), 1.0 - share), (material(row[2]), share)],
        squeal: 0.0,
        pitch: row[3] as f32 * FIXED * (1.0 - (1.0 - SQUEAL_SLIDE_PITCH) * past_peak(on)),
        off_road: !ROAD_SURFACES.contains(&surface),
        tarmac,
        grus_frames: if tarmac { 0 } else { (GRUS_RATE / (on.soil + GRUS_FORCE)) as i32 as u32 },
        grus_pitch: f32::from_bits(row[0]),
    };
    if !on.slide.is_nan() {
        let power = on.load * (on.speed + SQUEAL_RADIUS * on.spin_slip);
        let power = sound.share_of(Material::Tarmac) * (power / SQUEAL_POWER).clamp(0.0, 1.0);
        sound.squeal = smoothstep(SKID_FADE, on.slide) * power;
    }
    sound
}

/// The tyres' state between steps.
#[derive(Debug, Clone, Default)]
pub struct Tyres {
    /// The off-road timer (`+0x41944`).
    timer: f32,
    /// Per wheel: the contact flag, the tarmac flag and the hit period as the last contact left them (`+0x40`,
    /// `+0x278`, `+0x280`; a wheel in the air keeps the last two), the hits' base pitch, the frame counter
    /// (`+0xb74`) and the wetness level.
    contact: [bool; 4],
    tarmac: [bool; 4],
    grus_frames: [u32; 4],
    grus_pitch: [f32; 4],
    grus_count: [u32; 4],
    /// The frames of [`FRAME_RATE`] not yet counted.
    frames: f32,
    wet: [f32; 4],
    /// The last splash each wheel's `CSigTireParticles` carried (`+0xac`).
    splash: [f32; 4],
    /// `IMPACT::GRUS` samples.
    pub grus_count_samples: usize,
    /// Ours ([`Water`]): each wheel's water from the renderer.
    water: Option<[Water; 4]>,
}

impl Tyres {
    /// Ours (`crate::impact`'s slide): `None` with a wheel on the ground, else whether the ground the wheels last ran
    /// on is loose (fewer than two on a tarmac-first surface).
    pub fn slide(&self) -> Option<bool> {
        (!self.contact.contains(&true)).then(|| self.tarmac.iter().filter(|&&t| t).count() < 2)
    }

    pub fn new(grus_samples: usize) -> Tyres {
        Tyres { grus_count_samples: grus_samples, ..Tyres::default() }
    }

    /// Each wheel's water as the renderer saw it at its last frame (ours, [`Water`]); `None` leaves 1.02's splash
    /// alone on the wetness voice.
    pub fn set_water(&mut self, water: Option<[Water; 4]>) {
        self.water = water;
    }

    /// The commands for one step of `dt` seconds: the squeal and wetness loops, the gravel hits, and an off-road rattle
    /// when it is due. `splash` is each wheel's `CSigTireParticles` splash of the step, `car_distance` the car's distance
    /// from the listener and `listener` where it is (a gravel hit plays at its wheel). `pick` gives the random numbers
    /// (the original's `rand()`).
    pub fn step(
        &mut self,
        wheels: &[Wheel; 4],
        splash: &[Option<f32>; 4],
        speed: f32,
        dt: f32,
        (car_distance, listener): (f32, [f32; 3]),
        mut pick: impl FnMut() -> u32,
    ) -> Vec<Command> {
        let mut out = Vec::with_capacity(20);
        let mut all_off = true;
        // The frame clock: the wetness decay and the gravel hits run on the game's frames (`Vf0c`), taken
        // as [`FRAME_RATE`] of the drive's time, so the viewer's frame rate does not change them.
        self.frames += dt * FRAME_RATE;
        let frames = self.frames.floor();
        self.frames -= frames;
        let frames = frames as u32;
        for (k, Wheel { contact, .. }) in wheels.iter().enumerate() {
            if let Some(s) = splash[k] {
                self.splash[k] = s;
            }
            // The frames' decay of the wetness voice (`M7ba0`/`M7ea0`), before the splash sets it again.
            for _ in 0..frames {
                self.wet[k] = if self.wet[k] * WET_DECAY < QUIET { 0.0 } else { self.wet[k] * WET_DECAY };
            }
            let contact = contact.as_ref();
            let sound = contact.map(wheel);
            all_off &= sound.is_some_and(|s| s.off_road);
            self.contact[k] = sound.is_some();
            if let Some(s) = sound {
                self.tarmac[k] = s.tarmac;
                self.grus_frames[k] = s.grus_frames;
                self.grus_pitch[k] = s.grus_pitch;
                // M5fd0: the splash level, at most 1 (a splash of 0 or less silences it).
                self.wet[k] = if self.splash[k] > 0.0 { self.splash[k].min(1.0) } else { 0.0 };
            }
            let wheel = k as u8;
            // Ours: the squeal dies on a wet road, as water stops the rubber's stick-slip.
            let dry = self.water.map_or(1.0, |w| (1.0 - w[k].wet.clamp(0.0, 1.0)).powi(2));
            let (squeal, pitch) = sound.map_or((0.0, 1.0), |s| (s.squeal * dry, s.pitch));
            let gain = SQUEAL_GAIN * squeal.sqrt();
            out.push(Command::WheelLoop { wheel, voice: WheelLoop::Squeal, gain, pitch });
            let (gain, pitch) = self.water(k, contact);
            out.push(Command::WheelLoop { wheel, voice: WheelLoop::Wetness, gain, pitch });
        }
        for _ in 0..frames {
            if car_distance > GRUS_NEAR {
                break;
            }
            for (k, wheel) in wheels.iter().enumerate() {
                let n = self.grus_frames[k];
                if !(1..GRUS_FRAMES).contains(&n) || !self.contact[k] {
                    continue;
                }
                self.grus_count[k] += 1;
                let n = n.max(GRUS_MIN_FRAMES);
                if n <= self.grus_count[k] && self.grus_count_samples > 0 {
                    let pitch = self.grus_pitch[k] + (pick() % 10) as f32 * GRUS_PITCH_STEP - GRUS_PITCH_OFFSET;
                    self.grus_count[k] = 0;
                    let shot = Shot::Grus(pick() as usize % self.grus_count_samples);
                    let distance = crate::cues::distance(wheel.at, listener);
                    let gain = (n.min(GRUS_DENSE) as f32 / GRUS_DENSE as f32).sqrt();
                    out.push(Command::Hit { shot, gain, pitch, distance, wheel: k as u8 });
                }
            }
        }
        // Mce10: the speed is CarSensorData's |p+8| * 3.6; the car's speed is taken for it (inferred).
        let kmh = speed.abs() * 3.6;
        if kmh >= OFFROAD_SPEED && all_off {
            self.timer -= dt;
            if self.timer <= 0.0 {
                self.timer = OFFROAD_PERIOD / kmh;
                out.push(Command::Shot { shot: Shot::Offroad(pick() as usize % OFFROAD_SAMPLES), gain: 1.0 });
            }
        } else if !all_off {
            self.timer = 0.0;
        }
        out
    }

    /// The wetness voice's gain and pitch for wheel `k`, `on` the ground or in the air, over the step:
    /// 1.02's splash level, or with the renderer's water the louder of it and a puddle's swish ([`Water`]).
    fn water(&self, k: usize, on: Option<&Contact>) -> (f32, f32) {
        let splash = (self.wet[k], 1.0);
        let Some(waters) = self.water else { return splash };
        let Some(on) = on else { return splash };
        let (water, speed) = (waters[k], on.speed.abs());
        let swish = water.puddle * smoothstep(PUDDLE_SPEED, speed);
        if swish <= 0.0 {
            return splash;
        }
        ((SWISH_GAIN * swish).max(self.wet[k]), water_pitch(&water, speed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cabin's wheel: a gravel road is loose, tarmac is not, the ground beside the road a little; past the peak it
    /// slides.
    #[test]
    fn a_wheel_s_ground_for_the_cabin() {
        let on = |surface, slide| ground(&contact(surface, slide, 3000.0, 0.0, 30.0), false);
        let [gravel, verge] = [17, 113].map(|s| on(s, 0.1));
        assert_eq!((gravel.loose, gravel.snow, gravel.speed, gravel.slide), (1.0, 0.0, 30.0, 0.0));
        // Every tarmac, fine to coarse and clean to covered in 1.02's names.
        for surface in [37, 45, 53, 65, 69, 73, 77, 81, 85] {
            let tarmac = on(surface, 0.1);
            assert_eq!((tarmac.loose, tarmac.snow), (0.0, 0.0), "{surface}");
        }
        assert_eq!(verge.loose, FEW_STONES);
        assert!((on(37, 2.0).slide - 30.0 * CABIN_SLIDE_SHARE).abs() < 1e-4);
        // 1.02's Arctic road, seven eighths gravel to its own sound.
        let snow = on(101, 0.0);
        assert_eq!((snow.snow, snow.loose), (1.0, 0.0));
    }

    #[test]
    fn scrub_builds_beyond_peak_grip_and_stays_quiet_at_a_walk() {
        let scrub = |slide, speed| ground(&contact(17, slide, 3000.0, 0.0, speed), false).scrub;
        let [peak, past, full] = [1.0, 1.4, 2.0].map(|slide| scrub(slide, 20.0));
        assert!(peak == 0.0 && peak < past && past < full);
        assert_eq!(scrub(2.0, 1.0), 0.0);
        assert_eq!(scrub(f32::NAN, 20.0), 0.0);
    }

    /// Studs tap tarmac and ice, and sink into gravel and snow.
    #[test]
    fn studs_are_heard_on_hard_ground_alone() {
        let on = |surface, studded| ground(&contact(surface, 0.1, 3000.0, 0.0, 30.0), studded).studs;
        assert_eq!([37, 85, ICE, 17, 113, 101].map(|s| on(s, true)), [1.0, 1.0, ICE_TAPS, 0.0, 0.0, 0.0]);
        assert_eq!([37, ICE].map(|s| on(s, false)), [0.0; 2]);
    }

    fn contact(surface: u32, slide: f32, load: f32, spin_slip: f32, speed: f32) -> Contact {
        Contact { surfaces: [surface, 0], speed, slide, spin_slip, load, ..Contact::default() }
    }

    /// Four wheels on `contact`.
    fn wheels(contact: Contact) -> [Wheel; 4] {
        [Wheel { contact: Some(contact), ..Wheel::default() }; 4]
    }

    /// The first tarmac surface of one material.
    fn tarmac() -> u32 {
        (0..256).find(|&id| surface_row(id)[1] == 1 && surface_row(id)[2] == 1 && surface_row(id)[4] == 0).unwrap()
    }

    /// The first wheel's `voice` in `out`: its gain and pitch.
    fn heard(out: &[Command], voice: WheelLoop) -> (f32, f32) {
        out.iter()
            .find_map(|c| match *c {
                Command::WheelLoop { wheel: 0, voice: v, gain, pitch } if v == voice => Some((gain, pitch)),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn the_squeal_fades_in_with_the_slide_and_follows_the_sliding_power() {
        // 2500 N at 30 m/s and 0.315 m times 20 rad/s of spin slip: 91 kW of 150.
        let s = wheel(&contact(tarmac(), 2.0, 2500.0, 20.0, 30.0));
        assert!((s.squeal - 2500.0 * (30.0 + 0.315 * 20.0) / 150_000.0).abs() < 1e-6);
        // Full at 150 kW; at the peak the pitch is the table's, past it lower.
        let peak = wheel(&contact(tarmac(), 1.0, 6000.0, 0.0, 30.0));
        assert_eq!((peak.squeal, peak.pitch), (1.0, surface_row(tarmac())[3] as f32 * FIXED));
        assert!((s.pitch / peak.pitch - 0.9).abs() < 1e-6);
        // From half way to the peak of the grip to the peak, smoothly; a NaN does not squeal, nor does gravel.
        let at = |surface: u32, slide: f32| wheel(&contact(surface, slide, 6000.0, 0.0, 30.0)).squeal;
        assert_eq!([0.0, 0.5, 0.75, 1.0, 2.0, f32::NAN].map(|s| at(tarmac(), s)), [0.0, 0.0, 0.5, 1.0, 1.0, 0.0]);
        assert_eq!(at(1, 2.0), 0.0);
    }

    #[test]
    fn the_squeal_dies_on_a_wet_road() {
        let gain = |water: Option<f32>| {
            let mut tyres = Tyres::new(0);
            tyres.set_water(water.map(|wet| [Water { wet, ..Water::default() }; 4]));
            let on = wheels(contact(tarmac(), 1.0, 6000.0, 0.0, 30.0));
            heard(&tyres.step(&on, &[None; 4], 30.0, 0.01, (0.0, [0.0; 3]), || 0), WheelLoop::Squeal).0
        };
        assert_eq!([None, Some(0.5), Some(1.0)].map(gain), [SQUEAL_GAIN, 0.5 * SQUEAL_GAIN, 0.0]);
    }

    /// The table's rows as the hand copy that preceded `exe_data` held them (spot checks).
    #[test]
    fn surface_rows_are_the_exe_table() {
        assert_eq!(surface_row(0), [0x3f19999a, 0, 0, 65536, 0, 0]);
        assert_eq!(surface_row(2), [0x3f19999a, 0, 0, 73728, 0, 1024]);
        assert_eq!(surface_row(0x100 + 2), surface_row(2));
    }

    #[test]
    fn the_pairs_second_surface_and_its_road_list() {
        // Surface 1 (gravel) with 101 (snow first) at a share of 0.6 plays 101.
        let mut on = contact(1, 0.0, 0.0, 0.0, 20.0);
        (on.surfaces[1], on.share) = (101, 0.6);
        let s = wheel(&on);
        assert_eq!(s.materials[0].0, Material::Snow);
        on.share = 0.5;
        assert_eq!(wheel(&on).materials[0].0, Material::Gravel);
        // Surface 33 is a road surface, 72 is not.
        assert!(!wheel(&contact(33, 0.0, 0.0, 0.0, 20.0)).off_road);
        assert!(wheel(&contact(72, 0.0, 0.0, 0.0, 20.0)).off_road);
    }

    #[test]
    fn a_wheel_that_leaves_the_ground_falls_silent() {
        let mut tyres = Tyres::new(21);
        let mut on = contact(tarmac(), 3.0, 9000.0, 80.0, 50.0);
        on.soil = 49.99;
        let mut step = |wheels| tyres.step(&wheels, &[None; 4], 50.0, 0.05, (0.0, [0.0; 3]), || 0);
        let gain = |c: &Command| match *c {
            Command::WheelLoop { gain, .. } | Command::Hit { gain, .. } => gain,
            _ => 0.0,
        };
        assert!(step(wheels(on)).iter().any(|c| gain(c) > 0.0));
        assert!(step([Wheel::default(); 4]).iter().all(|c| gain(c) == 0.0));
    }

    #[test]
    fn gravel_hits_come_at_the_force_rate_off_tarmac() {
        let mut tyres = Tyres::new(21);
        // Surface 1 is gravel first: 4.99 litres of soil a second give a hit every trunc(50 / 5) = 10 frames.
        let mut on = contact(1, 0.0, 0.0, 0.0, 10.0);
        on.soil = 4.99;
        let hits = |c: &[Command]| c.iter().filter(|c| matches!(c, Command::Hit { shot: Shot::Grus(_), .. })).count();
        let count: usize =
            (0..100).map(|_| hits(&tyres.step(&wheels(on), &[None; 4], 10.0, 0.01, (5.0, [0.0; 3]), || 4))).sum();
        assert_eq!(count, 20); // frames 10 to 50 of the first 59
                               // Beyond 20 m from the listener there are none.
        let far: usize =
            (0..100).map(|_| hits(&tyres.step(&wheels(on), &[None; 4], 10.0, 0.01, (30.0, [0.0; 3]), || 4))).sum();
        assert_eq!(far, 0);
        let pitch = (0..20)
            .flat_map(|_| tyres.step(&wheels(on), &[None; 4], 10.0, 0.01, (5.0, [0.0; 3]), || 4))
            .find_map(|c| match c {
                Command::Hit { pitch, .. } => Some(pitch),
                _ => None,
            });
        // The table's word 0 plus 4 * 0.02 - 0.1.
        assert!(pitch.is_some_and(|p| (p - (f32::from_bits(surface_row(1)[0]) - 0.02)).abs() < 1e-6));
    }

    #[test]
    fn dense_gravel_hits_are_capped_and_quieter() {
        let mut tyres = Tyres::new(21);
        // 49.99 litres a second are due every frame: one every 3 frames instead, at sqrt(3 / 6).
        let mut on = contact(1, 0.0, 0.0, 0.0, 10.0);
        on.soil = 49.99;
        let gains: Vec<f32> = (0..100)
            .flat_map(|_| tyres.step(&wheels(on), &[None; 4], 10.0, 0.01, (5.0, [0.0; 3]), || 4))
            .filter_map(|c| match c {
                Command::Hit { shot: Shot::Grus(_), gain, .. } => Some(gain),
                _ => None,
            })
            .collect();
        assert_eq!(gains.len(), 76); // frames 3 to 57 of the first 59, each wheel
        assert!(gains.iter().all(|g| (g - 0.5f32.sqrt()).abs() < 1e-6));
    }

    #[test]
    fn the_wetness_follows_the_splash() {
        let on = wheels(contact(1, 0.0, 0.0, 0.0, 20.0));
        let out = Tyres::new(0).step(&on, &[Some(0.4); 4], 20.0, 1.0 / 60.0, (0.0, [0.0; 3]), || 0);
        assert_eq!(heard(&out, WheelLoop::Wetness).0, 0.4);
    }

    #[test]
    fn off_road_rattles_follow_the_speed() {
        let mut tyres = Tyres::new(0);
        let grass = wheels(contact(0, 0.0, 0.0, 0.0, 10.0));
        let shots = |c: &[Command]| c.iter().filter(|c| matches!(c, Command::Shot { .. })).count();
        // 36 km/h: one rattle at once, then one each 10 / 36 s.
        let mut count = 0;
        for _ in 0..100 {
            count += shots(&tyres.step(&grass, &[None; 4], 10.0, 0.01, (5.0, [0.0; 3]), || 3));
        }
        assert_eq!(count, 4);
        let road = wheels(contact(1, 0.0, 0.0, 0.0, 10.0));
        assert_eq!(shots(&tyres.step(&road, &[None; 4], 10.0, 0.01, (5.0, [0.0; 3]), || 3)), 0);
        assert_eq!(shots(&tyres.step(&grass, &[None; 4], 1.0, 0.01, (5.0, [0.0; 3]), || 3)), 0);
    }

    /// One step of `tyres` on gravel (surface 1) at wheel speed `speed` in `water`: wheel 0's wetness voice (the
    /// swish), its gain and pitch.
    fn wet_step(tyres: &mut Tyres, water: Water, speed: f32) -> (f32, f32) {
        tyres.set_water(Some([water; 4]));
        let on = wheels(contact(1, 0.0, 0.0, 0.0, speed));
        heard(&tyres.step(&on, &[None; 4], speed, 1.0 / 60.0, (0.0, [0.0; 3]), || 0), WheelLoop::Wetness)
    }

    fn wet_tyres() -> Tyres {
        Tyres::new(0)
    }

    #[test]
    fn a_puddle_swishes_and_a_wet_road_alone_is_silent() {
        let mut tyres = wet_tyres();
        let puddle = Water { puddle: 1.0, wet: 1.0, loose: true };
        assert_eq!(wet_step(&mut tyres, Water::default(), 20.0), (0.0, 1.0));
        assert_eq!(wet_step(&mut tyres, puddle, 20.0).0, SWISH_GAIN);
        // A rut's film is no puddle (the spray's depth is 0 under 0.15 standing water), nor is a wet road.
        assert_eq!(wet_step(&mut tyres, Water { puddle: 0.0, ..puddle }, 20.0), (0.0, 1.0));
        assert_eq!(wet_step(&mut wet_tyres(), puddle, 2.0).0, 0.0, "walking pace");
    }

    #[test]
    fn without_the_renderers_water_the_wetness_follows_the_splash_alone() {
        let run = |water: Option<[Water; 4]>| {
            let mut tyres = wet_tyres();
            tyres.set_water(water);
            tyres.step(
                &wheels(contact(1, 0.0, 0.0, 0.0, 20.0)),
                &[Some(0.3); 4],
                20.0,
                1.0 / 60.0,
                (0.0, [0.0; 3]),
                || 0,
            )
        };
        assert_eq!(run(None), run(Some([Water::default(); 4])));
    }
}
