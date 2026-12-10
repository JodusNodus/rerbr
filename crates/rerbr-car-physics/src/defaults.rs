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

/// Where the spring reaches its free length, m of travel from the `at_init` hub (positive: above it).
/// The core has no spring free length or preload (they sit in `ngp.*`). The rates as given predict a static
/// deflection of about 70 mm for a typical corner, and the loaded struts sit 80-130 mm above their init hub
/// (`notes/car-model.md` step 2), so the free length sits about 20 mm above the init hub: at init the spring
/// is fully uncompressed (held by the droop stop), loaded it works from there. Guess.
pub const SPRING_FREE_TRAVEL: f32 = 0.02;
/// Droop limit, m below the `at_init` hub: how far a wheel can fall. Guess (the core has no travel limits).
pub const TRAVEL_DROOP: f32 = -0.06;
/// Bump limit, m above the `at_init` hub. Guess.
pub const TRAVEL_BUMP: f32 = 0.25;
/// Where the bump stop engages, m above the `at_init` hub: loaded travel is roughly 0.08-0.10 m, leaving
/// typical bump travel. Guess (the core has no bump-stop positions).
pub const BUMP_STOP_ENGAGE: f32 = 0.17;
/// Bump-stop rate, N/m, where the axle gives none (the core usually does).
pub const BUMP_STOP_RATE: f32 = 80_000.0;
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
/// Closed-throttle engine braking friction as a share of peak torque at the rev limit (the core has no
/// `BrakeCoefficient`); a fifth of the tarmac packs' engines brake near that. Guess.
pub const ENGINE_BRAKING_AT_LIMIT: f32 = 0.18;
/// The same at idle, as a share of peak torque. Guess.
pub const ENGINE_BRAKING_AT_IDLE: f32 = 0.04;
/// The idle governor's gain, N·m per rad/s below idle, and its most torque. Guesses (no core field).
pub const IDLE_GAIN: f32 = 2.0;
pub const IDLE_MAX_TORQUE_FRACTION: f32 = 0.35;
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
