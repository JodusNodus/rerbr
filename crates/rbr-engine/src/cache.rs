//! The calibrations on disk (`notes/engine-model.md`): a calibration is a pure function of its [`Params`] and takes
//! up to two seconds on a turbo, and every drive the launcher starts is a new process, so a host that sets a
//! directory ([`set_calibration_cache`]) keeps one small file per params there. Unset (the default) means no disk
//! reads or writes.
//!
//! A file is `MAGIC, version, params, result, checksum`: the params' own encoding is stored and compared on a read
//! (the file name is only a hash of it), the result is the `(Spec, Calibration)` with every f64 as its bits, and a
//! checksum covers the rest. Anything that does not read back whole and equal is a miss, never an error.

use crate::calibrate::Calibration;
use crate::class::{Actuation, Class, Idle, Intake, Turbocharger};
use crate::curve::Curve;
use crate::engine::Spec;
use crate::friction::Geometry;
use crate::{turbo, Car, Params};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::OnceLock;

/// The calibration's version: raise it whenever `calibrate` or anything it produces changes (the model's constants,
/// the fields of [`Spec`] or [`Calibration`]), so files of the old version are read as misses and written again.
/// `the_calibration_is_pinned` fails on such a change.
pub const CALIBRATION_VERSION: u32 = 9;

const MAGIC: &[u8; 8] = b"RBRECAL\0";

static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Keeps the calibrations in `dir` (created on the first write). Set once per process; a second call is ignored.
pub fn set_calibration_cache(dir: impl Into<PathBuf>) {
    let _ = DIR.set(dir.into());
}

/// FNV-1a, 64 bit: fixed by definition, unlike `std`'s hashers.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

// ---- encoding: little endian, floats as their bits, lengths as u32 ----

#[derive(Default)]
struct Enc(Vec<u8>);

struct Dec<'a>(&'a [u8]);

impl Dec<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }
}

trait Codec: Sized {
    fn put(&self, e: &mut Enc);
    fn get(d: &mut Dec) -> Option<Self>;
}

macro_rules! number {
    ($($t:ty),*) => {$(
        impl Codec for $t {
            fn put(&self, e: &mut Enc) {
                e.0.extend_from_slice(&self.to_le_bytes());
            }
            fn get(d: &mut Dec) -> Option<Self> {
                d.take().map(<$t>::from_le_bytes)
            }
        }
    )*};
}
number!(u8, u32, f32, f64);

impl Codec for bool {
    fn put(&self, e: &mut Enc) {
        u8::from(*self).put(e);
    }
    fn get(d: &mut Dec) -> Option<Self> {
        match u8::get(d)? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}

impl Codec for String {
    fn put(&self, e: &mut Enc) {
        u32::try_from(self.len()).expect("a string under 4 GiB").put(e);
        e.0.extend_from_slice(self.as_bytes());
    }
    fn get(d: &mut Dec) -> Option<Self> {
        let n = u32::get(d)? as usize;
        let (head, rest) = d.0.split_at_checked(n)?;
        d.0 = rest;
        String::from_utf8(head.to_vec()).ok()
    }
}

impl<T: Codec> Codec for Option<T> {
    fn put(&self, e: &mut Enc) {
        self.is_some().put(e);
        if let Some(v) = self {
            v.put(e);
        }
    }
    fn get(d: &mut Dec) -> Option<Self> {
        Some(if bool::get(d)? { Some(T::get(d)?) } else { None })
    }
}

impl<T: Codec> Codec for Vec<T> {
    fn put(&self, e: &mut Enc) {
        u32::try_from(self.len()).expect("a list under 4 G items").put(e);
        self.iter().for_each(|v| v.put(e));
    }
    fn get(d: &mut Dec) -> Option<Self> {
        let n = u32::get(d)? as usize;
        // Every item takes at least a byte: a length past the rest is corrupt (and must not allocate).
        if n > d.0.len() {
            return None;
        }
        (0..n).map(|_| T::get(d)).collect()
    }
}

impl<A: Codec, B: Codec> Codec for (A, B) {
    fn put(&self, e: &mut Enc) {
        self.0.put(e);
        self.1.put(e);
    }
    fn get(d: &mut Dec) -> Option<Self> {
        Some((A::get(d)?, B::get(d)?))
    }
}

impl<A: Codec, B: Codec, C: Codec> Codec for (A, B, C) {
    fn put(&self, e: &mut Enc) {
        self.0.put(e);
        self.1.put(e);
        self.2.put(e);
    }
    fn get(d: &mut Dec) -> Option<Self> {
        Some((A::get(d)?, B::get(d)?, C::get(d)?))
    }
}

impl Codec for Curve {
    fn put(&self, e: &mut Enc) {
        self.0.put(e);
    }
    fn get(d: &mut Dec) -> Option<Self> {
        Some(Self(Codec::get(d)?))
    }
}

/// A struct's fields in the order given, all of them: `put` destructures the struct and `get` builds it, so a field
/// added to the type and not here does not compile.
macro_rules! record {
    ($t:ty { $($f:ident),* $(,)? }) => {
        impl Codec for $t {
            fn put(&self, e: &mut Enc) {
                let Self { $($f),* } = self;
                $($f.put(e);)*
            }
            fn get(d: &mut Dec) -> Option<Self> {
                Some(Self { $($f: Codec::get(d)?),* })
            }
        }
    };
}

/// A fieldless enum as a byte per variant.
macro_rules! variants {
    ($t:ty { $($v:ident = $n:literal),* $(,)? }) => {
        impl Codec for $t {
            fn put(&self, e: &mut Enc) {
                match self {
                    $(Self::$v => $n as u8,)*
                }
                .put(e);
            }
            fn get(d: &mut Dec) -> Option<Self> {
                match u8::get(d)? {
                    $($n => Some(Self::$v),)*
                    _ => None,
                }
            }
        }
    };
}

variants!(Actuation { Cable = 0, Dbw = 1 });
variants!(Intake { Single = 0, PerCylinder = 1 });
variants!(Idle { Ecu = 0, Stop = 1 });

record!(crate::gas::CableThrottle { area, plates });
record!(Turbocharger { restrictor, boost_cap, anti_lag });
record!(Car { folder, group, year, idle, cylinders, compression, turbocharger });
record!(Params {
    torque_knots,
    max_torque,
    rev_limit,
    idle_speed,
    brake_coefficient,
    turbo,
    cylinder_volume,
    inlet_area,
    cable_throttle,
    runner_throttle_bore,
    electronic_throttle_bore,
    torque_cut,
    inertia,
    car,
});
record!(Class { actuation, intake, idle, anti_lag, boxer, restrictor, boost_cap, cylinders, compression });
record!(Geometry { v_d, cylinders, bore, r_c });
record!(turbo::Spec {
    pi_wot,
    pi_star,
    w_star,
    omega_star,
    inertia,
    a_turbine,
    a_wastegate,
    gate_base,
    aim_open,
    a_bov,
    w_choke,
    v_boost,
    t_em0,
    t_em_k,
});
record!(Spec {
    class,
    cable_throttle,
    runner,
    geometry,
    turbo,
    rpm_limit,
    rpm_idle,
    torque_cut,
    cda,
    v_im,
    eta_v,
    leak,
    idle_air,
    overrun_air,
    idle_air_max,
    idle_kp,
    idle_ki,
    spark_kp,
    friction_scale,
    k,
    w_rated,
});
record!(Calibration {
    class,
    displacement,
    bore,
    friction_scale,
    friction_scale_raw,
    leak,
    idle_air,
    overrun_air,
    idle_kp,
    idle_ki,
    spark_kp,
    idle_surplus,
    k,
    pi_wot,
    turbine_area,
    design_flow,
    design_ratio,
    eta_ig_v,
    wot,
    held,
    flags,
});

fn encoded<T: Codec>(v: &T) -> Vec<u8> {
    let mut e = Enc::default();
    v.put(&mut e);
    e.0
}

/// A hash of every bit of a calibration's result, for the pin test.
pub fn result_hash(done: &(Spec, Calibration)) -> u64 {
    fnv1a(&encoded(&done.0)) ^ fnv1a(&encoded(&done.1)).rotate_left(1)
}

// ---- the files ----

/// The file's bytes for `params` and their calibration.
fn file_bytes(params: &Params, done: &(Spec, Calibration)) -> Vec<u8> {
    let mut e = Enc::default();
    e.0.extend_from_slice(MAGIC);
    CALIBRATION_VERSION.put(&mut e);
    params.put(&mut e);
    done.0.put(&mut e);
    done.1.put(&mut e);
    let sum = fnv1a(&e.0);
    e.0.extend_from_slice(&sum.to_le_bytes());
    e.0
}

/// The calibration in `bytes` when they are a whole file of this version for exactly `params`.
fn read_file(bytes: &[u8], params: &Params) -> Option<(Spec, Calibration)> {
    let (body, sum) = bytes.split_last_chunk::<8>()?;
    if fnv1a(body) != u64::from_le_bytes(*sum) {
        return None;
    }
    let mut d = Dec(body.strip_prefix(MAGIC)?);
    if u32::get(&mut d)? != CALIBRATION_VERSION {
        return None;
    }
    // The key is the params' bits (not `==`, which equals -0 and 0): the stored encoding must be the asked one.
    let key = encoded(params);
    let stored = d.0.get(..key.len())?;
    if stored != key {
        return None;
    }
    d.0 = &d.0[key.len()..];
    let done = (Spec::get(&mut d)?, Calibration::get(&mut d)?);
    d.0.is_empty().then_some(done)
}

fn path(dir: &Path, params: &Params) -> PathBuf {
    dir.join(format!("{:016x}.cal", fnv1a(&encoded(params))))
}

fn load_from(dir: &Path, params: &Params) -> Option<(Spec, Calibration)> {
    read_file(&std::fs::read(path(dir, params)).ok()?, params)
}

/// Writes through a temporary file renamed into place: a reader sees the old file or the whole new one.
fn store_to(dir: &Path, params: &Params, done: &(Spec, Calibration)) -> std::io::Result<()> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    std::fs::create_dir_all(dir)?;
    let target = path(dir, params);
    let temp = target.with_extension(format!("tmp{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    let written = std::fs::write(&temp, file_bytes(params, done)).and_then(|()| std::fs::rename(&temp, &target));
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

/// `params`' calibration: from the cache directory when one is set and has it, else calibrated (and written there).
pub fn calibrated_on_disk(params: &Params) -> (Spec, Calibration) {
    let Some(dir) = DIR.get() else { return crate::calibrate::calibrate(params) };
    load_from(dir, params).unwrap_or_else(|| {
        let done = crate::calibrate::calibrate(params);
        // A cache that cannot be written is a cache that is not there.
        let _ = store_to(dir, params, &done);
        done
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::realistic::Realistic;
    use crate::{samples, Inputs, Model};

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rbr-engine-cache-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// The turbo sample's calibration, run once for these tests: it takes most of their time.
    fn turbo() -> &'static (Spec, Calibration) {
        static TURBO: std::sync::OnceLock<(Spec, Calibration)> = std::sync::OnceLock::new();
        TURBO.get_or_init(|| crate::calibrate::calibrate(&samples::turbo()))
    }

    /// A change to `calibrate`, its constants or what it produces changes these and must raise
    /// `CALIBRATION_VERSION` (then repin them here); a cached file of the old version is read as a miss.
    #[test]
    fn the_calibration_is_pinned() {
        let turbo = result_hash(turbo());
        let na = result_hash(&crate::calibrate::calibrate(&samples::na()));
        assert_eq!((CALIBRATION_VERSION, turbo, na), (9, 13_859_700_005_172_471_522, 17_688_301_723_478_579_800));
    }

    #[test]
    fn fnv1a_is_the_published_function() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn changing_only_the_linkage_misses_the_cached_calibration() {
        let mut params = samples::na();
        let body = |start| {
            crate::gas::CableThrottle::new([
                (0.03, Curve(vec![(0., 0.), (1., 1.)])),
                (0.04, Curve(vec![(0., 0.), (start, 0.), (1., 1.)])),
            ])
            .unwrap()
        };
        params.cable_throttle = Some(body(0.4));
        let bytes = file_bytes(&params, &crate::calibrate::calibrate(&params));
        let (spec, _) = read_file(&bytes, &params).unwrap();
        assert_eq!(spec.cable_throttle, params.cable_throttle);
        params.cable_throttle = Some(body(0.5));
        assert!(read_file(&bytes, &params).is_none());
    }

    #[test]
    fn a_file_reads_back_bit_for_bit() {
        let na = crate::calibrate::calibrate(&samples::na());
        for (name, params, fresh) in [("turbo", samples::turbo(), turbo()), ("na", samples::na(), &na)] {
            let d = dir(name);
            store_to(&d, &params, fresh).unwrap();
            let read = load_from(&d, &params).expect("a hit");
            assert_eq!(encoded(&read.0), encoded(&fresh.0), "{name} spec");
            assert_eq!(encoded(&read.1), encoded(&fresh.1), "{name} calibration");
            let size = std::fs::metadata(path(&d, &params)).unwrap().len();
            eprintln!("{name}: {size} bytes");
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn an_engine_from_a_cached_calibration_steps_as_a_fresh_one() {
        let params = samples::turbo();
        let fresh = turbo().clone();
        let d = dir("steps");
        store_to(&d, &params, &fresh).unwrap();
        let cached = load_from(&d, &params).unwrap();
        let _ = std::fs::remove_dir_all(&d);
        let (mut a, mut b) = (Realistic::from_calibrated(fresh), Realistic::from_calibrated(cached));
        for i in 0..20_000_u32 {
            let t = i as f32 / 720.0;
            let input = Inputs {
                dt: 1.0 / 720.0,
                speed: 150.0 + 400.0 * (t * 0.7).sin().abs(),
                throttle: ((t * 0.9).sin() * 0.6 + 0.5).clamp(0.0, 1.0),
                pressure: 101_325.0,
                temperature: 293.0,
                engine_temperature: 363.0,
                damage: 1.0,
                ..Inputs::default()
            };
            assert_eq!(a.torque(&input).to_bits(), b.torque(&input).to_bits(), "step {i}");
        }
        assert_eq!(a.telemetry().boost_pressure.to_bits(), b.telemetry().boost_pressure.to_bits());
    }

    #[test]
    fn a_bad_file_is_a_miss() {
        let params = samples::na();
        let fresh = crate::calibrate::calibrate(&params);
        let good = file_bytes(&params, &fresh);
        assert!(read_file(&good, &params).is_some());
        assert!(read_file(&good, &samples::turbo()).is_none(), "other params");
        assert!(read_file(&[], &params).is_none());
        assert!(read_file(&good[..good.len() / 2], &params).is_none(), "short");
        assert!(read_file(&good[..good.len() - 1], &params).is_none(), "short by a byte");
        for at in [0, 9, 40, good.len() / 2, good.len() - 9] {
            let mut bad = good.clone();
            bad[at] ^= 0x10;
            assert!(read_file(&bad, &params).is_none(), "flipped byte {at}");
        }
        // Another version with a valid checksum.
        let mut other = good[..good.len() - 8].to_vec();
        other[MAGIC.len()..MAGIC.len() + 4].copy_from_slice(&(CALIBRATION_VERSION + 1).to_le_bytes());
        other.extend_from_slice(&fnv1a(&other).to_le_bytes());
        assert!(read_file(&other, &params).is_none(), "other version");
        // Garbage with a valid checksum and absurd lengths: no panic, no allocation.
        let mut junk = [MAGIC.as_slice(), &CALIBRATION_VERSION.to_le_bytes(), &[0xff; 64]].concat();
        junk.extend_from_slice(&fnv1a(&junk).to_le_bytes());
        assert!(read_file(&junk, &params).is_none());
        // On disk: a corrupt file is a miss and writing again replaces it.
        let d = dir("bad");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(path(&d, &params), b"not a calibration").unwrap();
        assert!(load_from(&d, &params).is_none());
        store_to(&d, &params, &fresh).unwrap();
        assert!(load_from(&d, &params).is_some());
        assert!(std::fs::read_dir(&d).unwrap().all(|f| f.unwrap().path().extension().is_some_and(|e| e == "cal")));
        let _ = std::fs::remove_dir_all(&d);
        assert!(load_from(&d, &params).is_none(), "a missing directory");
    }
}
