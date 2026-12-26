//! Documented defaults for what the car spec's core does not give this physics (slice 2's input: each of
//! these wants a core field mapped in `rbr-ngp-car`, never a per-car value here). One place, all guesses:
//! changing a car means adding its field to the core, not adding a row here.
//!
//! The surface a build reads layered values for is tarmac (slice 1 drives on the tarmac plane; the world's
//! surface read still decides the tyre's friction).

use rbr_car_spec::car::GearboxKind;

/// Gravity, m/s² (exact, not a guess).
pub const GRAVITY: f32 = 9.80665;
/// Air density, kg/m³ (the core has no weather; a standard-atmosphere value).
pub const AIR_DENSITY: f32 = 1.225;
/// The air at the cooling until the stage gives its own ([`crate::Car::set_air`]), K (ISA at sea level). The engine breathes
/// the air its torque curve is stated in ([`rbr_engine::gas::T_REF`]).
pub const AIR_TEMPERATURE: f32 = 288.15;

/// Fallbacks for a car whose core states no strut terms at all (an AC or synthetic car, which carries
/// neither the setup's spring lengths nor the derived init motion ratio): the stop lengths are the median
/// stop positions of the 42 RSF packs taken as lengths from the foot (such a car has no platform height
/// either, and only their separations from the rest length enter, so the ride is the old fallback's), the
/// free length puts the spring just free at the rest length, the helper spring is absent, and the motion
/// ratio is 1. These are never used for a car whose core gives the values (every NGP import does).
pub const FALLBACK_BUMP_STOP_LENGTH: f32 = 0.14;
pub const FALLBACK_DROOP_STOP_LENGTH: f32 = 0.32;
/// The handbrake's rear-axle torque over the rear service brakes' at a full pedal, both on the car's own balance and not a setup's
/// (the lever has its own cylinder), where the core states none (G): the 8 installed NGP packs set `MaxHandbrakePressure x HandbrakePercentage_NGP` over the rear's `MaxBrakePressure` at 2.2
/// to 3.8 (Peugeot 208 Rally4 2.22, Alpine A110 2.35, Porsche 911 SC RS 2.43, Escort Cosworth 2.80, Fiesta Rally2 3.28,
/// quattro A2 3.38, Lancer Evo II 3.41, C2 S1600 3.79), median 3.0. A rally hydraulic handbrake has its own calipers
/// sized to lock the rears at speed; the rear service torque alone (1) only just reaches the tyre's grip.
pub const HANDBRAKE_OVER_REAR_SERVICE: f32 = 3.0;

/// A live axle's springs' spacing over its track where the core states none: leaf springs under the axle tubes or coils
/// beside them stand inside the wheels (guess).
pub const SPRING_BASE: f32 = 0.75;

/// Bump-stop rate, N/m along the strut, where the corner gives none.
pub const FALLBACK_BUMP_STOP_RATE: f32 = 80_000.0;
/// Motion ratio at init where the core gives no derived view (see [`FALLBACK_BUMP_STOP_LENGTH`]).
pub const FALLBACK_MOTION_RATIO: f32 = 1.0;
/// Fallbacks at the wheel for a corner whose core gives no spring or damper, and for an axle whose core gives no
/// anti-roll bar. They are stated at the wheel; the build turns them into the element's rates through the
/// corner's motion ratio at init (`element = wheel × MR²`, MR = J_z, the wheel's rise per metre of element
/// travel), as the core's own rates are along the element (spec v5). Every NGP pack states all of them; an AC or
/// synthetic car is what reaches these. `notes/vehicle-dynamics-evidence.md` "Wheels, brakes, suspension, steering".
///
/// Spring rate, N/m at the wheel, by the variant's surface: gravel 30 kN/m (modern Rally2/Rally4 gravel springs
/// 16-38 kN/m at the wheel: `peugeot-sport-2021-208-rally4-user-guide`, `globalmotorsport-peugeot-citroen-rally-springs`,
/// `peugeotsport-store-208-t16-r5-springs`, `spareracingparts-clio-rally4-rally5-springs`), tarmac 55 kN/m (tarmac
/// sets 1.7-2.3 × gravel in the same catalogues, `tein-gr-n-rally-spring-lineup`, `pamsport-peugeot-sport-76-rally-springs`).
pub const SPRING_RATE: f32 = 30_000.0;
pub const SPRING_RATE_TARMAC: f32 = 55_000.0;
/// Damping, N·s/m at the wheel, one rate each way: secants of a rally damper's low-speed curve, an Öhlins TPX
/// strut of a Mini WRC on a dyno at 0.094 m/s giving about 4.5/6.7 kN·s/m bump/rebound at the damper
/// (`kth-2011-wrc-damper-model-ohlins-tpx`; a rallycross dyno-based curve, `kth-2015-rallycross-jump-simulation`,
/// rebound over bump 1.4-1.6). ζ about 0.8/1.1 at 30 kN/m and 280 kg sprung a corner. Guess (low-medium: one
/// rally damper measured, read from a figure).
pub const BUMP_DAMPING: f32 = 4_500.0;
pub const REBOUND_DAMPING: f32 = 6_500.0;
/// Roll stiffness of an axle's anti-roll bar, N·m/rad, by the variant's surface, where the core states no bar:
/// the build takes `K_φ / t²` (t the axle's track) as the bar's rate at the wheel pair, about 7.5 kN/m on gravel
/// and 18 kN/m on tarmac at t 1.5 m. From the Peugeot 208 Rally4's front bars, 8 200-47 000 N·m/rad over its
/// 15/18/22 mm bars and two positions, and its rear twist beam's 30 600 alone (`peugeot-sport-2021-208-rally4-user-guide`,
/// bar-to-value mapping inferred from table order); both axles alike when the layout is unknown. Guess (low-medium:
/// one car's figures, no measured rally roll gradient).
pub const ANTI_ROLL_STIFFNESS_GRAVEL: f32 = 17_000.0;
pub const ANTI_ROLL_STIFFNESS_TARMAC: f32 = 40_000.0;
/// Unsprung mass per corner, kg, where the core gives none: a gravel rally corner's parts, wheel 9 + tyre 13.5 +
/// disc ~5 + caliper 2.5 + upright, hub and links 12-15, about 42-48 kg (`oz-racing-2026-rally-motorsport-wheels`,
/// `hoosier-2023-gravel-rally-tyre-sizing`, `apracing-2019-brake-calipers`); road MacPherson fronts measure about
/// 40 kg (`beissbarth-1999-in-situ-shock-absorber-test-patent`). No weighed rally upright found: medium.
pub const UNSPRUNG_MASS: f32 = 45.0;
/// The least a hub weighs, kg: a corner's tyre, wheel and brake alone are over 20 kg, and a hub under about 10 kg is too
/// light for the substeps against its damper and tyre (NaN at 5 kg on the Golf's rates). A guard on a spec's figure.
pub const MIN_UNSPRUNG_MASS: f32 = 15.0;
/// The tyre's vertical damping as a fraction of critical against the hub's mass at the tyre's secant stiffness
/// (`c = 2 ζ sqrt(k_t m_u)`): 0.05, so about 190 N s/m on a Golf corner. A textbook quarter car carries 1447 N s/m on
/// 120 kN/m and 36 kg (ζ 0.35, `salem-2018-quarter-car`, an example, not a measurement); passenger tyres measure
/// in the low hundredths. The damping only keeps the hub's contact from ringing on a step. Guess (low).
pub const TYRE_DAMPING_RATIO: f32 = 0.05;

/// Steering-arm length, m, of the straight table (no linkage in the core): it turns rack travel into a road-wheel
/// angle (`angle = rack / arm`). Where the core states `steering.road_wheel_lock_rad` the arm is the rack's travel
/// at full lock over that lock instead (`build`); this constant only where it does not. 80 mm gives the packs' rack
/// travel at full lock (about 44 mm) a road-wheel lock of about 32 degrees, as rally cars have. Guess.
pub const STEERING_ARM: f32 = 0.08;

/// Clutch capacity as a multiple of the engine's peak torque, where the core states no `driveline.clutch_capacity`
/// (no NGP pack states one): competition clutches 1.25-1.6 × peak, a Rally2's AP twin 1.5 × (`apracing-cp2606-184-twin-
/// cerametallic`, `citroen-racing-c3-rally2-tech-sheet`); road clutches 2-3 × (`luk-clutch-course`). Medium-high.
pub const CLUTCH_CAPACITY_FACTOR: f32 = 1.6;
/// The clutch pedal's bite-point curve, as pedal-released fractions (1 - pedal): no capacity until the
/// release passes `CLUTCH_BITE_START`, full capacity by `CLUTCH_BITE_END`; between, a slow onset then a
/// near-linear rise still climbing at full (`driveline::clutch::bite_fraction`). LuK's road clutch: zero torque to about
/// 35 % of the release bearing's travel released (the air gap), then the cushion spring's slow rise at the kiss
/// point turning near-linear to full clamp (`luk-clutch-course`, a maker's measured diagram); torque against
/// bearing position a third-order polynomial set by the cushion (`linkoping-2014-dry-clutch-modeling`). The window
/// sits inside the note's 45-55 % to 85-95 % (pedal % taken as bearing %, free play left out) and leaves the last
/// 15 % of pedal travel as the fully-engaged region a released pedal rests in. Shape medium, ends low.
pub const CLUTCH_BITE_START: f32 = 0.55;
pub const CLUTCH_BITE_END: f32 = 0.85;
/// The engine dies when the clutch drags it under this share of its idle speed: a four-stroke cannot hold combustion
/// much below half its idle (a starter turns an engine over at about 150-250 rpm, against idles of 700-1000 rpm), so
/// a clutch dumped on held or heavy wheels kills it before it reaches a standstill. Guess (low: no measured stall
/// speed for a rally engine; the car's core has no field for it).
pub const STALL_SPEED_FRACTION: f32 = 0.4;
/// The wheels turning a dead engine over this share of its idle speed start it (a push start): well over the speeds a
/// petrol engine fires at (150-250 rpm, [`CRANKING_SPEED`]), and over [`STALL_SPEED_FRACTION`] so it does not die again
/// at once. NGP's engine gives its torque again over the same half of idle (its `wrapper_stall_speed`). Guess.
pub const PUSH_START_FRACTION: f32 = 0.5;
/// The starter turns a dead engine over, on the player's ignition, until it reaches this speed, rad/s (250 rpm: D, a
/// starter spins a petrol engine at 150-250 rpm, `rbr_engine::ecu::FIRE_RPM`'s source `turboford` in
/// `notes/engine-model.md`), and the engine's own idle control takes it from there (NGP's starter takes the engine
/// toward 80 rad/s, its own idle band: a cross-check only). Its torque is a share of the engine's peak torque: it has
/// to beat the compression and friction drag at cranking speed. G (no starter figure; the core has none).
pub const CRANKING_SPEED: f32 = 250.0 * std::f32::consts::TAU / 60.0;
pub const STARTER_TORQUE_FRACTION: f32 = 0.4;
/// The starter cranks once the ignition has been held longer than this, s, and while the hold is at most
/// [`STARTER_HOLD_TO`]: NGP's rule, a game rule not a physical one (`rbr_physics::engine_driveline::starter`'s `WINDOW`,
/// 0.5 s to 2.5 s from the ignition last clear; a longer hold must be let go and pressed again).
pub const STARTER_HOLD_FROM: f32 = 0.5;
pub const STARTER_HOLD_TO: f32 = 2.5;
/// A dead engine holds the car up to its breakaway torque ([`rbr_engine::Model::breakaway`]) at rest, falling to its
/// turning friction at this speed, rad/s (about 50 rpm, where `realistic`'s friction has faded in): past it a piston is
/// over its compression, which gives back on the way down what it took on the way up. Guess.
pub const BREAKAWAY_SPEED: f32 = 5.0;
/// Karnopp stick band, rad/s of slip at the crank: inside it the clutch sticks when the torque needed to
/// hold the slip there (over this step, against the other torques) is under capacity, and slides at
/// capacity otherwise. A few rad/s is numerically free at our steps (`notes/vehicle-dynamics-driveline.md`
/// "Clutch", on `tue-2002-friction-controlled-systems` and `mdpi-2025-stick-slip-numerics`). Guess.
pub const CLUTCH_STICK_BAND_RAD_S: f32 = 3.0;
/// Downshift blip gain, throttle per rad/s of speed error to the target gear's gearbox speed: the blip
/// throttle is this times (target - engine speed), clamped. Sized so the loop is stable at the 7 ms step
/// (the engine's full-throttle acceleration per unit throttle, about 2.2e3 rad/s² on a typical rally
/// engine, times this gain times 7 ms is about 0.12). Guess; a core field would state the blip strategy.
pub const SHIFT_BLIP_GAIN: f32 = 0.008;
/// Fallbacks for an engine whose core lacks the figures (an AC or synthetic car; every NGP import gives
/// them): closed-throttle braking at the rev limit as a share of peak torque (the packs run 0.20-0.30),
/// the share of torque kept during a shift cut and the throttle's inlet area, m² (the packs run
/// 0.0011-0.0022).
pub const FALLBACK_BRAKE_COEFFICIENT: f32 = 0.25;
pub const FALLBACK_TORQUE_CUT: f32 = 0.5;
pub const FALLBACK_INLET_AREA: f32 = 0.0018;
/// Shift times, s, where the core gives none and states no gearbox kind (the packs give all three).
pub const SHIFT_LATENCY: f32 = 0.05;
pub const GEAR_DISENGAGE: f32 = 0.08;
pub const GEAR_ENGAGE: f32 = 0.12;

/// The shift's phase times `[latency, gear out, engage]`, s, by the core's `driveline.gearbox_kind`, up or down, where
/// the core states no phase time (`notes/vehicle-dynamics-evidence.md` "Driveline", `SHIFT_LATENCY` row; no maker
/// splits a shift into its phases, so the splits are guesses on whole-shift times): a paddle actuator about 50 ms up
/// (Geartronics bench up < 50 ms, down < 80 ms, `geartronics-paddleshift-quick-setup`; MoTeC 40-80 ms,
/// `hpacademy-314-paddle-shift-motec-m1`), 1.5 × down; a sequential lever 0.12 s either way (the drum's 70-80 ms,
/// `stockhammer-2026-motorcycle-shift-drum-actuation`, plus the hand); an H-pattern 0.40 s (0.25-0.5 s throttle-off to
/// on, `grassroots-bimmerworld-clutch-shift-time`, forum). No kind: [`SHIFT_LATENCY`], [`GEAR_DISENGAGE`],
/// [`GEAR_ENGAGE`] both ways. Paddle medium, the others low.
pub fn shift_phases(kind: Option<GearboxKind>, down: bool) -> [f32; 3] {
    match kind {
        None => [SHIFT_LATENCY, GEAR_DISENGAGE, GEAR_ENGAGE],
        Some(GearboxKind::SequentialPaddle) if down => [0.015, 0.0225, 0.0375],
        Some(GearboxKind::SequentialPaddle) => [0.01, 0.015, 0.025],
        Some(GearboxKind::SequentialManual) => [0.03, 0.04, 0.05],
        Some(GearboxKind::HPattern) => [0.05, 0.20, 0.15],
    }
}
/// A gear the lever selects is the driver's own shift, without the phases above, while the clutch carries less than this
/// share of its capacity, or, coming out, at this throttle or less (`rbr_input::shifter`'s lift). Ours.
pub const HAND_SHIFT_CLUTCH: f32 = 0.5;
pub const HAND_SHIFT_THROTTLE: f32 = 0.2;
/// Where the core states no wheel spin inertia (`tyres[a].spin_inertia`): `WHEEL_FORM_FACTOR × m × R² +
/// WHEEL_HUB_INERTIA`, with the tyre and rim mass `m` estimated from the fitted wheel's unloaded radius R as
/// `WHEEL_ASSEMBLY_MASS × (R / WHEEL_ASSEMBLY_RADIUS)²`. The form factor is a measured 205/60R15 assembly's, 1.048
/// kg·m² at 17.7 kg and R 0.3135 m (`zegelaar-1998-tyre-dynamic-response`; TNO's two wheel sets 0.55-0.65,
/// `tno-2016-wltp-correction-algorithms`). The mass is a rally wheel's from catalogues: OZ gravel 15" and tarmac
/// 17-18" rims 8.6-9.9 kg (`oz-racing-2026-rally-motorsport-wheels`), gravel tyres 12.7-13.6 kg and a 235/40R18
/// tarmac tyre 12-14 kg (`hoosier-2023-gravel-rally-tyre-sizing`, `rallystore-pirelli-ra-235-40r18`): 22.3 kg on
/// both sizes, whose outer radius is about 0.322 m. The disc, hub and driveshaft end add 0.1 kg·m² (an estimate, the
/// note's). A rally wheel at R 0.322 m: 1.49 kg·m² (NGP's coast implies about 1.3, `notes/physical-car.md`).
/// Medium: the mass's scaling with R² (a smaller wheel's lighter rim and tyre) is an estimate.
pub const WHEEL_FORM_FACTOR: f32 = 0.6;
pub const WHEEL_ASSEMBLY_MASS: f32 = 22.3;
pub const WHEEL_ASSEMBLY_RADIUS: f32 = 0.322;
pub const WHEEL_HUB_INERTIA: f32 = 0.1;

/// The default wheel spin inertia for a wheel of unloaded radius `radius` (m), kg·m² ([`WHEEL_FORM_FACTOR`]).
pub fn wheel_spin_inertia(radius: f32) -> f32 {
    let mass = WHEEL_ASSEMBLY_MASS * (radius / WHEEL_ASSEMBLY_RADIUS).powi(2);
    WHEEL_FORM_FACTOR * mass * radius * radius + WHEEL_HUB_INERTIA
}

/// Driveline efficiency, engine to wheels, where the core gives none, by layout: a manual gearbox in an indirect
/// gear 0.965 (bench 92.5-97.5 %, 5th at 3500 rpm 95.2-96.8 %: `yan-2019-manual-transmission-efficiency-torque`;
/// 96.2 % typical, `patel-2012-manual-transmission-power-losses`), a final drive 0.97 (bevel/hypoid 93.5-97.5 %,
/// `kakavas-2016-hypoid-axle-efficiency`, `mdpi-2024-bevel-hypoid-efficiency`) and a transfer or centre diff 0.97 a
/// stage: FWD 0.94 (gearbox and final drive in one case), RWD 0.92 (a separate hypoid axle), AWD 0.89 (both axles'
/// drives and the transfer). Medium: no measured CV-joint, transfer-case or AWD wheel-vs-crank figure.
pub const EFFICIENCY_FWD: f32 = 0.94;
pub const EFFICIENCY_RWD: f32 = 0.92;
pub const EFFICIENCY_AWD: f32 = 0.89;

/// Drag area of the downforce devices per square metre of lift area squared, 1/m²: the form of induced drag, `Cd·A_dev =
/// WING_DRAG × (Cl·A)²`, added to the body's drag area for a source whose drag is the body's alone (an NGP file's). Fitted
/// on real cars: the 2017-21 World Rally Cars at full throttle on straights (WRC telemetry, 244 tarmac drives) have a drag
/// area of 1.74 m² against their files' 0.81 m² with 3.54 m² of lift area, (1.74 - 0.808) / 3.54²; the same rule on the
/// 2006 files gives 0.82 and 1.08 m² against the 2004 20 % WRC model's 0.85 (Dominy & Richardson, SAE 2004-01-3508)
/// (`notes/tyre-evidence.md` "The experimental profiles' aero", `notes/engine-model.md`). The lift area is the file's
/// downforce at its reference speed over `0.5 ρ v²`, at this physics' air.
pub const WING_DRAG: f32 = 0.074;
/// The share of an NGP file's downforce the real cars have, both axles, the balance kept: their hard straight braking
/// gains with the dynamic pressure as 1.3-1.5 m² of lift area would give (nine tarmac rallies, the 1.74 m² drag taken
/// off) where the game's i20 Coupe WRC reads 2.4-3.1 m² with the file's 3.54 (`notes/tyre-evidence.md` "The files'
/// downforce against these"). Applied only to a downforce an NGP file states; the devices' drag stays on the file's figure.
pub const NGP_DOWNFORCE_LEVEL: f32 = 0.5;
/// The loss from engine to road of a four-wheel-drive car, as a share of the engine's torque, where the source is an NGP
/// file: the real 2017-21 World Rally Cars lose 17-20 % to the road from their sheets' 380 PS (the low end taken, user
/// 2026-11-11; `notes/engine-model.md` "Wheel power"), where the files' `DriveTrainLoss_NGP` is 12 %. The efficiency is
/// the file's or this, the lower; two-wheel-drive files keep theirs (8-10 %, no telemetry of one).
pub const AWD_LOSS: f32 = 0.17;

/// Tread width, m, where a car's core states no tyre width (the fitted wheel's tread; a rally tyre's
/// 180-205 mm). Guess.
pub const TYRE_WIDTH: f32 = 0.20;
/// How a viscous coupling's torque rises with the speed difference, `T ~ dw^this`, where the core rates it
/// (`viscous_torque`): the silicone thins as it shears. A BMW 325iX centre coupling on a lathe from 30 to 220 rpm: 0.35
/// after 2.5 s to 0.6 fresh (`r3vlimited-2020-bmw-325ix-viscous-coupler-bench`).
pub const VISCOUS_EXPONENT: f64 = 0.5;
/// The speed difference couplings are rated at, 100 rpm, rad/s.
pub const VISCOUS_RATED_SPEED: f64 = 100.0 * std::f64::consts::TAU / 60.0;
/// Viscous diff coefficient per unit of (power lock x peak engine torque), s: the coupling torque is
/// `lock_power x peak_torque x this x (speed difference)`, N·m·s/rad of speed difference. For a core
/// without `viscous_torque` (a pack states only the lock fraction; NGP scales its viscous lock by the engine's
/// peak torque). Guess, tuned only as one global figure against the viscous-centre cars' launches.
pub const VISCOUS_TIME_S: f32 = 3.0;
/// The plane's friction levels (the test-support world; dry tarmac fine clean, the levels NGP's stage
/// init gives that material: static 1.30, kinetic 1.04). The tyre compounds scale these by their own
/// factors (decision 3).
pub const PLANE_FRICTION_STATIC: f32 = 1.30;
pub const PLANE_FRICTION_KINETIC: f32 = 1.04;
/// The plane's material tag and class: tarmac.
pub const PLANE_TAG: u32 = 2;
/// The body's collision box (contract item 5; the core states no collision shape, NGP's boxes stay in `ngp.*`),
/// built from the wheels at init: the box runs this far past the tyres' fore and aft edges (a rally car's
/// overhangs less the tyre, about 0.4-0.5 m), m. Guess.
pub const BODY_OVERHANG: f32 = 0.40;
/// The box's floor over the tyres' contact level at init, m: the bumpers' lower edge of a rally car on its springs
/// (one box has one floor; at the 0.14 m sill height its ends grazed the road at every change of slope on RSF
/// 504). Guess.
pub const BODY_CLEARANCE: f32 = 0.25;
/// The box's roof over the tyres' contact level at init, m (a rally hatchback's height). Guess.
pub const BODY_HEIGHT: f32 = 1.40;
/// The side drag coefficient over the side (profile) area: a bluff body broadside to the flow. Square-edged
/// rectangular prisms and plates in cross flow sit at 1.05-1.3 (Hoerner, Fluid-Dynamic Drag, ch. 3, from memory:
/// grade D, not in the library); a car's side is rounder, so 1.1 near the low end.
pub const SIDE_CD: f32 = 1.1;
/// The share of the body box's side (length x height) a car's profile fills: a hatchback's silhouette (roof and
/// glass tapering, the wheels and sills under the box's floor taken in) against its bounding rectangle, 0.7-0.8.
/// Grade D, derived from a profile's shape.
pub const SIDE_FILL: f32 = 0.75;

#[cfg(test)]
mod tests {
    use super::wheel_spin_inertia;

    #[test]
    fn the_default_wheel_inertia_is_a_rally_wheel_s() {
        // A rally wheel at R 0.322 m: 0.6 x 22.3 kg x 0.322^2 + 0.1 = 1.49 kg m^2 (the note's ~1.5).
        assert!((wheel_spin_inertia(0.322) - 1.487).abs() < 0.005, "{}", wheel_spin_inertia(0.322));
        // Smaller wheels are lighter and closer in: R 0.30 m about 1.15.
        assert!((wheel_spin_inertia(0.30) - 1.15).abs() < 0.01, "{}", wheel_spin_inertia(0.30));
    }
}
