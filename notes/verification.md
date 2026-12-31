# Verification

How the checks work and what they prove. Which check to run when: `AGENTS.md`. How to run each one: its script's docstring or
the [development guide](../docs/development.md).

## Done means

For the NGP port: fed a recorded drive's inputs, it gives the original's car and wheel state bit for bit after every physics
step, over the whole drive, and the same stage events (splits, finish, timing). A branch no recorded drive reaches is not
checked. Only these differences are allowed, each with evidence that the original differs from its own recording:

- the sign of a default NaN, negative on x86 and positive on arm64, which no comparison or arithmetic sees;
- words the original fills from uninitialised stack or heap and that nothing reads later, lane 3 of its vectors among them;
- heap addresses, which are counted and not compared;
- words the game writes once for each rendered frame, outside the step.

[Masks](#masks) names the words. The port is frozen at the tag `ngp-frozen`, so on main only the [NGP gate](#ngp-on-playground)
runs with every merge that touches it. Physical is held by its [locked outcomes](#locked-outcomes), the
[Playground gate](#driving-gates) and the closeness tests of `rerbr-car-tests`.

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

`scripts/gate.sh` drives the checks' car, a Golf ([docs/cars.md](../docs/cars.md)), on Playground and needs no installed data.

- Two traces of the mixed loop must be the same byte for byte.
- The mixed loop, the same on dry tarmac tyres, and the smooth, washboard and jump courses each have to finish within the
  measured limits of `data/playground-gate.csv`.
- A metric that moves from its baseline, the file's last column, fails the gate too. After a deliberate change
  `scripts/gate.sh --rebaseline` writes the measured values, when all are within their limits. Widen a limit only for a change
  that is meant to move it.
- A failed run keeps its traces and logs under `target/playground-tests/`.

### NGP on Playground

`./dev ngp-gate [PACK]` drives fixed controls in ReRBR's Golf model with the VW Golf II GTI 16V GrpA pack and NGP 7.4.778 on
four prepared courses: the tarmac straight, smooth gravel, the washboard and the jumps ([playground.md](playground.md)). It
boots with an empty game folder. `data/playground-ngp.json` holds the hashes of the courses and the car, and a digest of
every recorded car and wheel word for each block of 512 frames, so a failure names the first block that differs.

For a new baseline, write one with `--record NEW.json` and review the difference before replacing the file. A rebuilt Golf
model changes every checkpoint, because the car's record holds the model's node numbers. That alone is no physics change:
the frame traces of the old and the new model are then the same.

### Original recorded drive

The port matched the original on 84,084 frames of drive2 attempt 5 (`track-10_O`, Ford Focus RS WRC 06). `rbr-standalone --boot
--recording FILE` on main still compares the car and the wheels with a recording after every step. The wider comparison
(gameplay reads, sound, the session's force feedback, step cost) is in the archived checkout:

```sh
git worktree add --detach /tmp/rerbr-legacy-verification dfa33a13b
cd /tmp/rerbr-legacy-verification
./dev legacy-gate
```

It uses the data and the Python environment that checkout's development guide describes. The matrix over more cars and
surfaces, the runs with poisoned memory and the tools that record the original game run on the tag `ngp-frozen`.

## Recordings

`RBR_RECORDINGS` holds them; they are not in git. `scripts/fetch-test-data.sh` downloads the published set
(`data/test-data.recordings`). A recording is the only evidence of what the original did, and new ones need the tag's tools.

| File | Holds | Layout |
| --- | --- | --- |
| `drive-<name>.bin`, `.auto` | FRM1: the controls, the car and the four wheels, one frame for each physics step; the `StartGame` numbers | `rbr-recording/src/lib.rs` |
| `drive-<name>.playback.bin` | The same controls played back in the original: two runs of one drive show which words it does not repeat | as above |
| `<name>.peek.bin` | PEK1: gameplay values FRM1 lacks (race clock, timing, the input filter), one record for each step | `rbr-recording/src/peek.rs` |
| `rsf/<name>/<n>/` | A RallySimFans session's attempt, [below](#rsf-sessions) | `harness/session.py` |

### RSF sessions

Real drives in RallySimFans with NGP 7.5.779. `<n>` is the attempt.

| Path | What |
| --- | --- |
| `<n>/physics.bin`, `<n>/session.bin` | The attempt's FRM1, and its RSS1: devices, controls, sounds, force feedback, opened files |
| `<n>/attempt.txt` | The RSF car in slot 5 at the start (`rsf_car_id`, `rsf_car_physics`, `car_name`) and `setup=` |
| `<n>/setup.lsp` | The starting setup, when it was a saved one |
| `config/`, `devices.txt`, `meta.txt` | Controller profiles, RBRControls and NGP settings, the devices, the input settings |
| `audio.wav`, `audio.txt` | The session's sound |

A published session is stripped (`session.py --strip`): an opened file is only its SHA-256, except the player's own setups
and the `.acm` profile.

Facts for reading one:

- The game feeds the car from NGP's input thread, about 1000 times a second. The car's control filter runs on the step's
  thread.
- An attempt opens the pack's three `setups/d_*.lsp` and scans every `rsfdata/Physics/*/setups/`. The setup it drives is the
  saved one opened from `SavedGames/<pack>/` just before the first step, or else a default. The struts' damping in the first
  frame confirms it (`wheel+0x670`: bump at `+0xc`, rebound at `+0x10`, the setup's own values).
- Wine shows the wheel and the shifter as `/dev/input/event*`; `harness/ffb_trace.sh` traces what is written to them.

### Input chain check

`input_check SESSION_DIR [ATTEMPT...]` (`rbr-input`) runs a session's device reads through our input chain and compares each
control payload with the recorded one. `scripts/compat-check.sh` runs it over every session. Delivery rules and assumptions:
`crates/rbr-input/src/bin/input_check/session.rs`.

- A session that records when the game took each read (DLV1) is compared at those reads.
- In one that does not, a payload may also match one of the reads around the estimated one. That proves less.
- An attempt without an `.acm` that names the session's devices is not compared.
- Exit code 0: every payload is equal. 1: one differs. 3: no attempt could be compared.

## Masks

Words the recording compare leaves out. Each is named, with its evidence, in `crates/rbr-physics/src/step/runner/compare.rs`.

| Class | Words | In `compare.rs` |
| --- | --- | --- |
| Frame counters | car+0x824, +0x658, +0x674 | `static_mask` |
| Ever NaN, infinite or above 1e20 in the recording | per recording | `static_mask` |
| A wheel's stack garbage in the recording | wheel+0x9ac | `static_mask` |
| Stale stack: lane 3 of vectors and what is blended from it | 23 car words, 4 a wheel | `STALE_CAR`, `STALE_WHEEL` |
| Written once a rendered frame (`CCar::Vf28x`) | car+0x660, +0x670, +0x814 | `FRAME_LOOP_CAR` |
| Heap residue: w of the contact point, from the strut ray's start | wheel+0x6ec | `HEAP_WHEEL` |
| The w lane of a wheel body's position and window start under NGP | wheel+0x14c, +0x33c | `NGP_PADDING_WHEEL` |
| Run noise: the recorded load never changes the word and our boot holds another value | per recording, until either side changes it | `Compare::at_start_of` |

Differing stale words are counted and printed apart, never dropped. A word joins a list only with evidence that the original
differs from its own recording.

## Stage sweep

`scripts/stage-sweep.sh` drives every stage of a RallySimFans install with the autopilot. It checks loading and the ground, not
the driving:

- A stage that does not load is encrypted by RallySimFans (26 of 443 folders: the `.lbs`, or the textures of 432 in the
  archive of 431). Any other is a fault.
- No panic, no NaN, no car through the ground. A car far below the drive line can be one that slid down a bank.
- About one drive in six gets stuck or leaves the road, and that is the autopilot's: hairpins under 5 m/s, and walls in the
  `.col`, which it does not see. It steers around the `.trk` props only.
- Weather 1 (normal wear) changes the drive on a third of the stages, a wet row on all.

## Measuring cost

Compare instructions and allocations (`rbr-counters`), not wall time: busy cores raise the step's time by 60 to 80 % and its
instructions by under 0.1 %. `rbr-standalone --boot` prints them for each step, `viewer --frames N` for each frame. On Linux
they need `perf_event_paranoid` at most 2.

- Take the lowest of three runs, since other load only adds.
- Under 0.5 % is no change: code layout and inlining alone move the count by 0.2 to 0.3 %.
- The count does not follow the lines of code. One more arm in `Mem::pages_for` stopped `Mem::u32` from being inlined and
  cost 9 %.
- For the GPU, `scripts/perf-gpu.py` ranks the passes of one build, on macOS only. The GPU's clock moves the times by 30 %
  between runs, so two builds need a fixed performance state.
