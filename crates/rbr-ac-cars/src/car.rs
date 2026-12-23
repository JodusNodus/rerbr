//! The values of a car's data files the conversion uses, typed. A missing required file or key is an error naming
//! it; optional ones (turbo, AWD diffs) are `None`.
use crate::source::CarData;
use crate::text::{lut, Ini};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SuspensionKind {
    Strut,
    DoubleWishbone,
    /// `AXLE` (live axle), `ML` (multilink), `COSMIC` (rigid bodies and joints) or any other type: the linkage is not read
    /// (the arm points are zero), `Axle::type_name` names it. Track, hub mass, camber and toe are read; spring and
    /// damper where the file gives the wheel's own (see [`axle`]).
    #[default]
    Other,
}

/// One axle's suspension, points in AC's car frame (x left, y up, z forward; metres, from the axle's centre line
/// at the wheel's height: the file's own origin, see `notes`).
#[derive(Clone, Debug, Default)]
pub struct Axle {
    pub kind: SuspensionKind,
    /// The file's `TYPE` in upper case.
    pub type_name: String,
    pub track: f64,
    /// The wheel centre's height over the body's centre of gravity at rest, m (negative: under it).
    pub base_y: f64,
    pub hub_mass: f64,
    pub static_camber_deg: f64,
    pub toe_out: f64,
    /// The wheel rate (N/m); `None` where the file has only a corner spring whose lever ratio is not known.
    pub spring_rate: Option<f64>,
    pub bump_stop_rate: f64,
    /// The anti-roll bar's rate (`[ARB] FRONT`/`REAR`, N/m); `None` where the file has none.
    pub arb: Option<f64>,
    /// Fast damping (N s/m) and the wheel speed (m/s) it takes over at, `DAMP_FAST_BUMP` and `_BUMPTHRESHOLD`.
    pub fast_bump: Option<(f64, f64)>,
    /// `DAMP_FAST_REBOUND` and `_REBOUNDTHRESHOLD`.
    pub fast_rebound: Option<(f64, f64)>,
    /// Slow bump and rebound damping (N s/m); `None` as the spring.
    pub damp_bump: Option<f64>,
    pub damp_rebound: Option<f64>,
    pub strut_car: Option<[f64; 3]>,
    pub strut_tyre: Option<[f64; 3]>,
    pub arm_bottom_front: [f64; 3],
    pub arm_bottom_rear: [f64; 3],
    pub arm_bottom_tyre: [f64; 3],
    pub arm_top_front: Option<[f64; 3]>,
    pub arm_top_rear: Option<[f64; 3]>,
    pub arm_top_tyre: Option<[f64; 3]>,
    pub steer_car: [f64; 3],
    pub steer_tyre: [f64; 3],
}

#[derive(Clone, Debug)]
pub struct Tyre {
    pub name: String,
    pub width: f64,
    pub radius: f64,
    pub rim_radius: f64,
    /// `ANGULAR_INERTIA`, kg·m²: the wheel's spin inertia (tyre and rim), where the compound states it.
    pub angular_inertia: Option<f64>,
    /// `RATE`, N/m: the tyre's vertical spring rate (at `PRESSURE_STATIC`), where the compound states it.
    pub rate: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Turbo {
    pub max_boost: f64,
    pub reference_rpm: f64,
    pub gamma: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drive {
    Fwd,
    Rwd,
    Awd,
}

#[derive(Clone, Debug)]
pub struct Diff {
    pub power: f64,
    pub coast: f64,
    pub preload: f64,
}

#[derive(Clone, Debug)]
pub struct AcCar {
    pub name: String,
    pub mass: f64,
    pub inertia: [f64; 3],
    /// `None` where `car.ini` has no `[CONTROLS] STEER_LOCK`: the baseline's lock stays.
    pub steer_lock_deg: Option<f64>,
    pub steer_ratio: Option<f64>,
    pub wheelbase: f64,
    /// Share of the weight on the front axle.
    pub front_weight: f64,
    pub front: Axle,
    pub rear: Axle,
    /// Torque in N·m by rpm (AC's `power.lut`, whose name says power).
    pub torque: Vec<(f64, f64)>,
    pub limiter: f64,
    pub idle: f64,
    pub engine_inertia: f64,
    pub turbo: Option<Turbo>,
    pub drive: Drive,
    pub gears: Vec<f64>,
    pub reverse: f64,
    pub final_drive: f64,
    /// Front, centre, rear (AWD), or the single axle diff.
    pub diffs: Vec<(String, Diff)>,
    /// Front share of the drive torque in percent (AWD).
    pub awd_front_share: Option<f64>,
    /// The drag area (m²): each wing's `CD_GAIN × CD(0°) × chord × span`, summed.
    pub drag_area: f64,
    /// Downforce (N) on the front and rear axle at NGP's reference speed (`aero_downforce`); `None` without `aero.ini`.
    pub downforce: Option<[f64; 2]>,
    pub brake_torque: f64,
    /// The handbrake's torque on the rear axle (N·m).
    pub handbrake_torque: f64,
    pub brake_front_share: f64,
    pub tyre_front: Tyre,
    pub tyre_rear: Tyre,
    /// `[CLUTCH] MAX_TORQUE`, N·m; `None` where absent or 0 (AC then runs 450 N·m, a placeholder).
    pub clutch_max_torque: Option<f64>,
    /// `[GEARBOX] CHANGE_UP_TIME` and `CHANGE_DN_TIME`, s (the file's ms): the time the box sits in neutral a shift.
    pub change_up_time: Option<f64>,
    pub change_down_time: Option<f64>,
    /// `[GEARBOX] SUPPORTS_SHIFTER` is 1: the car takes an H-shifter (an H-pattern box).
    pub supports_shifter: bool,
    /// `[AUTOBLIP] ELECTRONIC` is 1: the car blips by its electronics (a paddle-shifted box).
    pub electronic_blip: bool,
}

fn need<T>(v: Option<T>, what: &str) -> Result<T, String> {
    v.ok_or_else(|| format!("missing {what}"))
}

/// A `COSMIC` axle's own spring or damper: the first `<AXLE>_COILOVER_0` / `<AXLE>_DAMPER_0` section that acts on the
/// hub or the live axle (a lever to a wishbone has an unknown ratio), as `(rate, bump, rebound)`.
fn cosmic_corner(ini: &Ini, s: &str) -> (Option<f64>, Option<f64>, Option<f64>) {
    let (mut rate, mut bump, mut rebound) = (None, None, None);
    for part in ["COILOVER_0", "DAMPER_0"] {
        let section = format!("{s}_{part}");
        let on_hub = ini
            .str(&section, "BODY_B")
            .is_some_and(|b| b.to_uppercase().starts_with("HUB") || b.eq_ignore_ascii_case("AXLE"));
        if on_hub {
            rate = rate.or(ini.f64(&section, "RATE"));
            bump = bump.or(ini.f64(&section, "DAMP_BUMP"));
            rebound = rebound.or(ini.f64(&section, "DAMP_REBOUND"));
        }
    }
    (rate, bump, rebound)
}

fn axle(ini: &Ini, s: &str) -> Result<Axle, String> {
    let f = |k: &str| need(ini.f64(s, k), &format!("{s}/{k}"));
    let v = |k: &str| need(ini.vec3(s, k), &format!("{s}/{k}"));
    let type_name = ini.str(s, "TYPE").map(|t| t.split_whitespace().next().unwrap_or("").to_uppercase());
    let kind = match type_name.as_deref() {
        Some("STRUT") => SuspensionKind::Strut,
        Some("DWB") => SuspensionKind::DoubleWishbone,
        Some(_) => SuspensionKind::Other,
        None => return Err(format!("missing {s}/TYPE")),
    };
    let strut = kind == SuspensionKind::Strut;
    let other = kind == SuspensionKind::Other;
    // The points only the linkage generator reads: zero for a type it does not take.
    let point = |k: &str| if other { Ok([0.0; 3]) } else { v(k) };
    let dwb = |k: &str| if strut || other { Ok(None) } else { v(k).map(Some) };
    let (spring_rate, damp_bump, damp_rebound) = if other && ini.f64(s, "SPRING_RATE").is_none() {
        cosmic_corner(ini, s)
    } else {
        (Some(f("SPRING_RATE")?), Some(f("DAMP_BUMP")?), Some(f("DAMP_REBOUND")?))
    };
    Ok(Axle {
        kind,
        type_name: type_name.unwrap_or_default(),
        track: f("TRACK")?,
        base_y: f("BASEY")?,
        hub_mass: f("HUB_MASS")?,
        static_camber_deg: f("STATIC_CAMBER")?,
        toe_out: f("TOE_OUT")?,
        spring_rate,
        bump_stop_rate: ini.f64(s, "BUMP_STOP_RATE").unwrap_or(0.0),
        arb: ini.f64("ARB", s),
        fast_bump: ini.f64(s, "DAMP_FAST_BUMP").zip(ini.f64(s, "DAMP_FAST_BUMPTHRESHOLD")),
        fast_rebound: ini.f64(s, "DAMP_FAST_REBOUND").zip(ini.f64(s, "DAMP_FAST_REBOUNDTHRESHOLD")),
        damp_bump,
        damp_rebound,
        strut_car: if strut { Some(v("STRUT_CAR")?) } else { None },
        strut_tyre: if strut { Some(v("STRUT_TYRE")?) } else { None },
        arm_bottom_front: point("WBCAR_BOTTOM_FRONT")?,
        arm_bottom_rear: point("WBCAR_BOTTOM_REAR")?,
        arm_bottom_tyre: point("WBTYRE_BOTTOM")?,
        arm_top_front: dwb("WBCAR_TOP_FRONT")?,
        arm_top_rear: dwb("WBCAR_TOP_REAR")?,
        arm_top_tyre: dwb("WBTYRE_TOP")?,
        steer_car: point("WBCAR_STEER")?,
        steer_tyre: point("WBTYRE_STEER")?,
    })
}

fn drag_area(data: &CarData) -> f64 {
    let Some(text) = data.text("aero.ini") else { return 0.0 };
    let aero = Ini::parse(&text);
    (0..)
        .map(|i| format!("WING_{i}"))
        .take_while(|s| aero.has_section(s))
        .map(|s| {
            let cd = aero
                .str(&s, "LUT_AOA_CD")
                .and_then(|f| data.text(f))
                .map_or(0.0, |t| crate::text::interp(&lut(&t), 0.0));
            aero.f64(&s, "CD_GAIN").unwrap_or(1.0)
                * cd
                * aero.f64(&s, "CHORD").unwrap_or(0.0)
                * aero.f64(&s, "SPAN").unwrap_or(0.0)
        })
        .sum()
}

/// One `[WING_n]` of `aero.ini`.
#[derive(Clone, Debug)]
pub struct Wing {
    pub chord: f64,
    pub span: f64,
    pub cl_gain: f64,
    /// Fixed angle of attack (degrees).
    pub angle: f64,
    /// Position along the car (m, AC's z: forward positive, the centre of gravity the origin).
    pub z: f64,
    /// Lift coefficient by angle of attack (degrees).
    pub cl: Vec<(f64, f64)>,
}

fn wings(aero: &Ini, data: &CarData) -> Vec<Wing> {
    (0..)
        .map(|i| format!("WING_{i}"))
        .take_while(|s| aero.has_section(s))
        .map(|s| Wing {
            chord: aero.f64(&s, "CHORD").unwrap_or(0.0),
            span: aero.f64(&s, "SPAN").unwrap_or(0.0),
            cl_gain: aero.f64(&s, "CL_GAIN").unwrap_or(1.0),
            angle: aero.f64(&s, "ANGLE").unwrap_or(0.0),
            z: aero.str(&s, "POSITION").and_then(|p| p.split(',').nth(2)?.trim().parse().ok()).unwrap_or(0.0),
            cl: aero.str(&s, "LUT_AOA_CL").and_then(|f| data.text(f)).map(|t| lut(&t)).unwrap_or_default(),
        })
        .collect()
}

/// NGP's reference for `FrontDownforce_NGP`/`RearDownforce_NGP`: the force at 150 km/h and sea-level density
/// (`rbr_physics::car_body::downforce`).
const REFERENCE_PRESSURE: f64 = 0.5 * 1.2040719 * 41.666668 * 41.666668;

/// The downforce (N) on the front and rear axle at NGP's reference speed: each wing's `0.5 rho v^2 x CL x chord x
/// span` (CL from the table at the wing's own angle, times `CL_GAIN`; AC's positive CL presses the car down; the
/// ground-height table is not used), shared between the axles by its distance from them (`z` from the centre of
/// gravity, the front axle `wheelbase x (1 - front_weight)` ahead of it), and not below 0.
pub fn aero_downforce(wings: &[Wing], wheelbase: f64, front_weight: f64) -> [f64; 2] {
    let mut out = [0.0; 2];
    for w in wings {
        let cl = if w.cl.is_empty() { 0.0 } else { crate::text::interp(&w.cl, w.angle) };
        let force = REFERENCE_PRESSURE * w.cl_gain * cl * w.chord * w.span;
        let front = ((w.z + wheelbase * front_weight) / wheelbase).clamp(0.0, 1.0);
        out[0] += force * front;
        out[1] += force * (1.0 - front);
    }
    out.map(|f: f64| f.max(0.0))
}

/// The tyre of the car's first compound: `[FRONT]`/`[REAR]`.
fn tyre(ini: &Ini, s: &str) -> Result<Tyre, String> {
    Ok(Tyre {
        name: ini.str(s, "NAME").unwrap_or("").to_owned(),
        width: need(ini.f64(s, "WIDTH"), &format!("{s}/WIDTH"))?,
        radius: need(ini.f64(s, "RADIUS"), &format!("{s}/RADIUS"))?,
        rim_radius: need(ini.f64(s, "RIM_RADIUS"), &format!("{s}/RIM_RADIUS"))?,
        angular_inertia: ini.f64(s, "ANGULAR_INERTIA").filter(|i| *i > 0.0),
        rate: ini.f64(s, "RATE").filter(|r| *r > 0.0),
    })
}

/// The diffs `drivetrain.ini` gives: an AWD car's front, centre and rear (`[AWD]`), else the axle's (`[DIFFERENTIAL]`).
/// `TYPE=AWD2` (the GT-R's electronic coupling) keeps its data in `[AWD2]` (`[AWD]` is a zero placeholder): the rear
/// diff the same, the centre a clutch pack of `CENTRE_MAX_TORQUE` N·m capacity, which is the preload of a diff (the
/// pack holds that torque whatever the engine's, folded into the centre lock by `spec::centre_lock`), and the front open: AC reads `[AWD2]`
/// `FRONT_DIFF_*` and never uses it (the fronts are an open diff on a massless carrier; `notes/ac-physics-driveline.md`
/// §1). An AWD car with neither section (Golf R, Audi S3 2008, Fiesta Rally3: only `[DIFFERENTIAL]`) has no centre
/// diff this reads; the fill then leaves the nearest peer's.
/// Whether `drivetrain.ini` is an `AWD2` car with its `[AWD2]` section (the GT-R's coupling; `[AWD]` is then a
/// zero placeholder whose `FRONT_SHARE` AC never reads).
fn is_awd2(drv: &Ini) -> bool {
    drv.str("TRACTION", "TYPE").is_some_and(|t| t.trim().to_uppercase().starts_with("AWD2")) && drv.has_section("AWD2")
}

fn read_diffs(drv: &Ini, drive: Drive) -> Vec<(String, Diff)> {
    let diff = |s: &str, p: &str| {
        Some(Diff {
            power: drv.f64(s, &format!("{p}POWER"))?,
            coast: drv.f64(s, &format!("{p}COAST"))?,
            preload: drv.f64(s, &format!("{p}PRELOAD"))?,
        })
    };
    let mut diffs = Vec::new();
    let awd2 = is_awd2(drv);
    if drive == Drive::Awd {
        let section = if awd2 { "AWD2" } else { "AWD" };
        if awd2 {
            // Open, whatever `[AWD2] FRONT_DIFF_*` says: AC never uses those keys.
            diffs.push(("front".to_owned(), Diff { power: 0.0, coast: 0.0, preload: 0.0 }));
        } else {
            diffs.extend(diff(section, "FRONT_DIFF_").map(|d| ("front".to_owned(), d)));
        }
        if awd2 {
            let clutch = drv.f64("AWD2", "CENTRE_MAX_TORQUE").map(|t| Diff { power: 0.0, coast: 0.0, preload: t });
            diffs.extend(clutch.map(|d| ("centre".to_owned(), d)));
        } else {
            diffs.extend(diff("AWD", "CENTRE_DIFF_").map(|d| ("centre".to_owned(), d)));
        }
        diffs.extend(diff(section, "REAR_DIFF_").map(|d| ("rear".to_owned(), d)));
    } else {
        diffs.extend(diff("DIFFERENTIAL", "").map(|d| ("axle".to_owned(), d)));
    }
    diffs
}

impl AcCar {
    pub fn read(name: &str, data: &CarData) -> Result<AcCar, String> {
        let ini = |file: &str| data.text(file).map(|t| Ini::parse(&t)).ok_or_else(|| format!("no {file}"));
        let (car, susp, eng, drv, brk, tyr) = (
            ini("car.ini")?,
            ini("suspensions.ini")?,
            ini("engine.ini")?,
            ini("drivetrain.ini")?,
            ini("brakes.ini")?,
            ini("tyres.ini")?,
        );
        let inertia = need(car.vec3("BASIC", "INERTIA"), "car.ini BASIC/INERTIA")?;
        let power_file = eng.str("HEADER", "POWER_CURVE").unwrap_or("power.lut").to_owned();
        let torque = lut(&need(data.text(&power_file), &power_file)?);
        let gears: Vec<f64> = (1..=need(drv.f64("GEARS", "COUNT"), "GEARS/COUNT")? as usize)
            .map(|i| need(drv.f64("GEARS", &format!("GEAR_{i}")), &format!("GEARS/GEAR_{i}")))
            .collect::<Result<_, _>>()?;
        let drive = match drv
            .str("TRACTION", "TYPE")
            .map(|t| t.split_whitespace().next().unwrap_or("").to_uppercase())
            .as_deref()
        {
            Some("FWD") => Drive::Fwd,
            Some("RWD") => Drive::Rwd,
            Some("AWD" | "AWD2") => Drive::Awd,
            other => return Err(format!("TRACTION/TYPE {other:?}")),
        };
        let diffs = read_diffs(&drv, drive);
        let wheelbase = need(susp.f64("BASIC", "WHEELBASE"), "WHEELBASE")?;
        let front_weight = need(susp.f64("BASIC", "CG_LOCATION"), "CG_LOCATION")?;
        Ok(AcCar {
            name: name.to_owned(),
            mass: need(car.f64("BASIC", "TOTALMASS"), "car.ini BASIC/TOTALMASS")?,
            inertia,
            steer_lock_deg: car.f64("CONTROLS", "STEER_LOCK"),
            steer_ratio: car.f64("CONTROLS", "STEER_RATIO"),
            wheelbase,
            front_weight,
            front: axle(&susp, "FRONT")?,
            rear: axle(&susp, "REAR")?,
            torque,
            limiter: need(eng.f64("ENGINE_DATA", "LIMITER"), "LIMITER")?,
            idle: eng.f64("ENGINE_DATA", "MINIMUM").unwrap_or(1000.0),
            engine_inertia: need(eng.f64("ENGINE_DATA", "INERTIA"), "engine INERTIA")?,
            turbo: eng.has_section("TURBO_0").then(|| Turbo {
                max_boost: eng.f64("TURBO_0", "MAX_BOOST").unwrap_or(0.0),
                reference_rpm: eng.f64("TURBO_0", "REFERENCE_RPM").unwrap_or(0.0),
                gamma: eng.f64("TURBO_0", "GAMMA").unwrap_or(1.0),
            }),
            drive,
            gears,
            reverse: drv.f64("GEARS", "GEAR_R").unwrap_or(0.0),
            final_drive: need(drv.f64("GEARS", "FINAL"), "GEARS/FINAL")?,
            diffs,
            // `[AWD] FRONT_SHARE` is an AWD key; an AWD2 car's placeholder share (0 or 1) is not read by AC.
            awd_front_share: if is_awd2(&drv) { None } else { drv.f64("AWD", "FRONT_SHARE") },
            drag_area: drag_area(data),
            downforce: data.text("aero.ini").map(|t| {
                let aero = Ini::parse(&t);
                let wings = wings(&aero, data);
                aero_downforce(&wings, wheelbase, front_weight)
            }),
            handbrake_torque: brk.f64("DATA", "HANDBRAKE_TORQUE").unwrap_or(0.0),
            brake_torque: need(brk.f64("DATA", "MAX_TORQUE"), "brakes MAX_TORQUE")?,
            brake_front_share: need(brk.f64("DATA", "FRONT_SHARE"), "brakes FRONT_SHARE")?,
            tyre_front: tyre(&tyr, "FRONT")?,
            tyre_rear: tyre(&tyr, "REAR")?,
            clutch_max_torque: drv.f64("CLUTCH", "MAX_TORQUE").filter(|t| *t > 0.0),
            change_up_time: drv.f64("GEARBOX", "CHANGE_UP_TIME").filter(|t| *t > 0.0).map(|ms| ms / 1000.0),
            change_down_time: drv.f64("GEARBOX", "CHANGE_DN_TIME").filter(|t| *t > 0.0).map(|ms| ms / 1000.0),
            supports_shifter: drv.f64("GEARBOX", "SUPPORTS_SHIFTER").is_some_and(|v| v == 1.0),
            electronic_blip: drv.f64("AUTOBLIP", "ELECTRONIC").is_some_and(|v| v == 1.0),
        })
    }

    /// Wide-open-throttle torque (N·m) at `rpm`: AC's `power.lut` times `1 + boost`. The boost builds as
    /// `MAX_BOOST × (rpm / REFERENCE_RPM)^GAMMA` up to `MAX_BOOST`. (An approximation: AC also lags it in time.)
    pub fn wot_torque(&self, rpm: f64) -> f64 {
        let base = crate::text::interp(&self.torque, rpm);
        match &self.turbo {
            Some(t) if t.reference_rpm > 0.0 => {
                base * (1.0 + (t.max_boost * (rpm / t.reference_rpm).powf(t.gamma)).min(t.max_boost))
            }
            _ => base,
        }
    }

    /// Peak torque in N·m and the rpm it is at.
    pub fn peak_torque(&self) -> (f64, f64) {
        self.torque
            .iter()
            .map(|&(rpm, _)| (self.wot_torque(rpm), rpm))
            .fold((0.0, 0.0), |b, c| if c.0 > b.0 { c } else { b })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_awd_car_with_only_a_differential_has_no_centre_diff_here() {
        let only = Ini::parse("[DIFFERENTIAL]\nPOWER=0.7\nCOAST=0.27\nPRELOAD=5\n");
        assert!(read_diffs(&only, Drive::Awd).is_empty());
        let full = Ini::parse(
            "[DIFFERENTIAL]\nPOWER=0.5\nCOAST=0.3\nPRELOAD=1\n[AWD]\nFRONT_DIFF_POWER=0.1\nFRONT_DIFF_COAST=0.1\nFRONT_DIFF_PRELOAD=0\nCENTRE_DIFF_POWER=0.4\nCENTRE_DIFF_COAST=0.4\nCENTRE_DIFF_PRELOAD=2\nREAR_DIFF_POWER=0.2\nREAR_DIFF_COAST=0.2\nREAR_DIFF_PRELOAD=0\n",
        );
        let labels: Vec<_> = read_diffs(&full, Drive::Awd).into_iter().map(|(l, _)| l).collect();
        assert_eq!(labels, ["front", "centre", "rear"]);
        assert_eq!(read_diffs(&only, Drive::Rwd)[0].0, "axle");
        // TYPE=AWD2: the data is in [AWD2], the centre a clutch pack's capacity.
        let two = Ini::parse(
            "[TRACTION]\nTYPE=AWD2\n[AWD]\nFRONT_DIFF_POWER=0\nFRONT_DIFF_COAST=0\nFRONT_DIFF_PRELOAD=0\nCENTRE_DIFF_POWER=0\nCENTRE_DIFF_COAST=0\nCENTRE_DIFF_PRELOAD=0\nREAR_DIFF_POWER=0\nREAR_DIFF_COAST=0\nREAR_DIFF_PRELOAD=0\n[AWD2]\nFRONT_DIFF_POWER=0.5\nFRONT_DIFF_COAST=0.03\nFRONT_DIFF_PRELOAD=80\nCENTRE_RAMP_TORQUE=300\nCENTRE_MAX_TORQUE=317\nREAR_DIFF_POWER=0.4\nREAR_DIFF_COAST=0.2\nREAR_DIFF_PRELOAD=150\n",
        );
        let d = read_diffs(&two, Drive::Awd);
        // The front is open whatever [AWD2] FRONT_DIFF_* says (AC reads and never uses them); the centre is the
        // coupling's capacity as a preload.
        assert_eq!(
            (d[0].1.power, d[0].1.coast, d[0].1.preload, d[1].1.preload, d[2].1.coast),
            (0.0, 0.0, 0.0, 317.0, 0.2)
        );
    }

    #[test]
    fn wing_downforce_is_shared_by_position() {
        let wing =
            |z, angle, cl_gain| Wing { chord: 1.0, span: 2.0, cl_gain, angle, z, cl: vec![(0.0, 0.2), (4.0, 0.4)] };
        // A rear wing 1.6 m behind the centre of gravity (wheelbase 2.6, 50 % front): all on the rear axle.
        // CL at 2 degrees is 0.3: 0.5 x 1.204 x 41.67^2 x 0.3 x 2 = 627 N.
        let [f, r] = aero_downforce(&[wing(-1.6, 2.0, 1.0)], 2.6, 0.5);
        assert_eq!(f, 0.0);
        assert!((r - 627.2).abs() < 0.5, "{r}");
        // A wing over the centre of gravity splits evenly; the gain scales it; lift (negative CL) is not downforce.
        let [f, r] = aero_downforce(&[wing(0.0, 0.0, 0.5)], 2.6, 0.5);
        assert!((f - r).abs() < 1e-9 && (f + r - 209.1).abs() < 0.5, "{f} {r}");
        assert_eq!(aero_downforce(&[wing(0.0, 0.0, -1.0)], 2.6, 0.5), [0.0, 0.0]);
    }
}
