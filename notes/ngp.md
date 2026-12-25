# NGP 7.4.778

NGP (Next Generation Physics, WorkerBee) patches the 1.02 SSE exe in memory: 1.02 physics plus retargeted calls,
repointed constants, code edits and per-car values in its `.data`. ReRBR targets 7.4.778 (`PhysicsRevision_NGP`
778; RSF's 7.5.779 has the same `physics.lsp` but for the revision). The author cannot share source: behaviour comes
from the binary (`ghidra/ngp`, `out/decomp-ngp/NGP.dll.c`) and recordings. History and detail: rbr-recomp
`notes/ngp*.md`.

No NGP.dll code runs in ReRBR. The x87 precision is the thread's (`rbr_physics::fpu`, below); ports of
functions NGP patches have NGP's behaviour only, NGP's functions are ports in `crates/rbr-physics/src/ngp/`, and
NGP's `.data` is mapped at reference base `0x791a0000` (addresses here are file addresses, base `0x10000000`). The
boot reads immutable data from the player's NGP 7.4.778 DLL (`rbr_formats::ngp::Tables`, SHA-256 checked;
`RBR_NGP_DLL` overrides the install's `Plugins/NGP.dll`; the launcher's saved `ngp_dll` choice follows that path
while empty and blocks Start when missing or unsupported). No plugin instructions run; the standalone maps no exe
`.text` and applies no executable patches. Named callees select the NGP bindings, typed boot settings
(`ngp::layout::runtime::Runtime`) the collision copies, damage gate and head-gasket coefficients
(`rbr-step/src/ngp/`). drive2 attempt 5 is physics PASS 84084/84084 with the DLL inputs and without code bytes.
Cars: NGP's `physics.rbz` (`--ngp-physics`) and community packs (`--rsf-car`, `rbr_formats::rsf`); a v2 car spec with an `ngp` namespace (`--car-spec FILE`, `notes/car-model.md`) is written as a pack in a temporary folder and loaded as one.

ReRBR steps NGP physics only (user decision): `rbr-standalone --boot` needs `--ngp-physics` and refuses a 1.02
snapshot; the launcher and the viewer's `--live` go through it. The archived exactness proof (checkout `dfa33a13b`) is `harness/rsf_compare.py
$RBR_RECORDINGS/rsf/drive2 --attempt 5 --sections physics` (84084/84084). The 1.02 behaviour arms are gone from
`rbr-physics`/`rbr-step`; 1.02 direct-call vectors remain only for functions NGP shares unchanged.

## Package and local data

- `original/ngp/7.4.778/`: the package (`NGP.dll` sha256 `95b6dbf5...edaaa4`, `physics.rbz` `831cf121...0c4b27`).
  Its `physics.rbz` differs from retail only in `physics.lsp` (stock cars); NGP's own cars are in
  `ngp-data/physics.rbz`. NGP refuses non-NGP cars (reverse and first gear only).
- Reverse is a negative gear row (`GearList01Gear -32`, GBX1 ratio -3.2): the NGP fill writes it negative from the core's
  magnitude (`fill::write_gear_rows`). Spec cars filled before that (installed `car.json` namespaces: the Golf, AC cars)
  hold a positive row and drive forward in reverse under NGP until filled again (`live::tests::reverse`).
- `original/ngp/cars-rsf/`: the 42 community NGP cars, one slot folder each (`common.lsp`, surface and `r_*` files,
  `setups/`); RSF installs one into a slot of `physics.rbz`, the model stays the slot's.
- `original/ngp/analysis/patches-runtime.tsv`: NGP's edits, diffed from a running game (`scripts/ngp-dump.py`,
  rbr-recomp's `scripts/ngp-memdiff.py`). Physics: 65 calls/jmps into NGP (45 targets), 56 repointed floats, 43
  other edits.

## Adding an NGP version

Only NGP 7.4.778 is supported: `rbr_formats::ngp::SUPPORTED` holds its `NGP.dll` SHA-256, and any other DLL is
refused (`validate`). RSF's 7.5.779 and later releases are checked, then added, like this:

1. `ngp-compat CANDIDATE.dll [--reference 7.4.778's NGP.dll] [--rbz candidate physics.rbz]`
   (`rbr_formats::ngp::compat`: reads found by content, tables and decoded code compared; "reads unchanged" does
   not prove the physics is the same, so step 2 decides).
2. Drives made with that version: record with the harness (as drive1 and drive2 were made with 779), then
   the original comparator and matrix on `ngp-frozen` ([verification.md](verification.md#original-recorded-drive)) must all
   be equal. 779 (RSF's `RBR_NGP_v4.1`, `NGP.dll` 7.5.779.508, sha256 `cf351cdf...01ec`) compares as *reads
   unchanged*: all 25 ranges found (moved up to 0x14140), every table equal, `physics.rbz` identical but for the
   revision line, ~8 % of `.text` new or changed. Known equal only on drive2 attempt 5 (snow, Ford Focus RS WRC 06,
   RSF car 55) against 778's tables; more drives (other cars, surfaces, damage) are needed to add it.
3. Add the hash and version to `SUPPORTED` with the evidence (the compare's verdict, the drives); the launcher then
   accepts the DLL.

## How NGP changes the exe

- Repointed constants are fixed (NGP `.rdata`, `0x1014fbxx`) or state (`.data`, `0x10171xxx`-`0x101767xx`: per-car
  init values, per-step atmosphere). The 33 per-car init floats the step reads are held typed after boot
  (`address::CarTuning`, `notes/physics.md` "Per subsystem"); the atmosphere words and the drag factor are held typed (`address::NgpAir` on `Typed`, retired from the image); its tables stay on the image.
- `.rdata`: `CBase::Parse` replaced in 8 `NTweak` vtables (key parsers); no physics vtable slot changes
  (`StepForward`'s `0x73f994` untouched, the harness hook coexists).
- NGP reaches the original through `0x101109d0` (exe VA -> pristine code). Its trampolines and emit wrappers run
  the original they stand for (`ngp::original_for`); hosts select named callees (`ngp::Call`) and relocate the NGP
  addresses to the snapshot's base.
- `g_7c755c` (collision system): all 21 operands reading it point at a heap variable holding NGP's own copy (list
  built at `0x1008c6d7`). The boot constructs three copies (`stage::layout::init::collision_copies`) and supplies
  their addresses directly in its runtime settings; `stage::layout::CollisionQuery` decodes operands only for
  snapshots.

## Differential locks

- A torque-biasing diff (type 4) of lock `x` sets its lock torque each step to `(r lo - hi) / (r + 1)`, `r = (1 + x) / (1 - x)`,
  at least the preload (`engine_driveline::diff::biasing`). `lo` and `hi` are the outputs' torques with the last step's
  transfer in them, so with axle torque `T` it is `x T / 2 - L` for the transfer `L` in force, and averages `x T / 4`:
  half of what a limited-slip diff of lock `x` holds.
- Measured on the gravel ramp, rear axles at `x = 0.50` slipping at 1000-2000 N m on power, two lock torques over the axle's:
  0.244-0.251 (Focus WRC 06, i20 WRC 2017, Mazda 323 BF).
- The core states what a diff holds, so the import halves these locks and their ranges and the export doubles them
  (`rbr-ngp-car`, `Conv::Lock`). Viscous, mapped and locked diffs keep their numbers.
- Open: a car `fill` makes from a core of its own (the Golf, AC cars) writes its lock as it stands, so NGP holds half
  of it.

## Shape in the code

One behaviour (NGP's): patched ports hold only the NGP arm with NGP state required; unchanged ports keep
their 1.02 vectors at `Precision::Pc24`; NGP ports are SSE, exe ports x87 (`tests/ngp_*.rs`). The step has no
"without NGP" branch: the selectors (`is_ngp()`, `ngp::only()`), the stock tuning values and the fallbacks from held
state to host calls are gone (a build that panicked in each ran the tests and ten recorded drives without a hit).
Every run of the runner opens the NGP scope (`ngp::Scope`), the playback's emit-only path included: the recorded
extra control emits ran without it and read 1.02's VCU tuning (drive2/5 frame 18849; the image is the same with
NGP's). 1.02's own entries that NGP replaces are not bound: `CScratch::Step` (0x5360c0) and `CSpringDamper::Step`
(0x52e090), whose NGP wrappers are bound and run the kernels, and `CDriveLine::SampleBig` (0x50b300, its port
removed: NGP retargets both callers to its own search); none ran on the gate's drives (87M binding runs). The
standalone has no branch on NGP's presence either (the boot fails without NGP). NGP base from the `CCar::CDef` key dict (`Options.ngp_base`; `rbr-step/src/ngp.rs`).

Where NGP's parts live (moves only, no logic change): `spring_damper::bump_stop` (bump rubber, rebound scale,
latch); `tyre::{heat_transfer, inclination, end_slips, step_scale}`; `engine_driveline::{brake, drive_wheels,
axle, diff, starter, engine_output, line_search}`; `car_body::{atmosphere, downforce, ffb_curve}`;
`wheel::tag_blend`; `stage::{material, layout::{material, init}}`. The step's NGP bindings live with the
subsystem that holds the physics they call: `spring_damper` (spring and damper wrappers, `damper_step` tuning),
`tyre` (heat bindings, thermal words, step wrapper, end slips), `engine_driveline::drive_wrapper` (drive wrapper,
axle worker, wheel leaves, curve term, drive line sample, clutch/split/engine tuning) and `::engine_output`
(starter, engine wrapper) plus `::brake_scale`, `car_body::aero` (atmosphere/downforce updates, drag factor) and
`::damage_ops` (damage tuning) plus `::aero_model` and crate-level `models`, `wheel::tuning`, `vcu::vcu_tuning`,
`stage::sample_slot`. What remains in the two `ngp` modules:
`rbr-physics`: `sign`, `layout::car_init`, `layout::runtime` (the drive line's memory side is
`engine_driveline::layout::line_search`, a module of its own beside 1.02's `point_at`); `rbr-step`: NGP.dll's
addresses, `Call`, the binding table.

## Stepping

- `MaxTimeStep` 1/720 s (`0x3ab60b61`, `stage::layout::init::stage_init`); load budget 150 -> 1500 at `0x482bc0`
  (`rbr_gameplay::stage::NGP_LOAD_SUBSTEPS`), 38 settle frames of 40 (to step 1520).
- The stage init writes one of two tables of 2740 words (`ngp::Tables::stage`): the first when `CDef+0x1607c`
  (`PhysicsRevision_NGP`) is 778, the second otherwise. RSF's 7.5.779 with its 779 drives as the first does, so ours
  takes it for 778 and 779 (`stage::layout::init`, `REVISIONS`). Wrong pairing (779 rbz, 778's rule) settles
  apart from step 40 with half standing-start traction; matched, rsf-input1 (Fiesta Rally3, Falstone, 2026-10-25)
  and drive2/2 hold STA1 every step.
- Collision: window `20 * dt` (`0x527447`, `physics_core::step`) and mask `counter & 0x13` (`0x527508`:
  substeps 0, 4, 8, 12 of 32). Ported, not exercised (`SUB_STEPPING` off on every snapshot).

## Stage material table

What `ngp::Tables::stage` writes (dumped from 7.4.778 by a scratch reader over `rbr_formats::ngp::parse`, 2026-12-09):

- Words: `CDef+0x1601c` = 1, `+0x1608c` `MaxTimeStep` 1/720, `+0x160b0..b8` `vecGravity` (0, 0, -9.81), and 144 material
  records at `CDef+0x30 + 0x160 * id`, each `CMaterial`'s fields at their key offsets
  ([physics-lsp-fields.md](../data/physics-lsp-fields.md)) plus an unnamed `+0x1c` (0 / 0.5 / 1 dry / damp / wet).
- `stage[1]` (revisions other than 778/779): every material μs 0.3, μk 0.225, soil 0.24 / 0.18 (142 of 144; two all
  zero), the stock `physics.lsp` placeholders: a car without NGP's revision drives on no grip of NGP's.
- `stage[0]` is a generated table, values to 6 decimals: one dry μs per surface (tarmac 1.1875-1.30, gravel
  0.8625-0.90, dirt 0.76-0.84, grass 0.65-0.70); damp × 0.925, wet × 0.85 of it; sprinkled and covered tarmac 2.5 % and
  5 % under clean; μk = μs × a ratio by family and wetness (gravel 0.84 / 0.82 / 0.80, tarmac 0.80 / 0.785 / 0.77, dirt
  0.85, grass 0.875); soil μs = μs × 0.93 / 0.94 / 0.95; soil μk = soil μs × μk/μs × (gravel 0.925, dirt 0.90 / 0.89 /
  0.88, grass 0.90). Not reproducible from those rules alone: the rounding (mostly half up, 1.0295625 → 1.029562), most
  μk (7 of 34 damp rows exact), material 92 (damp / wet 0.775 / 0.70 of 1.0), and the wet μs of the Medium, Coarse and
  BR2 Coarse gravels, rotated at every depth (Medium's is BR2 Coarse's dry × 0.85, Coarse's Medium's, BR2 Coarse's
  Coarse's). Ice 116 μs 0.1.

## x87 precision

Race steps run on NGP's thread at Windows' default control word `0x27f` (53 bits); vanilla runs at `0x7f` (24 bits,
D3D9). The load's settle runs on the game thread at 24 bits (`ngp-cw11`). `rbr_physics::fpu` holds the precision as
thread-local state (`fpu::set_precision`, scoped `Precision::scope` / `with_precision`; PC=53 until set); the pure
host sets it from the app state, the retired emulator took it from the snapshot (a 1.02 snapshot ran
at PC=24). At 53 bits an x87 chain rounds once at its store and st0 returns stay doubles, so such ports take a
53-bit path (`fpu::round_x87`). Files still rounding to 24 bits unconditionally are fixed as runs reach them.

## Atmosphere

`0x1004b5a0` (`car_body::atmosphere`), every engine step, from h = car z (`+0x148`), f32 with `pow` in double: T =
293.15 - 0.0065 h (`10171adc`), p = 101300 (1 - 0.0065 h / 288.15)^5.255 (`10171ad8`), rho = p / (287 T)
(`10171ae0`), `101767c8..d0` = 1/p, 1.15 p, 0.9871668 p. Weather does not enter. Read by the engine and heat
models. Drag factor `1017147c` = 0.5 rho / 1.20407. Checked on Tanner (z 684.1458: p 93349.91, T 288.7030). The six words and the drag factor live in `NgpAir` on `Typed`, built from the values `ngp_init` computes and retired from the image; `apply_atmosphere` and the downforce update write them there.
The coefficients (standard atmosphere, ideal gas; `.rdata` `0x10148a48..0x10148ad4`) are built in with 778's bits,
not read from the DLL (2026-12-09); the temperature lapse is one f32 step below 0.0065 (`0x3bd4fdf3`).

## Controls under NGP

Filtered input to the car (`rbr_gameplay::control`: `CarControl::ngp`, `ngp_direct_gears`, `live::poll`;
`rbr_recording::input`): NGP's singleton (`0x10177c88`) handles `CSigCarControlFiltered` (`0x1008e8a0`) with
unquantized channels, mapped flags, a gear select only when it differs from the drive's gear, then
`CCar::UpdateSeed` `0x4e91f0` and its own listener walk. Inline when byte `+0xd` is 0, else on an asio strand
(untested). NGP's `NotifyFilt` emits only in replay mode, so replays stay quantized.

- IGNITION is level-triggered (> 0.99, payload word 7 -> `CDrive+0x50`); the starter (`engine_driveline::starter`) cranks
  while held 0.5-2.5 s, timed by `QueryPerformanceCounter` in the game and simulation time in the port (they
  differ off real time). Reference
  drives must not press ignition (the test install starts idling, ~105 rad/s).
- Start hold: while car `+0x1670` > 0 the input is a fixed control (handbrake 1), ~1360 steps after step 1520.
- Clutch help (`LaunchClutch` `0x5375b0`): per-car engine speeds (`10171ae4`/`10172338`, 89.0/99.5 rad/s for the
  Celica; stock 200/275) make it an anti-stall at idle; rev cut margin `10171ab4` (25 rpm for 300).
- Input: NGP does not patch the filter (0x48c500); under RSF the grid is the built-in one or the profile's (see
  `notes/gameplay.md`, Input filter). With `threaded` the poll runs on NGP's input thread at `inputRate` (1000 Hz,
  `0x1003c650`); ours on its input thread at the bindings' rate.
- A controller that stops answering (ours): the game holds its last values; ours lets its controls go
  (`poll::Device::release`), pauses the drive and names it until it is back (`App::pause_for_lost`). Its force does not
  come back with it: the force thread opens the wheel once a drive (`ffb::run`).
- Unconfirmed without an NGP live recording: the direct gear action value (the binding's +0x30 raw value vs the
  viewer's pad value), the gear in use as the last sensor data's rather than the current step's, the threaded
  poll's timing, and the profile grid's effect on the payload.

## Load path

All in `rbr-standalone --boot --ngp-physics`:

1. Files: `*_NGP` keys go through the stock parser (keys below); `ntweak::plan`/`apply` are NGP's. NGP's load
   edits (`engine_driveline::layout::engine_def::NGP_WORDS`, `ntweak::plan`, `tyre::layout::construct`,
   `CBrakesPage::vf48` in `load`: `scripts/gen-engine-def.py`): `CEngine::CDef` gains `+0x2830` (`TorqueCut_NGP`,
   +0x2820 a `CRealPair`, `0x50f247`) and two zeroed defaults; `BrakeWearLimit_NGP` (`+0x58c`) uses NGP's `CUnsigned` reader
   (value plus up to 30 unnamed floats into `+0x59c`); `CTyre::CDef` leaves `+0xdc`, `+0xfc`, `+0x10c` at 0;
   `CBrakesPage::vf48` returns at once. Test: `ngp_definitions_match_the_game`
   (`crates/rbr-physics/tests/load_defs.rs`, `RBR_NGP_PHYSICS`, `RBR_NGP_LOAD`).
2. Per-car init and `.data` fill (`ngp::layout::car_init`: `0x1003f5b0`, listener `0x100f06b0`, tyre copy
   `0x100f1690`; heap idle table `0x101767e8` and speed ring `0x101767b0`; damage push `0x4f13a6` to 11000 x `r`;
   maps `EngineType_NGP` 11 to 1). Checked word for word against an NGP run's load dump (the tool, `ngp_init_diff.py`, is retired).
3. Not ported: the car CRC check (anti-tamper, not a load result): CRCs the loaded values (`0x100e88e0` mode 1,
   `0x10041810`) against `CarId` (car def `+0x44d0`), on a mismatch sets the drive def's gear count `+0x654` to 3;
   the frame listener `0x100f1780` then calls `abort()` (`0x100ef4b0`) in gear `>= +0x654` above `40 + rand() % 20`
   km/h, and one call in 300 re-CRCs (`0x100eece0`, mode 2) and aborts on a change.

| Per-car `.data` words | From (`base` = 0.5712 / `InverseMass`) |
| --- | --- |
| `1017130c`, `10171310`, `10171314` | base x 0.625, 1, 5 (`r` x 500, 800, 4000: damage, FFB rumble) |
| `10172ca8`, `10172f58/5c/64`, `10172f60` | base x 33.75, 35, 75, 1000; 1 / (base x 40) |
| `10171aa0`, `10171aa4`, `10171acc`, `10171ad0` | `MaxTorque_NGP` (integer) x 1, 3, 1.3, 13 |
| `1017234c` | `BrakeCoefficient_NGP` / 100 |
| `10171a90` | axle split: 0.5, or type 7 split % (`+0xe48`) / 100, max 1 |
| `10171470/74`, `10171478` | convection (`+0xe58`/`+0xe68`, else 6), `RelaxStep` rate (`+0xe78`, else 800) |
| `10171300`, `10171304`, `10171308` | wheel probe fill and pose (`ProbeTuning`, `WheelTuning`; 1.02 0.4, 0.15, 0.2) |
| `10176934` + `0x314` per wheel | `HubOffset_NGP`, `TreadWidth_NGP`, `CarcassWidth_NGP`, `SideWallHeight_NGP` |

Boot check: `ngp-hf-11.bin` (stage 11, slot 5), settle 38/38 and all 1,962 driving steps of 2,000 equal. Recordings
made before the harness hook fix (`cov-*`, `ngp-load11c`, `ngp-s0-11`, `ngp-cw11`) miss `UpdateMrr`'s `UpdateSeed`
call (car step count, drive words `+0x48/4c/7c/80`, `car+0x864` start at 0).

## NGP .lsp keys

All 421 NGP files parse with `lsp::parse` unchanged: 153 new `*_NGP` keys, 15 new materials
`Bendable_01..15_NGP` (ids 201-215, read from the DLL); test `all_ngp_lsp_keys_resolve_or_are_ngp`
(`crates/rbr-formats/tests/lsp_keys.rs`, `RBR_NGP`). Every key, member and replaced stock key:
[data/ngp-lsp-keys.md](../data/ngp-lsp-keys.md).

- Renames (`0x10060db0`): 41 stock records get NGP names (`Gear0OptionsMin` -> `CenterDiffMapLockPctMin_NGP`).
- Extended tables: for 8 classes NGP copies the stock table into `.data`, renames and appends records (stock
  format `{name, 0, member / 4, 0}`) and points the class dict (`+0xc` table, `+8` count) at the copy.
- Shared members: `DriveTrain_NGP` = `DriveType`, `EngineType_NGP` = `Turbo`, `Tq_xx_NGP` = `VExx`.
- `SubTics` (-> `reserved_NGP`) and `vecDriveAxleJointPos_VF` (-> `vecPosOffset_NGP`) are renamed but NGP's files
  still use the old names, so the parser skips them.
- `Features_NGP` (`r_*`): drivetrain type + diff types x 4096 (centre, front, rear) + feature x 65536 (0 2/3-way
  dampers, 1 4-way, 2 progressive bump stops); the def's packed word `+0x640` (`engine_driveline::diff`).

## Replacements

Of the 65 retargeted physics calls, 18 are emit wrappers (1.02's fan-out) that run as their 1.02 emits. Each NGP
target's binding in `rbr-step/src/ngp.rs` names the NGP address, the function it replaces and the Rust port
(`crates/rbr-physics/src/ngp/`); the exe ports' NGP-changed constants are in each port's docs, and the engine
direct calls in `crates/rbr-physics/tests/ngp_engine.rs` (`scripts/ngp-engine-vectors.py`).

### Engine wrapper

Death and idle-table lookup (`1004b8e0`, jmp `0x4e6657`): `rbr-step/src/ngp.rs` (`engine_wrapper`,
`engine_dies`), `engine_driveline::engine_output`. Every car
has 10-15 idle knots (42 community cars, `physics.rbz` 13-15); 0 and 1 come only from patched snapshots.

Engine model hook (the first part of ReRBR experimental physics (built on NGP 7), `rbr-engine`,
`notes/engine-model.md`): with a model set on the runner (`rbr_step::models::Models::set_engine`, `rbr-standalone
--physics experimental`, whose profile names each system's model, `rbr-standalone/src/profile.rs`) the running engine's torque is the model's,
whole (not over 1.05), in place of `ngp_engine::torque`; wear, death, the ring block, the atmosphere, `Sim8E20` and the not-running
return stay, and the speed ring moves as NGP's formula moves it (idle model only), giving the model the stall. Inputs:
air pressure `10171ad8` and temperature `10171adc` (`apply_atmosphere`'s order), engine temperature `CState +0x23c` (K,
358-363 on slot 5's idle and rev, new every tenth step). With none set the code is NGP's (rsf_compare drive2/5 84084).

Tyre model hook (the second part, `rbr-tyre`, `notes/tyre-evidence.md`): with a model set on the runner
(`rbr_step::models::Models::set_tyre`), the tyre step (`rbr_physics::tyre::step`) asks it after the slip phase, with
NGP's sliding solve already done, and blends its patch forces in by its weight (`rbr_physics::tyre::model::apply`):
deflection `-(soil + Fy)/(cos·k_lat)` and torsion `-(R·Fx + soil)/k_tors`, so `solve_forces` gives the model's forces;
trail, phases and friction forces likewise. Below 2 m/s `solve_forces` takes the model's weight and moves its damping
factors and trail scale toward 1 by it; NGP's hold torque stays unless the model answers with a torque about the
normal (`ForceOutput::normal_torque`), which replaces it by the weight. With none set the code is NGP's.

Aero and drivetrain loss hooks (ours, both experimental profiles; `notes/engine-model.md`, "Open";
`notes/tyre-evidence.md`, "The experimental profiles' aero"): with an aero model set on the runner
(`rbr_step::models::Models::set_aero`, `car_body/aero_model.rs`) NGP's downforce update takes its factors on the file's downforce,
front and rear, and on the drag; with a loss set (`Models::set_four_wheel_drive_loss`) the drive wrapper's
`after_loss` takes it in place of a four-wheel-drive car's smaller `DriveTrainLoss_NGP` (types 6 and 7, on the positive
drive gain as NGP's). With none set the code is NGP's (rsf_compare drive2/5 84084).

### Unreachable guards

The bindings in `rbr-step/src/ngp.rs` keep these as declines:

- another idle-table class: the table's only writer (engine init `0x1004ae53`) always builds vtable `10148930`.
- speed-ring growth: the ring is written by its static init (`0x100019b2`, map 32, 107 entries), the zeroing
  `0x1004b3b1` and the step's pop-then-push (`0x1004bb2e`); growth needs a map of 27 or fewer.
- settings or game object not made (`0x10013cd0`, `0x10011cb0`): order-of-construction guards (made on
  every NGP snapshot, load step 0 too). NGP itself does not null-check them (`0x100472be`, `0x10059fa5`,
  `0x10059fb8` would fault).
- axle blocks/packs out of range, a wheel's pack past the axles: packs `[1,1,2,2]` and pairs `[[1,2],[0,1],[2,3]]`
  are `CDrive::CDef`'s constructor defaults. No stock or NGP key sets them, and every snapshot has them.
- curve state not a wheel's: the only caller (`0x50a2a8`, `Step1E0`'s wheel loop) passes wheel states 0-3.

## Force feedback

One constant force from the steered wheels' torque, per step then per frame (`car_body::steering_ffb`,
`rbr_gameplay::ffb`): `StepEngine` 0x4e9930 clears `+0xadc`; `M3DD30` 0x53e780 adds each steered wheel's torque
about `+0x9a0` times `+0x9c0`/`+0x9c4` (`inv_arm`, `inv_rack` from 0x53b900; names inferred). Norm (`FfbNorm`
0x4e76c0). Per frame `EmitForce` 0x491930 -> `E28_GetFFBVal` 0x4c5f90 -> `m = trunc(-10000 x)` -> `SetFFBValue` 0x4c6b40. Rumble
(`HandleDamage`, `HandleNoise`) never reaches DirectInput.

NGP keeps the torque and gate and changes the curve and output (`car_body::ffb_curve::curve`, NGP's `0x10042120`; `sensitivity`,
`rbr_gameplay::ffb::{magnitude, dead_zone, racing_gate}`, `rbr_input::ffb::Wheel`; launcher `[ffb]`,
`rbr-standalone --ffb-sensitivity G,T,S`, `--trace-out` `.ext` vs the archived `harness/rsf_compare.py`):

- The racing gate's exe detail, past `0x5403e0` case 0xb (`0x5407b2`, called from 778 `0x1003c3eb`): it holds when `[[0x8951d0] + 4]` is set
  (not traced), or in app state 1 with FFB on (`0x1660ed4`) and `0x5fe390(0)` on `[0x167ea70]` (slot 0 not running,
  `+0x24 != 2`, or past its end `+0x4`; not shown to be the start timer). Ours gates on app state 1 alone, where
  the drives open it (cachy wheel trace, autopilot: 0 through load, countdown, after finish).
- Between attempts NGP sends the previous attempt's last stored force: the gate opens about 9 ms (8 sets) before
  the first driving StepForward (the last step's EmitForce ran in drive2/4, not in drive2/5), then the first step's
  own; 0 before (drive2 attempts 2-6). Ours sends the step's own (one 1.4 ms record the wheel thread did not
  reliably send on cachy; carrying it took a flag and a record field). `rsf_compare` classes it "carried (not
  copied, by decision)" against the recorded car's last two magnitudes (`ffb.last`).
- After a hitch the stored force stays until the burst's last step (drive2/4: 0.4 s, ~300 steps); ours sends each
  step's own. EFF1's QPC is taken after the call returns (e2e2 step 9466, 16 ms: sends the `x` of step 826 = ours
  at 9456); sessions from the plugin of 2026-10-21 on hold the call's QPC (`qpc_call`).
- Steering force travels in FFB1 (`rbr_recording::ffb`), not HUD2.
- Ours: the viewer's pause menu and end page hold the wheel at 0 (`Wheel::set_paused`): a step record already on its
  way when the process pauses would otherwise set the last driving force again.
- Per car (ours, 2026-11-03): each car's own sensitivities live in the launcher settings' `[ffb_cars]`
  (`rbr_input::ffb::CarSensitivity`, by the car's key: the launcher's `--car-key`, a pack car's `pack-<pack>`;
  an older `[ffb]` `sensitivity_car<id>` reads as `rsf-<id>`, which the launcher moves to the pack key), set on the launcher's Controls page ("Force feedback per car", with a one-off import of
  `rallysimfans_personal.ini`'s) and on the pause menu's Force feedback page (`hud::ffb_page`, the drive's surface
  only). The launcher passes the car's own as `--ffb-sensitivity`. A change in the pause menu takes effect at once in
  the viewer: FFB1 carries the surface NGP's car took its percentage by (`def + 0x44c0`, `car_body::ffb_curve::surface`; snow on
  map 11, live test), and the wheel reshapes the force from the percentage the car started with `p0` to the new `p`,
  `1 - (1 - |f|)^(p0 / p)` (`ffb::reshape`, exact for NGP's curve: `S` scales by `p / p0`); NGP's car keeps `p0`
  until the next drive, restarts included. A Yaris (RSF car 107) at the global 280 % gravel was heavier than RSF's
  own 352 % for it (user report, 2026-11-03).
- Steering load (ours, 2026-11-08; `rbr_input::ffb::load`, `Loads`, `[ffb_load]`): tracked and shown, never applied
  (user decision 2026-11-08: no setting changes by itself).
  - Why: the cars' steering torque differs about 4× at the same grip. r40 circle on map 85 tarmac, 24 RSF cars: the
    filtered `T` at 0.5 g is 44 (Porsche 911 SC RS, S 75) to 182-184 (Fiesta and GR Yaris Rally2, S 105); at 100 %
    the force there is 0.73 (Escort Mk II) to 0.99; the steps above 0.3 g with the force over 0.95 are 0 for the
    classic cars, 0.36-0.46 for R5 and WRC, 0.75-0.89 for Rally2 and Rally3 (local scripts `ffb-cars/runs.py`,
    `analyse2.py`; `S` per car `ForceFeedbackSensitivity_NGP`, 75-130).
  - Statistic: `x = |T| 100 / S_car = (p0 / 100) ln(1 - |f|) / ln 0.975`, from FFB1's force `f` at the started
    percentage `p0` (`|f| ≥ 0.9999` skipped), over kept frames (live NGP drive, racing, not paused, not a replay,
    above 10 m/s). The force at any percentage `p` follows from `x` alone: `1 - 0.975^(100 x / p)`. Smoke test
    (viewer, Fiesta Rally2, 417 tarmac, autopilot): the same `x` (p90 96.6) at `p0` 250 and 353.
  - Stored per car and surface (`<car key> <surface> = ...`): tenths of a second per bin of 5 in `x`, 0-400 and one
    bin past it. A drive with 20 s kept adds its own at its end (stage result, restart, exit); past 600 s the sum is
    scaled down to 600 s, so recent driving weighs more. Not split by physics profile (the brush's torque is about
    10 % lighter).
  - Shown (pause menu, Controls page): "maxed out" is the share with the force over 0.95 at the sensitivity shown;
    "suggested" (a hint, set only by the player's "Use suggested") puts the 90th percentile at
    force 0.65 (`load::TARGET`; `p = 100 x ln 0.975 / ln 0.35` ≈ 2.412 x, to 5 %, within 10-500 %; 0.5 and 3.653 x
    before 2026-11-12). Check (autopilot,
    map 41 tarmac and RSF 104 gravel, 6 cars, 150000 steps, `stage_runs.py`): the p90 is 0.66-0.75 (tarmac) and
    0.70-0.84 (gravel) of the car's circle `x` at 0.5 g, within about ±10 % against the raw 4×.
  - Why 0.65 (user decision 2026-11-12, from the 22 car and surface loads of 20 s or more in
    `launcher-settings.ini`): the user's own settings put the p90 at force 0.50-0.82 (median 0.63) with the wheel
    maxed out 0.4 % of the time at most; at 0.5 the suggestion was above the setting in 19 of 22 (1.0-2.0 times it)
    and at the 500 % cap in 6. Under 1 % maxed out is reached at 80-315 %, the p90 then at 0.81-0.90. At 0.65 it is
    above the setting in 8 of 22 and at the cap in 1, the wheel maxed out 0.4 % at most at the suggestion; the
    page's advice reads good for 18, lower for 3, raise for 1.
- Smoothing (ours, 2026-11-12; `rbr_input::ffb::smooth`, `[ffb] smoothing`, 0-10 ms (user, 2026-11-12), default 0 = NGP's own, the
  levels sent unchanged): one pole on the magnitude in the wheel thread, by the thread's measured interval, before
  the dead zone; a pause drops it to 0 at once. Set on the launcher's Controls page and the pause menu's Force
  feedback page (live, `Wheel::set_smoothing`), for every car.
  - Why: NGP's force carries bursts of 10-20 Hz at about ±0.1-0.15 of full force under a smooth steering input
    (drive2/5, Focus WRC 06 on snow, S 280, above 5 m/s, 720 Hz trace: rms 0.044 at 8-30 Hz and 0.053 at 3-8 Hz
    against 0.43 below 3 Hz; 12.6 reversals/s over 0.05). RSF sent the same values (`rsf_compare` ffb, exact), so it
    is NGP's.
  - Effect on that trace (thread at 1.08 ms; 8-30 Hz rms over NGP's, reversals/s over 0.05): 5 ms 0.90, 8.8; 10 ms
    0.73, 6.5; 15 ms 0.59, 3.7; 20 ms 0.49, 2.9; 30 ms 0.36, 2.0. Below 3 Hz the rms stays within
    1 % (0.4286 to 0.4267); the force trails by about the value. Two poles at the same lag did no better. Not tried
    on a wheel.
- Linearity (ours, 2026-11-12; `rbr_input::ffb::shape`): the wheel's force is that share of a line in the steering
  torque and the rest of NGP's curve. The line is `0.65 x / x(0.65, p)` from the curve inverted, equal to the curve
  at force 0.65 (`load::TARGET`) and held at 1 from 1.54 times that torque, where the curve gives 0.80. Since
  2026-11-13 (user: two models, NGP's without a linearity control or the force from the tyres mapped straight) it is
  no setting: 0 with NGP's force, 100 with the force from the tyres (`Options::linearity`; an older `[ffb] linearity`
  is ignored).
  - Why: the curve flattens what the steering loses towards the limit of grip (a quarter less torque from force
    0.65 is 16 % less force, from 0.82 12 %, from 0.95 6 %); the line keeps it whole, is lighter on small loads and
    reaches full force sooner.
  - The sensitivity still sets the level (both meet at 0.65). The page's graph, "maxed out" and advice follow the
    linearity (`load::shaped`, `load::maxed_from`), and the suggestion (`load::suggested`) is the p90 at 0.65 raised
    by 5 until the wheel maxes out under 5 % at it, so "raise to X" never names a percentage that still maxes out
    often. The HUD's force and the stored load stay NGP's. Not tried on a wheel.
- What the steering torque is made of (measured 2026-11-12 with a per-frame breakdown read at the wheel step's
  `AddADC`, since removed with its `--ffb-breakdown` and `--ffb-aligning` trial flags (user, 2026-11-12); the code is
  commit 515cf023's `rbr-standalone/src/steer_log.rs`):
  - Each steered wheel's add splits along the contact's axes into the lateral force's part (with the tyre's moment
    about the rolling direction: the caster trail), the longitudinal force's (the scrub radius), the vertical
    force's (the axis's inclination) and the tyre's moment about the normal (its aligning moment). Autopilot,
    `--car 2`, r40 circle on map 85, 30000 steps: the parts add up to the add within 2e-4; above 12 m/s the lateral
    part is 0.77 of the sum, the aligning 0.30, the vertical -0.075, the longitudinal 0.01; mechanical trail
    25-40 mm, pneumatic 10-17 mm; the tyre's torque is about the hub (at rest its 750 N m is the lateral 2486 N
    times the radius).
  - Units (from the keys, not measured): the sum is the rack's force, N (`inv_arm` 1/m, `inv_rack` the rod's
    cosine); `SteeringRackRatio` is the rack's travel per turn of the steering wheel, m (`wheel_rotation::car_degrees`),
    so the torque NGP's curve takes is 2π times the N m at the rim with the car's own lock. Consistent
    for `--car 2`: gain 9.56 /m times 0.0467 m per turn over 2π is 1/14.1, a 14:1 steering ratio.
  - A sensitivity per car from the car at rest (checked 2026-11-12, not built: the user keeps the manual
    sensitivity with its hint, and wants nothing learned from driving applied by itself): front axle load times
    (the caster trail at rest + 21 mm for the tyre) times gain times rack ratio over the car's `MaxFFTorque` scale.
    Against the user's stored loads (18 pack cars; p90 of the torque ratio): one scale per surface puts the p90 at
    0.76-1.15 of the cars' mean on tarmac (16 loads, cv 10 %; 0.52-1.78, cv 34 %, without it) and 0.83-1.18 on
    gravel (8 loads, cv 11 %; 48 % without); tarmac's scale is 1.4 times gravel's. The 4WD cars' drive torque
    through the scrub radius is not in it (up to 23 % of the sum on the circle).
- The force from the tyres (ours, 2026-11-13; `rbr-standalone --ffb-tyres MM`, `tyre_ffb.rs`; the launcher's Settings
  > Experimental "Force feedback: From the tyres", `[ffb] tyres`, passes 25 mm; since 2026-12-12 every NGP car takes
  its own levers (below) and `MM` is only the physical car's fixed trail; the viewer maps it as a line when
  its live command has `--ffb-tyres`; records are kept): AC EVO's way in place of NGP's torque sum and filter. The
  user drove it 2026-11-13 and preferred it to NGP's. The player's page: `docs/force-feedback.md`. Its `finalFF`
  (shared memory, GT4, MX-5 ND2, A110 S) fits `a Mz + b Fy` of the front tyres with `b / a` 36-45 mm, linear, no lag,
  clipped 1-5 % of the time. Ours: each front tyre on the ground gives `sgn(v_long) (pneumatic trail + MM) F_lat`
  about the contact normal (the tyre step's sign, right for the mirrored right-hand frame; below 1 m/s `v_long` in
  its place, as at rest the sign turned with the contact speed's noise and the wheel shook), its world vertical part,
  times `|inv_arm inv_rack|` and `|SteeringRackRatio|` (the Alpine A110 RGT pack has both negative), through NGP's
  curve, so the sensitivity, linearity (100 % is AC's line) and steering load apply. Read after the step, never
  written; `--trace-wheels` adds `tyres` (at 25 mm) and `aligning` (at 0).
  - Shape (r40 circle on pad-tarmac, autopilot, torque over its peak by front slip angle; AC EVO's: peak 4-6°,
    1° 0.31-0.40, 10° 0.68-0.89, aligning share at small slip 0.40-0.45): at 25 mm the peak is 4-6° for the
    Fiesta Rally2 and the A110 RGT under the NGP and brush tyres (NGP's own torque: 6° and 10° under the NGP tyre),
    1° 0.47-0.57, 10° 0.69-0.86, the share 0.41-0.47. At 40 mm (AC's fit) the share is 0.30-0.35 and 10° 0.79-0.92:
    our pneumatic trail is shorter than AC's, so less mechanical trail gives its shape.
  - Level against NGP's torque (median above 8 m/s): at 25 mm 0.73 of it for the Fiesta, 1.12-1.16 for the A110
    (its caster trail is short); the per-car sensitivity takes it up. Not tried on a wheel.
  - NGP's own caster trail by car (2026-11-23; `--autopilot --circle -260,120,40` on track-85_M, 24000 steps, with
    `--steer-breakdown`; `w_lateral / (w_gain w_fy)` over hub `|fy|` past 1500 N, both fronts, the 102 cars of the
    user's added-cars folder): median 24 mm (p10 21, p90 38, 15-43), so the fixed 25 mm is the typical car's. Long:
    the Rally2 and Rally3 Evo cars, the S2000s, the kit cars, the Punto S2000 (37-43); BMW M1 and M3, Porsche 911
    GT3, Fiat 131 31-37. Short: Favorit, Trabant, Wartburg, Skoda 130 15-18. Within a car it spans about 2 times
    over the circle (p10-p90 e.g. 11-31 mm). Pneumatic trail there median 14 mm (6-19). At a car's own lever the
    level against 25 mm is 0.72-1.46 (sensitivity takes it) and the long-trail cars' aligning share falls to
    0.26-0.28, AC's 40 mm shape, with less of the lightening.
  - The car's own levers (ours, 2026-11-23; `tyre_ffb::Levers`, always with `--ffb-tyres` since 2026-12-12, the
    `--ffb-levers` flag, `[ffb] levers` and the pause menu's Steering levers row removed): the fixed trail's moment
    replaced by each front wheel's lateral force (the hub's along the contact's `y`) at the contact one tyre
    effective radius under the hub, about the steering axis (`steer_parts::caster`, the lever within ±0.1 m), from
    the frame's last step's kept adds, faded below 1 m/s; the pneumatic trail's moment as before. NGP's own lateral
    part (the tyre's moment about `x` in place of radius times force) agrees in steady cornering but carries the
    hub's other moments: sliding sideways and on impacts it gave levers to 66 m. Against the fixed 25 mm (breakdown
    `levers`): circle level 0.84 (Favorit) to 1.30 (Fabia S2000), corr 0.90-0.99, the peak at the same 4.5-5.5°;
    the user drives 0.84-0.92 overall, by steering input (fraction of lock) 0.95-1.04 under 0.1, 0.71-0.87 at
    0.5-0.8, 0.30-0.50 at full lock on tarmac and gravel (snow 1.31, countersteer); 8-30 Hz rms 1.05-1.33 times;
    under 1 m/s p99 0.03-0.63 against the fixed 0.01-0.43 and NGP's 0.06-0.85 (the two fronts' resting lateral
    forces cancel less as their levers differ at lock). Physics PASS with it in the build (drive2/5, drive1/2,
    rsf-test1/1, rsf-test2/1). Not tried on a wheel.
  - Front lock-up (2026-11-23; breakdown `tK_kappa` = slip velocity along the rolling axis over the contact's
    longitudinal speed, at least 1 m/s, 1 locked; `tK_phase` 2 sliding): the force goes light as the fronts lock.
    Autopilot full brake mid-corner on the r40 circle (Escort Mk II, Fiesta Rally2, 208 Rally4, Fabia R5 evo, Stratos;
    tarmac from 15 m/s, gravel 345 from 12): on tarmac from 0.67-0.96 to 0.26-0.47 within 0.1-0.2 s, back to
    0.6-0.8 as the locked fronts' slip angle grows to 6-9 deg (Fy/Fz 0.2 to 0.4-0.5, the trail's 25 mm on the
    sliding force); on gravel from 0.44-0.64 to 0.05-0.21 and stays. Threshold braking (`--brake-slip 0.1`, kappa
    0.05-0.06) keeps 0.69-0.97 on tarmac. User drives (above 8 m/s, brake past 0.3, front slip 2-8 deg), by the
    larger front kappa: tarmac drive1/2 0.79 (under 0.05), 0.74, 0.48 (0.15-0.4), 0.33 locked (2.2 % of braking);
    gravel rsf-test1 0.47, 0.49, 0.29, 0.12, 0.11 locked (17.7 %); snow drive2/5 0.61, 0.55, 0.40, 0.28 (0.4-0.8;
    1.4 % locked). So lock-up needs no cue of its own. NGP's torque does the same on tarmac and swings ±0.9 on gravel.
- NGP's torque unfiltered and mapped as a line (ours, a trial 2026-11-21, dropped 2026-11-22 at the user's call):
  the last step's `rack_ratio * steer_torque_sum` (`+0xadc`, cleared at each step's start, read by
  `UpdateFfbTorque`) through NGP's curve without the filter's blend. The filter is light (blend 0.5-0.7 a 7 ms step:
  a time constant of about 6 ms above 13 m/s, 10 ms at rest), so it mostly swapped NGP's curve for the line.
- The torque's parts over recorded drives (2026-11-21; `rbr-standalone --recording .. --steer-breakdown FILE`,
  `headless/steer.rs`, a CSV row per step from a read-only hook at the wheel step's `AddADC`; the parts add up to the
  car's sum within 8e-5; physics PASS with it on for drive2/5, drive1/2, rsf-test1/1; rsf-test2/1 stands still). A
  row is a 1/720 s step (NGP's `MaxTimeStep`, one a recorded frame; until 2026-11-22 these were read as 7 ms, which
  put every time and frequency off 5 times: corrected below). Above 8 m/s, both fronts down, sizes over the p90 of NGP's |torque| (snow drive2/5, gravel rsf-test1, tarmac
  drive1/2):
  - Longitudinal (scrub radius): the front wheels' difference in braking or drive force, `lon = c (fx0 + fx1)` in the
    mirrored contact frames (`c` 0.038-0.041, R² 0.57-0.91 without impacts). Braking: median 0.17-0.21, p95 0.29,
    0.90, 0.51 (left-right `fx` p95 6.7-10.3 kN); under power median 0.05-0.10, p95 0.23-0.45. Impacts (one wheel's
    `fz` past 10 kN or `|fx|` past 8 kN, 0.4-1.4 % of steps) reach 2-12 times the p90.
  - Vertical (axis inclination): rms 0.09-0.15, p95 0.13-0.46, 0.09-0.36 of its variance at 3-30 Hz. At rest the two
    wheels' cancel (rsf-test2: 218 and -196).
  - 8-30 Hz rms over the p90: NGP's total 0.081, 0.239, 0.168; the force from the tyres (over its own p90, which is
    0.96-1.03 of NGP's) 0.066, 0.157, 0.140. Of NGP's parts the longitudinal has 0.085, 0.122, 0.060, the lateral
    0.036, 0.086, 0.073, the aligning 0.037, 0.074, 0.079, the vertical 0.034, 0.057, 0.042. At 40-150 Hz NGP's total
    has 0.051, 0.081, 0.121 and the force from the tyres 0.033, 0.058, 0.089.
  - A braking and drive pull on the force from the tyres (the longitudinal part, soft-limited at 0.4 `S`, smoothed
    over a pole meant as 25 ms that ran as 5 ms, the step taken as 7 ms; tried 2026-11-21, dropped 2026-11-22: not felt on a wheel). Under braking it moved the force after the curve by a median
    0.07-0.10 of full scale, and pointed with the cornering force 81-95% of the time (the loaded outer wheel brakes
    harder, its scrub moment centres the wheel), so it only made braked corners heavier. The distinct tug, braking with
    one side on looser ground, was rare in the drives.
  - The rear letting go (2026-11-22; the breakdown's `tK_alpha` columns, the right-hand tyres' mirrored; slides where
    the rear's slip angle passes the front's by 3 deg from below it in the 0.7 s before, held 0.3 s, above 12 m/s): 10
    on snow drive2/5, 3 on gravel rsf-test1, none on tarmac drive1/2 or in the gate's driverless playbacks. The
    rear's slip rises past the front's, then the front's falls (snow 10.6 to 4.9 deg in 0.4 s, gravel 7.0 to -4.6),
    the driver countersteering meanwhile. The force from the tyres after the curve, from 0.1 s before: snow 0.53 to
    0.30 at 0.8 s after; gravel 0.46 to 0.05 at 0.1 s, then with the car's swing back to -0.41. NGP's torque does the
    same (snow 0.43 to 0.12). By front slip the force is flat on snow from 3 to 12 deg (0.53-0.59) and rises steeply
    below 3-4 deg on all three.
  - The road's texture (ours, 2026-11-22, a trial; `rbr-standalone --ffb-surface W` with `--ffb-tyres`,
    `surface_ffb.rs`; the launcher's Settings > Experimental "Road texture", `[ffb] surface`, passes 1): per step the
    front wheels' longitudinal and vertical parts times the rack ratio, one pole each at 30 Hz (low-pass) and 5 Hz
    (high-pass), soft-limited at `0.3 S` (`L tanh(x / L)`), times `W`, added to the torque before NGP's curve; fed the
    runner's kept adds at each `wheel_force`. A front wheel's surface (the breakdown's `tK_class`, `tK_mu`, `tK_soil`):
    tarmac class 2 mu 1.26 soil 0, gravel 1 0.79 0.015-0.018, grass 5 0.63 0.025-0.030, snow 3 0.85 0.013; on
    tarmac drive1/2 a front wheel is off tarmac 14 % of the time above 10 m/s, 76 % of its changes one-sided, and the
    force from the tyres barely moves at them. The texture's change to the force after the curve, median rms of 0.25 s
    windows: fronts on tarmac 0.016, snow 0.015, gravel 0.054, one on gravel and one on tarmac 0.040, gravel and
    grass 0.070; at 5-30 Hz 68-73 % of it on gravel and tarmac, 50 % on snow; p99 0.25-0.32, at the limit on
    0.00-0.44 % of steps. Not tried on a wheel.
  - The grain below the mesh (ours, 2026-12-07, part of the trial; `surface_ffb.rs` `elevation`, `steer_parts.rs`
    `vertical_lever`): per front wheel a synthetic elevation profile under the 2 m the mesh already carries (its median
    triangle edge is 2.5 m on track-11_O, 41_M and 54_E, measured in-repo, fact), deterministic in the travelled
    distance (replays and recordings agree; an offline replay of the algorithm predicts the measured change at
    r = 0.89). Spectrum ISO 8608 `G_d(n) = G_d(n0) (n/n0)^-2`, `n0 = 0.1` cycles/m (fact: ISO 8608:2016, whose class
    geometric means are A 16, B 64, C 256, D 1024 x10^-6 m^3); `G_d(n0)` tarmac 32 (A/B, inferred), snow 64 (B,
    guess), gravel 512 (C/D, inferred) rising to 1024 (D) in deep soil (guess), grass 1024 (D, guess), rock 512
    (guess), else 256; paved well below unpaved is the textbooks' split (e.g. Wong; inferred for rally surfaces, which
    have no ISO class of their own). Slope -2 within 0.25 and level within 15 % in unit tests. Through the tyre's
    vertical stiffness (the car's own, 224 kN/m on the Evo IX) bounded by its load, the inclination lever and the
    rack ratio, the two fronts' difference, through the same band and limit at the same weight. Above 8 m/s, both
    fronts down, median rms after (before): tarmac 0.0236 (0.0231), snow 0.0193 (0.0165), gravel 0.0607 (0.0538),
    gravel+tarmac 0.0613 (0.0604), gravel+grass 0.0711 (0.0652); the synthetic fills 10-30 Hz where the mesh falls off
    (on tarmac 77 % of the synthetic at 10-30 Hz against 54 % of the mesh's); at the limit 0.00-0.21 %. Physics PASS
    with it on for drive2/5, drive1/2 and rsf-test1/1. Not tried on a wheel.
  - The grain's own band (ours, 2026-12-07): the synthetic part through 5-150 Hz, NGP's part kept at 5-30 Hz (its
    40-150 Hz is contact buzz, not road). The step records carry the force 720 times a second to the viewer's reader
    thread and the wheel thread sends at `rate` (1000), so 150 Hz gets through (fact: `rbr-render` `Live::on_step`,
    `rbr-input` `ffb::run`); the old "a frame's force" limit is NGP's, which emits once per drawn frame. drive1/2
    tarmac, above 8 m/s, both fronts on tarmac, the texture column of `--steer-breakdown`: median rms of 0.25 s
    windows 3.73 to 3.89 (+4 %), share above 30 Hz 0.20 to 0.24; physics PASS (gate). Small because ISO A/B tarmac
    is fine-grained at millimetres: the grain's level, not its band, holds tarmac back. Not tried on a wheel.

NGP 7.5.779's device calls (RSS1 EFF1 of drive1/2; ours in `rbr_input::ffb::Wheel`): the exe's `CreateFFB`
(`DIEFF_CARTESIAN | DIEFF_OBJECTIDS`, axes `0x1000002`, `0x1000102`, gain 10000, infinite); NGP's thread only
`SetParameters(0x20000141)` (`DIEFF_CARTESIAN | DIEFF_OBJECTOFFSETS`, two axes, {1, 0}), about every 1.15 ms
(Sleep(1) under Wine, ~810/s), the same value again 78 % of the time, no smoothing; no `DIPROP_AUTOCENTER` /
`DIPROP_FFGAIN`, no SendForceFeedbackCommand. Wine: `SetParameters` -> `Start(1)` -> `Download` (force report on a
change, update report always via `DIEP_DURATION`, then start); cartesian {1, 0} -> 9000 polar -> evdev direction
0x4000; acquire sends `DISFFC_RESET` and the gain, autocentre ON sends nothing; SDL bus `FF_GAIN` 0xffff,
`FF_AUTOCENTER` 0, per report one EVIOCSFF and one play (two EVIOCSFF on a change: 8523 calls of drive2
attempt 1).

Windows (2026-11-16, issue #7, hotfix; not run on Windows): DirectInput lets one open of a force-feedback device take
it exclusively, and SDL's DirectInput joystick takes one exclusively too (`SDL_dinputjoystick.c`), so a haptic opened
on its own and the drive's joystick are two opens of the wheel (SDL's FIXME in `SDL_dinputhaptic.c`). On Windows
`Wheel` opens the haptic through the wheel's joystick (`SDL_OpenHapticFromJoystick`; SDL keeps one joystick per device
in a process, which the input thread shares), the haptic devices on their own after; the launcher closes its joysticks
while the viewer runs (`ControlsPage::release`). The joystick route, forced on Linux, opens the G923 under the haptic
list's name. Not the cause: alpha.6 on the reporter's G29 failed the same, at `SDL_CreateHapticEffect` ("Haptic error
Unable to create effect"; SDL's `DI_SetError` drops the HRESULT). Since: `ffb::SHAPES` tries the steering axis
infinite, then for an hour (SDL passes `length * 1000` µs in a 32-bit `unsigned long`, infinite wraps to
4294966296 µs), then cartesian {1, 0} for an hour (NGP's direction; its sign on Windows unmeasured), the log naming
the one taken and each failure; all three create and play on the G923 under Linux. When none takes, Windows logs
`ffb: DirectInput probe:` (`ffb/dinput_probe.rs`): per force-feedback controller its FF driver GUID, caps, force
axes, the exclusive acquire, and SDL's three shapes and NGP's effect created and started at level 0, each with its
HRESULT. Every drive logs `ffb:` lines: SDL's version, joysticks and haptic devices, the device opened and its
features, each shape tried, the first update or run failure at once, and every 10 s and at the end the updates, the
largest magnitude, the failures and (where SDL has `SDL_HAPTIC_STATUS`) how often the effect was playing.
Test build 1 on the reporter's G29 (LGS 9.02.74, works in RSF): SDL lists three haptic devices, LGS's "G29 Driving
Force Racing Wheel" twice (one fails "Resetting device", the other opens with 0 axes and takes no shape) before the
wheel's "Logitech G29 Driving Force Racing Wheel USB"; its joystick is not haptic to SDL, so the joystick route is
skipped. DirectInput on the wheel (FF driver 920B2620-..., force axis "Wheel axis" 0x1000002): all four effects
create and start (status playing). So `open_device` now goes on to the next device when one takes no shape, and on
Windows a device opened on its own is dropped when a joystick that opened before no longer does (its exclusive hold
against the drive's controls); the log adds each joystick's GUID (its SDL driver) and `SDL_IsGamepad`. Confirmed by
the reporter (2026-11-16): Device set to "Logitech G29 Driving Force Racing Wheel USB" gives force feedback with the
wheel's controls working, so the wheel opened on its own and the drive's DirectInput joystick share it.

Setup (RSF on cachy: Proton cachyos-11.0 SLR, G923 PS on new-lg4ff `hid-logitech-new`, sysfs `autocenter` 0,
`gain` 65535, `spring_level`/`damper_level` 30): ours matches RSF's levels in order over the same 10 s of drive2
attempt 1 (5779 of 5815; ~1.08 ms sampling); not replicated: duplicate EVIOCSFF on a change, second `FF_GAIN` at
acquire. Unattended: `FFB=1` binds the profile, `FAST=1` paces real time (playback default 8 steps per requested
step). End to end (2026-10-21, det-audi66 playback): all 34981 RSF driving sets reached the wheel at our carried
magnitude's level, the 23068 steps both sent matched; step end to wheel p50/p90/p99 0.59/1.06/1.22 ms RSF vs
0.58/1.04/1.22 ms ours (file, not live loop; Wine QPC ±0.1 ms).

`rotation` (ours, `rbr_input::wheel_rotation`): lock-to-lock degrees to the wheel sysfs `range`, launcher on
change and viewer at live start: the setting or the car's lock up to it. RSF sets it per car from
`cars_data.json` `steering_wheel` through vendor tools (`RSFControlConfig.exe`), outside the game (sysfs `range`
540 before and after drive2). Car lock = `MaxSteeringLock x 720` degrees (`wheel_rotation::car_degrees`); RSF's
`steering_wheel` matched for every NGP car in `cars-rsf` (Yaris Rally2 479.52 -> RSF 479).

Soft lock (ours, 2026-11-24, `rbr_input::soft_lock`, `[ffb] wheel_rotation`, launcher Controls "Wheel's own
rotation"): the wheel's own lock-to-lock W, given by the player (its software's, or written to `range` where the
driver takes it and read back). A drive's rotation R below W: the input thread scales the steering axis by W/R before
the game's poll (full lock at R, clamped) and the force thread adds a stop past it, full force 4 degrees in, damped
(full at 400 deg/s), signed as a centring magnitude (same sign as the steering; `inverse` flips it), over the car's
force, paused or not. R at or above W (1050 car, 900 wheel): full lock at the wheel's end, no stop. Unknown W: the
`range` path only.

`rev_lights` (ours, 2026-11-21, `rbr_input::wheel_lights`, `[ffb] rev_lights`, on by default; launcher Controls
"Rev lights"): the wheel's five LEDs fill over the last 1500 rpm before SHF1's upshift point for the gear (the rev
limit without one) and flash at 4 Hz past it; dark while paused, at the stage result and after the drive; every
30 ms, written on a change. Linux: the wheel driver's LED class (`leds/*::RPM1`-`RPM5`, hid-lg4ff and new-lg4ff;
new-lg4ff's G923 PS: `max_brightness` 1, reads back 255 when on). Live autopilot drive on the G923 PS (Fiesta
Rally2, Thizy, 60 s from go, LEDs sampled at 20 Hz): 0-5 lit, falling at each upshift, 5 flashes, all dark after
exit. macOS and Windows: Logitech's classic `f8 12 <mask>` output report through SDL's HID API for the G27, G29
and G923 PS (crossover-ffb, `notes/references`); type-checked for Windows only, not run on a wheel.

### RSF settings

What an RSF drive's force feedback, wheel and aids take (`rbr_formats::rsf::settings`, CLI `rsf-settings`;
the archived `harness/rsf_compare.py`; the launcher imports none of them). Keys, addresses, defaults and precedence are in the
module docs; drive observations only:

- Sensitivity: drive2 runs 280/250/280, S 110 x 250 % = 275 maps the recorded torque exactly. The driven cars'
  per-car keys are empty; how a per-car value would reach NGP is unconfirmed.
- Surface is the stage's, not the setup's name: drive2/1 is stage 176, tarmac.
- Unused FFB keys `[NGP]` `adaptiveFFB`, `ffbBufferCycles`, `ffbMinFPS`: dead in 778 and 779 (a key builder and
  accessor each at 779 `0x10072fa0`, `0x10073490`, `0x10073dd0` that nothing calls, jumps to or holds the address
  of; settings init 779 `0x1009c1c0` reads the others).
- Profile: on, 1.0, normal, autocenter off (not in the session). Rotation per car (`NGPCarMenu.ini` `[Default]`
  `AdjustSteeringRotation` (1), `[car<id>]` `steeringrotation`, else `cars_data.json` `steering_wheel`) not seen
  applied (sysfs `range` 540 before and after drive2).
- Aids: drive1/drive2 all off, the profile agrees; drive2/2 45276/45486 equal with them.
- Head gasket: RSF 10, test install 1 (RSF's toggle: on 10, off 1); scale and bias in
  `ngp::layout::runtime::head_gasket`.
- No reader found: `[Settings]` `ConstantForceMultiplier` (-60) and `ForceFeedback`. Input only: the profile's
  input filter and controller options, `input.ini` `Invert*Axis`, the `.acm`, `RBRControls.ini`,
  `NGPCarMenu.ini` `SplitCombinedThrottleBrakeAxis`, `DeadzoneByTimeMSecGearShift`.

## Shifting

Two modes (user, 2026-12-24; `Shifting` in `crates/rbr-input/src/shifter.rs`, the Controls page, `shifting` in
`[controls]`). Simplified: NGP's direct gears and gear up/down in any car, with the game's clutch help and gear guard;
the automatic gears are a switch. Realistic: the car's own gearbox and none of the four aids; the control the gearbox does
not take is refused with a notice. A file from before reads the advanced H-shifter, or the clutch help off, as realistic.

The realistic H-shifter is in the same file (model, thresholds and grind pitch in its docs), per-car gearbox by car
name (`[gearbox]`, `rbr-launcher/src/settings/mod.rs`), grind sample `Shifter_Error.wav`
(`rbr-launcher/src/command.rs`). After real gearboxes and iRacing's two-step model (EdRacing's gear shift guide);
tolerances and rates are tuned, not measured. Reverse's
wait in a synchro box (1.5 s from idle) sits in the 1 to 3 s that makers ask for with the clutch in before an unsynchronised
reverse (GM bulletin PI0735A: 1 to 2 s; Mitsubishi's and Ford's manuals: 3 s, seen second-hand); no source was found for
the 400 rpm it goes in within, nor for a dog box's reverse. A car whose spec states its gearbox (`driveline.gearbox_kind`, for an H-pattern
box with `gear_engagement`) always has that one, over a saved pick (user, 2026-12-23).
NGP and the game's binding slots stop at sixth. A seventh gear is ours (`Action::Gear7`, gear word 8, for the Sierra's box): read beside
the poll, held and bound in bits 25 and 26 of the live input record's sixth word, and taken by our car's direct gears only. No RBRControls `CarInfo.ini` lookup (user decision): gvrc's car list
and packs carry no gearbox type.

## Test install and recordings

A separate NGP 7.4.778 install on this PC (vanilla 1.02 plus NGP under Wine, `RBR_NGP_GAME`/`RBR_NGP_PREFIX`;
harness plugin installed), `scripts/ngp-run.sh NAME [SECS]` (`LIVE=1`, `REPLAY=`). Slots
(`scripts/ngp-install-car.py`): 2 BMW M3 E30 (RWD), 4 Fiesta Rally4 (FWD), 5 Fiesta Rally3 (AWD), 6 Celica ST185
(AWD, centre diff type 5). Profile `pfMULLIGATAWNY` (`ClutchHelp 1`). Runs are kept in `$RBR_NGP_RUNS`.

- Harness NGP mode (`HookCarControl`): with NGP loaded the recorder and playback hook `0x4e91f0` for the player's
  car, taking only calls from NGP.dll (`harness/matrix.py`: recordings stop past 2 GiB, pairs take 130k).
- Oracle: the recorded-drive gate. (`replay.py`, retired, ran a whole NGP step bit-exact from a snapshot: UCRT
  emulated, CRT calls stubbed; noise mask on long runs.) NGP drives are deterministic in body state.
- `rbr-standalone --snapshot` is retired: ReRBR runs from `--boot` only.

### Replays

A `.rpl` does not run physics on playback (`scripts/ngp-rpl-playback.py`: entries, counts, quantized control,
NGP approximation). Map `0x1c`, car slot `0x20`; an `HGMD` block, the setup as `.lsp` text, body path chunks (one
32-byte pose per 5 steps under NGP); reference drives need live recordings.

## Sound

NGP patches ~120 1.02 sound sites; `rbr-sound` ports the audible ones (per-car words, road list, skid threshold,
`E30DXSound +0x74` as `SetMaxDistance`). NGP records and ghosts go under `NGP/`.

## UDP telemetry

SimHub's own packet (`--simhub`) is a separate one: [cameras-hud-launcher.md](cameras-hud-launcher.md), `[telemetry]`.

`rbr-standalone --live --telemetry-udp ADDR:PORT` (off by default; the launcher's Settings page) sends NGP's
packet (`crates/rbr-standalone/src/live/telemetry.rs`): 664 bytes, packed little endian, the SDK's `TelemetryData`
(`Plugins/NGP/sdk`, not committed); the RR tyre's segment 8 wear at 660, wheel blocks at 152/280/408/536. Sources
from NGP.dll 7.4.778 in Ghidra (fill `FUN_100cce60`); every field is exe memory, none NGP's own:

- Cadence (NGP): `100c4850` on exe signal #1 (`0x49af10`, from `TicPhysicsRecording`), state 1 only: one packet per
  driving substep after `E16Filter::Tic` and the replay counter's increment, before `StepForward`. None in replay
  playback (state 8), pause, the start orbit, load, race over; the count on the start line is state 1 and sends
  (telem-idle1: 5040 packets of race time 0, 7.0 s). `telemetryTics` (default 5) gates the file recorder only.
  The sender is made at stage load (CSigAppState 0xd) when `udpTelemetry` is set; `udpTelemetryEndpoints` is a `,`
  list of `host:port`. 'U' on NGP's page toggles the setting for the next load.
- Ours (user decision 2026-11-13): one packet per live frame after its last step (a `--live` frame is one step of
  wall time, so the rate matches; the values are a step later), one address, none during `--replay`; a send error
  prints one line until a send succeeds. `totalSteps` is ours (driving steps since the stage start; NGP's is the
  replay object's `+0x18b86c`, no per-stage reset found). Controls are the CTL1 car control (NGP reads the filter's
  outputs, filter `+0x324..`: equal unless a recorded payload drives).
- Units and axes: speed is the drive's wheel speed (drive state `+0x384` times car def `+0x24c`, `Sample9800`) in km/h
  (NGP: mph by the game's unit option `0x1660d00`); rpm the engine state `+0x188` times 9.549296; temperatures K;
  pressures Pa; brake discs microkelvin words / 1e6, wear word times 6.6666665e-8; gear 0 R, 1 N, 2 first (-1 sent as
  7). Motion in car axes: surge `-y`, sway `-x`, heave `z`; angular in degrees (x 57.29577791868205), linear
  accelerations (`+0x230`) in g (/ 9.81). Roll and pitch: the signed angle of the world's down (up) in car axes from
  car `x` (`y`) minus pi/2; yaw: car `+y` in the world from world `x` (`FUN_100b6b30`, `FUN_1002e4e0`).
- Our physical car (`--physics physical`, 2026-12-18) sends the same packet from its own state, not NGP's memory (the
  parked NGP car): `live/physical_telemetry.rs`, sources per field in its header, neutral fields listed in
  `notes/physical-car.md` "Live drive". Same units, axes, cadence and rules.
- Checked: `live::tests::telemetry_packets_follow_the_frames_they_are_sent_after` (12,000 autopilot frames on
  track-11_O: position, gear, rpm and race time equal to the frame's records; wheel over car speed 0.995 at the median).
- Checked against NGP 7.5.779's own packets (2026-12-08; `harness/telemetry_udp.py exact`, the sessions'
  `telemetry.tlm` against `rbr-standalone --boot --recording ... --telemetry-out`, the bit-exact replay's packet
  after each driving step; NGP's packet k is ours after step k, sent before step k + 1). The layout is the SDK
  header's (`sizeof` 664) and groybe/rbr-udp-telem's offset table, whose receiver reads ours.
  - telem-idle1 (map 10, Focus WRC 06, idle at the game's pace, 43,916 pairs, 720.4 packets a second): 161 of 166
    fields equal bit for bit in every pair. The rest: `totalSteps` is ours + 1 (NGP counts the packet before the
    first step); `raceTime`, `speed` and `rpm` are copies the game refreshes once a frame (equal to ours of up to
    40 steps earlier; the race time within 15 ms); `handbrakePressure` one pair at its edge.
  - telem-ngp3 (the same car driven by drive2/5's controls, a playback: 8 steps a packet, 10,505 pairs): 146 fields
    equal in every pair, among them every suspension, brake, tyre, engine temperature and position word and the
    linear and angular motion but five words within 1 ulp (roll, pitch, yaw, heave, the yaw rates: 3 to 191
    pairs). `speed`, `rpm`, `gear`, `progress`, `driveLineLocation` and `distanceToEnd` equal ours of an earlier
    step in every pair but 12 of rpm's.
  - Fixed by it: `distanceToEnd` is the finish key's distance less the driveline's (the start key's is not taken
    off; ours was 91.43 m short on map 10).
  - Controls (map 54, Evo II GrpA, the car standing, input injected: telem-keys1 the keyboard's throttle and
    brake through XTEST, 27,053 pairs; telem-wheel1 a uinput joystick's steering and brake axes, 36,702 pairs):
    `throttle`, `brake` and `steering` (0, 0.366 and 1 to the right) equal bit for bit but 2 to 4 pairs at each
    edge (NGP's packet has the control of the step it is sent before); `gear` equal or ours earlier; 148 fields
    equal in every pair on both, `distanceToEnd` among them.
  - Not checked: `handbrake` and `clutch` (0 in every session; they lie between the checked words of the
    filter's output), steering to the left, and a playback's `raceTime` (the game's clock runs a step a frame
    there).

## Open items

- Asio strand path (`+0xd` set); other wall-clock reads; whether Windows gives the same control word as Wine.
- `.data` not read: `10171aa8`/`aac`, `10171468`/`146c` (per-car x, source unknown), `10178138..`, `10171a94`.
- Bound offsets past the last stock key (`CDrive`, `CEngine`, `CTyre`, `CWheel` defs): whether NGP enlarges them.
- Tyre copies differ from the boot's in words the init does not read.
- Checked against the asm only: the step wrapper's surface scale.
- Supplemental all-binding steps match for `ngp-rpl11.snap-6438` and `ngp-fwd41b.snap-10880`, but the harness
  reports unverified modelled x87 results; equality alone does not verify those results.
- `ClutchHelp 0`: both callers skip `LaunchClutch` when the scratch's launch mode (`+0x4c`, ClutchHelp with the
  launch flag off) is 0 (`0x537f5f`, `0x5380a4`). A real NGP reference drive per surface class is still needed.
- The engine's death on the inline emit path (`+0xd` clear): run A stops at a listener's file I/O, so it is
  unchecked.
- FFB at runtime: NGP 7.5.779 under Wine is checked by the mapping from the recorded torque (RSF drive2, ini
  percentages); 1.02, 7.4.778 and Windows are not. The H-shifter on a real shifter.
