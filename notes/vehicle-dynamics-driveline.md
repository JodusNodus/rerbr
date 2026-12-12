# Vehicle dynamics references: driveline, brakes, aero (research; sources in `~/rerbr-dev/references/vehicle/sources`)

Reference library for `rerbr-car-physics`'s driveline, brakes and aero. Each line cites its source by
library slug. New sources are in `vehicle/sources/` (this topic's worker); `tyre-night/sources/` slugs are
the earlier tyre/engine library, cited where it already covers a topic. Nothing from either library is in git.
Spec state is the core-fields table in [physical-car.md](physical-car.md) "Spec fields per subsystem":
Driveline core has layout, ratios, final drive, efficiency, gearbox inertia, rear split, diffs by kind
(preload, scale torque, lock power/coast, throttle/brake/speed maps), shift times; missing clutch capacity
and inertia, wheel/shaft inertia, drop gear, shaft compliance. Brakes core has pad friction, effective
radius, piston area, max pressures; missing handbrake, disc temperature. Aero core has drag coefficient,
frontal area, downforce front/rear at a reference speed; missing positions, ride-height and yaw dependence.

## Already in the tyre library (grep of its `source.md` files: clutch 18, differential 47, viscous 26,
gearbox 13, brake 85, drag coefficient 5, downforce 5 files; most hits are incidental)

- `croft-white-2006-cranfield` (WRC test-car thesis): electro-hydraulic diffs (3 plates, 5-200 bar,
  plate radii 25/30 mm, mu 0.05), brake max 5500 Nm total 65/35 front/rear, aero Cx 0.3, Cz -0.005,
  frontal area 1.88 m2, downforce 70/30 front/rear (App. C). The one existing source with rally-car
  hardware numbers for all three topics.
- `dominy-richardson-2004` (SAE 2004-01-3508): generic WRC car aero vs yaw at 8/11/14 mm clearance,
  moving ground. Front downforce falls with yaw (lost entirely at 15 deg at the highest clearance),
  rear lift changes little, drag rises; effect on a 2 km stage about 0.3-0.4 s.
- `fia-254-2019`, `fia-255-2019`, `fia-260-2021`, `fia-261-2023`: Group N / Group A / Rally3-5 / Rally2
  regulations (what hardware is allowed, per era; clutch and diff freedoms quoted below).
- `pacejka-book`: converted chapters are tyre chapters; driveline appears only as references
  (Zegelaar/Pacejka on tyre response to brake torque). `wong-theory-ground-vehicles`: only tyre/terrain
  pages converted, its driveline/brake/aero chapters are not in the library. `cossalter-motorcycle-dynamics`:
  transmission inertia reflected through ratios (engine + primary + output inertias).
- The many "viscous" hits in the tyre library are hydroplaning/viscoelasticity, not viscous couplings.

## 1. Clutch

Model options, simplest to fullest. Let s = engine speed - gearbox input speed (rad/s), F = clamp load (N),
mu(s) the friction coefficient, r_i, r_o the lining radii, z the number of friction faces (2 for one disc).

- Capacity (all models): T_cap = z * mu * F * r_mean, with r_mean = (2/3)(r_o^3 - r_i^3)/(r_o^2 - r_i^2)
  for uniform pressure, or (r_i + r_o)/2 for uniform wear. Example road clutch: r_i 0.0925 m,
  r_o 0.135 m, z 2 (`mdpi-2019-dry-clutch-thermal-dynamic`, App. tables). Parameters: clamp load,
  radii, faces, mu. Core has none of them; capacity enters our car as one figure (below).
- mu as a function of slip speed, temperature and pressure: measured dry-lining fits are linear in slip
  speed over the engagement range, e.g. new lining mu = 0.48 - 0.021*v (v in m/s) at 20 C, falling to
  about 0.32 mu for worn lining (`mdpi-2019-dry-clutch-thermal-dynamic` Table 1). The negative slope is
  the judder driver (next bullet). Wet clutches: mu roughly 0.08-0.12 and strongly oil/additive
  dependent (`ltu-2015-wet-clutch-shudder`).
- Engagement/judder (Karnopp stick-slip): inside a small slip band |s| < d (the zero-velocity interval),
  the clutch is stuck: it transmits whatever torque the two sides demand, up to T_cap. Outside, it slips
  at mu(s)*F*r_mean. The band avoids zero-crossing stiffness at a fixed step
  (`tue-2002-friction-controlled-systems` ch. on friction models; `mdpi-2025-stick-slip-numerics` on
  choosing the band and step). Judder is the self-excited limit cycle when d(mu)/ds < 0 with low
  driveline damping: bench threshold dmu/dv < -0.005 s/m gives judder, above it the signal is suppressed
  (`cjme-2023-clutch-judder`); full-vehicle models agree the negative slope, not clamp load or inertia,
  is the main term (`springer-2021-dry-clutch-tribodynamics`, `mdpi-2019-dry-clutch-thermal-dynamic`).
  For our step (about 1.4 ms at 720 Hz substeps, 7 ms outer) a Karnopp band of a few rad/s at the crank
  is numerically free; judder itself (10-20 Hz driveline oscillation through compliant shafts) needs the
  shaft compliance of section 2 and is not worth modelling before the launch works.
- Launch/shift control (what a driver or slip controller does): hold a target slip speed by modulating
  pedal position through the strongly nonlinear torque-vs-position curve; feedforward inverts that curve,
  feedback trims slip (`kth-2014-clutch-slip-control`, truck launch with torque-pulse reduction).
  Our car-side equivalent: pedal position maps to clamp load (hence T_cap) through a bite-point curve,
  and gameplay's clutch help (decision 6 in physical-car.md) supplies the pedal from a slip target.
  The car must not pre-decide the slip (today's linear viscous clutch does, next section).
- Typical capacity vs engine torque: no retrieved source states a universal factor. Sanity bounds:
  rally rules require a cerametallic clutch of at least 183 mm diameter, at most 2 friction discs
  (`fia-260-2021` art. 602b, Rally2 cars); a racing clutch at 1.5-2x peak engine torque is workshop
  practice and is our current documented guess (`crates/rerbr-car-physics/src/defaults.rs`
  CLUTCH_CAPACITY_FACTOR 1.6). Organic road linings (mu about 0.3-0.48 above) with a 270 mm disc and
  a typical clamp load land near 1.2-1.5x. Treat the factor as a core field per layout class, not a
  constant of nature. Clutch/disc inertia: a road disc plus cover is of order 0.05-0.15 kg m2 at the
  crank (part of the core's engine inertia today); rally multi-plate units are lighter.

Our car today (`crates/rerbr-car-physics/src/driveline.rs`): clutch torque =
clamp(s * capacity / 25 rad/s, +-capacity), capacity = 1.6 * peak torque * engagement, engagement =
(1 - pedal) * shift factor, applied instantly. Two faults follow. At launch the slope saturates the
capacity at about 240 rpm of slip, so with the pedal up the clutch demands up to 1.6x peak torque
through a still-slow engine (torque there is near half its peak): the engine bogs instead of the
wheels spinning up, which is the measured +18-22 % 0-100 gap. Through a shift the engine model's
torque cut runs for the whole shift with the clutch open, so the unloaded engine flares to the
limiter and then bogs at engagement (physical-car.md slice-1 note). Both are clutch-model faults,
not engine or tyre faults.

## 2. Gearbox and shifting

- Dog-engagement sequential (rally): gears are selected by a shift drum sliding dog rings; no
  synchromesh speeds the shafts, so the engine must be unloaded (ignition/fuel cut) to unload the dogs
  and then speed-matched by the driver/ECU (`en-wikipedia-sequential-gearbox`,
  `tudelft-2015-paddle-shift-gearbox` ch. 2). Synchro boxes (road, WRC 2011+ paddle boxes keep a
  sequential drum but are dog boxes in the rally sense) add a friction synchronizer phase: the sleeve
  first friction-matches speeds (a double-integrator speed-sync problem), then engages the dogs
  (`chalmers-2020-gearbox-synchronizers`). In both, the shift sequence is: torque ramp-down/cut,
  sleeve to neutral, speed synchronization, sleeve to gear, torque ramp-up
  (`chalmers-2020-gearbox-synchronizers` phases 1-5; `tudelft-2015-paddle-shift-gearbox` 2.2.1).
- Torque cut forms: ignition retard to 5-10 deg BTDC (partial: retard some cylinders, a percentage
  setting), full ignition cut, or throttle closure. Duration ends when the target engine speed is
  reached, not after a fixed time (`tudelft-2015-paddle-shift-gearbox` 2.2.1.3). Downshift needs a
  throttle blip to raise engine speed (`tudelft-2015-paddle-shift-gearbox` 2.2.2). Flat shifting
  (cut with throttle held open) is the rally use; the cut fraction is a setup value (our core's
  `torque_cut` share of full torque is the same idea inverted).
- Shift times (total, paddle sequential on a Porsche 997 test car): upshift mean 68.5 ms, downshift
  mean 110.7 ms; this GCU classifies upshifts <60 ms excellent, downshifts take longer because road
  load resists accelerating the engine (`tudelft-2015-paddle-shift-gearbox` 5.7). Production
  single-clutch automatics of the same era: 80-250 ms minimum upshift (its Table 5); an H-pattern
  manual shift is 0.5-1 s. Dog-ring engagement itself is milliseconds once speeds match
  (`en-wikipedia-sequential-gearbox`, F1 figure 5 ms, an extreme). Our core's shift latency /
  disengage / engage times from the packs are the right parameters; defaults 0.05/0.08/0.12 s in
  `defaults.rs`. The latency is the delay before the actuator starts: the old gear still drives
  through it, so only disengage + engage are without drive (`driveline.rs`, user decision 2026-12-12).
- Re-engagement: with the clutch open during the shift (rally sequential shifts usually keep the
  clutch in; the cut alone unloads the box), re-engagement is a torque ramp, not a step, and if the
  clutch does close with a speed difference the inertias reconcile as one momentum-conserving
  impulse (`ac-physics-driveline.md` section 1, AC's model; the same algebra applies to ours).
- Driveline inertias: reflect every rotating mass to one shaft by ratio squared
  (`cossalter-motorcycle-dynamics` tyre-library; `ac-physics-driveline.md` section 1). Core has
  gearbox inertia [input, output] and engine inertia, and (spec v4) `tyres[a].spin_inertia` per wheel
  (AC's `ANGULAR_INERTIA`). NGP states none: its wheels are a fixed 1.0 kg m2 each (the drive state's
  tweak default, `engine_driveline/layout/construct.rs`, never overwritten) plus the reflected
  driveline. Where the core has none our default is the EU light-duty coast-down's rotating mass,
  3 % of the car's mass (`mdpi-2021-coastdown-heavy-duty-vehicles` eq. 5), a quarter per wheel:
  I = 0.0075 m R^2 (about 0.9 kg m2 on a 1200 kg car at R 0.31 m).
- Shaft compliance and backlash: half-shaft and propshaft torsional stiffnesses in a full clutch/driveline
  model run 1.5e4 to 2.5e5 Nm/rad with damping 1e2-6e2 Nm s/rad per element
  (`mdpi-2019-dry-clutch-thermal-dynamic` App. table). With wheel inertias of order 1 kg m2 the first
  torsional mode sits at roughly 10-30 Hz, period 30-100 ms, so at a 720 Hz step an explicit compliant
  shaft is stable and would only matter for judder, shift clunk and gear rattle. Backlash (a few
  degrees at the wheels) matters only for those NVH events and for torque reversal feel on lift-off.
  Recommendation: no compliant shaft in the clutch/shift round; add one element (engine-to-wheels
  through the gearbox, stiffness and a backlash gap) only if judder or shift shock is measured.
  What does matter at launch is the opposite: treat the engaged driveline as rigid (today's impulse
  couplings already do this for diffs), because a stiff spring at 7 ms is the unstable option.

## 3. Differentials

Notation: input (carrier) torque T_in, outputs 1 and 2, locking torque Delta = torque difference the
diff can sustain, so T_slow = T_in/2 + Delta/2... in the convention T1 = T_in/2 - Delta/2 (faster side),
T2 = T_in/2 + Delta/2. Torque bias ratio (TBR) = T_slow/T_fast at the limit.

- Open: Delta = 0. Torque splits 50:50, speeds free. Core: kind open. No parameters.
- Locked/spool: speeds equal; Delta is whatever traction demands. Core: kind locked (rigid impulse).
- Salisbury clutch-pack LSD (the rally default): Delta = preload + k * |T_in_diff|, where k comes from
  the ramp angle sigma: the wedging thrust on the clutch packs is proportional to T_in * cot(sigma), and
  Delta = (8 * mu * n_pairs * (R^3 - r^3)/(R^2 - r^2) / (3 * r_ramp)) * T_in * cot(sigma) + preload in
  `gadola-2018-passive-lsd` eqs. 20-21 (mu_S about 0.12, mu_D about 0.08 for wet packs). Power and coast
  ramps differ (their Fig. 3b example: 60 deg power, 30 deg coast, i.e. freer on coast); TBR on power
  then (1+k)/(1-k). k is ramp/lock fraction: ramp angles 30-60 deg give cot 0.58-1.73, and with typical
  plate geometry k lands at 0.3-0.7 power (TBR about 1.9-5.7) with preloads of order 20-150 Nm at the
  diff for rally axle units (the AC survey in `ac-physics-driveline.md` section 2 gives front/rear
  preloads 8-150 Nm, power 0.15-0.95 on rally mods; NGP floors in the same range). Core has exactly
  preload_torque + lock_power/lock_coast: our "torque-biasing" kind is this rule with the input torque
  replaced by half the carrier torque; making it a true clutch-pack rule needs only that the input
  torque be the diff's own input (centre: full shaft torque; axle: its share), which the current
  coupling already passes. Parameters: preload, power/coast fractions. Core: yes.
- Torsen/helical: gear friction makes Delta proportional to T_in with a fixed ratio TDR = T_slow/T_fast
  while slipping, and zero bias at zero input torque (no preload possible)
  (`liege-2011-differentials-4wd`: constant torque ratio, unlocks beyond it; `mit-2006-torsen-fsae`:
  bias set by thrust-washer friction). Model: the clutch-pack rule with preload 0 and k = (TDR-1)/(TDR+1).
  Core: same fields, preload 0. TDR numeric range was not found in the retrieved sources (gap).
- Viscous coupling: shear torque is linear in speed difference while the oil shears,
  T_v = C_v * d_omega, C_v proportional to n * rho_s * nu_s * (r2^4 - r1^4) / lambda (plate count,
  silicone viscosity and density, plate radii, clearance) (`mdpi-2021-viscous-coupling` eq. 1);
  nu_s falls with temperature, so T_v falls as the unit heats. Sustained slip heats the oil
  (power lost = T_v * d_omega in their notation integrated over time); expansion then closes the
  clearance and plate-to-plate friction takes over: the hump, a quasi-rigid lock
  (`mdpi-2021-viscous-coupling`; `en-wikipedia-limited-slip-differential` VLSD section). Full model
  needs an oil-temperature state (heat in from T_v*d_omega, out through the housing). Core: kind
  viscous but no coefficient; today `viscous_coeff = lock_power * peak_torque * 3.0 s` (a guess in
  defaults.rs). Add a core viscous coefficient (Nm per rad/s at the diff, at a stated temperature)
  or plate geometry; a temperature state is a later round. Note NGP's own viscous rule is a sqrt law
  in slip (`ac-physics-driveline.md` section 3), which fits neither the linear shear nor the hump;
  for our physics use the linear-plus-hump shape and fit C_v.
- Active/hydraulic (WRC 1997-2010 all three diffs, 2011+ centre only, section 4): a wet clutch pack
  whose clamp load is set by hydraulic pressure (5-200 bar in `croft-white-2006-cranfield` App. C,
  controllable per diff), so Delta = clamp(pressure) up to Delta_max regardless of T_in. Control maps
  in period WRC cars keyed lock on throttle, brake, speed, steering angle and gear, with driver
  switches for surface/mode; the exact maps are proprietary and no open primary source was found
  (gap). Our mapped kind (max of throttle/brake/speed map fractions times scale torque) is the right
  shape and matches NGP's type 1 (`ac-physics-driveline.md` section 3); add left-foot-braking and
  handbrake-release terms with the VCU round. Parameters: scale torque and the three maps. Core: yes.
- Centre diffs and splits: a planetary centre diff kinematically weights front/rear speeds by the
  split (omega_f * s + omega_r * (1-s) = omega_in for front share s) and splits torque by s at an open
  planetary; locking it (clutch pack, viscous, or active) is what transfers torque on loose surfaces.
  AC and NGP both cheat with a torque-only split on symmetric kinematics (`ac-physics-driveline.md`
  sections 1, 4), and we keep that cheat: rear_torque_split in the core, coupling impulses on top.
  50:50 viscous-centre AWD (Subaru DCCD aside, many Group A cars) is the viscous rule above on the
  centre with split 0.5. Active centre in WRC also modulated the split itself (70/30 switchable
  centre in `croft-white-2006-cranfield` 5.3.2); our split is static per car, which matches NGP packs
  (TorqueSplit_NGP per car) and is where a later controller field would go.
- Which diff configuration for rally: Croft-White's case studies (tyre-library) find LSDs at the axles
  with a freer centre settle a gravel corner exit fastest with least fish-tailing; three locked diffs
  are fastest in the corner and unstable on exit. Consistent with period practice (locked/active
  centre, clutch-pack axles) and with the RSF pack census in `ac-physics-driveline.md` section 3.

## 4. AWD rally systems by era (what was allowed)

- Group A (1983-1997): production-based, AWD free within the homologated shell; viscous centre and
  clutch-pack axle LSDs typical (Escort Cosworth viscous all through in the pack census,
  Celica ST185 viscous centre). `fia-255-2019` (Group A article, kept current for historic cars).
- WRC 1997-2010 (World Rally Car, ex-Group A kit): active electro-hydraulic diffs at centre, front and
  rear permitted until 2005; from 2006 front/rear mechanical only, centre stayed active
  (`en-wikipedia-world-rally-car` 1997-2010; cars by 2004 had ABS, paddle shift, three active diffs,
  GPS ride-height control). Handbrake turns on gravel need the centre released (section 5).
- WRC 2011-2021 (Super 2000-derived, 1.6T): electron
...[truncated 8529 chars]