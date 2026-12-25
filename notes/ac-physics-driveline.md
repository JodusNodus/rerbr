# Driveline: AC, NGP and ReRBR's own (design plan, not implemented)

The AC car import (`rbr-ac-cars`, `notes/ac-cars.md`) was removed 2026-12-24 (`status.md`); where this note names either,
read them at `02b0c491a`.

This plan is for ReRBR's own driveline. It is meant to let converted Assetto Corsa (AC) cars drive as their data says, and NGP's cars to fit the same system.

- Status: a plan only (2026-12-09). Nothing here is implemented. Since 2026-12-10 the route is
  [physical-car.md](physical-car.md): the driveline is built in `rerbr-car-physics` from the core, not as a seam in NGP's
  step under `experimental`. Sections 1-4 (AC, NGP, the comparison) and 7 (spec fields) stay as input for that work's
  driveline round; 5-6 (the model as a seam), 8a (overlay) and 9-10 (phases, decisions) are superseded.
- Rules:
  - The faithful path stays bit-exact (`notes/status.md` Decisions).
  - rustyAC (`~/Projects/rustyAC`, a port of AC 1.16) is a reference only. No code is copied from it. AC's behaviour is described here in our own words and equations, cited as `rustyAC <file>:<fn>` (files under `crates/rustyac-physics/src/car/`).
- Tags:
  - **verified**: read in our code, or in rustyAC's code.
  - **inferred**: algebra or offsets, not run.
  - **unverified**: open.

## 1. What AC models (verified in rustyAC unless tagged)

Notation: ω in rad/s; r = FINAL·GEAR_n (0 in neutral); c = clutch^1.5 (clutch 1 = pedal up); T_e the engine's output
torque; AC steps at dt = 3 ms.

### Solver
- Explicit Euler over lumped rigid blocks, one update per step. It has no substeps and no implicit solve (`drivetrain.rs:step_2wd`).
- Engine torque is evaluated at the speed the step starts with.
- States: engine ω_e, gearbox input ω_g, carrier ω_d, half-shafts ω_L, ω_R (and ω_LF, ω_RF for 4WD).
- Each tyre leaves a reaction torque fb (road, brake, rolling) and does not integrate a driven wheel's spin. The drivetrain integrates all driven wheels and writes their speeds back (`drivetrain.rs:step_2wd`).
- Inertias: from the engine I_E = I_eng + I_clutch + ΣI_shaft/r²; from the wheels, clutch closed, I_W = r²(I_eng +
  I_clutch) + I_d + ΣI_shaft (`drivetrain.rs:get_inertia_from_engine`, `get_inertia_from_wheels`). `[GEARBOX] INERTIA`
  sets both I_clutch and I_d (default 1.0 and 0.01); the shaft inertias are the tyres' own.
- In gear with the clutch locked, the engine increment dt·T_e/I_E goes to ω_g. The increment /r goes to the carrier and every shaft (`drivetrain.rs:accelerate_drivetrain_block`).
- The driven tyres' Σfb accelerates the whole block by dt·Σfb/I_W.

### Traction types (`[TRACTION] TYPE`, `drivetrain.rs:load_ini`)
- RWD and FWD run `step_2wd`; AWD `step_4wd` (all four tyre inertias set to the mean of the rear-left and front-left);
  AWD2 `step_4wd_new`; any other string fails to load.

### 2WD diff (`[DIFFERENTIAL] POWER, COAST, PRELOAD`; `drivetrain.rs:step_2wd`)
- Spool: if POWER ≥ 1 and COAST ≥ 1, the two shafts are set to the carrier speed every step.
- Lock torque, wheel side: L = |r|·POWER·T_in + PRELOAD when T_in > 0, else |r|·COAST·|T_in| + PRELOAD; T_in = c·T_e,
  replaced by the clutch's transmitted torque while the clutch slips.
- **Power or coast is picked by the sign of the engine-side drive torque**, not by the wheels. POWER and COAST are fractions of the input torque, not ramp angles.
- Stuck test: |ω_L − ω_d| < 0.1 and |fb_R − fb_L| ≤ L. When stuck, both shafts are set to the carrier speed.
- Slipping: friction F = −L·Δω/(|Δω| + 0.01) (a smoothed sign), ±dt·F/(2I) on the two shafts, plus the open share
  ∓dt·(fb_R − fb_L)/(2I); the shafts' mean stays at the carrier speed.
- Equivalent bias ratio, power side: the sides' torque difference is at most L = k·T_in. So T_hi/T_lo ≤ (1+k)/(1−k) (**inferred**, algebra).

### AWD (`[AWD]`; `drivetrain.rs:step_4wd`)
- FRONT_SHARE is in percent. FRONT_, REAR_ and CENTRE_DIFF_POWER/COAST/PRELOAD each make one lock as in 2WD, but with
  no clutch factor c, a 0.1 smoothing constant instead of 0.01, no stuck snap and no spool.
- Inputs to the diffs: front s·T, rear (1−s)·T, centre T, where s = share.
- The engine increment Δ goes to the carrier as Δ, to each front shaft as 2sΔ and to each rear shaft as 2(1−s)Δ.
  - With equal inertias, this is a torque split. It is not a planetary kinematic split.
  - A gear engagement realigns with s = 0.5.
- Order: rear diff, then front, then centre.
- Centre diff: slip Δ = mean rear ω − mean front ω; friction −L·Δ/(|Δ| + 0.1) and the open share of (Σfb_rear −
  Σfb_front), both over I_Σ, which counts the rear-right inertia twice and the front-right not at all (a game quirk).

### AWD2 (`[AWD2]`; `drivetrain.rs:step_4wd_new`)
- First a whole RWD step: engine, clutch, rear LSD from `REAR_DIFF_*`. The engine sees only the rear inertia.
- Coupling C = clamp(ramp·(mean rear ω − mean front ω), ±max); ramp `CENTRE_RAMP_TORQUE` (N·m per rad/s, default 20),
  max `CENTRE_MAX_TORQUE` (default 800).
- The fronts, as one body of inertia I_LF + I_RF, get +dt·C/I_F. Each front then moves under its own fb: an open front diff with a massless carrier.
- `FRONT_DIFF_*` is read and never used.
- The rear block loses dt·C/I_W.
- `ctrl_awd2.ini`, when present, replaces max every step, after the rear step. Its SLIPRATIO_* inputs read 0 on AWD2 cars (`dynamic_controller.rs:get_input`).

### Dynamic controllers (`ctrl_*.ini`; `dynamic_controller.rs:load`, `eval`)
- Stages `[CONTROLLER_n]`: INPUT, COMBINATOR (ADD or MULT; anything else makes the output 0), LUT or CONST_VALUE,
  FILTER, UP_LIMIT, DOWN_LIMIT.
- Evaluation from 0, per stage: v = LUT(input); if |v − v_prev| ≥ 0.001, v = v_prev + k(v − v_prev) with k = clamp((1 −
  FILTER)·1.3333, 0, 1) per 3 ms step; ADD or MULT into the output; clamp unless both limits are 0. An unknown INPUT
  gives 0, not an error.
- Inputs: GAS, BRAKE, STEER, STEER_DEG, WHEEL_STEER_DEG, SPEED_KMH, GEAR (−1 reverse, 0 neutral), RPMS, LATG, LONG,
  SLIPRATIO_MAX/AVG, SLIPANGLE_FRONT/REAR_AVG/MAX, OVERSTEER_FACTOR (mean |rear slip angle| − mean |front|, degrees),
  REAR_SPEED_RATIO (mean rear ω / mean front ω), LOAD_SPREAD_LF/RF, suspension travels, CONST.
- Outputs in the driveline (`drivetrain.rs:step_controllers`):

  | File | Effect | Traction |
  | --- | --- | --- |
  | `ctrl_single_lock` | ramps 0, preload = output | RWD only |
  | `ctrl_awd_center_lock` | centre ramps 0; preload = 20 + (out − 20)·clamp((v_kmh − 5)/20, 0, 1) | AWD |
  | `ctrl_awd_front_share` | share = output (a fraction, no ×0.01) | AWD |
  | `ctrl_awd2` | coupling max = output | AWD2 |

- Outputs outside the driveline: `ctrl_turboN` and `ctrl_wastegateN` (the turbo's MAX_BOOST and WASTEGATE, `engine.rs:step_turbos`); `ctrl_ebb`, `ctrl_arb_*`, `ctrl_4ws`, `ctrl_ers_*`.
- `ctrl_diff_power`, `ctrl_diff_coast` and `ctrl_diff_preload` are not read by acs.exe (rustyAC `docs/map/drivetrain.md`).
- A car with a drivetrain controller loses its DIFF_* setup items (`setup.rs`).

### Clutch, autoclutch (`drivetrain.rs:step_2wd`; `shift_assists.rs:Autoclutch`)
- Capacity = c·`[CLUTCH] MAX_TORQUE` (0 means 450 N·m).
- The clutch slips if c < 1 or |ω_g/ω_e − 1| ≥ 0.1.
- Slip torque = −cap·s/(|s| + 4), with s = ω_e − ω_g: a smoothed Coulomb clutch.
- `[AUTOCLUTCH]` is an aid that writes the pedal: UPSHIFT_/DOWNSHIFT_PROFILE sections' POINT_0..2 (ms) shape it over a
  shift; the pull-away ramp runs from MIN_RPM to MAX_RPM (defaults 1500, 2500) at most 1/s; FORCED_ON only with VERSION > 2.

### Gearbox (`drivetrain.rs:gear_up`, `gear_down`, `reallign_speeds`, `set_current_gear`; `shift_assists.rs`)
- Paddle shift: the box goes to **neutral at once** for CHANGE_UP_TIME or CHANGE_DN_TIME ms (defaults 100, 150); an
  upshift with AUTO_CUTOFF_TIME forces the throttle to 0 for that time.
- Engagement: with c > 0.9, ω_g jumps to the inertia-weighted common speed (momentum conserved), else ω_g = r·ω_d.
- `[DOWNSHIFT_PROTECTION]` refuses a downshift that would over-rev.
- The H-shifter engages within VALID_SHIFT_RPM_WINDOW (0 means 500), weighted by CONTROLS_WINDOW_GAIN, else it grinds.
- Aids: `[AUTOBLIP]` (LEVEL, POINT_0..2, ELECTRONIC) and `[AUTO_SHIFTER]` (UP, DOWN, SLIP_THRESHOLD, GAS_CUTOFF_TIME).

### Engine coast, limiter (`engine.rs:load_coast_settings`, `step`)
- `[COAST_REF] RPM, TORQUE, NON_LINEARITY` is read only with `[HEADER] COAST_CURVE=FROM_COAST_REF`.
- Coast curve C(rpm): with x = rpm − idle, C = coast1·x − coast2·x². It is linear to −TORQUE at RPM when NL = 0, which is the case on all Kunos cars.
- `[COAST_DATA]` is not read.
- Output = ((T_full − C)·gas + C)·air, so the throttle blends from coast to full torque.
- Limiter: gas is held at 0 for (1000/LIMITER_HZ)/3 steps (50 when LIMITER_HZ is 0).

### Turbo (`engine.rs:Turbo::step`)
- target = clamp(gas·rpm/REFERENCE_RPM, 0, 1)^GAMMA.
- The turbo moves toward the target at its LAG_UP or LAG_DN rate.
- MAX_BOOST·rotation is capped by WASTEGATE.
- Only full-throttle torque is multiplied by (1 + boost).

## 2. Which AC cars use what (the user's install, 2026-12-09)

- 432 of 434 cars were read: 382 `data.acd` and 50 `data/` folders.
- Five archives decrypt only under the lower-cased folder name, as `rbr-ac-cars` `source.rs` already handles.
- Rally means class, tags or name say rally, WRC, Rally1/2/3, Gr.B or Kit Car: 27 cars.

| Feature | All 432 | Rally 27 |
| --- | --- | --- |
| TYPE RWD / AWD / FWD / AWD2 | 291 / 58 / 42 / 41 | 5 / 18 / 2 / 2 |
| `[DIFFERENTIAL]` POWER median, PRELOAD median (max) | 0.35, 5 N·m (200) | AWD cars 0/0/0, real diffs in `[AWD]` |
| Spool (POWER ≥ 0.99) | 10 RWD | 0 |
| `[AWD]` section; FRONT_SHARE 50 | 96; 26 | 19; 13 (others 25, 30, 30.1, 35, 40, 48) |
| `[AWD2]` section | 57 (13 of them under TYPE=AWD, ignored: AC reads `[AWD2]` only in the AWD2 arm of `drivetrain.rs:load_ini`) | 7 (5 under TYPE=AWD) |
| `ctrl_awd2` / `ctrl_single_lock` / `ctrl_awd_center_lock` | 46 / 32 / 13 | 0 / 0 / 3 (the Delta S4s) |
| `ctrl_turbo*` / `ctrl_wastegate*` | 83+ / 2 | 8 / 0 |
| `[CLUTCH] MAX_TORQUE` | 70-2000, median 738 N·m | 400-1000, median 700 |
| CHANGE_UP / DN / AUTO_CUTOFF ms, medians | 230 / 260 / 230 | 100 / 130 / 100 |
| `[AUTOCLUTCH]` / `[AUTOBLIP]` / `[AUTO_SHIFTER]` | 428 / 429 / 402 | 27 / 27 / 21 |
| `[COAST_REF]` | 432 | 27 |
| TURBO count 0/1/2/3 | 191/126/109/5 | 4/16/4/3 |

- Rally centre diffs: locked (POWER 1, preload 300-500: Puma Rally1, Clio Rally3, Yaris WRC); open with heavy preload
  (POWER 0-0.05, preload 500-600: Polo, DS3, Fiesta WRC 2015); mild (POWER 0.5-0.9, preload 10-300). Front/rear POWER
  0.15-0.95, preloads 8-150 N·m.
- Rally AWD2: ramp 66-76 with max 800 (Celica ST185 and ST205, quattro S1 E2); ramp = max = 1430-2135 on the Delta S4 ×3,
  as `[AWD2]` under TYPE=AWD, so unused.

The Delta S4s' `ctrl_awd_center_lock` reads REAR_SPEED_RATIO, FRONT_SPEED_RATIO and SPEED_KMH.

- Inputs by file, most used first: `ctrl_awd2` GEAR, REAR_SPEED_RATIO, SPEED_KMH, RPMS, BRAKE, LATG, GAS,
  OVERSTEER_FACTOR, LONG, STEER_DEG; `ctrl_single_lock` GEAR, OVERSTEER_FACTOR, BRAKE, GAS; `ctrl_awd_center_lock` GEAR,
  REAR_SPEED_RATIO, BRAKE, FRONT_SPEED_RATIO. Mods add inputs AC does not know (AXLES_DIFFERENCE_ABSOLUTE ×35,
  RIDE_HEIGHT, LIGHT_EXTRA_A, SCRIPT_n), which read 0 in AC.
- Junk values exist (POWER 95, FRONT_SHARE 0 or 1 on AWD2 cars), so the converter must clamp.

## 3. What NGP models (our port; verified in code unless tagged)

### The solve (`engine_driveline/layout/step.rs:step_drive`, `drive_worker.rs:wheel_worker`, `axle.rs:axle_worker`)

**Drive step.** `CDrive::Step1E0`, in order: the ratio ring; the wheels' latch bounds from NGP's curve term (brake,
handbrake, rolling; `rbr-step engine_driveline/drive_wrapper.rs:curve_term`); the gear trim; the clutch torque; the drive
gain = clutch torque × k2 (k2 = gear ratio × the def's ratio gain); the wheel worker.

**Diff terms.** The drive has three diff terms: 0 centre, 1 front, 2 rear (wheels 0 and 1 front, `curve_term`'s `front = u < 2`). Each term has `term` (the diff's slip, integrated each step), `scale` (its **lock torque bound**) and `sign`.

**Wheel worker (types 6 and 7).**
- A 4×4 active-set solve: step matrix × step vector, with the step matrix the inverse transpose of the clutch matrix.
- A term whose |solution| exceeds its `scale` is released to sign·scale, and the solve repeats (`wheel_worker`'s loop).
- So each diff is a **Coulomb friction constraint on its slip, bounded by its lock torque**: locked while the bound holds, sliding at ±bound otherwise.

**Axle worker (types 4 and 5).** The same on one axle with a 2×2 matrix. Type 3 (`DriveType` 3, the MG ZR) runs the 1.02 pair worker.

**Kinematics.** They are symmetric, with no split:
- front and rear axle speeds = (direction/scale)·carrier + ½·centre term (`wheel_worker`'s tail);
- the matrix (`drive_leaf::clutch_values`) has no split in it.

**Torque split** (`drive_wheels.rs:split_factor`). It enters only the engine drive term of each wheel's step vector and latch: wheels 0 and 1 get (1 − split), wheels 2 and 3 get split.
- split = 0.5, or for drive type 7 `TorqueSplit_NGP`/100, clamped to [0, 1] (`ngp/layout/car_init.rs:drive`, data word `10171a90`).
- That it is the `TorqueSplit_NGP` key is **inferred**: the options offset `+0xe48` sits 0x10 after `Features_NGP`'s `+0xe38`, as the two keys do in the key table.
- So **NGP already solves an uneven split, the rear share**. This is the same heuristic as AC AWD's FRONT_SHARE: a torque split on symmetric kinematics (**inferred**).
- `notes/ac-cars.md` says "NGP's centre diff has no split key". That holds only for drive type 6.

**Clutch** (`drive_step.rs:clutch_input`, `drive_worker.rs:clutch_torque`).
- Capacity b = (1 − pedal)·damage gain·3·`MaxTorque_NGP` (`10171aa4`, `rbr-step engine_driveline/workers.rs:step_drive`): linear in the pedal.
- Lock/slip is an active set with a sign word, not a smoothed sign.
- Experimental already has `GearHost::clutch_holds_only_with_capacity`, which relocks only when the clutch can hold.

### Lock torques: `diff.rs:lock_torques` (`rbr-step drive_wrapper.rs:drive_wrapper`, types 4-7)

`lock_torques` runs after the downforce and `after_loss`. It is a pure function of the worker and `DiffTuning`.

**Per-wheel inputs:** side force |prev_force| and diff torque |latch bound + clutch load term|, summed per axle for the
centre.

**Rules by diff type** (the `Features_NGP` nibbles: centre, front, rear):

| NGP type | Lock bound L |
| --- | --- |
| 1 map | kept: the VCU's `Locks::set` = MaxTorque·clamp(map, 0, 1)·ratio band (`vcu/locks.rs:diff_locks`, `lock_output`). The map value is the max of the throttle map, the brake map and the speed map (key 0.3·drive speed), with left-foot maps above the threshold and the centre at 0 while handbrake ≥ release. Ratio band: \|gear ratio\| < 1 gives 0, 1-2 is linear, ≥ 2 gives the full value. |
| 2 open | 0 |
| 3 locked | side sum x + y, always enough |
| 4 torque-biasing | max(floor, (R·lo − hi)/(R + 1)), and 0 when hi/lo > R; R = (1 + k)/(1 − k), k = the map's first knot (throttle when drive gain ≥ 0, else brake), capped at 0.99 |
| 5 viscous | √min(100, \|term\|)·2·`MaxTorque_NGP`·k + floor |

- The floor is `<Centre|Front|Rear>DiffMaxTorque` (drive def `+0x58 + 0x60g`).
- Common to every type, applied after the rule (these are the driveline's, not the rule's):
  - all of a diff's side forces < ε gives 0;
  - centre 0 while handbrake > release;
  - 0 when the damage block's enable is 0, unless the type is 3.
- Units of `term` (the slip) and of the drive gain against wheel-side N·m are **unverified**. Phase 0 measures them.

### NGP packs in RSF (42 cars, `rsfdata/cars/*/r_*.lsp` `Features_NGP`)

| Drive type (wheels) | Centre / front / rear diff types: cars |
| --- | --- |
| 4 (front) | -/4/-: 8; -/2/-: 2 (R1s); -/1/-: 2 (kit cars) |
| 5 (rear) | -/-/4: 7 |
| 6 (AWD 50:50) | 3/4/4: 10; 1/4/4: 5; 5/4/4: 3; 3/2/4: 1 (quattro A2) |
| 7 (AWD split) | 1/4/4: 2 (Fiesta WRC 2019, i20 WRC 2020); 5/4/4: 1 (Delta HF 4WD); 5/5/5: 1 (Escort Cosworth). `TorqueSplit_NGP` 60, 60, 65, 50-55 |

### Gear change, engine braking (NGP)

- Shift timing:
  - VCU shift lockouts after a request: `shift_lockout_up_s` and `_down_s`, def `+0x14c` and `+0x15c`, defaults 0.7 and 0.2 s (`vcu/layout.rs`).
  - That these are `UpShiftDelay_NGP` and `DownShiftDelay_NGP` is **inferred** from the offsets.
  - The drive's gear trim limits (def `+0xa74` slope, `+0xa84` reach; `drive_worker.rs:gear_trim`) time the engagement.
  - Which keys feed them, and NGP's real torque gap at a shift, are **unverified**. `ShiftLatency_NGP` is unread by the port (`notes/ac-cars.md`).
- Engine friction comes from the thermal model's coefficients. The experimental engine model has its own.

## 4. AC against NGP

| Item | AC | NGP | Agree? |
| --- | --- | --- | --- |
| Solve | explicit, sequential diffs, smoothed friction | implicit active-set, all three diffs at once | different method, same idea (bounded diff friction) |
| Power/coast pick | sign of engine-side drive torque | sign of the drive gain (clutch torque × k2) | agree |
| Axle LSD | L = ramp·T_in + preload, applied as friction | type 4: TBR from the side torques, floor = MaxTorque | power side equal at R = (1+k)/(1−k) when T_in = side sum (**inferred**); preload is additive in AC, a floor in NGP |
| Locked | spool (2WD only) | type 3 | agree |
| Viscous | AWD2 linear clamp(ramp·Δω, max) | type 5 √-law + floor | different law |
| Map-driven | `ctrl_*` (any inputs, LUT stages) | type 1 VCU maps (pedals, speed, left foot, handbrake) | different inputs and shape |
| Split | FRONT_SHARE on engine increments (AWD) | split on the drive term (type 7) | same heuristic; neither is a planetary |
| AWD2 | RWD + bounded coupling to an open front | none (nearest: type 7 split 100 rear + type 5 centre) | no |
| Clutch | c^1.5·MAX_TORQUE, smoothed slip | linear (1 − pedal)·3·MaxTorque_NGP, active set | capacity and shape differ |
| Shift | neutral for CHANGE_*_TIME, throttle cut, momentum-conserving engage | VCU lockout + gear trim (**unverified**) | unknown |
| Engine braking | COAST_REF linear curve | thermal-friction model | different |

## 5. Proposed ReRBR driveline

**Principle.** NGP's solve already holds the right abstraction: a diff is a slip with a lock-torque bound, plus a per-car torque split. So ReRBR's driveline keeps NGP's solve (`wheel_worker` / `axle_worker`) and replaces only:
- the inputs that set each diff's bound (the **lock rule**);
- the split;
- the clutch capacity.

No copy of the solve is needed for any rule below.

### Lock rules (one `Rule` per diff: centre, front, rear)

**What a rule reads.** One plain `LockInput` per step: drive torque T (the drive gain after loss) and its sign, the two
sides' diff torques (x, y) and forces, the slip `term`, the VCU's map lock (type 1's kept value), car speed, pedals, gear,
engine speed, wheel speeds, optional controller signals. **Its output:** L ≥ 0.

**Common driveline steps, kept as NGP's:** zero forces, the handbrake release, damage.

| Rule | L | NGP type / AC source |
| --- | --- | --- |
| `Open` | 0 | NGP 2; AC POWER = COAST = PRELOAD = 0 |
| `Locked` | x + y | NGP 3; AC spool, AC centre POWER = 1 with large preload (optional) |
| `Map` | the VCU's map lock (already in `scale`) | NGP 1 |
| `TorqueBiasing { k_power, k_coast, floor }` | NGP's biasing | NGP 4 |
| `Viscous { gain, k, floor }` | √min(100, \|slip\|)·2·gain·k + floor | NGP 5 |
| `ClutchPack { power, coast, preload }` | ramp·\|T_diff\| + preload, ramp by the sign of T | AC `[DIFFERENTIAL]`, `[AWD]` |
| `Coupling { ramp, max }` | min(ramp·\|slip\|, max) | AC AWD2 centre |

- T_diff is the torque into that diff: centre T, front (1 − split)·T, rear split·T. The axle diff of a 2WD car takes T.
- **NGP cars under ReRBR.** `Rule::from_ngp(type, tuning)` gives exactly `lock_torques`'s per-type branch, with type 0 keeping the previous value as now. Computed in the same f32 order, the NGP rules are bit-identical by construction. The gate checks it (section 8).
- **AC AWD2** is solved as split 1.0 to the rear, rear = `ClutchPack` from `REAR_DIFF_*`, front = `Open` (AC ignores
  `FRONT_DIFF_*`), centre = `Coupling`. As a friction bound, the coupling's transmitted torque while slipping is ramp·|Δω|, which is AC's C. It locks only where AC would also pass the whole demand (**inferred**).
- **Split.** The car's front share (CarSpec) sets `split = 1 − front_share` for any AWD drive type, through the same `split_factor`. NGP cars keep `10171a90`.
- **Kinematics stay symmetric**, as in both games. A planetary centre diff (kinematics weighted by the split) would need our own copy of the matrix build. That is deferred: decision D5.

### Controllers (`ctrl_*.ini`)

**Recommendation: a subset, late (phase 6).** Implement:
- the four diff outputs: axle preload, centre preload with AC's speed blend, front share, coupling max;
- as a `Controlled { base: Rule, output, stages }` wrapper;
- with a stage evaluator: table, add or multiply, smoothing, limits.

Inputs, a whitelist ReRBR can read without new state: GAS, BRAKE, SPEED_KMH, GEAR, RPMS, REAR_SPEED_RATIO, FRONT_SPEED_RATIO, LATG, LONG, STEER_DEG, CONST.

The converter refuses any other input, as a Report note, and keeps the static diff. That covers:
- the 3 rally Delta S4s;
- most `ctrl_awd2` and `ctrl_awd_center_lock` stages over the install;
- not OVERSTEER_FACTOR or the slip angles. Those could be added later from the tyre state.

Smoothing is per AC step (3 ms). Ours is 7 ms (`MaxTimeStep`), so k is converted to a time constant: k_7ms = 1 − (1 − k)^(7/3) (**inferred**).

Turbo, wastegate, ebb, arb, 4ws and ers controllers are out of scope: engine model or other areas.

### Clutch and shifts

**Clutch.**
- `ClutchSpec { max_torque, exponent }`, with capacity = (1 − pedal)^exponent·max_torque·damage gain.
- NGP: exponent 1, max_torque = 3·`MaxTorque_NGP`, bit-identical.
- AC: exponent 1.5, max_torque = MAX_TORQUE (0 means 450).
- The slip law stays NGP's active set. AC's smoothed law differs only within ±4 rad/s of lock (**inferred**).

**Shifts.** `ShiftSpec { up_s, down_s, throttle_cut_s }` is recorded now. It is applied only after phase 0 measures what NGP's shift does to the drive gain on drive2/5. AC's shift is a neutral gap. Ours would zero the drive gain (gear flag) for up_s or down_s and cut the throttle for throttle_cut_s.

**Out of scope:** autoclutch, autoblip and auto-shifter. They are aids; ReRBR keeps NGP's clutch help and VCU gear logic.

**Engine coast (`COAST_REF`)** belongs to `rbr-engine`. It is noted in the CarSpec as optional data only.

## 6. Seams (where it plugs in)

| Seam | File:function | Today | Change |
| --- | --- | --- | --- |
| Lock bounds | `rbr-physics engine_driveline/diff.rs:lock_torques` (called from `rbr-step engine_driveline/drive_wrapper.rs:drive_wrapper`) | NGP types → `terms[g].scale` | split into `lock_inputs(w, split) -> LockInput`, `Rule::lock(&LockInput) -> f32` per diff, and `finish(...)` (zero force, handbrake, damage). NGP: `Rule::from_ngp`. Experimental: `Models::driveline()` gives the car's rules |
| Map lock (type 1) | `rbr-physics vcu/locks.rs:diff_locks`, `Locks::set` (VCU step) | VCU writes the lock channels | unchanged. `Map` reads the value the VCU stored |
| Split | `rbr-step drive_wrapper.rs:wheel_slip_value`, `wheel_latch` and `DiffTuning.split` read `data_f32(SPLIT)`; `drive_worker.rs:wheel_worker` takes `split` | one data word | one helper `split(ctx)`: `Models::driveline().split()` or the data word |
| Clutch capacity | `rbr-step engine_driveline/workers.rs:step_drive` (scale `10171aa4`); `rbr-physics drive_step.rs:clutch_input` | (1 − slip)·gain·scale | `clutch_input` gains an exponent (1.0 is NGP's, same bits); the scale comes from the model when set |
| Drive types 4 and 5 | `drive_wrapper` → `axle::axle_worker` | front or rear only | unchanged: AC FWD/RWD map to 4/5 |
| Models | `rbr-step models.rs:Models` | engine, tyre, aero, loss | `driveline: RefCell<Option<Box<dyn rbr_driveline::Model>>>`, `set_driveline` |
| Profile | `rbr-standalone profile.rs:Profile`, `physics.rs:fit_physics` | engine, tyre, aero, loss | `driveline: "ngp" \| "rules"`; `fit_physics` builds the car's rules from the loaded state (NGP) or the pack's spec sidecar (AC) |

- **New crate `rbr-driveline`** (ours, one crate per model as `rbr-engine` and `rbr-tyre`): `Rule`, `LockInput`, the controller evaluator and `Model`. Pure f32/f64, no `Mem`. `rbr-physics` keeps NGP's `lock_inputs` and `finish`. The profile flag picks NGP's own `lock_torques` or the model.
- **Untouched in the faithful path:** the solve, VCU, gear logic, clutch worker, NGP's `lock_torques` per-type arithmetic, and car init. The refactor in phase 1 must leave every bit equal, and the gate checks that.
- **State the rules read beyond the worker:**
  - pedals from the VCU scratch, as `drive_wrapper` already does for the handbrake;
  - car speed (`read_car`);
  - engine speed (`drive.engine_speed`);
  - wheel speeds (blocks' prev force or slope, which **needs a check**);
  - for controllers, body accelerations from `rbr_step::read`.

## 7. CarSpec additions (`crates/rbr-car-spec`, SI, no NGP names)

| Field | Unit | AC source | NGP source (later) |
| --- | --- | --- | --- |
| `Diff.rule`: `open`, `locked`, `clutch_pack`, `torque_biasing`, `viscous`, `coupling`, `map` | - | as section 5 | `Features_NGP` nibble |
| `Diff.power_lock`, `coast_lock` (kept; doc fixed to "friction torque bound as a fraction of the diff's input torque") | 1 | POWER, COAST | `*DiffThrottle_00`/`Brake_00` (types 4, 5) |
| `Diff.preload` (kept) | N·m | PRELOAD | `*DiffMaxTorque` (floor) |
| `Diff.coupling: Option<{ ramp, max_torque }>` | N·m/(rad/s), N·m | `[AWD2] CENTRE_RAMP_TORQUE`, `CENTRE_MAX_TORQUE` | - |
| `Diff.viscous: Option<{ gain }>` | N·m/(rad/s)^½ | - | 2·`MaxTorque_NGP`·k |
| `Diff.map: Option<LockMap>` (throttle/brake 11 knots, speed knots, left-foot maps, handbrake release, max torque) | 1, m/s, N·m | - | VCU maps |
| `Diff.controller: Option<LockController { output: preload \| max_torque \| front_share, stages: [{ signal, table: [[x, y]], combine: add \| multiply, smoothing_s, limits }] }>` | output's unit | `ctrl_single_lock`, `ctrl_awd_center_lock`, `ctrl_awd2`, `ctrl_awd_front_share` | - |
| `Driveline.awd_front_share` (exists; now mapped) | 0-1 | FRONT_SHARE/100 (AWD); 0 (AWD2) | 1 − `TorqueSplit_NGP`/100 (type 7), 0.5 (type 6) |
| `Driveline.clutch: Option<{ max_torque, exponent }>` | N·m, 1 | MAX_TORQUE, 1.5 | 3·`MaxTorque_NGP`, 1 |
| `Driveline.shift: Option<{ up_s, down_s, throttle_cut_s }>` | s | CHANGE_UP_TIME, CHANGE_DN_TIME, AUTO_CUTOFF_TIME (ms/1000) | from phase 0 |
| `Engine.coast: Option<{ rpm, torque }>` | rpm, N·m | `[COAST_REF]` | - (engine model's) |

**Converter** (`rbr-ac-cars car.rs:read_diffs`, `spec.rs`):
- AWD reads `[AWD]` as now. FRONT_SHARE is clamped to [0, 1]; 0 or 1 under AWD2 is a placeholder and is ignored.
- AWD2 reads `[AWD2]` rear plus the coupling. Front = open. The `[AWD2]` section under TYPE=AWD is ignored.
- RWD spool = `locked`.
- Controller stages are read from the files, refused per section 5.
- The spec is written beside the pack as `spec.json`, decision D1.

**NGP path, now:** `ngp_adapter.rs` could write drive type 7 with `TorqueSplit_NGP` = 100·(1 − front_share). That would fix the FRONT_SHARE gap in `notes/ac-cars.md` without any physics change: decision D4.

## 8. Validation

**NGP unchanged, faithful.** Phases 1-3 touch the faithful path's code, so they need, on each:
- `scripts/gate.sh` PASS: drive2/5 84084/84084, poison, aids-on, tarmac, gravel;
- `scripts/rust-check.sh` PASS.

**NGP rules under the experimental profile.**
- A headless run with `--physics experimental` with and without the driveline model, NGP rules, on the gate's inputs, must be bit-identical.
- Check by the image-free state hash, or `rbr_step::read` every step.
- Run it on the 4 NGP diff families: 6/3/4/4, 6/1/4/4, 6/5/4/4, 7/5/5/5.

**Unit tests per rule (`rbr-driveline`):** open → 0; locked = x + y; biasing 0 within R and the floor; viscous's 100 cap;
clutch pack power or coast by sign, preload at T = 0, each side's share; coupling linear to max; `from_ngp` equal to
`lock_torques` on recorded `DriveWorker` states (the `tests/engine_driveline_vectors.rs` records); the controller
evaluator's table edges, add/multiply, smoothing over 7 ms, limits, unknown input 0; split: the step vector's drive terms
sum to the drive gain.

**Against AC (rustyAC tools, observe only).** The bench is the driveline alone, since the tyres differ:
- Feed our driveline (rules + NGP solve in a test harness) the per-wheel reaction torques and engine torque recorded from AC for the same car and manoeuvre. Compare the outputs.
- Source: `car_oracle` `.carrec` records `drivetrain.*` (engine, carrier, out-shaft speeds, clutch torque, ratio, diff settings, `awd2.currentLockTorque`) and per-tyre `feedbackTorque` at 333 Hz.
- It needs Windows `acs.exe` 1.16.4. Under Wine this is **unverified**.
- The fallback is the Rust port headless (`rustyac --replay … --headless --dump-states`); its contents are **unverified**.
- Lock torque for 2WD and AWD is rebuilt from the recorded engine or clutch torque, ratio and ramps (the formula in section 1).

**Manoeuvres:**
- Standing launch to 100 km/h, flat, uniform μ, autoshift (`pt_autoshift`; `launch_*` shift points are the F2004's).
- Split-μ launch: left wheels low μ, which needs a track or surface patch in the oracle (**unverified**).
- Steady cornering at a fixed radius on part throttle: inside-wheel spin.

**Cars:** Fiesta Rally2 (AWD, centre 0.7/10), Polo WRC 2015 (AWD, centre 0/500), Celica ST185 (AWD2 76/800), Escort Mk2
Rally (RWD), R2 Fiesta 2020 (FWD).

**Measures:** per-axle and per-wheel drive torque, wheel speeds, each diff's slip, lock torque against time, the centre's
transmitted torque; the 0-100 time of a full-car run is only informative.

**Proposed tolerances** (a decision, D7):
- steady-state lock torque and axle torque share within 2 % or 5 N·m;
- wheel-speed RMS difference over a launch within 0.5 rad/s;
- time of the first diff lock/unlock within 2 steps of ours (14 ms).
- Larger gaps are reported with their cause: explicit vs implicit solve, 3 against 7 ms.

## 8a. NGP cars with better data: a local per-car overlay (opt-in)

The user wants to feel more realistic driveline behaviour on NGP cars too. A per-car **driveline overlay** does this.

**What it is.**
- A local JSON per NGP car: the section 7 driveline subset (diff rules, front share, clutch, shift), each value with its
  `source`.
- It lives in ReRBR's user content, keyed by the car's folder. It is never committed, since values copied from an AC
  mod are community content.
- Under an opt-in profile it replaces the pack's lock rules, split, clutch capacity and later the shift gap. With no
  overlay, the car runs its NGP rules.
- Sources:
  - an AC mod of the same car in the player's install, written by a converter subcommand (`rbr-ac-cars overlay AC_CAR
    --for NGP_CAR`, the `read_diffs` reader);
  - published specs, cited per value. **Unverified** until a source is named.

**Candidates.** Each is an RSF NGP car with a same-car AC mod. NGP values are from `rsfdata/cars/<car>/r_*.lsp`; AC
values are from `rbr-ac-cars inspect`.

| NGP car (diff types c/f/r) | NGP today | AC mod's data | Gain |
| --- | --- | --- | --- |
| `Ford_Fiesta_Rally2_ngp7` (6: 3/4/4) | locked centre; front and rear torque-biasing (k from the maps), floors 60-90 / 120-150 N·m; clutch 3·460 = 1380 N·m | `Ford_Fiesta_Rally2`: front and rear 0.65/0.20/15, centre 0.7/0.4/10, share 50 | clutch-pack axle diffs with a separate coast lock (0.2: freer on lift-off and braking than power), AC's clutch capacity and shift times. No split change. |
| `Toyota_Celica_2000GT-FOUR_RC_ST185_GrpA_ngp6` (6: 5/4/4) | viscous centre √-law, gain 460; front floor 90, rear 130 | `ks_toyota_celica_st185` (Kunos): AWD2, rear 0.6/0.4/10, front open, coupling 76 N·m/(rad/s) to 800; `_gravel`: AWD, centre 0.8/0.8/300, share 50 | a linear bounded coupling or a clutch-pack centre instead of the √-law; clutch-pack rear. The two AC variants disagree, so pick one (D9). |
| `Ford_Escort_Mk_II_RS_Grp4_ngp6` (5: -/-/4) | rear torque-biasing, floor 120-150; clutch 3·230 = 690 N·m | `ford_escort_mk2_rally_spec`: rear 0.5/0.3/19 | rear clutch pack with its own coast ramp; clutch and H-pattern shift time. RWD only, the simplest case. |

- Converter finding: `read_diffs` takes an AWD2 car's front diff from `[AWD2] FRONT_DIFF_*` (ST185: 0.6/0.4/10). AC never
  uses it; its front is open (section 1). The overlay and the AC rules must use `Open`.

**Smallest A/B milestone** (phases 1, 2 and A):
1. The phase 1 refactor and the `rbr-driveline` crate with `ClutchPack` and the clutch exponent and scale.
2. An overlay loader in `fit_physics`.
3. A new profile `ngp-driveline`: NGP's engine, tyre and aero, with the overlay's driveline only, so the A/B isolates the
   driveline. It saves no records or ghosts, as experimental.
4. One hand-written overlay for `Ford_Fiesta_Rally2_ngp7`: front and rear clutch packs plus the clutch. It needs no split
   and no shift work.

The user then drives the same stage with `--physics ngp` and `--physics ngp-driveline` (`scripts/launcher.sh` for a
session). The headless autopilot (`--rsf-stage 504 --flat-out`) gives both times.

## 9. Phases

| # | Step | Size | Done when | Checks |
| --- | --- | --- | --- | --- |
| 0 | Probes: units of `term` and the drive gain against wheel-side ω and N·m; the split's axle (log drive2/5 and a type 7 RSF car); NGP's shift torque gap (drive gain around gear changes on drive2/5); can `car_oracle` run under Wine | S | findings in this note, tagged verified | none (read-only) |
| 1 | Refactor `diff::lock_torques` into `lock_inputs` + per-type rule + `finish`, no behaviour change; `split(ctx)` helper; `clutch_input` exponent (1.0) | M | gate PASS bit-exact | `rust-check.sh`, `gate.sh` |
| 2 | `rbr-driveline` crate: `Rule`, `from_ngp`, `ClutchPack`, `Coupling`, `Model`; `Models::set_driveline`; `Profile.driveline`; experimental with NGP rules bit-identical | M | unit tests; experimental A/B identical; NGP gate PASS | `rust-check.sh`, `gate.sh` |
| 3 | CarSpec fields (section 7), converter fills them, `spec.json` beside the pack, `fit_physics` loads it; AC cars run AC rules under experimental | M | Fiesta Rally2, Polo WRC, ST185 convert and drive the autopilot (`--rsf-stage 504 --flat-out`), times in `notes/ac-cars.md` | `rust-check.sh`, `gate.sh` (shared code) |
| 4 | NGP-path quick win (if D4): type 7 + `TorqueSplit_NGP` from FRONT_SHARE; AWD2 as type 7 split 100 + viscous | S | slow AWD cars (`j8_nissan_r32_vspec_2`, `hsrc_subaru_gc8`) re-run | `rust-check.sh` |
| 5 | Driveline bench against rustyAC's recordings, 5 cars × 3 manoeuvres | M-L | tolerance table met or gaps explained | bench tests (data-gated, `AC_ROOT`) |
| 6 | Controllers (subset), Delta S4s | M | evaluator tests; S4 centre preload against AC's recorded stage values | `rust-check.sh` |
| 7 | Clutch capacity and shift gap from the spec (experimental only) | S-M | launch slip and shift gap against AC | `rust-check.sh`, `gate.sh` |
| A | Overlay (section 8a): loader, `ngp-driveline` profile, `rbr-ac-cars overlay`, Fiesta Rally2 overlay; then ST185, Escort | S-M (after 1-2) | the user drives Fiesta Rally2 A/B; autopilot times both profiles | `rust-check.sh`, `gate.sh` (profile code) |
| 8 | (If D5) own matrix build with planetary split kinematics | L | bench improves; NGP rules still on NGP's solve | `gate.sh`, bench |

## 10. Decisions for the user (recommendation first)

1. **D1: where AC-only driveline data lives at run time.** Recommended: `spec.json` beside the converted pack, read by `fit_physics` under the experimental profile. The alternative, squeezing it into NGP keys, cannot carry clutch packs or couplings.
2. **D2: which profile runs AC rules.** Recommended: only the experimental profile. The default NGP profile keeps the converter's NGP-key mapping, and NGP cars keep NGP rules in every profile.
3. **D3: `ctrl_*.ini`.** Recommended: the subset in section 5 (diff outputs, whitelisted inputs), after phase 5. Alternatives: none (bake a constant) or all inputs (needs slip angles and suspension signals).
4. **D4: the NGP-path quick win now** (FRONT_SHARE → type 7 `TorqueSplit_NGP`). Recommended: yes. It needs no physics change, only the converter, and it addresses the open slow AWD cars.
5. **D5: planetary centre kinematics** (our own matrix build). Recommended: defer. AC and NGP both use a torque-only split, so parity needs none.
6. **D6: clutch capacity and shift gap from AC data under experimental.** Recommended: yes, after phase 0 measures NGP's own gap.
7. **D7: tolerances against AC** as in section 8. Recommended: accept them as targets. Results are reported against them, not used as a gate.
8. **D8: the overlay's profile.** Recommended: a separate `ngp-driveline` profile, so the A/B isolates the driveline. Experimental also takes an overlay when one exists.
9. **D9: overlay sources.** Recommended: an AC mod of the same car, chosen per car where variants disagree (ST185: the gravel AWD variant for gravel), and published specs cited per value. Overlays stay local and are never committed.

## 11. Risks and unverified points

- **Units and frames of NGP's `term` and drive gain** (phase 0). If the drive gain is not wheel-side N·m, `ClutchPack` needs the ratio applied.
- **Engine-side vs carrier torque.**
  - AC's T_in (c·T_e·|r|) is not NGP's drive gain under clutch slip. AC then uses the clutch's torque, which is close to NGP's clutch torque × k2 (**inferred**).
  - The drivetrain loss is applied before the locks in NGP, while AC has no loss, so the experimental 17 % changes the input torque.
- **Asymmetric splits on symmetric kinematics** do not conserve power while the centre slips, in AC as in NGP (**inferred**). Matching AC accepts it.
- **Step size.** AC uses 3 ms explicit, ours is 7 ms implicit. A coupling with a high ramp (Delta S4 2135 N·m/(rad/s)) is stiff explicitly but stable in the active set, so it behaves more like a lock in ours.
- **Approximate mappings.**
  - AWD2 → `Coupling` as a friction bound is exact only while slipping.
  - AC's stuck test (|Δω| < 0.1) and the smoothing constants (0.01, 0.1, 4) are not reproduced.
- **`ctrl_*` smoothing conversion and missing inputs.** Mods use inputs AC ignores; we read those as 0, like AC.
- **Junk data in mods** (POWER 95, FRONT_SHARE 0 or 1 under AWD2): the converter clamps and reports it.
- **`car_oracle` needs Windows `acs.exe`.** Wine is unverified. Without it, the bench rests on the Rust port's own dumps, whose fidelity is rustyAC's claim (bit-exact on its recordings, rustyAC `docs/port/drivetrain.md`, `awd_ers.md`), not ours.
- **The AC survey's rally list is a judgment call** (27 cars). `[AWD2]` under TYPE=AWD is treated as ignored per `step_4wd`, which never reads it (**verified** in rustyAC); the survey did not run AC.
