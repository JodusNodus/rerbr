# Verification

NGP 7's port is frozen (tag `ngp-frozen`): it stays bit-exact against the recorded drives, checked by the one
regression drive in `scripts/legacy-gate.sh`. Physical (our car) is checked by `rerbr-car-tests` and its autopilot traces.
A branch no recorded drive reaches is not checked. Allowed differences are in `notes/rust-plan.md` ("Done means");
[Masks](#masks) tells where each is applied.

## Dev setup

One Linux x86_64 PC. Copy `dev.env.example` to `dev.env` (gitignored; worktrees read the main checkout's);
`scripts/dev-env.sh` loads it for the scripts and the harness (`harness/dev_env.py`), filling the folders below
from `RBR_DEV` (`~/rerbr-dev`). All values are absolute paths. The original runs vanilla 1.02 (retail data plus the
1.02 patch; [below](#the-original-binaries)), started with Proton's `umu-run`.

| Variable | What |
| --- | --- |
| `RBR_RECORDINGS` | the published recordings (`scripts/fetch-test-data.sh`): `drive-*.bin` drives and `rsf/` sessions |
| `RBR_RSF`, `RBR_NGP_PHYSICS`, `RBR_DATA`, `RBR_PATCH` | the installs and data `rbr-standalone` and `rsf_compare.py` read |

The variables for running the original game retired with the recording tooling to the `ngp-frozen` tag and are no
longer set by `scripts/dev-env.sh`; it defaults only what the remaining scripts read (`RBR_TOOLCHAIN` and
`RBR_FFB_TRACE` for `harness/ffb_trace.sh`, `RBR_RUNS` for the sweeps).

### The original binaries

| Source | Notes |
| --- | --- |
| Retail 1.0 disc | data extracted to `original/retail-1.0/install/`; the disc exe has a copy-protection wrapper and is not used |
| Official 1.02 patch | InstallShield SFX: `scripts/is_sfx_extract.py`, then `unshield`, into `original/patch-1.02/files/`. The target: `Main_group/RichardBurnsRally_SSE.exe` (game), `HedgeHog3D.dll` (3D engine), `LocoMotion.dll` (driver animation) |
| RSF install | a player's RallySimFans install: read it, never modify it. Its exe differs from 1.02 only by the large-address flag, the checksum, one code byte at file offset `0xb225` and trailing zeros |
| Vanilla 1.02 test install | retail data with the 1.02 patch laid over it, ours to run. It needs `trackinfo.dat` in the game root (29 bytes, `"rbr pc version 0.42"`; copy in `original/install-generated/`) |

## Recording the original: retired

The harness plugin (`RBRRecompHarness.dll`), `play.sh`/`record.sh`, `slots.sh`, `v1-drive.sh`, `drive-trial.sh`,
`matrix.py`, `diverge.py`, the peeks, the early-stop mode and the RSF session recording (`scripts/rsf-session.sh`,
`scripts/rsf-autopilot.sh`, `scripts/ngp-run.sh`) are retired: they recorded the original game and proved NGP
refactors, and both are frozen now. They run on the `ngp-frozen` tag. Main keeps only the readers of the published
recordings (`crates/rbr-recording`, `harness/session.py`) and `harness/rsf_compare.py`, the gate's comparison.

## Recordings

FRM1, one frame per `CPhysics::StepForward` call. Layout: `crates/rbr-recording/src/lib.rs` (little-endian; `FRM1` magic, pre/post step counters, the `StepForward` argument substeps, car block, the 0x20 car-control payload, the car, four 0xa00 wheel blocks). The car is `CCar` (`*0x8ef660`); each wheel the first 0xa00 bytes of a `CWheel` (car+0x470), zeroes where the pointer was invalid. No frame boundaries. Reader: `crates/rbr-recording` (`rec_info`, `drive_path`).

Recordings live in `RBR_RECORDINGS` (not in git) as `drive-<name>.bin` with `drive-<name>.auto` (the `StartGame` numbers). Each drive also has `drive-<name>.playback.bin`; the older drives have two identical playback runs `ref-<name>-1/2.bin` and `ref-<name>-1.bin.mask` (tanner-corolla: `ref1.bin`, `ref1.bin.mask`), made by rbr-recomp's `drive-setup.sh`.

### Making a drive

New recordings are made with the retired tooling on the `ngp-frozen` tag. The drives already published
(`scripts/fetch-test-data.sh`) are the set main checks against.

### Peek probes

`RBRRecompPeek.txt` lines are `name <chain> <type>`: chain starts at `*0xADDR`, adds `+0xNN` or `*`; types `f32`, `u32`, `u8`, `i32`. A bad read (`IsBadReadPtr`) gives a marker (`f32` 0x7fc00000, all ones, or i32 minimum). Output `<name>.peek.bin` starts with `PEK1`, version 1, probe count, then each probe's type and name, then records of a u32 step and one value per probe. Peeks pin gameplay state FRM1 does not hold (race clock, timing, filter).

```sh
cargo run -p rbr-recording --bin peek_info -- <file>   # a peek file recorded by the tag's tooling
```

### RSF sessions

Recorded RSF sessions (NGP 7.5.779 drives with FRM1+RSS1 per attempt, recorded by the retired
`scripts/rsf-session.sh` on the `ngp-frozen` tag). A session's folder:

| Path | What |
| --- | --- |
| `<n>/physics.bin`, `<n>/session.bin` | attempt n's FRM1 and RSS1 |
| `<n>/attempt.txt` | plugin tick, RSF car in slot 5 at attempt start (`rsf_car_id`, `rsf_car_physics`, `car_name` from `Cars.ini [Car05]`), `setup=` |
| `<n>/files/`, `<n>/setup.lsp` | opened files by lower-case relative path (`session.py --files`); starting setup (`session.py --setup`) |
| `audio.wav`, `audio.txt` | whole session's game output (f32, native rate) |
| `config/` | at session start: controller profiles, RBRControls and NGPCarMenu settings, RSF's `cars_data.json` |
| `devices.txt`, `meta.txt` | the game's devices and the settings that shape input and FFB, before and after |
| `harness.log`, `watch.log` | plugin log, session watcher's log |

Read one with `harness/session.py` (`.venv/bin/python -I -B harness/session.py $RBR_RECORDINGS/rsf/<name>/1/session.bin`);
the RSS1 record formats are its docstring.

Published sessions (`data/test-data.recordings`, `rsf/`): `session.bin` through `session.py --strip` (each FIL1 but the player's saved setups and `.acm` holds `sha256:<hex>`), no `files/`, `setup.lsp` only when a saved setup; `rsf_compare.py` takes a missing setup from `RBR_RSF` by `attempt.txt`'s `setup=`, or for `physics/<slot>/` from the pack's own folder, whichever matches the digest (`install_file`).

Replay an attempt as `rbr-launcher`'s command does for a pack car: `rbr-standalone --boot --recording <n>/physics.bin --stage track-<map>_<letter> --weather W --tyre T --ngp-physics $RBR_NGP_PHYSICS --rsf-car $RBR_RSF/rsfdata/cars/<pack>` (map, weather, tyre from `GAM1`, the pack from `attempt.txt`; the launcher passes the same car resolved as `--car-pack/--car-model/--car-bank/--car-key`).

Polling: the exe feeds the car from NGP's input thread (about 1000 Hz); the car control input runs on the step thread. RBRControls.dll makes its own devices, reads properties and HID (`DeviceIoControl`), bundles SDL (raw input, HIDAPI, XInput, DirectInput); JoyKey sends keys with `SendInput`: `MOD1` counts these, none recorded. Wine's dinput has one vtable per interface whose A methods call the W ones through it, so hooks pass nested calls through (a TLS guard) and record the outer call only. Wine's winedevice holds wheel and shifter as `/dev/input/event*` (winebus's SDL bus); FFB ioctls and writes traced without root by `harness/ffb_trace.sh` (notes/ngp.md "Force feedback").

A stage load opens the car pack's three `setups/d_*.lsp`, RSF scans every `rsfdata/Physics/*/setups/`, and its choice is a saved setup opened from `SavedGames/<pack>/` seconds before the first step. Check: struts' effective damping in the first frame (`wheel+0x670` `CSpringDamper::CState` +0xc bump, +0x10 rebound, the setup's values with no fade) matches the picked file in all six drive2 attempts (four saved setups, two defaults).

## Driving gates

`scripts/gate.sh` drives the built-in Golf on Playground without installed data. Two mixed-loop traces must
match byte for byte. The mixed, smooth, washboard and jump courses each require a finish and satisfy the
measured limits in `data/playground-gate.csv`. Update the limits when an intentional change moves a metric
outside its range. Failed runs keep their traces and console logs under `target/playground-tests/`.

### NGP on Playground

`./dev ngp-gate PACK_DIR` runs the fixed Golf controls at one physics period per frame on the
0.38 verification straight, smooth gravel, washboard and jumps. It uses ReRBR's Golf model, the
unpacked VW Golf II GTI 16V GrpA pack (revision 25) and `RBR_NGP_PHYSICS` from NGP 7.4.778.
It boots with an empty game-data folder and resolves Playground from the generator. The stage and
car fixture hashes and the checkpoints are in `data/playground-ngp.json`. The checkpoints cover every
recorded car and wheel digest, grouped in 512-frame blocks so a failure names the first differing block.

The reference from `30950ab7f` covers 61,756 physics steps. The tarmac drive reached 39.6 m/s and braked to a stop,
the two gravel runs crossed the washboard's distance window, and the jump run crested at 3.89 m and
landed on the flat runout. To record a proposed baseline, add `--record NEW.json` and review the diff
before replacing the checked-in JSON. That file holds hashes and counts.

### Original recorded drive

`scripts/legacy-gate.sh` is NGP's recorded regression check: a release build of `rbr-standalone` (and `rsf-settings`), then
drive2 attempt 5 (retail `track-10_O`, Ford Focus RS WRC 06, RSF car 55) through `harness/rsf_compare.py --sections physics
--fast --stop-on-diff`, physics PASS 84084/84084. `--quick` is the same run. Run it when a change touches
`rbr-physics`, the world or the step. The wider matrix it replaces (the poison build, the aids-on run, the tarmac,
retail and driverless playbacks, `harness/matrix.py`) retired with the freeze and runs on the `ngp-frozen` tag.

## Masks

Allowed differences, and where each is applied:

| Class | Applied in |
| --- | --- |
| Frame artifacts: car+0x824, control word 0x18, car+0x658, car+0x674 (frame-driven, shift by whole frames) | the recording compare's static mask (`compare.rs`) |
| Lane 3 of vectors filled from stale stack: car+0x8ec … +0x150c, car+0x1cc; wheel+0x99c, +0x9bc, +0x9dc | the recording compare's static mask (`compare.rs`) (the C++ gate's mask) |
| Words ever NaN, inf or \|x\| > 1e20 in the reference | the recording compare's static mask (`compare.rs`) |
| Words differing between two reference runs and the count runs (about 170, heap shifts) | `REF.mask` (written by the tag's `diverge.py`) |
| Proven stale-stack words (car+0x161c, 0x22c, 0x32c, 0x38c, 0x15dc, …; wheel+0x73c) | `rbr-step/src/runner/compare.rs` `STALE_CAR`/`STALE_WHEEL` ([physics.md](physics.md#step): residue sites) |
| wheel+0x9ac (stack garbage in the recording) | `compare.rs` static mask, recording compare only |
| Frame-loop words car+0x660, +0x670, +0x814 (`CCar::Vf28x` 0x4ea020, once a rendered frame) | `compare.rs` `FRAME_LOOP_CAR`, recording compare only |
| Wheel+0x6ec (w lane of the contact point, from the never-initialised w of the strut ray's start, +0xa3c: heap residue) | `compare.rs` `HEAP_WHEEL` |
| Heap pointers | counted, not compared |

A word joins the stale lists only with evidence that the original differs from its own recording.

## Comparing RSF sessions

`harness/rsf_compare.py SESSION_DIR --out REPORT_DIR [--attempt N]` compares each attempt of an RSF session (the published session tree: `<n>/physics.bin`, `<n>/session.bin`, `audio.wav`, `audio.txt`, `meta.txt`) with ReRBR; writes `REPORT_DIR/<n>/report.md`, `summary.json`, PNG plots, `REPORT_DIR/index.md`. Tests: `.venv/bin/python -I -B harness/tests/test_rsf_compare.py` (synthetic RSS1 files, drive2 attempt 5 end to end).

- Physics: `rbr-standalone --boot --recording` with the launcher's flags from GAM1 (map, car slot, weather, tyre, damage level when recorded; NGP physics, no NGP.dll is a FAIL; `--rsf-car`, else the stage-load OPN1 pack under `rsfdata/cars/<pack>/` (noted when differing from `<n>/attempt.txt`, whose `Cars.ini [Car05]` can lag: drive1/1), else `attempt.txt`'s `rsf_car_id` or `meta.txt`'s one `[carNN]`; retail variant is the weather's; `<n>/setup.lsp`), `--recorded-payload` (NGP live payloads are unquantized; without it the entry rounds the payload, and the game side clamps to the quantized range: NGP full lock 1.0 rounds past step 127), `--trace-out` (our FRM1 and `.ext`: force, engine speed, gear, tyre slip from STA1 where held, settle left out; words differing from the first differing step on listed apart, with the first step another word differs), `--head-gasket-durability` (`[NGP] headGasketDurability`, NGP's stall-roll edit), `--extra-payloads` (CTL1's earlier payloads at a step, a call for help FRM1 lacks), `--wall-clock` (STP1's QPC in us: NGP's starter holds 0.5 s by the wall clock, crossed a step apart in simulation time).
- Pass: `rbr-standalone` exits 0 (every step, Game's control, time card and state equal, no stop), runs the whole recording (ending ours where the recording steps on is a FAIL), STA1 bit-equal past the settle where held. Unheld words are missing coverage in the verdict (`PASS (STA1: slip only; engine, gear not recorded)`); fixed since a529d299e (drive2's dd0c14677 read engine/drive through the wrong pointers; e2e4: every word equal to the parting).
- Input, exact: [Input chain check](#input-chain-check) per attempt.
- FFB, exact per value: magnitudes are rbr-standalone's (`.ext`, `--ffb-settings`); each constant-force SetParameters (EFF1 by DIEP flags; gain != 10000 is a FAIL) matches by class (`ffb_candidates`), `s` the post of the last STP1 before the call: plain, ours at `s`/`s - 1` (EmitForce stores after STP1); burst, ours before a catch-up burst, at its last step that or the step's; gate, ours not driving, 0; carried (not copied, by decision; counted, no FAIL), settle-to-first-driving-step sets sending RSF NGP's kept force from the previous attempt (recorded car's last two magnitudes, `ffb.last`; [0] first), never 0 after it in the gate window where ours sends the step's own; gap/after, over 0.1 s without a step or past the last, 0 or the plain values; not_run, past our run (a FAIL). Without EFF1's call QPC a miss equal to the force 2 steps back stays a FAIL, named a possible late call. Settings from `rsf-settings --session` (`notes/ngp.md` "RSF settings"; `--ffb-sensitivity G,T,S` overrides); game strength/direction from `--profile pf<name>.rbr` (not in the session; else on, 1, normal); non-own sensitivity (`rallysimfans_personal.ini`) noted. Mapping alone: the same of NGP's curve of FRM1 recorded torque (car `+0xaec`, gate `+0x1ec`) with our S must equal the car's `common.lsp` S times the stage surface percentage (correlation, RMS error, lag secondary). Feel plots: both forces over the drive, 3 s at the start, the biggest impact (speed drop over 0.1 s) and slide (sideways speed), each with its lag.
- Sound, approximate only (rough baseline, no check): `rbr-sound` (chase camera default; NGP payloads at 7 ms) against `audio.wav` by CLK1, `start_unix_ns`, then loudness envelopes; per-second loudness and spectrograms side by side around the attempt only. Holds every played sound (camera, menus). Not run on community stages (retail maps only).
- `summary.json` `checks` gives each area's expectation, pass/fail and reason (physics, STA1, input, FFB and mapping exact; sound approximate, no verdict). An error, missing record or unrun section is a FAIL with its reason.
- Not in the session: the driven setup unless `<n>/setup.lsp` (else default boot; `--setup FILE`), race options (gearbox aids; damage before GAM1), game profile (FFB strength/direction), `NGPCarMenu.ini`, `cars_data.json` (per-car rotation).
- Gate results (drive2: NGP 7.5.779, community cars, setups and aids from the capture):

  | Attempt | Physics | FFB / mapping | Input |
  | --- | --- | --- | --- |
  | drive2/5 (snow) | PASS 84084/84084 (STA1: slip only) | FFB pass (8 carried); mapping pass | PASS-BY-SEARCH |
  | drive2/2 (gravel) | exact to 23425 but `car+0x160`, the car's cell link's next (`CELL_LINK`): from step 23425 to the car's leaving the cell (frames 21943-22387) the original's cell at x 1360-1370, y 340-350 of track-21_O holds a body after the car, ours none (the car alone, count 1). Ours has all 36 `.trk` placements of the 5x5 cells around, none in that cell; the `.lbs` (2,14) spectator 98015 (`RUN_THREESTATE.LUA`) stands in it (1363.7, 348.4), so a character's body in the original's grid is the likely one (unproven: other spectators' cells match); position and speed equal throughout, not masked | FFB from our physics misses only its 2 late-call sets; mapping misses 2 sets | PASS-BY-SEARCH |
  | drive2/1,3,4 (tarmac, saved setups) | part in the settle (steps 120, 40, 80) at first ground contact, mm apart (body z +2.4, -7.6, -2.6 mm): a different car or start, not drift | mapping misses 1, 1, 3 sets, each the recorded force 2 steps back (no call QPC in drive2 to tell a late call) | PASS-BY-SEARCH |
  | drive1/2 | PASS 103802/103802 `--damage off` (STA1 not recorded); on safe parts at 22803 (impact damage words `car+0x11a8`, `+0x1288..0x1290`) | FFB pass | - |
  | rsf-test1/1, rsf-test2/1 (gravel, map 54, car 24; idle) | PASS 32623/32623 (STA1 not recorded), 58619/58619 (STA1: slip only) | - | - |
  | the ap-* playbacks (above) | PASS to the step before their controls end (STA1: all) | - | - |
  | drive1/1 (map 127, car 24) | exact to 66628 `--damage off` (62192 on safe); parts standing, engine stalled (ours 0.002-0.007 rad/s), every FRM1 word equal but frame-loop `car+0x670` | mapping pass | - |
  | e2e4 (`FFB=1 FAST=1`, call QPC) | physics and STA1 (every word) equal to the parting at 31682 | ours every set before the parting; mapping PASS | - |

  drive1/drive2 predate GAM1's damage level (`0x1660850`): drive2 on safe (attempt 5 on off parts at 18311), drive1/2 on off with drive2/1's setup (drive1 captured no setup). The original disagrees with itself at the tarmac settle (drive1/2 vs drive2/1 part at step 120), so our tarmac physics and saved-setup load hold; what drive2's tarmac attempts ran is in no file (uncaptured service setup change; `SNAPS=1` would show the definitions). drive1/1's `attempt.txt` names car 88 (RSF's `Cars.ini [Car05]` lag); car 24 matches frame 0 (car 88 parted at step 0, body 34.9 mm high, wheel anchors `wheel+0x140` apart). drive1 lacks STA1 and snapshots, so its parting cause is in state FRM1 does not hold (not the wall clock, head-gasket edit, or a missing control call). Start pose is the original's (`0x46b160`: `(x, z, y + 0.5)`, yaw from HedgeHog `CHH_World::Unk88`, `.lbs` (2,11) position/rotation; zero matrix skipped).

`rbr-standalone --extra-payloads` delivers every earlier control payload before stepping; drive2 attempt 5's first extra (pre 20331, compared frame 18850) must reach the playback, else the connection-list pointer at car+0x18 differs.


### Input chain check

`target/release/input_check SESSION_DIR [ATTEMPT...]` (`crates/rbr-input/src/bin/input_check`, `cargo build
--release -p rbr-input --bin input_check`; `scripts/compat-check.sh` runs it over every `$RBR_RECORDINGS/rsf/*` session
with CTL1 and an `.acm`): each CTL1 payload against the chain's for polls delivered before it. Chain, delivery rules
and assumptions for what the session lacks are `session.rs`'s docstring
(`crates/rbr-input/src/bin/input_check/session.rs`).

Verdicts: PASS needs DLV1 with every delivery's raw control equal to our poll group's (`deliveries equal D of N`; CTL1
is no gate there, a playback supplies the steering); without DLV1 every call equal after the delivery search is
PASS-BY-SEARCH (weaker evidence, gates as a pass, shown as such); anything else FAILs, as does a DLV1 session whose
check does not pair DLV1. Calls with flags 0x30 (pause menu, reset) are skipped. An attempt without an `.acm`, or whose `.acm` has no record naming the session's devices, is not compared
(exit 3 when no attempt is): telem-wheel1's harness wheel appeared as two devices and its profile names the one that
never moved, so the game's bindings there are unknown (2026-12-09). (`deliveries equal D of N`: D == N on
all 7 DLV1 sessions with an `.acm`.)

drive2 (G923 + T500 RS, record 6, no DLV1): every call of attempts 1-6 equal after the search (PASS-BY-SEARCH); by the
delivery estimate alone 45097/45138, 45398/45448, 61030/61118, 39997/40355, 83953/84046, 195467/195689. Through our
bindings (the `.acm` imported) drive2 gives the same numbers. drive1, ngp-pair1, rsf-test1/2: no CTL1 or no `.acm`.
DLV1 sessions on cachy (ffb-e5/e6, ffbtrace-e2e1..e4): deliveries all equal (e2e2 37455 of 37455); their calls take the
playback's controls, not the wheel's (CTL1 word 4, steering, differs: e2e2 19183 of 30363).

## Stage sweep

`scripts/stage-sweep.sh` (docs/development.md). Full-install sweep (car 5 unless named, NGP physics, 2M-step limit, 443 stage folders of the RSF install):

- Load: 417 stages load; the 26 that do not are RSF-encrypted (`.lbs`, or 432's textures in 431's archive). No
  panic, no NaN, no car through the ground on any drive (the lowest, 10.3 m under the driveline, is 641 wet sliding
  down the bank 20 m off the road at 3.7 m/s).
- Weather 0 / 1 / 2: 349 / 352 / 346 finish, 59 / 55 / 63 stuck, 9 / 10 / 8 off the road. Weather 0 and a dry
  weather-2 row on another variant drive the same steps (the variants share the road); weather 1 (normal wear) changes
  the drive on a third of the stages, a wet row on all.
- Cars: the 42 installed RSF cars (`rsf:ID`; `cars.json` lists 60 more, not installed) finish 141 (tarmac,
  209-232 s), 113 (gravel, 139-154 s) and 162 (snow, 153-167 s).
- The stuck and off-road drives are the autopilot's: of weather 0's 68, 22 in hairpins under 5 m/s, 5 rolled, 36
  over 2 m off the driveline at speed, 5 on the road at speed. Those 5: 620 at 460 m (every car) hits a 1.4 m `.col` wall corner
  standing 1 m into a village street at (-172.5, 566.5), 19 g; 571, 641, 456 stop at different points with cars 2, 4
  and 6; 346 finishes with them. The autopilot steers around the `.trk` heavy props only, not `.col` walls.
- Stages with a `.lb2` get stuck twice as often (10 of 32 against 58 of 385); the `.lb2` holds only render chunks
  (geometry, object lanes, visibility) and the `.lbs` the interactive objects and start, so physics misses nothing.

## Rust checks

`scripts/rust-check.sh` runs fmt, clippy and tests for crates changed since the merge base with `main`, plus
dependents. `--batch` tests the touched crates only. `RUST_CHECK_ALL=1` checks everything. The default tests
run with repository data. `scripts/compat-check.sh` checks the whole workspace with data from `dev.env`,
including the tests for retail and RSF content.

The refactor comparisons (`same-build.sh`, `same-image.py`, `same-boot.sh` and `--boot-digest`) retired with the
freeze: NGP refactors no more, so the legacy gate's drive2 run is the regression check. They run on the `ngp-frozen` tag.

## Measuring cost

Compare instructions and allocations (`rbr-counters`), not wall time. `rbr-standalone --boot` prints them per step,
`viewer --frames N` per frame with the GPU idle, `scripts/perf-step.sh A B` compares two builds' step over alternating
runs. Instructions and cycles are per thread, no root: macOS `thread_selfcounts`, Linux `perf_event_open` (user space,
summed over a hybrid CPU's PMUs; needs `perf_event_paranoid` at most 2). Elsewhere they read 0.

- The allocation counts are sharded a thread each, on their own cache lines: one shared pair made the viewer's
  parallel BTB load (`rbr_btb::scene`) 9 times slower than under the system allocator (Mont Ventoux 26.7 s against
  3.1 s; sharded 3.4 s).

- Cores busy raises stepping time 60-80 %, instructions under 0.1 %; the lowest of 3 runs is the figure, since load
  only adds. An oversubscribed machine still adds up to 0.15 %, and an edit outside the step moved it 0.2-0.3 %
  (code layout and inlining), so under 0.5 % is no change. Cycles move 30-40 % between runs on a loaded machine.
- `scripts/perf-step.sh` measures drive2 attempt 5 (13000 steps). The count is not linear in the code: an extra arm in
  `Mem::pages_for` stopped `Mem::u32` inlining and cost 9 %. Most allocations left are the engine's two-level blend
  tables, loaded as nested vectors on each damper step; then the car body's scatter points, the edge pairs and
  gameplay's substep list.
- GPU: `scripts/perf-gpu.py VIEWER_ARGS --frames N` gives GPU ms per pass per frame from Metal System Trace (viewer's
  work only). The GPU clock moves it 30 % between runs (states Minimum to Medium in one run), so it ranks passes; for
  build-to-build changes it needs a template with the performance state fixed (`PERF_GPU_TEMPLATE`, made in
  Instruments; `xctrace` sets neither that nor GPU counters). Start view: stage 2.0-3.6 ms of 2.6-4.5 ms.

Detail (plugin modes, C++ transplant flow, timings): rbr-recomp `harness/README.md`.
- Constant-block survey (the progress meter of their retirement): build with `--features rbr-physics/image-survey`
  and run a drive with `RBR_IMAGE_SURVEY=<path>`: the reads of each `ConstBlocks` owner after the handover, a line
  `OWNER READS` each, written as the run's blocks drop (stderr without the path).
