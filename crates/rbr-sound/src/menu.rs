//! The championship service park. A fan in the open air, metal knocks and an impact wrench.
//! The timing and positions follow CServiceParkSnd (0x4b98c0): at 60 Hz a draw starts a 0.7 s wait,
//! then a count of two gives one hit and a count of one gives none. Its 15-bit random numbers divided
//! by 65536 reach only the first three of five kinds, within eight metres on each axis. We choose
//! among all our takes of that kind. The co-driver preview shares the output device.

use std::sync::{Arc, Mutex};

use crate::data::{self, Wave};
use crate::device::{Output, Render};
use crate::engine::Rng;
use crate::extras::Extra;
use crate::mechanical::{overlay, strikes};
use crate::mixer::voices::{at_rms, LoopVoice, Playing};
use crate::mixer::{soft_clip, FULL_SCALE, GAIN_TIME};
use crate::preview::Preview;
use crate::world::{distance_gain, DEFAULT_MAX_DISTANCE};

/// The menus' headroom (ours): the drive's until Sound-5 lowered that one.
const HEADROOM: f32 = 0.5;

/// The service park's hit kinds, in `CServiceParkSnd`'s state order (`Vf4c` to `Vf5c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hit {
    Pneumatic,
    Hard,
    Medium,
}

const HITS: [Hit; 3] = [Hit::Pneumatic, Hit::Hard, Hit::Medium];

impl Hit {
    /// The voice's min distance (`+0x78`, after `+0x74` 17 m: 0x4b9d0e-0x4b9f95). 1.02 keeps it as the min with
    /// DirectSound's default max; NGP's max of 17 m would not change the gain, the hits being within 12 m.
    fn min_distance(self) -> f32 {
        match self {
            Hit::Pneumatic => 1.0,
            Hit::Hard => 5.0,
            Hit::Medium => 3.0,
        }
    }

    /// The wrench plays a little quieter than the other hits (`Vf4c`, 0x72f610).
    fn factor(self) -> f32 {
        if self == Hit::Pneumatic {
            0.8
        } else {
            1.0
        }
    }
}

/// The hit timer after a new draw (0x3f333333), seconds.
const HIT_TIMER: f32 = 0.7;
/// The menus' frame (ours: the original's is the render frame).
const FRAME: f32 = 1.0 / 60.0;

/// `rand() & 0xffff` as a fraction (`0x7319f4` = 1/65536).
fn fraction(rand: u32) -> f32 {
    (rand & 0xffff) as f32 / 65536.0
}

/// A tool at a place relative to the listener (x right, y, z).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParkSound {
    pub hit: Hit,
    pub at: [f32; 3],
}

/// `CServiceParkSnd`'s state: pure, a frame at a time.
#[derive(Debug, Clone, Default)]
pub struct Park {
    running: bool,
    timer: f32,
    count: i32,
    state: usize,
    at: [f32; 3],
}

impl Park {
    pub fn start(&mut self) {
        self.running = true;
        self.timer = 0.0;
        self.count = 1;
    }

    /// `CSigServicePark` 2: it stops (the caller stops the background).
    pub fn stop(&mut self) {
        self.running = false;
    }

    /// `M96b0`: true while the counter runs; else a new place, count and timer, and false.
    fn burst(&mut self, rand: &mut impl FnMut() -> u32) -> bool {
        if self.count != 0 {
            return true;
        }
        let y = (fraction(rand()) + 0.5) * 32.0;
        let x = (fraction(rand()) + 0.5) * 32.0;
        self.at = [(x as i32 - 24) as f32, (y as i32 - 24) as f32, -1.0];
        self.count = (fraction(rand()) * 4.0) as i32 + 1;
        self.timer = HIT_TIMER;
        false
    }

    /// `Vf08`: one frame of `dt` seconds.
    pub fn frame(&mut self, dt: f32, mut rand: impl FnMut() -> u32) -> Option<ParkSound> {
        if !self.running {
            return None;
        }
        if self.timer <= 0.0 {
            self.count -= 1;
            if self.count == 0 {
                self.state = (fraction(rand() & 0x7fff) * 5.0) as usize;
            }
            if self.burst(&mut rand) {
                self.timer -= dt;
                return Some(ParkSound { hit: HITS[self.state], at: self.at });
            }
        }
        self.timer -= dt;
        None
    }
}

/// The service park's samples.
#[derive(Debug, Clone)]
pub struct MenuBank {
    background: Arc<Wave>,
    hits: [Vec<Arc<Wave>>; 3],
}

impl MenuBank {
    /// Our fan and wind under the tools. Rates and relative levels are guesses.
    pub fn embedded() -> Result<MenuBank, String> {
        let mut fan = Wave::decode(Extra::CoolingFan.bytes())?;
        let wind = Wave::decode(data::WIND)?;
        overlay(&mut fan, 0, &wind, 0.24);
        let dogs = data::waves(&data::DOG_RINGS)?;
        let hard = data::waves(&data::DRIVE_SHAFTS)?;
        let wrench = data::waves(&data::BLOW_OFFS)?
            .into_iter()
            .enumerate()
            .map(|(i, air)| {
                let mut burst = strikes(&dogs, 34.0, 9 + 3 * i, 0x8811 + 2 * i as u32);
                let release = burst.samples.len().saturating_sub(burst.rate as usize / 20);
                overlay(&mut burst, release, &air, 0.55);
                burst
            })
            .collect();
        let hits =
            [wrench, hard, dogs].map(|takes| takes.iter().map(|w| Arc::new(at_rms(w, 0.16 * FULL_SCALE))).collect());
        Ok(MenuBank { background: Arc::new(at_rms(&fan, 0.04 * FULL_SCALE)), hits })
    }
}

/// Plays the menus' sounds into stereo frames.
pub struct MenuMixer {
    rate: u32,
    bank: MenuBank,
    /// The effects volume (linear).
    pub volume: f32,
    park: Park,
    background: LoopVoice,
    hits: Vec<Playing>,
    /// The co-driver preview, played as the race plays speech.
    preview: Option<Playing>,
    /// Seconds to the next park frame.
    clock: f32,
    rng: Rng,
    k: f32,
}

impl MenuMixer {
    pub fn new(bank: MenuBank, rate: u32, volume: f32) -> MenuMixer {
        MenuMixer {
            rate,
            bank,
            volume,
            park: Park::default(),
            background: LoopVoice::default(),
            hits: Vec::new(),
            preview: None,
            clock: 0.0,
            rng: Rng::new(0x5e7c),
            k: 1.0 - (-1.0 / (GAIN_TIME * rate as f32)).exp(),
        }
    }

    /// Plays `wave` at the co-driver volume `gain`, replacing a preview playing.
    pub fn play_preview(&mut self, wave: Wave, gain: f32) {
        self.preview = Some(Playing::new(Arc::new(wave), gain * self.volume));
    }

    /// Starts (`CSigServicePark` 1) or stops (2) the service park's ambience.
    pub fn set_park(&mut self, on: bool) {
        if on == self.park.running {
            return;
        }
        if on {
            self.park.start();
            self.background = LoopVoice::bed(self.bank.background.clone(), self.rng.rand());
        } else {
            self.park.stop();
        }
    }

    fn hit(&mut self, hit: Hit, [x, y, z]: [f32; 3]) {
        let takes = &self.bank.hits[hit as usize];
        let wave = &takes[self.rng.rand() as usize % takes.len()];
        let d = (x * x + y * y + z * z).sqrt();
        let gain = self.volume * hit.factor() * distance_gain(d, (hit.min_distance(), DEFAULT_MAX_DISTANCE));
        let mut playing = Playing::new(wave.clone(), gain);
        playing.pan = (x / d.max(2.0)).clamp(-1.0, 1.0);
        self.hits.push(playing);
    }

    /// Stereo frames, -1 to 1, into `out` (overwritten).
    pub fn render(&mut self, out: &mut [[f32; 2]]) {
        out.fill([0.0; 2]);
        self.background.gain.target = if self.park.running { self.volume } else { 0.0 };
        let mut done = 0;
        while done < out.len() {
            // The park's frames fall between the blocks.
            let n = ((self.clock * self.rate as f32).ceil() as usize).clamp(1, out.len() - done);
            let block = &mut out[done..done + n];
            self.background.add(block, self.rate, self.k);
            let rate = self.rate;
            self.hits.retain_mut(|p| p.add(block, rate));
            if self.preview.as_mut().is_some_and(|p| !p.add(block, rate)) {
                self.preview = None;
            }
            done += n;
            self.clock -= n as f32 / self.rate as f32;
            if self.clock <= 0.0 {
                self.clock += FRAME;
                let rng = &mut self.rng;
                if let Some(ParkSound { hit, at }) = self.park.frame(FRAME, || rng.rand()) {
                    self.hit(hit, at);
                }
            }
        }
        let scale = HEADROOM / FULL_SCALE;
        for frame in out.iter_mut() {
            *frame = frame.map(|s| soft_clip(s * scale));
        }
    }
}

impl Render for MenuMixer {
    fn render(&mut self, out: &mut [[f32; 2]]) {
        MenuMixer::render(self, out);
    }
}

/// The menus' sound on the audio device.
pub struct MenuPlayer {
    mixer: Arc<Mutex<MenuMixer>>,
    _output: Output,
}

impl MenuPlayer {
    pub fn start(volume: f32) -> Result<MenuPlayer, String> {
        let bank = MenuBank::embedded()?;
        let (output, mixer) = Output::start(|rate| MenuMixer::new(bank, rate, volume))?;
        Ok(MenuPlayer { mixer, _output: output })
    }

    pub fn set_park(&self, on: bool) {
        if let Ok(mut mixer) = self.mixer.lock() {
            mixer.set_park(on);
        }
    }

    /// Builds a preview on its own thread and plays it at the co-driver volume `gain`, replacing one playing.
    pub fn preview(&self, gain: f32, build: impl FnOnce() -> Result<Preview, String> + Send + 'static) {
        let mixer = self.mixer.clone();
        std::thread::spawn(move || match build() {
            Ok(preview) => _ = mixer.lock().map(|mut m| m.play_preview(preview.wave, gain)),
            Err(e) => eprintln!("co-driver preview: {e}"),
        });
    }

    pub fn set_volume(&self, volume: f32) {
        if let Ok(mut mixer) = self.mixer.lock() {
            mixer.volume = volume;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_park_plays_tools_over_the_fan_then_leaves_the_preview_on_its_own() {
        let mut mixer = MenuMixer::new(MenuBank::embedded().unwrap(), 44100, 1.0);
        let mut out = vec![[0.0; 2]; 44100 * 6];
        mixer.set_park(true);
        mixer.render(&mut out);
        assert!(out[..22050].iter().any(|f| f[0].abs() > 0.01), "missing background");
        assert!(out.iter().any(|[l, r]| (l - r).abs() > 0.01), "missing panned tools");
        mixer.set_park(false);
        mixer.render(&mut out);
        assert!(out[88200..].iter().flatten().all(|s| s.abs() < 1e-5), "park still playing");
        let preview = data::CoDriverBank::builtin().unwrap().numbers.remove(1);
        mixer.play_preview(preview, 1.0);
        mixer.render(&mut out);
        assert!(out.iter().flatten().any(|s| s.abs() > 0.01), "silent preview");
    }

    /// A `rand` that returns `values` in turn.
    fn seq(values: &[u32]) -> impl FnMut() -> u32 + '_ {
        let mut i = 0;
        move || {
            i += 1;
            values[(i - 1) % values.len()]
        }
    }

    #[test]
    fn the_park_draws_a_burst_then_plays_it_after_the_timer() {
        let mut park = Park::default();
        park.start();
        // The first frame draws: kind 16384 / 65536 * 5 = 1 (hard), place (0.25 + 0.5) * 32 - 24 = 0, count 2.
        assert_eq!(park.frame(FRAME, seq(&[16384])), None);
        // 0.7 s on: the count drops to 1 and the hit plays; the next frame draws again.
        let frames = (1..60).find(|_| park.frame(FRAME, seq(&[0])).is_some()).unwrap();
        assert!((42..=43).contains(&frames), "{frames}");
        assert_eq!(park.at, [0.0, 0.0, -1.0]);
        assert_eq!((park.state, park.count), (1, 1));
        assert_eq!(park.frame(FRAME, seq(&[0])), None);
        assert_eq!((park.state, park.count), (0, 1));
        park.stop();
        assert_eq!(park.frame(1.0, seq(&[0])), None);
    }

    #[test]
    fn the_park_plays_each_tool_within_earshot() {
        let mut park = Park::default();
        park.start();
        let mut rng = Rng::new(7);
        let mut kinds = std::collections::HashSet::new();
        for _ in 0..100_000 {
            if let Some(ParkSound { hit, at }) = park.frame(FRAME, || rng.rand()) {
                kinds.insert(hit);
                assert!(at[0] >= -8.0 && at[0] < 8.0 && at[1] >= -8.0 && at[1] < 8.0);
            }
        }
        assert_eq!(kinds, [Hit::Pneumatic, Hit::Hard, Hit::Medium].into_iter().collect());
    }
}
