//! The embedded driving sounds and the rally school's voice.

use std::collections::HashMap;
use std::io::Cursor;

use rbr_formats::audio::AudioDat;

/// Ours: the bump stops' knocks, soft to hard, embedded from `sounds/` (`sounds/CREDITS.md`)
/// ([`CarBank::bottomings`], `crate::suspension`).
const THUDS: [&[u8]; 8] = [
    include_bytes!("../sounds/thud1.wav"),
    include_bytes!("../sounds/thud2.wav"),
    include_bytes!("../sounds/thud3.wav"),
    include_bytes!("../sounds/thud4.wav"),
    include_bytes!("../sounds/thud5.wav"),
    include_bytes!("../sounds/thud6.wav"),
    include_bytes!("../sounds/thud7.wav"),
    include_bytes!("../sounds/thud8.wav"),
];
/// Ours: a tyre squealing on tarmac (`sounds/CREDITS.md`), six seconds in place of `TIRE::SURFACES SkidTarmac`'s
/// one ([`CarBank::surfaces`]).
const SKID_TARMAC: &[u8] = include_bytes!("../sounds/skid_tarmac.wav");
/// A file of the embedded ElevenLabs set (`sounds/elevenlabs/`, `sounds/CREDITS.md`; built by
/// `scripts/make-elevenlabs-set.py` from `scripts/elevenlabs-set.tsv`): one by name, or a numbered set by prefix.
macro_rules! set {
    ($name:literal) => {
        include_bytes!(concat!("../sounds/elevenlabs/", $name, ".wav"))
    };
    ($prefix:literal; $($n:literal)+) => {
        [$(include_bytes!(concat!("../sounds/elevenlabs/", $prefix, stringify!($n), ".wav")) as &[u8]),+]
    };
}
/// Rolling, skid, rumble and wetness loops, off-road knocks and gravel hits from the embedded set.
const ROLL_GRAVEL: &[u8] = set!("roll_gravel");
const SKID_GRAVEL: &[u8] = set!("skid_gravel");
const ROLL_TARMAC: &[u8] = set!("roll_tarmac");
const ROLL_SNOW: &[u8] = set!("roll_snow");
const SKID_SNOW: &[u8] = set!("skid_snow");
const RUMBLE: &[u8] = set!("rumble");
const WETNESS: &[u8] = set!("wetness");
const OFFROAD: [&[u8]; 7] = set!("offroad"; 1 2 3 4 5 6 7);
const GRUS: [&[u8]; 20] = set!("grus"; 01 02 03 04 05 06 07 08 09 10 11 12 13 14 15 16 17 18 19 20);
/// The ElevenLabs set: the ranged crashes (`IMPACT::RANGED`, light knocks to heavy), and the
/// gravel hits heard in the car (`cabin_stones`, the [`GRUS`] lengths and levels; [`CarBank::grus_inside`]).
const RANGED: [&[u8]; 20] = set!("ranged"; 01 02 03 04 05 06 07 08 09 10 11 12 13 14 15 16 17 18 19 20);
const GRUS_INSIDE: [&[u8]; 20] = set!("grus_inside"; 01 02 03 04 05 06 07 08 09 10 11 12 13 14 15 16 17 18 19 20);
/// The layers of a crash (`scripts/make-crash-set.py`, [`CarBank::crash`]).
macro_rules! crash {
    ($kind:literal; $($k:literal)+) => { &[$(include_bytes!(concat!("../sounds/crash/", $kind, $k, ".wav"))),+] };
}
const CRASH: [&[&[u8]]; 4] = [
    crash!("knock"; 1 2 3 4 5 6 7 8),
    crash!("blow"; 1 2 3 4 5 6 7 8),
    crash!("crumple"; 1 2 3 4 5 6),
    crash!("debris"; 1 2 3 4 5),
];
/// The ElevenLabs set (`crate::verge`): long grass swishing along the body and the leaves
/// brushing it, loops ([`CarBank::grass`], [`CarBank::brush`]).
const GRASS: &[u8] = set!("grass");
const BRUSH: &[u8] = set!("brush");
/// Ours: the windscreen's recordings (`sounds/CREDITS.md`): [`GlassBank`]; the motor and the wet strokes from the
/// ElevenLabs set, the dry strokes and the rain from `sounds/` (CC0 and CC-BY 4.0).
const WIPER_MOTOR: &[u8] = set!("wiper_motor");
const WIPER_WET: [&[u8]; 2] = set!("wiper_wet"; 1 2);
const WIPER_DRY: [&[u8]; 2] = [include_bytes!("../sounds/wiper_dry1.wav"), include_bytes!("../sounds/wiper_dry2.wav")];
const CABIN_RAIN: [&[u8]; 2] = [include_bytes!("../sounds/rain_light.wav"), include_bytes!("../sounds/rain_heavy.wav")];
/// Ours: the world's and the car's smaller voices (`sounds/CREDITS.md`): wind and ambience (`crate::world`:
/// [`CarBank::wind`], [`CarBank::birds`], [`CarBank::siren`]), the scripted events' ([`CarBank::helicopter`],
/// [`CarBank::bird_hit`]), and the car's effects (`crate::car`, `crate::exhaust`,
/// `crate::suspension`, `crate::driveshafts`: transmission, turbo, blow-off, gear changes, driveshaft clunks, dog
/// rings, exhaust pops, bangs, fire, ignition, cooler, squeaks; the gravel hits are the contact voices' [`GRUS`]).
/// The ElevenLabs set.
pub(crate) const WIND: &[u8] = set!("wind");
const BIRDS: [&[u8]; 7] = set!("bird"; 1 2 3 4 5 6 7);
const HELICOPTER: &[u8] = set!("helicopter");
const BIRD_HIT: &[u8] = set!("bird_hit");
const IGNITION: &[u8] = set!("ignition");
const GEAR_CHANGES: [&[u8]; 3] = set!("gear"; 1 2 3);
const TRANSMISSION: &[u8] = set!("transmission");
const TURBO: &[u8] = set!("turbo");
pub(crate) const BLOW_OFFS: [&[u8]; 3] = set!("blow_off"; 1 2 3);
pub(crate) const DRIVE_SHAFTS: [&[u8]; 13] = set!("driveshaft"; 1 2 3 4 5 6 7 8 9 10 11 12 13);
pub(crate) const DOG_RINGS: [&[u8]; 8] = set!("dogring"; 1 2 3 4 5 6 7 8);
const EXHAUST_POPS: [&[u8]; 11] = set!("epop"; 1 2 3 4 5 6 7 8 9 10 11);
const POPS: [&[u8]; 11] = set!("pop"; 1 2 3 4 5 6 7 8 9 10 11);
const BANGS: [&[u8]; 6] = set!("bang"; 1 2 3 4 5 6);
const FIRE: &[u8] = set!("fire");
const COOLER: &[u8] = set!("cooler");
const SQUEAKS: [&[u8]; 18] = set!("squeak"; 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18);

/// Ours: the windscreen's embedded recordings, which play as the renderer's glass model shows it
/// ([`crate::effects::Glass`]) and for the rain heard in the car ([`crate::world::cabin_rain`]).
#[derive(Debug, Clone, Default)]
pub struct GlassBank {
    /// The wiper motor and linkage between strokes, a loop.
    pub motor: Wave,
    /// A stroke on wet glass and on dry glass, each by direction: turning back at the top, then setting out from the
    /// park.
    pub wet: Vec<Wave>,
    pub dry: Vec<Wave>,
    /// Rain on the roof and windscreen heard inside, light and heavy, loops.
    pub rain: [Wave; 2],
}

impl GlassBank {
    pub fn embedded() -> Result<GlassBank, String> {
        let [light, heavy] = CABIN_RAIN.map(Wave::decode);
        Ok(GlassBank {
            motor: Wave::decode(WIPER_MOTOR)?,
            wet: waves(&WIPER_WET)?,
            dry: waves(&WIPER_DRY)?,
            rain: [light?, heavy?],
        })
    }
}

/// One frame's mean over its channels: stereo is mixed down.
pub(crate) fn mono(channels: usize, frame: impl Iterator<Item = f32>) -> f32 {
    frame.sum::<f32>() / channels as f32
}

/// A mono sample as floats in the 16-bit range, with its rate.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wave {
    pub rate: u32,
    pub samples: Vec<f32>,
}

pub(crate) fn waves(files: &[&[u8]]) -> Result<Vec<Wave>, String> {
    files.iter().map(|b| Wave::decode(b)).collect()
}

impl Wave {
    /// A 16-bit PCM WAV; a stereo one is mixed down.
    pub fn decode(bytes: &[u8]) -> Result<Wave, String> {
        let mut reader = hound::WavReader::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let spec = reader.spec();
        if spec.bits_per_sample != 16 || spec.sample_format != hound::SampleFormat::Int {
            return Err(format!("{} bits, {:?}", spec.bits_per_sample, spec.sample_format));
        }
        if spec.sample_rate == 0 {
            return Err("sample rate 0".to_owned());
        }
        let raw: Vec<i16> = reader.samples::<i16>().collect::<Result<_, _>>().map_err(|e| e.to_string())?;
        let channels = usize::from(spec.channels.max(1));
        let samples = raw.chunks(channels).map(|frame| mono(channels, frame.iter().map(|&s| f32::from(s)))).collect();
        Ok(Wave { rate: spec.sample_rate, samples })
    }

    /// An Ogg Vorbis file, from its first `OggS` page (some retail files have bytes before it); stereo is mixed
    /// down.
    pub fn decode_ogg(bytes: &[u8]) -> Result<Wave, String> {
        let start = bytes.windows(4).position(|w| w == b"OggS").ok_or("no OggS page")?;
        let mut reader =
            lewton::inside_ogg::OggStreamReader::new(Cursor::new(&bytes[start..])).map_err(|e| e.to_string())?;
        if reader.ident_hdr.audio_sample_rate == 0 {
            return Err("sample rate 0".to_owned());
        }
        let channels = usize::from(reader.ident_hdr.audio_channels.max(1));
        let mut samples = Vec::new();
        while let Some(packet) = reader.read_dec_packet_itl().map_err(|e| e.to_string())? {
            samples.extend(packet.chunks(channels).map(|frame| mono(channels, frame.iter().map(|&s| f32::from(s)))));
        }
        // lewton trims the end off the last packet only; it can lie packets earlier. Further off than a block, the
        // position is no length (a stream cut out of a longer one, or several in a row).
        let end = reader.get_last_absgp().map_or(samples.len(), |end| end as usize);
        if samples.len().saturating_sub(end) <= 1 << reader.ident_hdr.blocksize_1 {
            samples.truncate(end);
        }
        Ok(Wave { rate: reader.ident_hdr.audio_sample_rate, samples })
    }
}

/// The level every co-driver voice plays at: the RMS of its speech, dBFS (ours: as decoded, packs range from -16,
/// the built-in, to -4.5).
pub const SPEECH_LEVEL: f32 = -12.0;

/// Brings a voice's clips to [`SPEECH_LEVEL`] with one gain, so its takes keep their levels relative to each other.
/// The RMS is over the 20 ms frames above -50 dBFS (the pauses left out).
pub fn level_speech(clips: &mut [Wave]) {
    let gate = (32768.0f64 * 32768.0) * 1e-5;
    let (mut energy, mut frames) = (0.0f64, 0usize);
    for clip in clips.iter() {
        for frame in clip.samples.chunks_exact((clip.rate / 50).max(1) as usize) {
            let e = frame.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / frame.len() as f64;
            if e > gate {
                (energy, frames) = (energy + e, frames + 1);
            }
        }
    }
    if frames == 0 {
        return;
    }
    let rms_db = 10.0 * (energy / frames as f64 / (32768.0 * 32768.0)).log10();
    let gain = 10f64.powf((f64::from(SPEECH_LEVEL) - rms_db) / 20.0) as f32;
    clips.iter_mut().flat_map(|clip| &mut clip.samples).for_each(|s| *s *= gain);
}

/// A clip of the built-in co-driver's voice (`sounds/codriver`).
macro_rules! daniel {
    ($name:literal) => {
        include_bytes!(concat!("../sounds/codriver/sounds/kokoro-daniel/", $name, ".ogg"))
    };
}

/// The damage calls by code (the table at 0x7c37e0).
pub const DAMAGE_CALLS: [&str; 9] = [
    "",
    "batterys_flat",
    "steering_broke",
    "problem_engine",
    "wv_lost_brakes",
    "water_temp",
    "sus_broke",
    "weve_got_fire",
    "gearbox_broke",
];

/// The co-driver's countdown and damage calls, in the built-in voice (1.02's pace-note words are not read: a pack
/// says the notes, `crate::custom_codriver`).
#[derive(Debug, Clone, Default)]
pub struct CoDriverBank {
    /// The countdown by number, the go at 0.
    pub numbers: Vec<Wave>,
    /// The damage calls by code (index 0 empty).
    pub damage: Vec<Wave>,
}

/// The built-in co-driver's countdown (the go, one to three) and damage calls by code (`DAMAGE_CALLS`' order), from
/// the pack's voice (`scripts/codriver-tts/build_pack.py` `EXTRAS`).
const BUILTIN_NUMBERS: [&[u8]; 4] = [daniel!("go"), daniel!("one"), daniel!("two"), daniel!("three")];
const BUILTIN_DAMAGE: [&[u8]; 8] = [
    daniel!("the_batterys_flat"),
    daniel!("steerings_broken"),
    daniel!("engine_problem"),
    daniel!("weve_lost_the_brakes"),
    daniel!("water_temperatures_high"),
    daniel!("suspensions_broken"),
    daniel!("weve_got_a_fire"),
    daniel!("gearbox_is_broken"),
];

impl CoDriverBank {
    /// The built-in co-driver's countdown and damage calls, install or not (one voice with the default pack;
    /// `notes/standalone-plan.md` "Direction").
    pub fn builtin() -> Result<CoDriverBank, String> {
        let decode = |bytes: &&[u8]| Wave::decode_ogg(bytes);
        let mut numbers: Vec<Wave> = BUILTIN_NUMBERS.iter().map(decode).collect::<Result<_, _>>()?;
        let mut damage: Vec<Wave> =
            std::iter::once(Ok(Wave::default())).chain(BUILTIN_DAMAGE.iter().map(decode)).collect::<Result<_, _>>()?;
        level_speech(&mut numbers);
        level_speech(&mut damage);
        Ok(CoDriverBank { numbers, damage })
    }
}

/// The rally school's English speech samples (`E25School::OnSignal` 0x4b8200 queues `Audio\RS\ENG\<id>.ogg`),
/// by id. Loaded on demand for a school drive, not with the car's bank.
#[derive(Debug, Clone, Default)]
pub struct SchoolBank {
    pub words: HashMap<u32, Wave>,
}

impl SchoolBank {
    /// Every English rally-school sample in `dat` (`Audio\RS\Eng\<id>.ogg`, matched ignoring case).
    pub fn load_eng(dat: &AudioDat) -> Result<SchoolBank, String> {
        let mut words = HashMap::new();
        for (path, bytes) in dat.files() {
            let lower = path.to_lowercase();
            let Some(file) = lower.strip_prefix("rs/eng/").and_then(|f| f.strip_suffix(".ogg")) else {
                continue;
            };
            let Ok(id) = file.parse() else { continue };
            let wave = Wave::decode_ogg(bytes).map_err(|e| format!("audio.dat {path}: {e}"))?;
            words.insert(id, wave);
        }
        if words.is_empty() {
            return Err("audio.dat has no RS/Eng oggs".to_owned());
        }
        Ok(SchoolBank { words })
    }
}

/// Everything a drive's sound plays but the engine, which is the car's own or the default bank's (`crate::fmod`). The
/// original's own names for a sound are in its [`crate::voice`].
#[derive(Debug, Clone)]
pub struct CarBank {
    /// The cues' recordings.
    pub extras: Vec<(crate::extras::Extra, Wave)>,
    pub transmission: Wave,
    pub turbo: Wave,
    pub blow_off: Vec<Wave>,
    pub gear_changes: Vec<Wave>,
    /// The tyre loops by material (gravel, tarmac, snow), rolling then skidding.
    pub surfaces: [[Wave; 2]; 3],
    /// The rattles off the road.
    pub offroad: Vec<Wave>,
    /// Each wheel's third and fourth voice.
    pub rumble: Wave,
    pub wetness: Wave,
    /// The verge's loops (`crate::verge`).
    pub grass: Wave,
    pub brush: Wave,
    /// The gravel hits, and those heard in the car (`crate::mixer`).
    pub grus: Vec<Wave>,
    pub grus_inside: Vec<Wave>,
    pub squeaks: Vec<Wave>,
    /// The bump stops' knocks, soft to hard.
    pub bottomings: Vec<Wave>,
    pub drive_shafts: Vec<Wave>,
    /// The misfire's pops, the runs' and the bangs.
    pub exhaust_pops: Vec<Wave>,
    pub pops: Vec<Wave>,
    pub bangs: Vec<Wave>,
    pub fire: Wave,
    /// `crate::effects`; the wiper's motor and its two strokes are for a car without a glass model.
    pub ignition: Wave,
    pub dog_rings: Vec<Wave>,
    pub cooler: Wave,
    pub wiper: [Wave; 3],
    pub glass: GlassBank,
    /// The knocks a hard bump adds, light to heavy (`crate::suspension`).
    pub ranged: Vec<Wave>,
    /// A crash's layers, by [`crate::voice::Crash`].
    pub crash: [Vec<Wave>; 4],
    pub codriver: CoDriverBank,
    pub wind: Wave,
    pub birds: Vec<Wave>,
    pub siren: Wave,
    pub helicopter: Wave,
    pub bird_hit: Wave,
}

impl CarBank {
    pub fn embedded() -> Result<CarBank, String> {
        // The motor plays as a one-shot at each stroke, where the whole loop would pile up: one stroke's worth of it.
        let mut motor = Wave::decode(WIPER_MOTOR)?;
        motor.samples.truncate(motor.rate as usize * 2 / 5);
        Ok(CarBank {
            extras: crate::extras::bank()?,
            transmission: Wave::decode(TRANSMISSION)?,
            turbo: Wave::decode(TURBO)?,
            blow_off: waves(&BLOW_OFFS)?,
            gear_changes: waves(&GEAR_CHANGES)?,
            surfaces: [
                [Wave::decode(ROLL_GRAVEL)?, Wave::decode(SKID_GRAVEL)?],
                [Wave::decode(ROLL_TARMAC)?, Wave::decode(SKID_TARMAC)?],
                [Wave::decode(ROLL_SNOW)?, Wave::decode(SKID_SNOW)?],
            ],
            offroad: waves(&OFFROAD)?,
            rumble: Wave::decode(RUMBLE)?,
            wetness: Wave::decode(WETNESS)?,
            grass: Wave::decode(GRASS)?,
            brush: Wave::decode(BRUSH)?,
            grus: waves(&GRUS)?,
            grus_inside: waves(&GRUS_INSIDE)?,
            squeaks: waves(&SQUEAKS)?,
            bottomings: waves(&THUDS)?,
            drive_shafts: waves(&DRIVE_SHAFTS)?,
            exhaust_pops: waves(&EXHAUST_POPS)?,
            pops: waves(&POPS)?,
            bangs: waves(&BANGS)?,
            fire: Wave::decode(FIRE)?,
            ignition: Wave::decode(IGNITION)?,
            dog_rings: waves(&DOG_RINGS)?,
            cooler: Wave::decode(COOLER)?,
            wiper: [motor, Wave::decode(WIPER_WET[0])?, Wave::decode(WIPER_WET[1])?],
            glass: GlassBank::embedded()?,
            ranged: waves(&RANGED)?,
            crash: [waves(CRASH[0])?, waves(CRASH[1])?, waves(CRASH[2])?, waves(CRASH[3])?],
            codriver: CoDriverBank::builtin()?,
            wind: Wave::decode(WIND)?,
            birds: waves(&BIRDS)?,
            siren: Wave::decode(crate::extras::Extra::AirHorn.bytes())?,
            helicopter: Wave::decode(HELICOPTER)?,
            bird_hit: Wave::decode(BIRD_HIT)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_glass_sounds_decode() {
        let bank = GlassBank::embedded().unwrap();
        let waves: Vec<&Wave> = [&bank.motor].into_iter().chain(&bank.wet).chain(&bank.dry).chain(&bank.rain).collect();
        assert_eq!(waves.len(), 7);
        for wave in waves {
            assert_eq!(wave.rate, 44100);
            assert!((0.4..4.0).contains(&(wave.samples.len() as f32 / 44100.0)));
        }
    }

    fn wav_bytes(rate: u32) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::new(&mut out, spec).unwrap();
        writer.write_sample(1000i16).unwrap();
        writer.finalize().unwrap();
        out.into_inner()
    }

    /// The embedded bank's tyre/contact voices are all filled and non-silent (phase 4b).
    #[test]
    fn the_embedded_bank_fills_every_contact_voice() {
        let bank = CarBank::embedded().expect("disc-less bank");
        let rms_db =
            |w: &Wave| 10.0 * ((w.samples.iter().map(|s| s * s).sum::<f32>() / w.samples.len() as f32).log10());
        for (m, pair) in bank.surfaces.iter().enumerate() {
            for (skid, wave) in pair.iter().enumerate() {
                assert_eq!(wave.rate, 44100, "surface {m} skid {skid}");
                assert!(rms_db(wave) > -60.0, "surface {m} skid {skid} silent: {} dB", rms_db(wave));
            }
        }
        assert_eq!(bank.offroad.len(), 7, "off-road rattles");
        for (k, wave) in bank.offroad.iter().enumerate() {
            assert!(rms_db(wave) > -60.0, "offroad{k} silent");
        }
        assert!(rms_db(&bank.rumble) > -60.0, "rumble silent");
        assert!(rms_db(&bank.wetness) > -60.0, "wetness silent");
        assert_eq!(bank.grus.len(), 20, "gravel hits");
        for (k, wave) in bank.grus.iter().enumerate() {
            assert!(rms_db(wave) > -60.0, "grus{k} silent");
        }
        let bytes: usize = [ROLL_GRAVEL, SKID_GRAVEL, ROLL_TARMAC, ROLL_SNOW, SKID_SNOW, RUMBLE, WETNESS]
            .iter()
            .map(|b| b.len())
            .sum::<usize>()
            + OFFROAD.iter().map(|b| b.len()).sum::<usize>()
            + GRUS.iter().map(|b| b.len()).sum::<usize>();
        assert!(bytes < 3 * 1048576, "contact voices {bytes} bytes over 3 MB");
    }

    /// The built-in co-driver says the countdown, its go and every damage call.
    #[test]
    fn the_builtin_codriver_bank_has_the_countdown_and_the_damage_calls() {
        let bank = CoDriverBank::builtin().unwrap();
        assert_eq!(bank.numbers.len(), 4);
        assert_eq!(bank.damage.len(), DAMAGE_CALLS.len());
        assert!(bank.damage[0].samples.is_empty(), "code 0 is no call");
        for wave in bank.numbers.iter().chain(&bank.damage[1..]) {
            assert!(wave.rate > 0 && wave.samples.len() > wave.rate as usize / 10, "a clip under 0.1 s");
        }
    }

    /// A voice comes to the speech level with one gain; its pauses are left out of the measure.
    #[test]
    fn a_voice_is_brought_to_the_speech_level() {
        let tone = |amp: f32| (0..8000).map(|i| amp * (i as f32 * 0.3).sin()).chain([0.0; 8000]).collect();
        let mut clips = [Wave { rate: 8000, samples: tone(1000.0) }, Wave { rate: 8000, samples: tone(2000.0) }];
        level_speech(&mut clips);
        let speech: Vec<f32> = clips.iter().flat_map(|c| c.samples[..8000].to_vec()).collect();
        let rms = (speech.iter().map(|&s| s * s).sum::<f32>() / speech.len() as f32).sqrt() / 32768.0;
        assert!((20.0 * rms.log10() - SPEECH_LEVEL).abs() < 0.05, "{}", 20.0 * rms.log10());
        let peak = |c: &Wave| c.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((peak(&clips[1]) / peak(&clips[0]) - 2.0).abs() < 1e-3, "the takes keep their levels");
    }

    #[test]
    fn a_zero_sample_rate_is_rejected() {
        assert!(Wave::decode(&wav_bytes(44100)).is_ok());
        let mut zeroed = wav_bytes(44100);
        zeroed[24..28].copy_from_slice(&0u32.to_le_bytes());
        // hound itself rejects a zero rate ("inconsistent fmt chunk"); either error rejects the sound.
        assert!(Wave::decode(&zeroed).is_err());
    }

    fn stereo_wav_bytes() -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 44100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::new(&mut out, spec).unwrap();
        for s in [1000i16, 3000, -1000, -3000] {
            writer.write_sample(s).unwrap();
        }
        writer.finalize().unwrap();
        out.into_inner()
    }

    #[test]
    fn stereo_is_mixed_down_to_mono() {
        let wave = Wave::decode(&stereo_wav_bytes()).unwrap();
        assert_eq!((wave.rate, wave.samples.as_slice()), (44100, &[2000.0f32, -2000.0][..]));
    }

    /// The English rally-school samples load (`RBR_DATA`).
    #[test]
    fn the_school_bank_holds_the_end_page_ids() {
        let Some(data) = rbr_formats::data::Data::from_env() else { return };
        let Some(path) = data.audio_dat() else { return };
        let dat = rbr_formats::audio::AudioDat::open(&path).expect("audio.dat");
        let bank = SchoolBank::load_eng(&dat).expect("school bank");
        assert!(bank.words.len() > 300, "{} RS/Eng samples", bank.words.len());
        for id in [294, 499, 242, 468, 495, 317, 497] {
            assert!(bank.words.contains_key(&id), "RS/Eng/{id}.ogg");
        }
    }
}
