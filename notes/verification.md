# Verification

NGP 7's port is frozen at tag `ngp-frozen`. The current NGP regression uses fixed inputs on Playground.
Physical is checked by the Playground gate, `rerbr-car-tests` and its autopilot traces.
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
| `RBR_RSF`, `RBR_NGP_PHYSICS`, `RBR_DATA`, `RBR_PATCH` | the installs and data used for content compatibility and the archived comparator |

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
refactors, and both are frozen now. They run on the `ngp-frozen` tag. Main reads and packages the published
recordings with `crates/rbr-recording` and `harness/session.py`. The most recent original comparison tools are
preserved at `dfa33a13b`.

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

## Locked outcomes

`data/physics-outcomes.csv` holds what Physical gives: every catalogue tyre's side, braking, driving and locked grip on
every ground, how five tyres' force builds with slip, load, speed, lean, pressure, heat and wear, what four made engines
give by the pedal and after a lift, and what the checks' car (on tarmac, gravel and snow) and a made four-wheel-drive car
do at their limits, braking in a turn and lifting off among them. The checks' car also rolls over tarmac's and gravel's
own bumps and lands from 0.4 m: on a flat road 30 % more damping, a stiffer tyre or a longer travel stop moves next to
nothing. rerbr-cars holds its cars the same way (`checks/outcomes.csv`). The physics gives the same bits on every system, so `crates/rerbr-car-physics/tests/outcomes.rs`
(5 s) fails on any difference and lists each outcome's old and new value. `rust-check.sh` runs it at every merge, whatever
changed. For a change that is meant:

1. Raise `PHYSICAL_VERSION` (`crates/rbr-recording/src/physics.rs`): `rust-check.sh` fails when an outcome differs from
   main's under main's version, also when two branches took the same number.
2. `RERBR_OUTCOMES_BLESS=1 cargo test -p rerbr-car-physics --test all outcomes`, and commit the file: its diff is the list
   of what the change did. `python3 scripts/physics-docs.py --since main` tells it beside the real ranges, and
   `--write` brings the notes' tables up to date.
3. Once it is merged, rerbr-cars' list is behind: write that one too (`./car check` there fails and says how), and read what
   the change did to the nine cars.

A row with `low`, `high` and `decided` is a decision, the owner's or the evidence's, with its date and reason
([decision register](physics-decisions.md#protected-outcomes)). Outside those bounds nothing is written: ask who decided it
before changing them. A new decision that a number can state gets a row in `decisions()` there.

A row with `real low` and `real high` has a range of the real thing, one place for each of its values, with its source, its
evidence, `measured`, `proxy` (another tyre, car or engine), `inferred` or `simulation`
([what they mean](physical-realism.md#evidence-kinds)), and its role. `tested against`: none of our numbers was chosen on
it. `set from`: one was, also where the choice was only informed by it, so being near it proves nothing. When in doubt it is
`set from`, and a row turns to it the day a number is chosen on its evidence.
[Where we stand](physical-realism.md#against-the-real-thing) is written from them. A value outside its range is a known miss and may stand; one that goes further out fails and is not
written. When the loss is taken on purpose, that is a decision: state it in `low`, `high` and `decided`. A comparison with
NGP is for finding a cause and is never such a range.

The list stays worth reading by three rules:

- A new row is there for real evidence, a decision, or a fault we had. The many rows with neither range nor decision only
  show what a change does elsewhere; that they hold says nothing of how real they are, and the report counts them apart.
- A range changes only with its source. `--since` scores both versions by today's ranges and names those that changed.
- An investigation ends with a row or two here, and its script goes in the same change. A script stays only while its
  question is open, or when it replays real telemetry, which no row can: `./dev gt86` does, in the daily check.

### The retired scorecards' ranges

The scorecards retired with the list held 252 real ranges (`git show 4af3367a3:data/engine-targets.csv`, `tyre-targets.csv`,
`vehicle-targets.csv`). Each was gone through on 2026-12-31:

| Where it is now | Ranges |
| --- | --- |
| On a row of the list | 118 |
| Held by a named test: a slide's direction, light braking in a turn, side grip at 10-20°, TRL's speeds, pressure, wet cooling (`rerbr-tyre-model`), the FIA's restrictors (`rbr-engine`) | 38 |
| Cited at the constant it set or bounds, where a row would only repeat the constant | 27 |
| Dropped | 69 |

Why the 69 were dropped:

- 25 are the levels of road tyres on gravel, snow and ice, or bounds on one side only. A rally tyre's level is not theirs; ours is
  held on every ground by `data/tyre-ranges.csv`.
- 16 make a claim a row holds on better evidence, 2 more on a better tyre.
- 13 are another tyre, soil or snow than any stage has, or a range too wide to say anything.
- 9 are a fifth engine sample's, made as a real car. This repository holds none.
- 3 are whole-car stops with locked wheels, which showed the test driver and not the tyre. A row on the tyre replaces them.
- 1 is a term left out on purpose: cornering stiffness against temperature (`physics-decisions.md`).

## Driving gates

`scripts/gate.sh` drives the checks' car, a Golf (`docs/cars.md`), on Playground without installed data. Two mixed-loop traces must
match byte for byte. The mixed loop, the same on dry tarmac tyres, and the smooth, washboard and jump courses each require a finish and satisfy the
measured limits in `data/playground-gate.csv`; the courses build and drive side by side. Each metric that moved
from its baseline (the file's last column) prints with the change and fails the gate; `scripts/gate.sh --rebaseline` writes the measured
values as the baseline when all are within their limits. Update the limits when an intentional change moves a metric
outside its range. Failed runs keep their traces and console logs under `target/playground-tests/`.

### NGP on Playground

`./dev ngp-gate [PACK]` runs the fixed Golf controls at one physics period per frame on the
0.38 verification straight, smooth gravel, washboard and jumps. It uses ReRBR's Golf model, the
VW Golf II GTI 16V GrpA pack (revision 25; unpacked or its zip, by default the zip in `$RBR_RSF/rsfdata/cars`) and `RBR_NGP_PHYSICS` from NGP 7.4.778.
It boots with an empty game-data folder on the prepared courses ([playground.md](playground.md)). The stage and
car fixture hashes and the checkpoints are in `data/playground-ngp.json`. The checkpoints cover every
recorded car and wheel digest, grouped in 512-frame blocks so a failure names the first differing block.

The reference from `30950ab7f` covers 61,756 physics steps. The tarmac drive reached 39.6 m/s and braked to a stop,
the two gravel runs crossed the washboard's distance window, and the jump run crested at 3.89 m and
landed on the flat runout. To record a proposed baseline, add `--record NEW.json` and review the diff
before replacing the checked-in JSON. That file holds hashes and counts.

A rebuilt Golf model changes every checkpoint, because the car record holds the model's node numbers. Its last
baseline change was only that: the frame traces of jumps and washboard are byte for byte those of the old model.

### Original recorded drive

The last original-game comparison matched 84,084 frames of drive2 attempt 5 on retail `track-10_O`
in the Ford Focus RS WRC 06. The comparison, its tests, the performance wrapper and the original-session
FFB step comparison are available from the archived checkout.

```sh
git worktree add --detach /tmp/rerbr-legacy-verification dfa33a13b
cd /tmp/rerbr-legacy-verification
./dev legacy-gate
```

The archive uses the data and Python environment described by that checkout's `docs/development.md`.
Pass `--perf BASE_BIN` there to compare step cost. The wider poison, aids and driverless matrix lives on
`ngp-frozen`.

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

The archived `harness/rsf_compare.py` compares physics, input, force feedback and sound per attempt.
See [the archived checkout command](#original-recorded-drive). That checkout's `notes/verification.md`
holds the report fields, alignment rules and recorded results. The input chain check can also run on
published sessions from the current checkout.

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

`scripts/rust-check.sh` runs fmt, clippy and tests for crates changed since the merge base with `main`, clippy for their
dependents too. `scripts/daily-check.sh` checks everything and runs both gates. The default tests
run with repository data. `scripts/compat-check.sh` checks the whole workspace with data from `dev.env`,
including the tests for retail and RSF content.

The refactor comparisons (`same-build.sh`, `same-image.py`, `same-boot.sh` and `--boot-digest`) are archived
on the `ngp-frozen` tag.

## Measuring cost

Compare instructions and allocations (`rbr-counters`), not wall time. `rbr-standalone --boot` prints them per step,
and `viewer --frames N` prints them per frame with the GPU idle. The archived performance wrapper compares
two builds' step over alternating runs. Instructions and cycles are per thread, no root: macOS `thread_selfcounts`, Linux `perf_event_open` (user space,
summed over a hybrid CPU's PMUs; needs `perf_event_paranoid` at most 2). Elsewhere they read 0.

- The allocation counts are sharded a thread each, on their own cache lines: one shared pair made the viewer's
  parallel BTB load (`rbr_btb::scene`) 9 times slower than under the system allocator (Mont Ventoux 26.7 s against
  3.1 s; sharded 3.4 s).

- Cores busy raises stepping time 60-80 %, instructions under 0.1 %; the lowest of 3 runs is the figure, since load
  only adds. An oversubscribed machine still adds up to 0.15 %, and an edit outside the step moved it 0.2-0.3 %
  (code layout and inlining), so under 0.5 % is no change. Cycles move 30-40 % between runs on a loaded machine.
- The archived `scripts/perf-step.sh` measures drive2 attempt 5 (13000 steps). The count is not linear in the code: an extra arm in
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
