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
/// neither the setup's spring lengths nor the derived init motion ratio): the stop positions are the
/// median of the 42 RSF packs, the free length puts the spring just free at the init travel, the helper
/// spring is absent, and the motion ratio is 1. These are never used for a car whose core gives the
/// values (every NGP import does).
pub const FALLBACK_BUMP_STOP_POS: f32 = 0.14;
pub const FALLBACK_DROOP_STOP_POS: f32 = 0.32;
/// Bump-stop rate, N/m along the strut, where neither the axle setup nor the corner's rubber gives one.
pub const FALLBACK_BUMP_STOP_RATE: f32 = 80_000.0;
/// Motion ratio at init where the core gives no derived view (see [`FALLBACK_BUMP_STOP_POS`]).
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
/// Clutch damping, N·m per rad/s of slip: full capacity at about 25 rad/s (240 rpm) of slip. Guess.
pub const CLUTCH_SLIP_RAD_S: f32 = 25.0;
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
/// Wheel spin inertia as a share of `m·R²` (tyre and rim toward a hoop, disc inside it). Guess (the core
/// has no tyre inertia).
pub const WHEEL_INERTIA_SHARE: f32 = 0.55;
/// Rolling resistance coefficient (the brush has none at zero slip). A rally tyre on tarmac: 0.012-0.018.
/// Guess.
pub const ROLLING_RESISTANCE: f32 = 0.015;
/// Viscous diff coefficient per unit of (power lock x peak engine torque), s: the coupling torque is
/// `lock_power x peak_torque x this x (speed difference)`, N·m·s/rad of speed difference. The core has no
/// viscous coefficient (a pack states only the lock fraction; NGP scales its viscous lock by the engine's
/// peak torque). Guess, tuned only as one global figure against the viscous-centre cars' launches.
pub const VISCOUS_TIME_S: f32 = 3.0;
/// The brush's one parameter set (slice 1; decision 2 derives these from NGP's compound tables in slice 2):
/// a nominal load, slip stiffnesses of a racing radial at that load, friction levels of dry tarmac, and the
/// tyre-side conditions the model normalises to.
pub const BRUSH_FZ0: f64 = 4_000.0;
pub const BRUSH_CY0: f64 = 85_000.0;
/// Contact half-length at the nominal load, m: a 200 mm-wide tyre at 4 kN patches about 140 mm long. Guess.
pub const BRUSH_HALF_LENGTH: f64 = 0.07;
pub const BRUSH_MU_STATIC: f64 = 1.15;
pub const BRUSH_MU_KINETIC: f64 = 0.95;
/// Lateral carcass stiffness, N/m, for the brush's relaxation length. Published passenger values are
/// 160-200 kN/m (`rerbr-tyre-model` notes the sources). Guess for a rally tyre.
pub const CARCASS_Y: f64 = 180_000.0;
/// The plane's friction levels (the test-support world; dry tarmac, matching the brush set's levels so the
/// surface ratios are 1).
pub const PLANE_FRICTION_STATIC: f32 = 1.15;
pub const PLANE_FRICTION_KINETIC: f32 = 0.95;
/// The plane's material tag and class: tarmac.
pub const PLANE_TAG: u32 = 2;
