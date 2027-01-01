# Agent guide

ReRBR is a Rust reimplementation of Richard Burns Rally 1.02 with NGP 7 physics: a standalone program, no original
code running, that plays the 1.02 stages, the NGP cars and the modded stages. The NGP physics is bit-exact against
recordings of the original and frozen; gameplay began as the original's and changes where we name it
(`notes/status.md`, Decisions). Rendering, sound, the HUD and the launcher are new; UI, menus and the 1.02 renderer
are not carried over.

## Start here

1. Run `git status --short` and preserve existing changes.
2. Read `notes/status.md` (what is open, decisions) and `docs/development.md` (set up, running, rules, checks).
3. Open the note for your area.

`README.md` is the user-facing overview. Keep this file an index. Paths under `src/` in comments refer to rbr-recomp, the
frozen C++98 reconstruction of the 1.02 binaries, which keeps every note as of the split.

## Where a fact goes

A fact has one place, the nearest to what it governs, so that it changes with it or fails a check:

| A fact | Its place |
| --- | --- |
| What a number rests on | The comment beside it, naming the real source: the paper, the maker, the entry of the reference library, the log and the script that reads it. Never a note |
| What the real thing does | An outcome's range (`data/physics-outcomes.csv`), a guess's range (`data/physics-guesses.csv`), a tyre's (`data/tyre-ranges.csv`) |
| What must not break | A test |
| Why it is so, or what was tried and dropped | One row in the area's decisions: `notes/physics-decisions.md` for the physics, the area's note for the rest |
| How it works now, where the code cannot show it | The area's one note |
| How to run a tool | Its `--help` or docstring |
| What a player wants to know | `docs/`, in plain words |
| What happened, when, on which branch, with which runs | Git |

An investigation, a plan or a review gets no note: when it ends, its facts go to these places and the rest is dropped.
`scripts/notes-check.py` (part of `guide-check.sh`) fails on a reference to a note or section that went, on a note this file
does not list and on a dated heading.

## How we build

What the user has asked for again and again. Where no other rule decides, these do.

- **The code is the memory.** The next change copies what it finds here, so leave one way to do a thing. Extend the
  shared helper instead of writing a local copy, share a piece when its second copy appears, and delete what a change
  replaces in that change.
- **On for everyone.** A finished improvement replaces what was there. It gets a setting only when it costs frames a
  slower machine needs, or when players' taste or hardware really differs. A switch made to try something is marked
  experimental and goes once the user has judged it: into the default, or out.
- **A better rule, not an exception.** Fix why it goes wrong everywhere, not the one stage, car or file it showed on: no
  opt-out lists, no numbers for one stage in the code.
- **Real, or called a guess.** Physical's numbers, the looks and the sounds follow data. Where there is none, say it is a
  guess in the code and in the note.
- **Physics goes from guess to fact.** Every agent changing Physical, its data and defaults too, works through
  [Working on the physics](docs/development.md#working-on-the-physics): start from a known miss or a guess, look in our
  sources first, say what should move, fix the cause, and compare with the real thing. Review the player guides, the
  engineering reference, the decision register and the area's notes in the same batch, and report what changed or why they
  still hold.
- **A test names the fault it catches.** Write one for behaviour that can break unseen. None that repeats a constant,
  a default or the code's own formula.
- **Ready to try.** For anything seen, heard or driven, end with what to start and where to look.
- **Leave the user the machine.** One viewer at a time, closed when its picture is taken.

When the user corrects the same thing a second time, propose what would have stopped it: a check first
(`scripts/guide-check.sh`), a line here only where no script can tell.

## The repositories

Each thing is changed in one place. The checkouts are side by side in `~/Projects`; each has its own `AGENTS.md`.

| Repository | What is made there |
| --- | --- |
| rerbr (this one) | The game, its physics, renderer and launcher. It holds no car |
| rerbr-cars (private) | The cars, whole: their numbers and the tests of them, engine sounds, models, textures and liveries, the converter and the checker |
| rerbr-tracks (private) | The stages: the Playground and the Spa rally |
| rerbr-content (**public**) | Nothing is made there: the finished cars and stages as packs, their pictures and the signed list the launcher reads |

A car goes rerbr-cars → `./car pack` (into rerbr-content) → published; the checks here drive a published one (`docs/cars.md`, "The checks' car"). A stage goes
rerbr-tracks → `publish.py` in rerbr-content → published. Publishing is always the user's call.

## Notes

For players:

| Page | What it tells |
| --- | --- |
| `docs/experimental-physics.md`, `docs/force-feedback.md` | How Physical drives, and what the wheel gives |
| `docs/cars.md`, `docs/packs.md` | A car's folder and the checks' car; getting, installing and making packs |
| `docs/assetto-tracks.md`, `docs/import-disc.md`, `docs/screens.md` | Adding Assetto Corsa tracks, importing the retail disc, ultrawide and triple screens |

Physical, our car physics:

| Page | What it holds |
| --- | --- |
| `docs/physical-reference.md` | How it works: a step, the tyre, the axles and what each setup key does, engine to brakes, damage, how it meets the game, how to measure it |
| `notes/physics-decisions.md` | Why it is so, and what was tried and dropped |
| `notes/physical-realism.md` | Where it stands beside the real thing, what misses, what would settle each open point |
| `notes/physics-numbers.md` | What each number rests on, generated from the comments beside them; the guesses ranked by what they do in a drive: `data/physics-guesses.csv` |
| `data/tyres/SOURCES.md`, `data/tyre-ranges.csv` | The tyre types: what each value rests on, the published ranges |
| `notes/water.md` | Water on the roads: the water map, how it is built, what the physics and the renderer take from it |
| `notes/verification.md`, `harness/README.md` | How the checks work: locked outcomes (`data/physics-outcomes.csv`), gates, recordings, masks, stage sweep, measuring cost |

The original and NGP:

| Page | What it holds |
| --- | --- |
| `notes/physics.md` | NGP's physics, frozen and exact: the step in order, where each quantity is, float rules, porting rules, store seam |
| `notes/ngp.md` | NGP 7.4.778: adding a version, stepping, load path, controls, force feedback, H-shifter, UDP telemetry |
| `notes/ngp-fill.md` | Our cars on NGP: their own values (`ngp.json`), the fill they come from, the strut fit |
| `notes/car-model.md` | The car file, `car.json`: who reads what, adding a field, an NGP pack as a car file |
| `notes/playground.md` | The four prepared courses of the driving checks, and making them again |
| `notes/formats.md` | File formats: what spans several files; each layout stands at its parser. Key tables `data/physics-lsp-fields.md`, `data/ngp-lsp-keys.md` |

Stages, picture, sound and game:

| Page | What it holds |
| --- | --- |
| `notes/btb.md`, `notes/assetto.md`, `notes/dirt-rally.md` | BTB stages, and Assetto Corsa and DiRT Rally ones converted to them (experimental) |
| `notes/renderer.md` | The renderer: how a frame is made, each system's rules, measuring |
| `notes/sound.md` | Sound: sources in play, places, volumes, voices, banks |
| `notes/gameplay.md` | Controls and the steering filter, race flow, rally school, weather, sessions and circuits, saves |
| `notes/season.md` | The championship: the pace model's calibration, choices |
| `notes/cameras-hud-launcher.md` | Cameras, HUD, launcher: rules across the pages, the player's folder, replays' side files |
| `notes/sources.md` | Where the game's files come from: the sources list, the retail disc, how our packs are published |
| `notes/references/README.md` | Third-party code, data and recordings: licences and what each covers |

In the other repositories: how a car is made and checked (`rerbr-cars/README.md`, `rerbr-cars/docs/process.md`,
`rerbr-cars/docs/requirements.md`), and the track maker (`rerbr-tracks/notes/track-maker.md`). The papers, logs and manuals the
comments name are in the reference library, `~/rerbr-dev/references/sources`.

## Important paths

| Path | Purpose |
| --- | --- |
| `crates/rbr-formats` | Game file parsers, one module per format |
| `crates/rbr-btb` | BTB stages (experimental): their files, the map 41 files built from them, their scene |
| `crates/rbr-ac-tracks` | Assetto Corsa tracks as BTB stages (experimental): KN5 and AI readers, the import the launcher's Add calls |
| `crates/rbr-image` | Image decoding (JPEG, PNG, BMP, every DDS layout) and DXT1/DXT5/BC7 encoding with mips, for the renderer and the converters |
| `crates/rbr-btb-writer` | The BTB stage writing the converters share (experimental): textures, meshes, road, pacenotes, collision checks, stage preparation |
| `crates/rbr-stage-edits` | Hand edits of a built stage (ours): props placed, generated objects removed or changed, in a JSON beside the stage's sources; written by the viewer's edit mode, applied by rerbr-tracks' build |
| `crates/rbr-car-model` | The car model writer our cars' models are made with: pieces, styles, the template's model and ini, the shaders file (`docs/cars.md`, "The model") |
| `crates/rbr-dirt-rally` | DiRT Rally and DiRT Rally 2.0 stages as BTB stages (experimental): readers of the player's install (PSSG, binary XML, JPAK collision, NeFS archives), kept in this crate, and the import on the shared BTB writer |
| `crates/rbr-math` | Shared vector, quaternion, matrix and x87-compatible math primitives used by physics, gameplay and rendering |
| `crates/rbr-physics` | Physics ports (1.02 and NGP), `ports.csv` lists them; the step (the runner) on the ports and the typed state in `src/step` |
| `crates/rbr-world` | The world (ours and the ports' shared half): stage, entities, collision solver, drive line, `WorldHandle`/`StageWorld` queries, scenery, and the foundation (`mem`, store seam, exe view, math) the ports share; `rbr-physics` depends on it, the physical glue depends on it instead of `rbr-physics` |
| `crates/rerbr-car-physics` | Our physical car (the Physical profile): rigid body on four corners, suspension, driveline, aids, aero, damage hooks, built from the car file's core only and stepped through the contract; no NGP code (`docs/physical-reference.md`) |
| `crates/rerbr-car-contract` | The world-car contract (ours): the plain values and the two traits, `CarPhysics` and `WorldQuery`, a car and a world meet in (`docs/physical-reference.md`, "The contract") |
| `crates/rerbr-contacts` | Body contacts (ours, pure): the car's hull or box and the movable props against triangles and convex hulls, resolved as impulses; what stands against a wheel (`wheel`) (`docs/physical-reference.md`, "Contacts and props") |
| `crates/rerbr-car-damage` | The physical car's damage (ours, pure): the game's damage state (lossless with `CarriedDamage`), the exe's tables, the impact rules, zones from the car model's maps, the impact's force; tests against the port (`docs/physical-reference.md`, "Damage") |
| `crates/rerbr-car-tests` | The closeness tests (ours): pad manoeuvres, straight-line schedules, metrics, noise floor and report over the contract; run as `rbr-standalone --car-tests` (`docs/physical-reference.md`, "Measuring") |
| `crates/rbr-engine` | Engine models (ours): `realistic`, the mean-value engine Physical drives, calibrated on a car's full-load curve; `curve`, the torque curve the closeness tests and the driveline's tests use |
| `crates/rbr-ffb` | Force-feedback models (ours, no NGP state): the road's texture and the physical car's tyre torque; `rbr-standalone`'s `ngp_ffb` feeds NGP's car into them |
| `crates/rbr-counters` | Work counts for measuring the step and the frame: retired instructions, cycles, allocations |
| `crates/rerbr-water` | The water map (ours, pure): wetness and standing water per road spot from the `.col`, `.trk` and the weather; road material families (`notes/water.md`) |
| `crates/rerbr-tyre-model` | The tyres (ours): the types in `data/tyres` sized to a car (`catalogue`), hard ground (`brush`), loose ground (`loose`), grip per ground (`grip`), heat and wear (`tread`, `thermal`), pressure, flats, bore torque; no `rbr-physics` |
| `crates/rbr-gameplay` | Gameplay loop: input to car control, tick, stage events, timing, race flow |
| `crates/rbr-season` | The championship (ours): built rallies and seasons on any installed stages; the 1.02 AI engine (`ai`), service park, field, tracks, standings, save |
| `crates/rbr-car-spec` | The car file, `car.json` (ours, `notes/car-model.md`): the core with sources, curves and per-surface values, and simulator namespaces; one version is read. The fields' docs hold real cars' figures with their sources |
| `crates/rbr-ngp-car` | NGP packs as car specs and back, lossless (`ngp-car`): the core where a key's meaning is clear, the rest verbatim in `ngp`; and our cars' own NGP values (`own`), made from their core and laid over an installed pack |
| `crates/rbr-lang` | The texts a player reads (ours): one JSON per language, `t!` (`docs/development.md`, Texts) |
| `crates/rbr-session` | Sessions (ours): course, format, timing events, lap timing and end rules over the 1.02 loop |
| `crates/rbr-school` | Rally school: lessons, filter bank, verdict, on `rbr_gameplay::format` |
| `crates/rbr-standalone` | The physics program (`--boot`, `--live`) |
| `crates/rbr-render` | wgpu renderer and the driving window (`viewer`) |
| `crates/rbr-input` | Live input: bindings, joysticks, the control payload (`controls`), force feedback, wheel rotation and rev lights, H-shifter, menu gamepads; `input_check` |
| `crates/rbr-sound` | Gameplay sound from the car's state (`rbr_recording::car`) and the race's and step's records |
| `crates/rbr-launcher` | The launcher (binary `rerbr`) |
| `crates/rbr-recording` | Harness recording and live record readers |
| `harness/` | Driving manoeuvres and telemetry against real drives, session files |
| `RBR_RECORDINGS` | Recorded drives (`drive-*.bin`, RSF sessions); not in git, published set via `scripts/fetch-test-data.sh` |
| `docs/` | The development guide, the players' pages, Physical's reference, the reference shots |
| `original/` | Original binaries and game data (gitignored, `SHA256SUMS` only) |
| `data/` | Test data hashes and file lists, generator inputs |
| `scripts/` | `rust-check.sh`, `guide-check.sh` (this guide's rules over the added lines), `daily-check.sh` (main's daily checks), `gate.sh` (the checks' car on Playground), `gt86-check.sh` (a real car's track drives on the physical car), `gt86-logs.sh` (fetches those drives), `checks-car.sh` (fetches that car), `same-drive.sh` (its drives recorded on one system and replayed on another), `ngp-playground-check.sh` (the NGP Golf on Playground), `compat-check.sh` (Rust tests with installed data), `test.sh` (a crate's tests, binaries side by side), `heavy.sh` (the machine-wide queue), `dev-env.sh` (the `dev.env` folders), `render-shots.py` (reference shots, `data/shots.json`), `weather-sheet.py` (local weather reference), `grade-chart.py` (the `viewer --chart` ColorChecker read against its own colours), `bench.py` (worst-case frame rate), `make-hrtf.py` (the headphone mode's filters), `school-sweep.sh` (every lesson headless), `stage-sweep.sh` (every RSF stage headless), generators of Rust tables, NGP tools |

Treat `original/`, `build/` and the recordings as local data. Do not commit their contents.

## Shared helpers

Look here before writing one; extend it when it nearly fits.

| For | Use |
| --- | --- |
| Reading little-endian bytes and NUL-ended strings | `rbr_formats::le`: `Reader`, `u32_at`, `f32_at`, `c_str` |
| INI text, a file in an `.rbz`, a DDS header | `rbr_formats::ini::{sections, read, section}`, `rbr_formats::rbz::{read, read_from}`, `rbr_image::dds_header` |
| A reader's test against damaged files | `rbr_formats::damage`: `never_panics`, and `Capped` as the test binary's allocator (feature `fixture`) |
| A text a player reads | `rbr_lang::t!`, its English in `crates/rbr-lang/lang/en.json` (`docs/development.md`, Texts) |
| Vectors and triangles of a converter | `rbr_btb_writer::geometry` |
| A game's stage written as a BTB stage: its materials, grounds, instances and picture | `rbr_btb_writer::{convert, preview}`; the game's folder in a Steam library `rbr_btb_writer::steam`; a country's code `rbr_btb_writer::ini::country_code` |
| `smooth`, `smoothstep` | `rbr_math::math` |
| wgpu buffers, layouts, samplers, reading back | `rbr-render/src/gpu_util.rs`; in shaders `colour.wgsl`, `froxels.wgsl`, `vertex_words.wgsl` |
| A mesh in a test | `rbr-render/src/stage/testing.rs`, and `..Default::default()` for `Mesh`, `DrawState`, `Vertex` and `Stage` |
| A flat or empty world under a car | `rerbr_car_contract::worlds`; a tyre alone `rerbr-tyre-model/src/rig.rs`; a booted drive `rbr-standalone/src/test_boots.rs` |
| A launcher setting | One field, one read line and one write line in its group (`rbr-launcher/src/settings/keys.rs`), its viewer flag in the group's `args` |
| A viewer flag, or one in a saved command | `rbr_render::options::{Args, Flag}`; `rbr_recording::replay::{value, has}` |
| A live record | `impl rbr_recording::live::Record`, a field in the standalone's `Picture` and a `records.push` line in `Live::answer_bytes`; the viewer takes it with `records.get()` |

## Rust rules

- NGP 7's port is frozen at tag `ngp-frozen`. The current NGP regression uses fixed Playground recordings
  through `./dev ngp-gate`. The original comparison tools are archived at `dfa33a13b`.
  Physical is checked by its locked outcomes, `scripts/gate.sh`, `./dev gt86`, `rerbr-car-tests` and its autopilot traces.
- Presentation (rendering, sound, HUD, launcher) never changes the physics: it reads the physics' state after a step
  through `rbr_physics::step::read` (plain values), or copies a payload at an existing host sink, without writing to it.
- One module or crate per system. Shared files (`renderer.rs`, `viewer.rs`, both `live.rs`, `lib.rs`, `Cargo.toml`,
  the README tables) get small hooks only. Data parsers go in `rbr-formats` (DiRT Rally's stay in `rbr-dirt-rally`), one module per format, with a test over
  every retail file it covers (`RBR_DATA`).
- Never branch on an error's text: give the error a type.
- A comment states the rule, why it holds and what a number rests on. Dates are git's; what was tried and dropped goes in the
  area's decisions.
- Physics ports are pure functions over typed values; memory access (`Mem`, raw offsets) only in the subsystem's
  `layout.rs` or `layout/` directory.
- Never commit game files: no binaries, data, community content or anything extracted from them. The exceptions are
  generated tables of small functional game data (`exe_data.rs`, `lsp_tables.rs`, `prime_lsp.rs`), which let the game
  run on the retail disc's files alone; assets (textures, models, animations, sounds, speech, binaries) are never
  committed, except our own under `crates/*/assets`. A car's are never here: they are rerbr-cars'.

## Git hygiene

- Keep the main checkout (`~/Projects/rerbr`) on `main`. Create or reuse a separate Git worktree for worker
  branches before making changes.
- Keep changes limited to the assigned system.
- Preserve unrelated dirty files in the main checkout.
- Commit small, logical batches on the worker branch. Do not push.
- Never use `git stash`: the stash is shared by every worktree, so another worker can pop your entry. Set work aside
  with a WIP commit or a patch file.
- Merge the current integration branch into a worker branch that has fallen behind, before its final check.
- Report conflicts, failing checks and unresolved questions.
- Run heavy commands (wide tests, surveys, sweeps, release builds of many crates) through `scripts/heavy.sh
  COMMAND`: one at a time on the machine, in a memory-capped scope, so a run out of memory is killed alone, not the
  agent manager it runs under. `rust-check.sh`, `gate.sh`, `test.sh` and the sweeps already do. Queue at most one at
  a time; `scripts/heavy.sh --status` shows the run holding the lock and the runs waiting. A build of one or two
  crates does not need it. While a run holds the lock it should use the machine: tests through `scripts/test.sh`
  (the binaries side by side; `cargo test` runs them one by one), independent drives or commands side by side
  (`xargs -P`, or `&` and `wait`), and a bisect's or a survey's steps in one run, not one run each.
- Know a heavy run's usual time (the release test suite about 2 min, `gate.sh` a few, `test.sh` on a crate or two a
  few). A run far past it is a slowdown your change made: stop it, time one slow test alone outside
  the queue against the integration branch, fix it, then run the checks again. `heavy.sh` stops any run after
  `RBR_HEAVY_TIMEOUT` minutes (default 40). Never raise `RBR_HEAVY_MEMORY` or run outside the queue to get ahead of
  it; start a long queued run detached (`setsid nohup`) so a tool call's timeout cannot kill it while it waits.
- Each worktree has its own `target/`, so a new one compiles everything again.
  Reuse a worktree for the next task (a new branch from the integration branch in it) rather than making a new one;
  remove worktrees when their line of work ends.
- The disk is shared and fills: keep run outputs under `/tmp/<worktree>-<what>/` and remove them when the task ends;
  when a branch merges, run `cargo clean` in its worktree: build files can be on another disk (`docs/development.md`),
  where removing the worktree leaves them.
  `heavy.sh` refuses to start a run below `RBR_HEAVY_MIN_FREE` GB free (default 20, exit 75): free your own space,
  never another session's files.

## Checks: when and who

Checks take minutes and queue machine-wide (`scripts/heavy.sh`). Run the cheapest check that answers the question.

- While working: `cargo check -p <crate>` and the unit tests you touch (`cargo test -p <crate> <filter>`).
- A crate's integration tests are one program: a new file in `tests/` gets its `mod` line in `tests/all.rs` (each program
  links the whole crate again, and writing them was most of a full test build's time).
- Before every commit: `scripts/guide-check.sh`, this guide's rules a script can read (under a second, no queue).
- A worker branch, when its change is complete: `cargo fmt --all`, `cargo clippy -p <crate>` and
  `scripts/test.sh -p <crate>` (every test binary runs even after one fails) on the touched crates, once.
  Run `scripts/gate.sh` only for a change meant to alter how the car drives, whose new baseline is committed with it, or to
  the gate itself, and `./dev ngp-gate` for changes to the NGP port, its world or its step (`rust-check.sh` runs it when the change
  touches `rbr-physics` or a crate it builds on). A deleted or renamed port also
  updates `crates/rbr-physics/ports.csv`.
- Every merge into main or an integration branch (whoever merges): `scripts/rust-check.sh`, once on the merged result, or
  once for a batch of merges. It is never skipped: "merge without checks" means without the daily ones.
- Once a day on main, and on the commit of a release: `scripts/daily-check.sh`, in the main checkout: every
  crate's tests and both gates. `rust-check.sh` ends with its last result. When that says it is due, whoever merged runs
  it after the merge; when it says main failed, mending that comes before any other merge.
- A failing check is diagnosed from the code and targeted tests, then run again once after the fix; never re-run
  to probe.
- Notes, docs and comments need no checks.

## Definition of done

A Rust batch, as merged, includes:

- `scripts/rust-check.sh` printing PASS with repository data.
- Changes to the NGP port, its world or its step also require `./dev ngp-gate` to print PASS (`rust-check.sh`
  runs it for them when `dev.env` sets `RBR_NGP_PHYSICS` and `RBR_RSF`).
- A physics outcome that moved (`data/physics-outcomes.csv`, `notes/verification.md` "Locked outcomes") only on purpose:
  with a new `PHYSICAL_VERSION`, the file written anew, and never past a decision's bounds or further from the real thing
  without its owner. An investigation ends with a row there, and its script goes. rerbr-cars' list follows.
- A gate whose metrics moved from their baseline fails; after a deliberate change to the car or the courses,
  `scripts/gate.sh --rebaseline` writes the new baseline into `data/playground-gate.csv`, committed with the change.
  Changes to retail or RSF formats and loading also run the
  relevant tests with `scripts/test.sh --compat -p <crate>` and the required data in `dev.env`.
- For a format, a test parses every retail file it covers.
- for visible or audible systems: before/after captures or a short audio render;
- each new fact in [its place](#where-a-fact-goes), what the change made untrue taken out, and a report listing commits,
  checks and blockers.
