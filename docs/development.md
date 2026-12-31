# Development

How to build ReRBR, run it, find your way around the code and check a change. Each area has a note in
[`notes/`](../notes/) with the detail, and [status.md](../notes/status.md) lists the open work.

## What ReRBR is

ReRBR is a Rust rally simulator. It reads an existing RBR or RSF install in place or runs on stages and cars
you add. No original code runs. The 1.02 data words are built in (`rbr_formats::exe_data`). The default NGP
profile reads the player's NGP 7.4.778 tables from `NGP.dll` and physics data from `physics.rbz`.

The NGP simulation must match recordings of the original bit for bit. Gameplay began as the original's and
differs where [gameplay.md](../notes/gameplay.md) says so. ReRBR's own
[physical car](../notes/physical-car.md) is in preview. The renderer, sound, HUD, cameras and launcher are
ours. See the [Rust plan](../notes/rust-plan.md) for scope and milestones.

## Set up

You need Rust through rustup (`rust-toolchain.toml` pins the version CI uses), SDL3 and `pkg-config`, plus the ALSA
and udev development packages on Linux. On Windows 10 or 11
(x86_64), use rustup's MSVC toolchain with the Visual Studio Build Tools ("Desktop development with C++") and cmake
in place of SDL3 and `pkg-config`, and add `--features rbr-input/sdl-static` to every cargo build, test and clippy.
That builds SDL3 from source, as CI does. The repository checks use Python 3 for the physics guides.
No third-party packages are needed for that check.

```sh
git clone https://github.com/JodusNodus/rerbr.git && cd rerbr
cargo test --workspace
python3 -m venv .venv && .venv/bin/pip install unicorn numpy   # only for the harness tools
```

Tests that need game data or recordings skip when their environment variables are unset.

### Test data

The default Rust checks and driving gate use repository data and one published car, [the checks' car](cars.md#the-checks-car):
`scripts/checks-car.sh` fetches it once (`scripts/test.sh` and the gates run it), and `RERBR_CHECKS_CAR=FOLDER` names
another car folder in its place. Without it the tests that need a car skip. For compatibility checks, copy
`dev.env.example` to `dev.env` and fill in what you have. Worktrees read the main checkout's copy.
`scripts/compat-check.sh` names the unset variables whose tests skip.

| Variable | What | Where from |
| --- | --- | --- |
| `RBR_DATA` | the retail 1.0 install, one folder per installer group (`Root/`, `Cars/`, `Maps/`, ...) | your disc (below): `OUT/retail-install` |
| `RBR_PATCH` | the official 1.02 patch's `Main_group` (tests and `scripts/gen-exe-data.py`; the program does not need it) | your disc and patch (below): `OUT/Main_group` |
| `RBR_RECORDINGS` | drives recorded in the original game (`drive-*.bin`) | `scripts/fetch-test-data.sh` (below) |
| `RBR_NGP_PHYSICS` | an NGP 7.4.778 `physics.rbz` with NGP cars in slots 2, 4, 5 and 6 | below |
| `RBR_NGP_DLL` | NGP 7.4.778's `Plugins/NGP.dll`, in place of the install's | the NGP package; the reader checks its SHA-256 |
| `RBR_NGP` | a folder with `7.4.778/physics.rbz` and NGP car `.lsp` files under `cars-rsf/` | the NGP package and the car packs |
| `RBR_RSF` | the game folder (the first source) in use when set (an unsaved developer override pairing the game data with sample community packs) | your own install |
| `RBR_CAR_PACKS` | folders holding NGP pack folders and zips (`:`-separated), for `rbr-ngp-car`'s tests and `scripts/ngp-car-spec-drive-check.sh`; unset skips them | your own packs |
| `RBR_SAVES` | the `SavedGames` files 1.02 wrote: `pf<name>.rbr`, `.acm`, `pfresult.rst` | play 1.02 once (a new profile, no records) and copy the folder |

**From your disc.** `DISC` is the retail disc's `.iso` or folder, `PATCH` the official 1.02 patch (`RBR_v102.zip` or
the patch `.exe`). `OUT` must be new or empty and takes 2.8 GB.

```sh
cargo run --release -p rbr-launcher -- --extract-test-data DISC PATCH OUT
export RBR_DATA=OUT/retail-install RBR_PATCH=OUT/Main_group
```

`cd OUT/retail-install && shasum -a 256 -c <repo>/original/retail-1.0/install.SHA256SUMS` checks the install.

**NGP.** Only the 7.4.778 `NGP.dll` is supported (`ngp-compat` checks another one against it:
[ngp.md](../notes/ngp.md#adding-an-ngp-version)). Take `physics.rbz` from the NGP package (`RBR_NGP-7.4.778.507.7z`)
and put four NGP cars in it, each from its gvrc.de physics pack (`<Car> - NGP
Physics.zip`, unzipped; an install with community packs has the same folders under `rsfdata/cars/`):

```sh
cp <NGP package>/physics.rbz ngp-physics.rbz
python3 -I scripts/ngp-install-car.py ngp-physics.rbz mg_zr    "BMW_M3_E30_GrpA_ngp6"                         # slot 2
python3 -I scripts/ngp-install-car.py ngp-physics.rbz p_206    "Ford_Fiesta_Rally4_ngp6"                      # slot 4
python3 -I scripts/ngp-install-car.py ngp-physics.rbz s_i2003  "Ford_Fiesta_Rally3_ngp6"                      # slot 5
python3 -I scripts/ngp-install-car.py ngp-physics.rbz t_coroll "Toyota_Celica_2000GT-FOUR_RC_ST185_GrpA_ngp6" # slot 6
export RBR_NGP_PHYSICS=$PWD/ngp-physics.rbz
```

**Recordings.** They are release assets; `data/test-data.SHA256SUMS` names the release and checks the download:

```sh
eval "$(scripts/fetch-test-data.sh ~/rerbr-test-data)"   # sets RBR_RECORDINGS
```

The published RSF sessions store hashes of game and car-pack files. `harness/session.py --strip` prepares
those bundles, and the compatibility tests read the recordings. The archived comparator can resolve the
original drive's setup from `RBR_RSF` and check its hash.

## Running it

`cargo build --release && target/release/rerbr` builds the three programs a player needs and starts the launcher:
`rerbr` (the launcher), `viewer` (the driving window) and `rbr-standalone` (the physics). The launcher starts the
viewer, which starts the physics process. `cargo build --workspace` builds every tool as well. Each program has `--help`.

Run `./dev` for the command list. Use `./dev test physics` for the physics crate, `./dev check` for the Rust
checks and `./dev gate` for the physical Golf on Playground. Use `./dev ngp-gate` to check
the NGP Golf against the Playground baseline. The [archived original comparison](../notes/verification.md#original-recorded-drive)
runs in a separate checkout. On Windows, build and test with cargo and `--features rbr-input/sdl-static`, as in Set up above.

`./dev run` (`scripts/launcher.sh`) builds them and starts the launcher with the overrides below, taken from the main checkout's
`original/` folder where it has them. Settings > General > Physics offers NGP 7 and Experimental (Physical).
`./dev run --physics ngp` or `physical` picks one for the session.
Without overrides the launcher reads the sources chosen on its Settings page.

| Override | Replaces |
| --- | --- |
| `RBR_DATA`, or `rerbr --data DIR` | the game data (the extracted retail install works too) |
| `RBR_PATCH` | the 1.02 files |
| Settings field `ngp_dll` (unsaved: `RBR_NGP_DLL`) | NGP's DLL. Empty, it follows the game folder's `Plugins/NGP.dll`; with a missing or unsupported DLL the drives run on Experimental (Physical). With this and `ngp_physics` empty, a downloaded copy in the player's folder (`NGP 7.4.778/`) is used |
| Settings field `ngp_physics` (unsaved: `RBR_NGP_PHYSICS`) | NGP's archive |
| `RBR_RSF` (unsaved, never saved) | the game folder (the first source) in use when set, for pairing the game data with sample community packs |
| `RBR_CIRCUIT=1` | shows the Circuit page (laps on a circuit), not released yet |
| `RERBR_HDR=1` | offers HDR10 and scRGB output on Windows and Linux (experimental): the launcher's HDR row and the viewer's `--hdr` (`hdr_output::offered`); without it both are off there. macOS's extended dynamic range needs nothing |

On Windows the launcher and the viewer open no console window. Started from Explorer or `cmd`, they write stderr to
`rerbr.log` in the player's files folder, and stdout shows only when redirected (`rerbr.exe --list > list.txt`).

## Code map

Each crate in the Cargo workspace lives in `crates/<name>/`. [AGENTS.md](../AGENTS.md) indexes the
crates, scripts and notes. Follow one physics step in [NGP](physics-map.md) or
[Physical](physical-reference.md). The local caches, builds and packages in `build/`, `target/`
and `dist/` stay out of git.

## Rules

- NGP 7's port is frozen at tag `ngp-frozen`. Its current driving regression uses `./dev ngp-gate`
  and the recorded Golf checkpoints on Playground. Physical is checked by `scripts/gate.sh`,
  `rerbr-car-tests` and its autopilot traces.
- Presentation (rendering, sound, HUD, launcher) never changes the physics. It reads values after a step
  through `rbr_physics::step::read` or copies a payload at an existing host sink.
- One module or crate per system. Shared files (`renderer.rs`, `viewer.rs`, both `live.rs`, `lib.rs`, `Cargo.toml`,
  the README tables) get small hooks only.
- Each ReRBR physics profile has a version in
  `crates/rbr-recording/src/physics.rs`; times, ghosts and the stage records and personal bests (a folder of
  `SavedGames` each, `SaveDir::physics`) are kept per line, `profile@major.minor` (`PhysicsId::line`, the folder named
  `profile@major.minor.0`). A change that moves the car differently under a profile raises its version: a patch keeps
  the players' records and times, a minor or major raise starts them afresh. A replay plays only on its exact version
  (kept beside it, `.rrp.physics`). The retired experimental profiles' versions stay in the same table as
  known-but-never-current entries, so their times still list and label; their replays play on `ngp-frozen`.
- Physical steps a drive to the same bits on every system. Its code takes `sin`, `powf`, `hypot` and the like from the
  `libm` crate, never from the floats' own methods (the system's library answers those, and the last digit differs), and
  turns with `DQuat`, never glam's `f32` `Quat` (its SIMD differs by processor). `rbr-standalone`'s test
  `same_everywhere` names a line that breaks this; `scripts/same-drive.sh` checks the drives. NGP's port still uses the
  system's maths, so its replays are only sure on the system that drove them.
- File readers go in `rbr-formats`, one module per format, with a test over every retail file they cover.
- Physics code names physical quantities; addresses and the original's names stay in `layout` code, the bindings and
  the CSVs ([rbr-physics README](../crates/rbr-physics/README.md#code-style)).
- Never commit game files: no binaries, game data, NGP or community content, or anything extracted from them.
- Portable code (CI builds on macOS, Linux and Windows); code, comments and notes in English.
- What a player reads is in `crates/rbr-lang/lang/en.json`, not in the code ([Texts](#texts)).

## Texts

One JSON file per language in `crates/rbr-lang/lang/`, built in: `en.json` has every text, in groups by page. Code
shows one with `rbr_lang::t!`:

```rust
t!("drive.stop")                                  // &'static str
t!("drive.from_ghost", weather = label)           // String: "from the ghost: {weather}"
t!("drive.length", km = format!("{km:.1}"))       // a number is formatted by the caller
t!("settings.cars", count = n)                    // {"one": "{count} car", "other": "{count} cars"}
```

- A missing key or a wrong argument does not compile; a text no code uses fails `rbr-lang`'s test.
- A text is a whole sentence or label: a sentence put together from pieces cannot be translated. A count is a plural.
- Look the text up where it is shown, not in a `const` or a saved value. Never compare, save, parse or make a flag, an
  egui id or a file name of a text: those keep a word of their own.
- `common` has the labels several pages share with the same meaning.
- Not translated: `--help`, command-line tools, logs, developer errors, names (cars, stages, people, tyre brands,
  programs, files, keys of a file) and units. The texts of 1.02's own string table (`rbr_formats::strings`: lessons,
  service park) are not in the JSON.

**Adding a language**: copy `en.json` to `<ISO 639-1 code>.json`, set `language` to its name in itself and translate the
values; what is left out shows in English. A language whose plurals are not English's gets an arm in
`rbr_lang::plural`; a text that counts may have forms here that English does without. The Settings page offers it, and a
system set to it starts in it (`rbr-launcher/src/language.rs`). The launcher's and the HUD's fonts must have the letters
(`rbr-launcher/src/theme.rs`, `rbr-render/src/fonts.rs`).

## Checks

When the checks run and who runs them: `AGENTS.md`, "Checks: when and who". They are split by cost, from the repository
root:

```sh
scripts/rust-check.sh    # every merge
scripts/daily-check.sh   # once a day on main, and on a release's commit
```

`rust-check.sh` runs the guide's rules over the added lines (`scripts/guide-check.sh`), `cargo fmt --check`, clippy with
`-D warnings` for the crates the change touches and the crates that depend on them, the touched crates' tests, and
Physical's [locked outcomes](../notes/verification.md#locked-outcomes), then
prints PASS or FAIL and how main did in its last daily check. `--direct` leaves the dependents out of clippy too.
`daily-check.sh` runs every crate's clippy and tests, the NGP gate, the driving gate and the real track drives, keeps the result for every
worktree and, on a failure, lists the merges since the last pass. `rust-check.sh` uses three quarters of the CPUs (`RUST_CHECK_JOBS` sets the
cargo jobs) and runs the test binaries side by side through `scripts/test.sh`, which also runs one crate's tests that
way. Pass `scripts/test.sh -p <crate> [-- <filter>]` for core tests or add `--compat` before the crate arguments
to load installed data. `scripts/compat-check.sh` runs the whole workspace with the configured data and checks
published RSF input sessions when present. Use `scripts/rust-check.sh --compat` for the changed crates. When the change touches `rbr-physics` or a crate it builds on, `rust-check.sh` also runs the NGP gate,
or says it skipped it when `dev.env` sets no `RBR_NGP_PHYSICS` or `RBR_RSF`.

`rust-check.sh`, `daily-check.sh`, `gate.sh` and `test.sh` queue machine-wide on `scripts/heavy.sh`'s lock, one run at a time in a
memory-capped scope; `scripts/heavy.sh --status` shows the run holding it and the runs waiting. Link it as `heavy` on
your PATH to queue other projects' heavy runs on the same lock.

Every worktree has its own `target/`, so a new worktree's first check builds every dependency again. A shared compile
cache avoids that: install `sccache`, set `rustc-wrapper` to it in `~/.cargo/config.toml` (`[build]`), and run its
server as a user service (`SCCACHE_START_SERVER=1`, `SCCACHE_NO_DAEMON=1`, `SCCACHE_IDLE_TIMEOUT=0`), so no build
spawns it: `scripts/heavy.sh` starts `sccache.service` before taking its lock, since a server spawned inside a run
would live in the run's memory-capped scope. Optional; without it nothing changes.

`build-dir = "/other/disk/cargo-build/{workspace-path-hash}"` in the same `[build]` puts what cargo compiles on another
disk, a folder per worktree; the finished programs stay in `target/`. `heavy.sh` then checks that disk's free space too.
`cargo clean` clears both, so run it before removing a worktree.

CI (`.github/workflows/ci.yml`) runs fmt, clippy and the tests with the checks' car on macOS, Ubuntu and Windows, and on macOS (arm64) the
published recordings as well. Ubuntu then records six Playground drives (`scripts/same-drive.sh record FOLDER`) and
macOS and Windows replay them (`replay FOLDER`), failing at the first frame that differs. The retail files are not published, so CI skips the tests that need them; run those
locally.

Some changes need more:

| Change | Also |
| --- | --- |
| renderer, HUD, cameras, launcher | before and after captures (`viewer --screenshot`, `rerbr --screenshot DIR`); for the renderer the [reference shots](#reference-shots) |
| sound | a short audio render |
| a file format | a test that parses every retail file it covers |
| A change meant to alter how the car drives, or the gate | `scripts/gate.sh` checks the checks' car, a Golf, on Playground with the limits in `data/playground-gate.csv` and checks two mixed-loop traces for equality. A metric that moved from its baseline in the same file fails it; `--rebaseline` writes the measured values there after a deliberate change. |
| Physical's steering, tyres, suspension or chassis | `./dev gt86` drives a real GT86's logged steering on the held-out days, and holds the car on the real motion on all days. It fails when the yaw rate or an axle's side force is further from the real car's than in `data/gt86-replay.csv`; `--write` keeps new ones with the change. It needs the logs [`harness/gt86_replay.py`](../harness/gt86_replay.py) names and is skipped without them. |
| NGP port, its world or its step | `./dev ngp-gate [PACK]` replays the fixed Golf controls and compares the state with the Playground baseline. |

## Working on the physics

Physical becomes more real by closing a known miss or replacing a guess with a fact, one at a time, and the checks keep
what was won. These steps hold for every change to it: parameters, defaults, imported values, surface data and the shared
world too. How it works is in the [reference](physical-reference.md).

**Before the edit**

1. **Start from a gap**: a [known miss](../notes/physical-realism.md#against-the-real-thing), an [open
   point](../notes/physical-realism.md#what-would-settle-it), a guess ([the most felt
   first](../notes/physics-numbers.md#guesses-the-most-felt-first)), or something felt in a drive. Trace it to the mechanism
   and the number that cause it.
2. **Look first.** Read the comment beside the number, why it was [decided](../notes/physics-decisions.md) and what would
   change that. Then search the reference library by the quantity (`~/rerbr-dev/references/sources`, its `INDEX*.md` list it
   by subject): a work read for one number often holds another.
3. **Say what should move**: which [outcomes](../notes/verification.md#locked-outcomes), which way, and which should not.

**The edit**

4. **Fix the cause, one thing at a time.** A number with a source is not bent to make up for an error elsewhere: two errors
   that cancel are still two errors. No exception for one car, tyre or stage.
5. **Say in the comment of every number what it rests on**: the real source by name (a paper, a maker, a web address, an
   entry of the reference library, a log and the script that reads it), what it was fitted to, that it is inferred, the
   owner's decision, the game's, or a setting. A note is no source. Where there is nothing, call it a guess and put the
   range it may lie in into `data/physics-guesses.csv`. A new value needs a new reason, so the comment changes with it. A
   tyre type's values say it in `data/tyres/SOURCES.md`.
6. **Keep what tests apart from what tunes.** Hold some of the data back before choosing a number on it. What chose the
   number no longer tests it: its rows turn to `set from`.

**After the edit**

7. **Compare with step 3 and with the real thing.** An outcome that moved unforeseen is a finding: explain it before going
   on. Follow the [outcome rules](../notes/verification.md#locked-outcomes); what gets less real is the owner's choice. For
   steering, tyres and chassis also run `./dev gt86`, the real track drives.
8. **Put each fact in its one place** (`AGENTS.md`, "Where a fact goes") and take out what the change made untrue.
   - Why it is so, and what was tried and dropped: a row in the [decisions](../notes/physics-decisions.md).
   - A gap opened or closed: [what would settle it](../notes/physical-realism.md#what-would-settle-it).
   - A mechanism the code cannot show at a glance: the [reference](physical-reference.md).
   - What a player notices: the [guide](experimental-physics.md) and [force feedback](force-feedback.md). A new
     `PHYSICAL_VERSION` becomes the `### Physical X.Y.Z` heading under [Recent
     changes](experimental-physics.md#recent-changes), one or two plain sentences, and the one before it a row of the table
     there. After a release the rows older than it go.
9. **Run** `python3 scripts/physics-docs.py --write`, which refreshes the tables, the chart and the list of numbers from the
   repository's data and never accepts new results, and read its diff. Then `scripts/guide-check.sh`: it fails on stale
   tables, on a number that says nothing about its ground, on one that changed under its old comment, and on a reference to a
   note that is gone. It cannot judge whether an explanation holds. In the handoff, name the pages reviewed and what
   changed, or why they still hold.

When editing the documentation check itself, run `python3 -B scripts/test_physics_docs.py`.

### NGP recording comparisons

The original game is the oracle, frozen at tag `ngp-frozen`: the recording tooling (the harness plugin and its
scripts) lives on that tag, and main reads the published recordings (`scripts/fetch-test-data.sh`).
`rbr-standalone --boot` loads a recorded drive's stage and car from the game files, runs the Rust step and compares
the car and wheels after every step against the recording. There is no per-call check against the original: a branch
no recorded drive reaches is not checked.

A short list of documented differences is allowed (the default NaN sign, stale stack words the original never reads,
heap addresses, frame-loop words). [verification.md](../notes/verification.md) has the commands and the masks,
[physics.md](../notes/physics.md) the float rules.

New recordings are made from the `ngp-frozen` tag's tooling; a release set is packed here with
`scripts/pack-test-data.sh` and fetched with `scripts/fetch-test-data.sh`.

The C++98 reconstruction of the 1.02 binaries, used for the ports, lives in the frozen rbr-recomp repository with
every note as of the split under the same paths. Paths under `src/`, `symbols/` and `types/` in comments refer to it.

## Reference shots

`scripts/render-shots.py` renders the 49 shots of `data/shots.json` at 1080p with every enhancement on. They are the
README pictures and the reference for graphics changes. The README's 22 show ReRBR's own six cars, driven by the
Physical car (`"physics": "physical"` in the shot's settings); the others show community cars under NGP. The script
needs release builds of `rerbr`, `viewer` and `rbr-standalone`, an install with NGP, the stages and cars the shots
name (ours as [packs](packs.md)), and the upscaler for the same textures. Its docstring lists the options.

For a graphics change:

1. Build from main and render a baseline: `scripts/render-shots.py --out BASE`.
2. Make the change, rebuild and render again: `--out NEW` (`--only NAME...` for a subset).
3. `--out NEW --compare BASE --diff DIFFS` prints each shot's RMSE and writes a diff image for each changed one.
4. When the change is wanted, update the committed JPEGs: `--out NEW --no-render --previews docs/shots --gallery
   docs/shots/README.md`.

For a change to the sky, clouds, haze, rain or exposure, `scripts/weather-sheet.py` renders one view with the sky in
frame under every cloud cover, moment of the day and rain the launcher offers (100 pictures, one sheet per moment);
`--doc target/weather/sheets` writes the sheets and a local Markdown gallery.

For a change to the exposure, tone curve or grade, `viewer --chart camera|up` puts a ColorChecker in the view, lit as
the scene (a screenshot writes where its patches landed); `scripts/grade-chart.py SHOTS_DIR` reads it against the
chart's own colours: grey card, white and black, cast, contrast and saturation at the same grey. With
`render-shots.py --args "--chart camera"` it runs over the reference shots' outside views.

Compare renders made on one machine. GPUs and C libraries round differently: a Mac and an AMD desktop differ by 2-3
of 255 on average, at foliage edges and dust. The PNGs are game content and stay out of git; `data/shots.json` and
the JPEGs in [`docs/shots/`](shots/README.md) are committed.

A README clip comes from a replay: `viewer --replay FILE --video clip.webp --video-span 290,297 --video-fps 25 --size
1280x720 --no-hud --view chase --enhance all,grass --detail ultra`. A `.webp` path writes an animated WebP, and
`--video-span FROM,TO` encodes only those game seconds, without sound.

## Benchmark

`scripts/bench.py` measures the frame rate of the worst case we know: the autopilot drives Gabiria in heavy rain from
the cockpit of the Fiat 131, fullscreen, every graphics option at its most and the frame rate uncapped, and the
viewer's performance log times 90 s from the go. It prints average fps, the 1% and 0.1% lows, frame time percentiles,
hitches and the costliest GPU passes and CPU spans, the median of 3 runs. The same release builds and install as the
reference shots, and a display; the window takes the screen for a few minutes. `--out NEW --compare BASE` compares two
results. The scene's choice and a baseline are in [renderer.md](../notes/renderer.md#benchmark-2026-11-02).

## Rally school sweep

`scripts/school-sweep.sh` drives every rally school lesson headless with the autopilot (`-l` lessons, `-c` car slots
or RSF pack folders, `-j` jobs) and prints each drive's verdict, race end and why the drive stopped, in about a
minute. It checks the school's wiring end to end: every lesson should end by its box, its finish, the school or a
retire. It does not check the judging; the autopilot fails most timed lessons, and it gets stuck in lessons 1 and 8.

## Stage sweep

`scripts/stage-sweep.sh` drives every stage folder of the RSF install (`RBR_RSF`) headless with the autopilot (`-s`
stages, `-w` weathers, `-c` car slots, `rsf:ID` RSF cars or pack folders, `-n` step limit, `-j` jobs, `-o` folder;
`RBR_STANDALONE` names another binary) and writes a row a drive to `sweep.tsv`: whether the stage loads, how far the
car got, how the drive and the race ended, the worst distance off and height under the driveline, NaN lines and the
error. It is resumable (a drive with a log is skipped) and opens no input device. A stuck or off-road drive is mostly
the autopilot's (hairpins, props); results: [verification.md](../notes/verification.md#stage-sweep).

## Disc-less smoke

`scripts/discless-smoke.sh` checks that ReRBR runs with no retail install: it assembles a fresh temporary player
home (no install) from an NGP 7.4.778 download, car packs and BTB stage sources (`-n`/`-c`/`-s`, or
`RBR_DISCLESS_*`), asks the launcher for the exact commands (`rerbr --command`) and drives every startable stage
with them: `rbr-standalone --boot` plus the autopilot (default 60000 steps), one viewer `--screenshot` (chase,
HUD on) and, once, a few seconds of `rbr-sound` from an autopilot replay. All program logs are scanned for
panic/error/"not found"/"missing" against `data/discless-allowlist.txt`; any new line fails the run with one
`discless-smoke: PASS/FAIL` line. Needs a display for the screenshots (as for the reference shots); nothing is
read or written outside the temp dir.

## Packaging

`scripts/package.sh` builds the players' download into `dist/` with `cargo build --profile play`. The version is the
launcher's (`crates/rbr-launcher`): raise it on main as soon as a release is out, since a car's pack asks for the version
it is packed with ([packs.md](packs.md#the-manifest)). SDL3 is built from source and linked in (`rbr-input` feature `sdl-static`, needs
cmake), so players install nothing else. `.github/workflows/release.yml` runs it on a pushed `v*` tag and attaches
the packages to a draft release; nightly on main and by hand (Actions, "Run workflow") it keeps them as the run's
artifacts only.

- macOS: `ReRBR-<version>-macos.dmg` with `ReRBR.app`, for Apple silicon and macOS 11 or later. It is ad-hoc signed,
  not notarised.
- Linux: `ReRBR-<version>-<arch>.AppImage` (needs the ALSA and udev headers, and libxkbcommon-x11, which it bundles
  with libxkbcommon and libxcb-xkb, their licences beside them: winit needs it on X11 and a bare system has none.
  `scripts/packaging/AppRun` takes the bundled three only where the system has no libxkbcommon-x11, since an old
  libxkbcommon gives up a newer system's Compose file; `zsync` embeds `gh-releases-zsync` update info and writes
  `.AppImage.zsync` beside it for AppImage managers). Build it on an old distribution to keep the glibc floor low,
  for example:

  ```sh
  docker run --rm -v "$PWD":/src -w /src -e CARGO_TARGET_DIR=/target rust:1-bookworm bash -c \
    'apt-get update && apt-get install -y cmake libasound2-dev libudev-dev libxkbcommon-x11-0 zsync && scripts/package.sh'
  ```
- Windows: `ReRBR-<version>-windows-x86_64.zip`. Run the script in Git Bash with the MSVC toolchain and cmake. The C
  runtime is linked in, so players need no Visual C++ redistributable. Microsoft's DXC (`dxcompiler.dll`, pinned
  release, its licences beside it) goes in next to the programs: wgpu compiles the shaders with it in place of FXC
  ([renderer.md](../notes/renderer.md#decisions)). The zip is unsigned; the README says how to get past SmartScreen.

**Updates.** The launcher tells players about a newer release. On Windows and Linux its popup installs it too, when the release
has an `update.txt`: the zip's and the AppImage's names, sizes and SHA-256 under our signature. Without one, and on macOS,
the popup opens the release's page. So, once the draft has its packages and before publishing it:

```sh
scripts/sign-release.sh v0.1.0-alpha.12   # downloads the draft's two files, writes dist/update.txt, prints the upload command
```

To try an update before publishing, start an older package on Windows or Linux with `RERBR_RELEASES` set to the address of a
list of your own: `[{"tag_name": "v…", "body": "…", "assets": [{"name": "…", "browser_download_url": "…"}]}]`, with the
draft's zip or AppImage and its `update.txt` as assets.

The icons are in `scripts/packaging/`. The player's files go to the platform's data folder
([home.rs](../crates/rbr-launcher/src/home.rs)), since an app bundle is read-only.
