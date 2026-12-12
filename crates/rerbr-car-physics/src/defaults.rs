//! Documented defaults for what the car spec's core does not give this physics (slice 2's input: each of
//! these wants a core field mapped in `rbr-ngp-car`, never a per-car value here). One place, all guesses:
//! changing a car means adding its field to the core, not adding a row here.
//!
//! The surface a build reads layered values for is tarmac (slice 1 drives on the tarmac plane; the world's
//! surface read still decides the tyre's friction).

/// Gravity, m/s² (exact, not a guess).
pub const GRAVITY: f32 = 9.80665;
/// Air density, kg/m³ (the core has no weather; a standard-atmosphere value).
pub const AIR_DENSITY: f32 = 1.225;
/// Standard atmosphere at sea level for the engine model's air: pressure Pa and temperature K (ISA).
pub const AIR_PRESSURE: f32 = 101_325.0;
pub const AIR_TEMPERATURE: f32 = 288.15;

/// Fallbacks for a car whose core states no strut terms at all (an AC or synthetic car, which carries
/// neither the setup's spring lengths nor the derived init motion ratio): the stop lengths are the median
/// stop positions of the 42 RSF packs taken as lengths from the foot (such a car has no platform height
/// either, and only their separations from the rest length enter, so the ride is the old fallback's), the
/// free length puts the spring just free at the rest length, the helper spring is absent, and the motion
/// ratio is 1. These are never used for a car whose core gives the values (every NGP import does).
pub const FALLBACK_BUMP_STOP_LENGTH: f32 = 0.14;
pub const FALLBACK_DROOP_STOP_LENGTH: f32 = 0.32;
/// Bump-stop rate, N/m along the strut, where the corner gives none.
pub const FALLBACK_BUMP_STOP_RATE: f32 = 80_000.0;
/// Motion ratio at init where the core gives no derived view (see [`FALLBACK_BUMP_STOP_LENGTH`]).
pub const FALLBACK_MOTION_RATIO: f32 = 1.0;
/// Spring rate, N s/m damping values and rates where a corner gives none: mid-range rally figures at the
/// wheel. Guesses (the RSF packs give all of them).
pub const SPRING_RATE: f32 = 30_000.0;
pub const BUMP_DAMPING: f32 = 2_000.0;
pub const REBOUND_DAMPING: f32 = 3_000.0;
/// Unsprung mass per corner, kg, where the core gives none. Guess.
pub const UNSPRUNG_MASS: f32 = 35.0;

/// Steering-arm length, m: hub to tie-rod end, turning rack travel into a road-wheel angle
/// (`angle = rack / arm`). The core has tie-rod length and rack ends but not the arm; 80 mm gives the packs'
/// rack travel at full lock (about 44 mm) a road-wheel lock of about 32 degrees, as rally cars have. Guess.
pub const STEERING_ARM: f32 = 0.08;

/// Clutch capacity as a multiple of the engine's peak torque. No pack states a clutch (the core has none);
/// a racing clutch holds about 1.5-2 times peak torque. Guess.
pub const CLUTCH_CAPACITY_FACTOR: f32 = 1.6;
/// The clutch pedal's bite-point curve, as pedal-released fractions (1 - pedal): no capacity until the
/// release passes `CLUTCH_BITE_START`, full capacity by `CLUTCH_BITE_END`, smoothstep between. Real clutch
/// torque-vs-position curves are strongly nonlinear with a distinct bite point the driver modulates through
/// (`kth-2014-clutch-slip-control`, via `notes/vehicle-dynamics-driveline.md` "Clutch"); the core has no
/// clutch figures, so both ends are guesses. The window leaves the last 15% of pedal travel as the
/// fully-engaged region a released pedal rests in.
pub const CLUTCH_BITE_START: f32 = 0.55;
pub const CLUTCH_BITE_END: f32 = 0.85;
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
/// Shift times, s, where the core gives none (the packs give all three).
pub const SHIFT_LATENCY: f32 = 0.05;
pub const GEAR_DISENGAGE: f32 = 0.08;
pub const GEAR_ENGAGE: f32 = 0.12;
/// Where the core states no wheel spin inertia (`tyres[a].spin_inertia`): the wheels' rotating parts
/// (tyre, rim, disc, hub) as an equivalent translating mass of this share of the car's mass, a quarter
/// per wheel, so each wheel's inertia is `share / 4 · m · R²`. The share is the EU light-duty type
/// approval's default rotating mass for a coast-down with the gearbox in neutral, 3 %
/// (`mdpi-2021-coastdown-heavy-duty-vehicles` eq. 5, citing the LDV procedure; references in
/// `notes/vehicle-dynamics-driveline.md`): about 0.9 kg·m² a wheel on a 1200 kg car at R 0.31 m, where the
/// whole unsprung mass near the tread (the old default) gave 1.5-2.5. Guess (a road-car figure).
pub const WHEEL_ROTATING_MASS_SHARE: f32 = 0.03;
/// Tread width, m, where a car's core states no tyre width (the fitted wheel's tread; a rally tyre's
/// 180-205 mm). Guess.
pub const TYRE_WIDTH: f32 = 0.20;
/// Viscous diff coefficient per unit of (power lock x peak engine torque), s: the coupling torque is
/// `lock_power x peak_torque x this x (speed difference)`, N·m·s/rad of speed difference. The core has no
/// viscous coefficient (a pack states only the lock fraction; NGP scales its viscous lock by the engine's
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
