//! What the car spec's core does not give this physics, in one place, each number with what it rests on. A car that needs
//! another value gets a field in the core, never a row here.

use rbr_car_spec::car::GearboxKind;

/// Gravity, m/s² (the standard value, by definition).
pub const GRAVITY: f32 = 9.80665;

/// Fallbacks for a car whose core states no strut terms at all (an AC or synthetic car, which carries
/// neither the setup's spring lengths nor the derived init motion ratio): the stop lengths are the median
/// stop positions of the 42 RSF packs taken as lengths from the foot (such a car has no platform height
/// either, and only their separations from the rest length enter, so the ride is the old fallback's), the
/// free length puts the spring just free at the rest length, the helper spring is absent, and the motion
/// ratio is 1. These are never used for a car whose core gives the values (every NGP import does).
pub const FALLBACK_BUMP_STOP_LENGTH: f32 = 0.14;
pub const FALLBACK_DROOP_STOP_LENGTH: f32 = 0.32;
/// The handbrake's rear-axle torque over the rear service brakes' at a full pedal on the car's own balance (not a
/// setup's: the lever has its own cylinder), where the core states none. A guess: 8 installed NGP packs run 2.2 to 3.8,
/// median 3.0; a rally lever (7:1, 17.8 mm cylinder, `apracing-2026-product-catalogue`) pulled at 200-400 N comes to
/// about 1 to 3.3 on the pedal's own rear calipers, which the DS3 R3T's works (`citroen-racing-2011-ds3-r3t-manual`).
/// At 1 the rears sit at the tyre's grip and never lock.
pub const HANDBRAKE_OVER_REAR_SERVICE: f32 = 3.0;

/// A live axle's springs' spacing over its track where the core states none: leaf springs under the axle tubes or coils
/// beside them stand inside the wheels. A guess, over the three held: our Escort's 0.62 and Volvo's 0.69, both partly
/// estimated, and a simulated big saloon's 0.71 (`deleys-parada-1986-rollover-vol2`, table 37).
pub const SPRING_BASE: f32 = 0.75;

/// Bump-stop rate, N/m along the strut, where the corner gives none. A guess: a simulated rallycross car's equivalent
/// stop is 250 kN/m (`kth-2015-rallycross-jump-simulation`, table 11); a VW Rabbit's in a simulation start at 26-53 and
/// stiffen (`deleys-parada-1986-rollover-vol2`, table 32). Many rally stops are hydraulic and mostly damp, an i20 R5's
/// over its last 24 to 27 mm (`scribd-i20-r5-tb007-damper-ride-height`). No force curve of one is held, so a car that
/// states no damping for its stop has none.
pub const FALLBACK_BUMP_STOP_RATE: f32 = 80_000.0;
/// Motion ratio at init where the core gives no derived view, the element taken at the wheel: a setting (see
/// [`FALLBACK_BUMP_STOP_LENGTH`]).
pub const FALLBACK_MOTION_RATIO: f32 = 1.0;
/// Fallbacks at the wheel for a corner whose core gives no spring or damper, and for an axle whose core gives no
/// anti-roll bar. They are stated at the wheel; the build turns them into the element's rates through the
/// corner's motion ratio at init (`element = wheel × MR²`, MR = J_z, the wheel's rise per metre of element
/// travel), as the core's own rates are along the element. Every NGP pack states all of them; an AC or
/// synthetic car is what reaches these.
///
/// Spring rate, N/m at the wheel, by the variant's surface: gravel 30 kN/m (modern Rally2/Rally4 gravel springs
/// 16-38 kN/m at the wheel: `peugeot-sport-2021-208-rally4-user-guide`, `globalmotorsport-peugeot-citroen-rally-springs`,
/// `peugeotsport-store-208-t16-r5-springs`, `spareracingparts-clio-rally4-rally5-springs`), tarmac 55 kN/m (tarmac
/// sets 1.7-2.3 × gravel in the same catalogues, `tein-gr-n-rally-spring-lineup`, `pamsport-peugeot-sport-76-rally-springs`).
pub const SPRING_RATE: f32 = 30_000.0;
pub const SPRING_RATE_TARMAC: f32 = 55_000.0;
/// Damping, N·s/m at the wheel, one rate each way. A guess from low-speed secants: an Öhlins TPX strut of a Mini WRC
/// gives about 4.5/6.7 kN·s/m bump/rebound at 0.094 m/s (`kth-2011-wrc-damper-model-ohlins-tpx`). Rally dampers soften
/// with speed: an i20 R5's bump goes from about 6 at 0.2 m/s to 3.7 at 0.8 (`feup-2020-citroen-c3-r5-dynamics`), and
/// Bilstein rates rally dampers near 2.3/5.3 at 0.52. ζ about 0.8/1.1 at 30 kN/m and 280 kg sprung a corner.
pub const BUMP_DAMPING: f32 = 4_500.0;
pub const REBOUND_DAMPING: f32 = 6_500.0;
/// Roll stiffness of an axle's anti-roll bar, N·m/rad, by the variant's surface, where the core states no bar:
/// the build takes `K_φ / t²` (t the axle's track) as the bar's rate at the wheel pair, about 7.5 kN/m on gravel
/// and 18 kN/m on tarmac at t 1.5 m. A guess inside the Peugeot 208 Rally4's front bars, 8 200-47 000 N·m/rad over
/// three bars and two positions, and its rear beam's 30 600 alone (`peugeot-sport-2021-208-rally4-user-guide`); both
/// axles alike when the layout is unknown. An i20 R5's base setups fit no front bar on gravel or dry tarmac.
pub const ANTI_ROLL_STIFFNESS_GRAVEL: f32 = 17_000.0;
pub const ANTI_ROLL_STIFFNESS_TARMAC: f32 = 40_000.0;
/// Unsprung mass per corner, kg, where the core gives none: a gravel rally corner's parts, wheel 9 + tyre 13.5 +
/// disc ~5 + caliper 2.5 + upright, hub and links 12-15, about 42-48 kg (`oz-racing-2026-rally-motorsport-wheels`,
/// `hoosier-2023-gravel-rally-tyre-sizing`, `apracing-2019-brake-calipers`); road MacPherson fronts measure about
/// 40 kg (`beissbarth-1999-in-situ-shock-absorber-test-patent`). No weighed rally upright found: medium.
pub const UNSPRUNG_MASS: f32 = 45.0;
/// The least a hub weighs, kg: a corner's tyre, wheel and brake alone are over 20 kg, and a hub under about 10 kg is
/// too light for the substeps against its damper and tyre (NaN at 5 kg on the Golf's rates). The solver's setting, a
/// guard on a spec's figure.
pub const MIN_UNSPRUNG_MASS: f32 = 15.0;
/// The tyre's vertical damping as a fraction of critical against the hub's mass at the tyre's secant stiffness
/// (`c = 2 ζ sqrt(k_t m_u)`): 0.05, so about 190 N s/m on a Golf corner. It keeps the hub's contact from ringing on a
/// step. A guess: a road tyre standing on a four-post rig was set at 0.053 (400 N s/m, `reul-2011-diss`, table 9.4),
/// rolling tyres settle at 0.01-0.02 (`gent-walter-2006`, ch. 9).
pub const TYRE_DAMPING_RATIO: f32 = 0.05;

/// Steering-arm length, m, of the straight table (no linkage in the core): it turns rack travel into a road-wheel
/// angle (`angle = rack / arm`). Where the core states `steering.road_wheel_lock_rad` the arm is the rack's travel
/// at full lock over that lock instead (`build`); this constant only where it does not. A guess, not a real arm's
/// length: it turns the packs' short rack (about 44 mm at full lock) into a lock of 31.5 degrees, as a Lancer Evo V
/// has (28-33, `mitsubishi-1998-lancer-evo-iv-v-technical-information`), whose 68 mm of rack makes its arm 0.126.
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
/// bearing position a third-order polynomial set by the cushion (`linkoping-2014-dry-clutch-modeling`). Read off that
/// diagram the window may start at 45-55 % and end at 85-95 % (pedal % taken as bearing %, free play left out); this one
/// leaves the last 15 % of pedal travel as the fully-engaged region a released pedal rests in. Shape medium, ends low.
pub const CLUTCH_BITE_START: f32 = 0.55;
pub const CLUTCH_BITE_END: f32 = 0.85;
/// What a broken driveshaft leaves turning in the differential, kg m²: the side gear, the inner joint (about 1.5 kg at
/// 35 mm) and a piece of the shaft. A guess, under a road car's whole axle shaft at 0.005-0.007
/// (`nhtsa-docket-2016-awd-component-analysis`): anything this light against a wheel's 1.5 does the same to the car.
pub const STUB_INERTIA: f32 = 0.002;
/// The engine dies when the clutch drags it under this share of its idle speed, so a clutch dumped on held or heavy
/// wheels kills it before it reaches a standstill. A guess, and a high one: World Rally engines, idling at 1900-2500
/// rpm, came back from nearly all of some 80 dips to 300-900 rpm and died from about 350 down (WRC telemetry, 10 Hz),
/// where this gives 360-720 rpm on idles of 900-1800.
pub const STALL_SPEED_FRACTION: f32 = 0.4;
/// The wheels turning a dead engine over this share of its idle speed start it (a push start): over the 290-400 rpm
/// World Rally engines catch at on the starter (`wrc-2022-rally1-telemetry`), and over [`STALL_SPEED_FRACTION`] so it
/// does not die again at once. NGP's engine gives its torque again over the same half of idle (its
/// `wrapper_stall_speed`). A guess.
pub const PUSH_START_FRACTION: f32 = 0.5;
/// The starter turns a dead engine over, on the player's ignition, until it reaches this speed, rad/s, and the
/// engine's own idle control takes it from there. 250 rpm: the starter turns a warm engine at 200-300 r/min in
/// Subaru's compression test (`subaru-2002-impreza-sti-service-manual-supplement`), at 250-300 in Volvo's
/// (`volvo-1986-tp30176-11-specifications-240`); World Rally cars' reach 300-360 (`wrc-2022-rally1-telemetry`).
pub const CRANKING_SPEED: f32 = 250.0 * std::f32::consts::TAU / 60.0;
/// The starter's torque over the breakaway torque, as a share of the engine's peak: it has to beat the friction drag
/// at cranking speed. A guess, and a high one for a turbo engine: a road car's 1.1-1.4 kW starter has the power for
/// 40-70 N m at the crank at 150-250 rpm (`volvo-1986-tp30176-11-specifications-240`), 0.10-0.17 of a Rally2 engine's
/// 420 N m. Rally1 engines take 0.2-0.4 s to reach cranking speed (`wrc-2022-rally1-telemetry`), ours under 0.1 s.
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
/// Downshift blip gain, throttle per rad/s of speed error to the target gear's gearbox speed: the blip
/// throttle is this times (target - engine speed), clamped. Sized so the loop is stable at the 7 ms step
/// (the engine's full-throttle acceleration per unit throttle, about 2.2e3 rad/s² on a typical rally
/// engine, times this gain times 7 ms is about 0.12). A guess: drivers' blips, the opening over the speed gained, are
/// 0.002-0.003 in a Ferrari 250 LM (`revs-hd122pw0365`), 0.008-0.012 in a Corvette Grand Sport (`revs-tt103jr6546`)
/// and 0.011-0.012 in a GT86 (`libxrk-toyota-86-fuji-2025`).
pub const SHIFT_BLIP_GAIN: f32 = 0.008;
/// Fallbacks for an engine whose core lacks the figures (an AC or synthetic car and our own cars; every NGP import gives
/// them). Closed-throttle braking at the rev limit as a share of peak torque: the packs run 0.20-0.30. Three naturally
/// aspirated engines with the fuel cut (Mazda 2.0 and 2.5, Toyota 2.5, EPA's NCAT test data packages) brake with 0.18-0.21
/// at 4500-5800 rpm, which Sandoval's friction carries to 0.22-0.23 at their limits and the growth of their own last points
/// to 0.26-0.27. That friction follows the torque is the packs' form, not a measurement: on our cars it comes to 0.92-1.26
/// of Sandoval's. Then the share of torque kept during a shift cut and the throttle's inlet area, m² (the packs run
/// 0.0011-0.0022).
pub const FALLBACK_BRAKE_COEFFICIENT: f32 = 0.25;
pub const FALLBACK_TORQUE_CUT: f32 = 0.5;
pub const FALLBACK_INLET_AREA: f32 = 0.0018;
/// Shift times, s, where the core gives none and states no gearbox kind (the packs give all three). A guess, 0.25 s in
/// all: between a paddle box's 40-110 ms (40-80, `hpacademy-314-paddle-shift-motec-m1`; 69 up and 111 down measured,
/// `tudelft-2015-paddle-shift-gearbox`) and an H-pattern by hand, 0.40-0.50 s in the median ([`shift_phases`]). The split
/// into three is ours.
pub const SHIFT_LATENCY: f32 = 0.05;
pub const GEAR_DISENGAGE: f32 = 0.08;
pub const GEAR_ENGAGE: f32 = 0.12;

/// The shift's phase times `[latency, gear out, engage]`, s, by the core's `driveline.gearbox_kind`, up or down, where
/// the core states no phase time (no maker splits a shift into its phases, so the splits are guesses on whole-shift
/// times): a paddle actuator about 50 ms up (Geartronics bench up < 50 ms, down < 80 ms,
/// `geartronics-paddleshift-quick-setup`; MoTeC 40-80 ms, `hpacademy-314-paddle-shift-motec-m1`), 1.5 × down; a
/// sequential lever 0.12 s either way (the drum's 70-80 ms, `stockhammer-2026-motorcycle-shift-drum-actuation`, plus
/// the hand); an H-pattern 0.40 s (throttle off to on in three cars' track logs: 0.40-0.50 s in the median, 0.27-0.39 s
/// in the quicker quarter; `revs-hd122pw0365`, `revs-tt103jr6546`, `libxrk-toyota-86-fuji-2025`). No kind:
/// [`SHIFT_LATENCY`], [`GEAR_DISENGAGE`], [`GEAR_ENGAGE`] both ways. Paddle and H-pattern medium, the lever low.
pub fn shift_phases(kind: Option<GearboxKind>, down: bool) -> [f32; 3] {
    match kind {
        None => [SHIFT_LATENCY, GEAR_DISENGAGE, GEAR_ENGAGE],
        Some(GearboxKind::SequentialPaddle) if down => [0.015, 0.0225, 0.0375],
        Some(GearboxKind::SequentialPaddle) => [0.01, 0.015, 0.025],
        Some(GearboxKind::SequentialManual) => [0.03, 0.04, 0.05],
        Some(GearboxKind::HPattern) => [0.05, 0.20, 0.15],
    }
}
/// A gear the lever selects is the driver's own shift, without the phases above, while the clutch carries less than
/// this share of its capacity, or, coming out, at this throttle or less (`rbr_input::shifter`'s lift). Settings of
/// ours: they tell a driver who declutches or lifts from one who does not.
pub const HAND_SHIFT_CLUTCH: f32 = 0.5;
pub const HAND_SHIFT_THROTTLE: f32 = 0.2;
/// Where the core states no wheel spin inertia (`tyres[a].spin_inertia`): `WHEEL_FORM_FACTOR × m × R² +
/// WHEEL_HUB_INERTIA`, with the tyre and rim mass `m` estimated from the fitted wheel's unloaded radius R as
/// `WHEEL_ASSEMBLY_MASS × (R / WHEEL_ASSEMBLY_RADIUS)²`. The form factor is a measured 205/60R15 assembly's, 1.048
/// kg·m² at 17.7 kg and R 0.3135 m (`zegelaar-1998-tyre-dynamic-response`; TNO's two wheel sets 0.55-0.65,
/// `tno-2016-wltp-correction-algorithms`). The mass is a rally wheel's from catalogues: OZ gravel 15" and tarmac
/// 17-18" rims 8.6-9.9 kg (`oz-racing-2026-rally-motorsport-wheels`), gravel tyres 12.7-13.6 kg and a 235/40R18
/// tarmac tyre 12-14 kg (`hoosier-2023-gravel-rally-tyre-sizing`, `rallystore-pirelli-ra-235-40r18`): 22.3 kg on
/// both sizes, whose outer radius is about 0.322 m. The disc, hub and driveshaft end add 0.1 kg·m² (an estimate).
/// A rally wheel at R 0.322 m: 1.49 kg·m² (NGP's coast implies about 1.3).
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

/// What turns without a torque through it drags in its oil, bearings and seals, N m at rest and per rad/s. It is part of
/// the loss above, which is the whole loss at the engine's most torque (`Step::solve`): so for a loss read from power at the
/// wheels, and up to 0.5 % too little for the defaults, whose benches had no wheel bearings or pads.
///
/// A gearbox in gear, at its input: what a five-speed's loss at 54 and 108 N m comes to at none, 1.6-1.8 N m at 3500 rpm
/// and 80-100 °C, its rise with speed read off fig. 9 (`yan-2019-manual-transmission-efficiency-torque`). With a final
/// drive it gives 1.8 N m where a transaxle for 320 N m is calculated at 1.7
/// (`michaelis-hoehn-2011-gearbox-power-loss-factors`, fig. 24). That it does not grow with the torque a box is made for
/// is an assumption on those two.
pub const GEARBOX_DRAG: [f32; 2] = [0.8, 0.0026];
/// A final drive with its differential, at the wheels' speed: a car's hypoid axle running down in warm oil, 1.5, 2.9, 4.4
/// and 6.7 N m at 100, 500, 1000 and 2000 rpm (`kakavas-2016-hypoid-axle-efficiency`, fig. 12, 22 cSt; 1.2-1.4 times as
/// much at 48). A front-drive car's driven axle takes 4.8 over a free one out of gear
/// (`tno-2016-wltp-correction-algorithms`, 6.2).
pub const FINAL_DRIVE_DRAG: [f32; 2] = [1.4, 0.026];
/// A wheel's bearings, seals and rubbing brake pads, N m: a guess, the middle of 0.7, an estimate of a free wheel
/// (`tno-2016-wltp-correction-algorithms`, 6.2), and 2.8, a typical value (`michelin-2003-tyre-rolling-resistance`, 50 N a
/// car with the differential, at any speed). EPA's front-drive cars leave room for 1.1 to 1.7, its others and the
/// replayed GT86 for more. No reading of a rally car's pads was found.
pub const WHEEL_DRAG: f32 = 1.7;

/// Drag area of the downforce devices per square metre of lift area squared, 1/m²: the form of induced drag, `Cd·A_dev =
/// WING_DRAG × (Cl·A)²`, added to the body's drag area for a source whose drag is the body's alone (an NGP file's). Fitted
/// on real cars: the 2017-21 World Rally Cars at full throttle on straights (webappsdata.wrc.com, 244 tarmac drives) have a drag
/// area of 1.74 m² against their files' 0.81 m² with 3.54 m² of lift area, (1.74 - 0.808) / 3.54²; the same rule on the
/// 2006 files gives 0.82 and 1.08 m² against the 2004 20 % WRC model's 0.85 (Dominy & Richardson, SAE 2004-01-3508).
/// Eight tarmac rallies read alone, with the air at their heights, give 1.63-1.84 m², median 1.71, for which this would be
/// 0.066-0.082, median 0.072 (`harness/rally_wot.py fit`). The lift area is the file's downforce at its reference speed over
/// `0.5 ρ v²`, at this physics' air.
pub const WING_DRAG: f32 = 0.074;
/// The share of an NGP file's downforce the real cars have, both axles, the balance kept, inferred from telemetry:
/// their hard straight braking gains with the dynamic pressure as 1.3-1.5 m² of lift area would give (nine tarmac
/// rallies of webappsdata.wrc.com, the 1.74 m² drag taken off) where the game's i20 Coupe WRC reads 2.4-3.1 m² with
/// the file's 3.54.
/// Weak: the rallies read from 0.9 to 3.1 (`harness/rally_wot.py`), all of one class of car, and their corners show no
/// gain, the fastest tenth level in g from 40 to 170 km/h on seven tarmac rallies. Applied only to a downforce an NGP
/// file states; the devices' drag stays on the file's figure.
pub const NGP_DOWNFORCE_LEVEL: f32 = 0.5;
/// The loss from engine to road of a four-wheel-drive car, as a share of the engine's torque, where the source is an
/// NGP file: the real 2017-21 World Rally Cars put 218-231 kW on the road (webappsdata.wrc.com, eight tarmac rallies,
/// 6500-7500 rpm) of their sheets' 380 PS (280 kW), 17-22 % less, the low end by the owner's decision, where the files'
/// `DriveTrainLoss_NGP` is 12 %. Part of it is the thin air they were driven in: in sea level's it is 231-241 kW, 14-17 %
/// less, median 14.5 (`harness/rally_wot.py fit`). Most of our stages stand near sea level ([`crate::air`]), where this gives
/// the power those rallies had. The efficiency is the file's or this, the lower; two-wheel-drive files keep theirs (8-10 %,
/// no telemetry of one).
pub const AWD_LOSS: f32 = 0.17;

/// Tread width, m, where a car's core states no tyre width. A guess: rally tyres have 0.14-0.185 m of tread on gravel
/// and 0.15-0.21 on tarmac (`dmack-2012-competition-range`); a 205/65 R15 has 0.181 in a 0.204 section.
pub const TYRE_WIDTH: f32 = 0.20;
/// How a viscous coupling's torque rises with the speed difference, `T ~ dw^this`, where the core rates it
/// (`viscous_torque`): the silicone thins as it shears. A BMW 325iX centre coupling on a lathe from 30 to 220 rpm: 0.35
/// after 2.5 s to 0.6 fresh (`r3vlimited-2020-bmw-325ix-viscous-coupler-bench`).
pub const VISCOUS_EXPONENT: f64 = 0.5;
/// The speed difference couplings are rated at, 100 rpm, rad/s, by definition.
pub const VISCOUS_RATED_SPEED: f64 = 100.0 * std::f64::consts::TAU / 60.0;
/// Viscous diff coefficient per unit of (power lock x peak engine torque), s: the coupling torque is
/// `lock_power x peak_torque x this x (speed difference)`, N·m·s/rad of speed difference. For a core
/// without `viscous_torque` (a pack states only the lock fraction; NGP scales its viscous lock by the engine's
/// peak torque). A guess, tuned as one global figure against the viscous-centre cars' launches; a BMW 325iX coupling on
/// a bench, turned to the wheels, asks for about 1.5-5 (`r3vlimited-2020-bmw-325ix-viscous-coupler-bench`).
pub const VISCOUS_TIME_S: f32 = 3.0;
/// The body's collision box (contract item 5; the core states no collision shape, NGP's boxes stay in `ngp.*`),
/// built from the wheels at init: the box runs this far past the tyres' fore and aft edges, m. Eight rally hatchbacks'
/// homologated overhangs (field 209) less a 0.31 m tyre average 0.40, from 0.32 to 0.50, a Peugeot 306's 0.42
/// (`fia-homologation-a5576-peugeot-306-s16`); saloons have 0.60-0.76. The box's length also sets the side drag.
pub const BODY_OVERHANG: f32 = 0.40;
/// The box's floor over the tyres' contact level at init, m: the bumpers' lower edge of a rally car on its springs
/// (one box has one floor; at the 0.14 m sill height its ends grazed the road at every change of slope on RSF
/// 504). A guess: a small road car's bumper starts at 0.216 (`tti-2011-mash-3-10-w-beam-guardrail`), and the models of
/// three installed cars have their lowest point at 0.23-0.26.
pub const BODY_CLEARANCE: f32 = 0.25;
/// The box's roof over the tyres' contact level at init, m: rally cars stand 1.32 to 1.48 high, a Polo R WRC 1.356
/// (`volkswagen-2012-polo-r-wrc-press-kit`), a Golf II 1.405 (`tech-racingcars-golf`), a Clio R3 1.48, a 911 1.32.
pub const BODY_HEIGHT: f32 = 1.40;
/// The side drag coefficient over the side (profile) area: a bluff body broadside to the flow. Square-edged
/// rectangular prisms and plates in cross flow sit at 1.05-1.3 (Hoerner, Fluid-Dynamic Drag, ch. 3, from memory:
/// grade D, not in the library); a car's side is rounder, so 1.1 near the low end.
pub const SIDE_CD: f32 = 1.1;
/// The share of the body box's side (length x height) a car's profile fills: a hatchback's silhouette (roof and
/// glass tapering, the wheels and sills under the box's floor taken in) against its bounding rectangle, 0.7-0.8.
/// Inferred from a profile's shape.
pub const SIDE_FILL: f32 = 0.75;

#[cfg(test)]
mod tests {
    use super::wheel_spin_inertia;

    #[test]
    fn the_default_wheel_inertia_is_a_rally_wheel_s() {
        // A rally wheel at R 0.322 m: 0.6 x 22.3 kg x 0.322^2 + 0.1 = 1.49 kg m^2.
        assert!((wheel_spin_inertia(0.322) - 1.487).abs() < 0.005, "{}", wheel_spin_inertia(0.322));
        // Smaller wheels are lighter and closer in: R 0.30 m about 1.15.
        assert!((wheel_spin_inertia(0.30) - 1.15).abs() < 0.01, "{}", wheel_spin_inertia(0.30));
    }
}
