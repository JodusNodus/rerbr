# Status

Every 1.02 gameplay system and where it stands in Rust. G: gameplay-critical (changes times, penalties, results or
the car's motion). States: done, partial, out (the user's decision), user (the user's own work). "Original run": a run
of the original game is still wanted to compare. Checks: [verification.md](verification.md). Detail per row:
rbr-recomp `notes/progress/systems.md`; history up to the split: rbr-recomp `LOG.md`, `notes/archive/`.

## Current state

- **Physics:** the default NGP 7.4.778 profile runs the [Rust step](../crates/rbr-physics/src/step) against recorded
  drives. `crates/rbr-physics/ports.csv` lists the ports. The port is frozen (2026-12-22 decision below).
- **Physical car:** Settings > General > Physics offers NGP 7 by default and [Experimental (Physical)](physical-car.md),
  the only one without NGP (2026-12-24), for every car (retail slots from NGP's archive). The NGP-based experimental profiles were retired 2026-12-22
  (the `ngp-frozen` build runs them). The launcher passes `physical-classic` for the Classic tyre set.
  See the [player guide](../docs/experimental-physics.md), [engineering reference](../docs/physical-reference.md)
  and [decisions](physics-decisions.md).
- **Load path:** 1.02 data words are built in (`rbr_formats::exe_data`). NGP reads `physics.rbz` and tables from the
  verified NGP 7.4.778 DLL. `rbr-standalone --boot` requires `--ngp-physics` except with `--physics physical`.
- **Gameplay loop:** done on the recorded drives (control payload, stage states, timing, time card), plus the
  championship, service park and saves.
- **Championship (ours):** `crates/rbr-season` builds rallies and seasons from presets on any installed stage, with a
  curvature pace model calibrated to the 1.02 AI's winning times, the classes and each field car model to the
  RallySimFans hot laps, a fictional AI field, standings, points and a text save ([season.md](season.md)).
- **Driving checks:** the Physical and NGP gates run the Golf on Playground. The
  [archived original comparison](verification.md#original-recorded-drive) matched 84,084 frames of drive2 attempt 5.
  The 1.02 drives (4 hand-recorded, 35 playback-made) feed playback
  ([verification.md](verification.md#original-recorded-drive)).
- **NGP 7.4.778:** physics, load path, force feedback and the H-shifter in Rust ([ngp.md](ngp.md)).
- **Sound** uses the [embedded set](sound.md#sound-sources-in-play-2026-12-29) for driving and service stops.
  Rally school speech stays on the player's `audio.dat` (user, 2026-12-29).
- **Presentation:** renderer, sound, HUD, cameras and launcher in live play; leftovers in the tables below.

## Driving and stage flow

| System | State | Open items |
| --- | --- | --- |
| G Physics step (all subsystems) | done for NGP in `rbr_physics::step` | NGP gate matrix to every car and surface |
| G Surfaces, grip, weather tables, tyres | done | - |
| G Damage model, physical detach | done | - |
| G Damage level option | done | original runs for levels 0 and 2 |
| G Brake walls, stuck detection, recovery | done | - |
| G Outside-assistance penalty | done | 20/35 s not compared with the original |
| G Retire and end pages | done | original run: a championship retire and a wrecked finish, a stop in the finish zone, a full replay buffer (945 s) |
| G Physics clock and frame scheduling | done | - |
| G Stage and car load | done | map 68 (a home base map, not listed by the launcher) has table row 267 but is in neither `nice_w.ini` nor `bad_w.ini`, so the original's good and bad weather stop at the int3; ours gives it row 267 (dry crisp clear, `68M_crisp_clear`) for all three weathers (`Season::unlisted`) |
| G Community stages | partial | textures from other variants; encrypted stages not read; full-install sweep done ([verification.md](verification.md#stage-sweep)), no original run |
| G BTB stages (`RX_CONTENT`, experimental) | partial | bump, specular and multiply-add drawing; own number, records, ghosts and map 41's weather rows (converted stages: damp and wet surfaces, shared col corners); no original run ([btb.md](btb.md)) |
| G Community cars (NGP car packs) | partial | option folders |
| G Load settle, start states, the go | done | original run: the go's frame count, a championship start (confirm, 2 s) |
| G Countdown, race clock, jump start | done | moving start checked only on playback |
| G Time keeper, splits, finish | done | speed start and split 1 have no peek; a hand drive held 20 s past the finish |
| G Marker ticker, pace-note callouts | done | fired counts checked at six snapshot checkpoints only |
| G Stage result, records, personal best | done | original run: a drive that beats a record |
| G Restart | done | the viewer's key for RTS1 and its display after a restart |
| Start and finish set pieces | done | original run: the start marshal |

## Modes, setup, options

| System | State | Open items |
| --- | --- | --- |
| G Quick rally | done | - |
| G Game flow state machine | done | - |
| G Rally, service park, tyre and setup choice | done | original run: time-out message, NGP tyre rows; recce/shakedown |
| G Championship season, AI, forecast, offers, trials | done | original run: a season golden, the original reading our save |
| G Rally school | partial: all 17 lessons, demonstration, ride, speech, failure reasons, replay with Richard's ghost (ours) | an original school drive to check the judging, the ghost's timing and the brief's camera |
| G Unlocks, RB Challenge, hot seat | out | - |
| Profiles and save files | done | which profile options the launcher shows (user) |
| G Default setup, option selection | done | - |
| G Player-edited and saved setups | done | original run: a drive with a changed setup; a golden slot file (the format; the launcher offers named setups, not slots) |
| G Driver aids | done | original run: a drive per changed aid; no auto-gears recording |
| G Season difficulty, weather draw, pace-note settings | done | - |
| Particle and render quality options | out | always highest |

## Presentation

| System | State | Open items |
| --- | --- | --- |
| Co-driver phrases, countdown, damage calls | done | not listened to against the original; option gate inferred |
| Co-driver mods (Pacenote plugin voices, styles, MyPacenotes) | done (ours) | not compared by ear with the plugin; speed not `Dot150` |
| Locally owned co-driver and stage-note packs (`codrivers/`, `notes/`, `--import-codriver`) | done (ours) | discovery lists what a pack ships, not full note coverage |
| Engine, transmission, turbo, pops | done | harness hook for `CEngine +0x101c` |
| Tyres, suspension, impacts | done | run the frame finish read-only |
| Wind, rain, ambient, scripted sounds | done | trace `E25Rain::Render90`; listen live |
| Extras (ours, our set only: handbrake, brake squeal, fan, windows, loose bodywork, burst tyre and rim, mud, cabin air, rain outside, thunder, woods, crowd) | wired (`notes/sound.md` "Extras, cues and the frame context") | not judged by ear |
| Music | out | - |
| Stage, sky, car rendering (our lighting only; the retail look removed 2026-12-03) | done | - |
| HUD, messages, dash lamps, pace-note symbols, units | done | result page from a real finish |
| RBRHUD working dials | done | oil, tyre health fixed; `Damage` unverified |
| Particles | partial | rates against a capture |
| Tyre marks (ours; the 1.02 skid marks removed 2026-12-03) | done | - |
| Car lights | partial | recordings without live data infer brake only (the gear and lamp words are heap; a replay's sidecar covers reverse and damage) |
| Deformation, cracks, detached parts, dirt | partial | door-detach crash drive (the renderer hangs/detaches doors by DOR1/DET1; no natural detach found yet) |
| Interactive scenery, fences | done | - |
| Stage characters (animals, birds); our crowd, marshals, photographers (ours since 2026-12-03, where the stage places people since 2026-12-04); the recovery after a call for help (ours: people right or push the car, `rbr_render::recovery`); our in-car crew (ours since 2026-12-03, every car) | done | animals: original run; crowd: captures |
| Rescue helicopter (ours since 2026-12-03, every stage), bird strike | done | bird strike: original run, clip orientation |
| Rain and snow particles | done | - |
| Windscreen, wipers | partial | crack normal map, camera dirt |
| Night mode, render enhancements | done (ours) | - |
| Stage lamps (the night stages' street lights) | partial (ours) | shadows, fire lights ([renderer.md](renderer.md#time-of-day-and-night)) |
| Cockpit mirrors | done (ours) | set for the driver's eye, not as modelled; the Fiesta Rally2: none found; images not anti-aliased |
| In-car and chase cameras | done | mode 3 ground probe; chase capture |
| Start orbit, helicam, seat shake | done | - |
| ReRBR replays (`.rrp`), history and video export | done (ours) | playback re-simulates logged frames; requires the drive's build, install, profile and exact physics version (the setup, starting damage, physics and a fingerprint of the stage's and car's files are kept beside the replay, `.rrp.setup`, `.rrp.damage`, `.rrp.physics`, `.rrp.fingerprint`); Physical's play on every system, NGP's surely on the one that drove; `viewer --replay FILE --screenshot PNG --at N` draws the Nth answer headless (the replay runs `--replay-pace free`, not lockstep's `--frames -`) |
| Original replays (`.rpl`), replay cameras and filters | out | - |
| Ghost car (1.02; RSF ghosts not supported) | done | best-ghost store; original run: a ghost with a penalty |
| NGP UDP telemetry (`--telemetry-udp`, [ngp.md](ngp.md#udp-telemetry)) | done | equal to NGP 7.5.779's own packets field by field on four RSF sessions, throttle, brake and steering among them (handbrake and clutch were 0 in every session); `totalSteps` one less; per frame after the step (NGP: per substep before it); no mph |
| SimHub packet (`--simhub`, [cameras-hud-launcher.md](cameras-hud-launcher.md)) | open | sent for NGP's car and ours, equal to the HUD's records in the live tests; not tried in SimHub; the launcher registers its definition on Windows, not tried there |

## Input

| System | State | Open items |
| --- | --- | --- |
| G Input filter, quantisation | done | - |
| Devices, bindings, pause menu | done | the original's default map is not reproduced |
| Steering input (ours): stick and keys, [steering-input.md](steering-input.md) | user | tune on a pad |
| Force feedback | user | - |
| G NGP physics | user | - |

## Next

1. Runs of the original: damage levels 0 and 2, each driver aid, a changed setup, the go's timing, a season
   golden, a retire, a record-beating drive.
2. Extend the NGP gate matrix ([verification.md](verification.md#ngp-on-playground)) to whole stages for
   every car and surface class, with damage and collisions.
3. Community stages and cars: the FMOD leftovers, encrypted stages.
4. Presentation leftovers: door detach, windscreen cracks, game captures to compare.
5. Image retirement, then the simplification pass (decision 2026-12-15; stopped after the runner's host-call
   deletion, decision 2026-12-16 below). It was to take the `Mem` type out of the ports' signatures, the step's
   last view being the read-only `ConstBlocks`; the bulk `Mem` signatures stay (2026-12-16 decision below).
   - The step: S7a, S7b-1 (state words), S7b-2 (boot-constant blocks), S7b-3 (scratch as values) and S7c (the step
     touches no mutable image: after the handover its image is the read-only `ConstBlocks`) done.
   - The boot (plan of 2026-12-16; each slice proven by `same-boot`, every `Typed` section over a boot matrix, and
     the gate): done (S1–S6, S5b, S8, C0–C8, T1, T2, R1, R2; batch 29 at 994e24e15: poison suite, full gate,
     `rust-check --batch`, `same-build 99e5955e4` PASS). Image retirement is done; the simplification pass
     stopped after the runner's host-call deletion (2026-12-16 decision below), so nothing here is next work.
     - C1: the step's definitions decoded. C2: NGP's `car_init` mutates a definitions-only image (`Defs::build_image`),
       takes the tyre copies as values and writes no `.data` word. C3: setups and options decoded. C4: the definition
       walk in its own records (no `Mem`). C5: the car spec is the walk's input for every car, retail slots imported
       from `physics.rbz` (`car_spec::retail`; proven byte-equal on 8 slots and 102 RSF packs × 3 surfaces).
     - C6: the car's placements, damage host, grids, mesh names and seed in build blocks, decoded from the store's
       view; `frame_boot` from that view. C8: the damage handler built from its constructor, resets or carried words
       and level. T1/T2/R1: the stage, its objects and the physics object, keeper and app objects as build blocks.
     - R2: no pages behind the boot. The boot store is its route's only memory (the stack, scratch, the exe's
       `.data`, NGP's image as fixed-address blocks; `.rdata` from `exe_view`; NGP's ring and idle table build
       blocks; `Defs::capture`/`lift_mounted` over the store's view). Adoption stays on the store-backed `Mem`;
       `DamageHandlerOwn::built`'s scratch `Mem` stays. Left for the simplification pass: the port and host
       traits' `Mem`. Boot addresses stay identical as ids (the boot heap is a 16-byte bump
     allocator, so the same allocations in the same order give the same addresses) until the simplification pass;
     raw stage and grid blocks keep the original's layout until then.

## Decisions

What still holds, roughly newest first. Replaced or finished ones, whole: [decisions-archive.md](decisions-archive.md).
A decision that replaces another moves the old one there in the same change.

- 2026-12-30 (user): the Assetto Corsa Rally import is dropped, a day after it came: its mods need the installed game, so it was
  never the clean import wanted. What the renderer, the loading and the mesh reader gained for it stays, and the stages it made still
  drive and keep their label ([btb.md](btb.md) "Stages converted from Assetto Corsa Rally").
- 2026-12-29 (user): the checks are split by cost. Every merge runs `rust-check.sh`, never skipped; the driving gate and every
  crate's tests run once a day on main and before a release (`daily-check.sh`). A driving regression can stand on main for up
  to a day; a failed daily check is mended before anything else merges.
- 2026-12-28 (user): `car.json` is read at version 5 only, what 0.1.0-alpha.12 and later release: a car of another version
  is refused with the reason and installed or converted again ([car-model.md](car-model.md)).
- 2026-12-28 (user): the crash and contact tests of Physical drive the engine players drive (`Profile::PHYSICAL.engine`,
  `realistic`). The closeness tests keep `curve`.
- 2026-12-27 (user): Physical's wheels ride our own bumps, a real road's spread of lengths, always, with no switch (0.1.52).
  Each surface is as rough against the others as NGP has it, the gravels at 0.6 of its height. Replaces the same day's
  choice of NGP's own bumps (0.1.48) ([physical-car.md](physical-car.md) "The ground's bumps").
- 2026-12-24 (user): gameplay is no longer held bit-exact to the original: a rule of the game's that is wrong for our
  play is changed, named in its area's note, and pinned by our own test. The NGP port stays frozen and exact
  (`ngp-gate`); a drive under the original's gameplay plays on `ngp-frozen`. First changes, for both physics unless said: the race clock keeps time (`f64`), records are written at the
  finish line, a stage without a record compares with nothing (not 5:00, 10:00 and 20:00), the jump start is judged
  on every stage ([gameplay.md](gameplay.md)); a crash keeps the queued pace notes and a call says all its
  modifiers ([sound.md](sound.md)); Physical's wall check counts 0.7 s samples, its school results are kept, its
  gear changes click and its driver moves in the seat ([physical-car.md](physical-car.md)).
- 2026-12-26 (user): two sets of tyres on Physical, Pro (today's) and Classic (like the 1970s' and 80s': 15 % less grip on tarmac, 10 % on
  gravel and in the wet, 5 % on snow), for any car, picked per car, each with its own records and championships: `--physics physical-classic`
  ([tyre-catalogue.md](tyre-catalogue.md) "The Classic set"). Until the player picks, a car runs the set its `car.json` states (`tyre_set`): Classic on our
  cars of the 1970s and 80s, Pro on every other. Open: the championship rivals' pace takes no account of the set.
- 2026-12-26 (user): every tyre on every ground sits at the middle of a believable range or a bit above it, from
  published data: ranges, our place and the gaps in [tyre-realism.md](tyre-realism.md) (Physical 0.1.44).
- 2026-12-25 (user): what our cars are on NGP is made with the car, not worked out here: rerbr-cars puts their own NGP values in
  the pack (`ngp.json`, no other car's data), the launcher lays them over an NGP car the player has (`ngp-fill.md`).
- 2026-12-24 (user): this repository holds no car. Their numbers, sound and models are rerbr-cars'; players get them as signed
  packs, none is built in; the checks here drive the published Golf (`docs/cars.md` "The checks' car").
- 2026-12-24 (user): no Assetto Corsa car import. The converter (`rbr-ac-cars`), its place in the launcher and its site
  link are deleted; cars for our physics are written in our own format (`docs/cars.md`). AC track import stays. Cars
  converted before are spec cars in `vehicles/` like any other and keep running. The NGP fill it was measured on stays
  for our own cars (`ngp-fill.md`).
- 2026-12-22 (user): experimental retired; the ngp-frozen tag runs it. Players keep NGP 7 or Physical: the
  profiles, the hooks in NGP's step, `rbr-tyre` and `rbr-tyre-lab` are deleted, and a retired name is refused
  naming `ngp-frozen`. Retired names stay known in `rbr_recording::physics` (last versions, labelled, never
  current) so their times still list; a replay under one plays on `ngp-frozen`. Physical is unchanged.
- 2026-12-22 (user): NGP frozen at tag `ngp-frozen`; the NGP gate is fixed drives (drive2 then, the Playground
  recordings now), the poison build and the refactor and
  recording tools are retired (they run on the tag). Players choose NGP 7 or Physical.
- 2026-12-11 (user): a ReRBR physics version's major and minor decide what the player keeps: records, personal bests,
  circuit laps, times and best ghosts are kept per line (`PhysicsId::line`, `experimental@0.3.0` for every 0.3
  release, so the folders from before keep their names); a patch keeps them, a minor or major raise starts them
  afresh. Replays are kept with their exact version (`.rrp.physics`) and play on it only, since they are stepped
  again. Old ReRBR replays without one do not play.
- 2026-12-09 (user): rustyAC (`~/Projects/rustyAC`, a Rust port of Assetto Corsa 1.16's `acs.exe`) is a reference only:
  read it for what AC does with a car's data, and run its tools beside ours to compare, but port no code from it into
  ReRBR (its GPL files are translated from Kunos' binary). Its MIT OR Apache-2.0 part we used (the
  `acd` key) went with the car import (2026-12-24).
- 2026-12-10 (user): crate names say whose they are. `rbr-` for a crate that implements or reads something of RBR's
  (its formats, its ported code, its data: `rbr-formats`, `rbr-physics`, `rbr-gameplay`, `rbr-recording`,
  `rbr-ngp-car`, the BTB crates, `rbr-school`, `rbr-season`); `rerbr-` for ours (the car spec, tyre, engine, maths,
  image, session, renderer, sound, input, launcher, standalone, the importers from other games). New crates take the
  rule now (`rerbr-car-contract`, `rerbr-car-physics`, `rerbr-car-tests`, `rerbr-tyre-model`); the existing ones are renamed later, in one change once the open
  branches are in.
- 2026-12-11 (user): the tyre is not part of the car. It is a model of our physics library, and every car runs on our
  brush or on NGP's tyre, interchangeably: the car spec states the wheel it fits (size), the run picks the tyre model
  and compound. Replaces [physical-car.md](physical-car.md) decision 2's "derived at import, kept with the car".
  Revised the same day (user): our physics builds only our engine and tyre models; bare RBR+NGP physics stays separate
  and working, so NGP's tyre is not offered to our car (`rbr_tyre::ngp` removed).
- 2026-12-22 (user): each physics has its own setups, `.lsp` for NGP and `.json` for Physical; neither lists, reads or
  converts the other's ([physical-car.md](physical-car.md), "Setups").
- 2026-12-22 (user): NGP's boot reads a pack's own files again; only a car with no pack is made from its spec
  ([car-model.md](car-model.md)). Replaces two entries of 2026-12-10 (pack -> spec -> init files).
- 2026-12-08 (user): the goal is a more general rally simulation that slowly moves away from being an RBR clone. What is
  still held bit-exact on the way: 2026-12-22 and 2026-12-24.
- 2026-12-08 (user): the memory image is not kept: the goal is a modern game system. The physics' state lives in
  Rust structs that own their parts (a car with its wheels, drive, engine and VCU; the world's bodies and props as
  Rust collections), functions call each other directly, and presentation reads that state through a read API, not
  the image. The recordings stay the oracle (the gate); "every non-stack word of the image equal" was a refactoring
  check and goes subsystem by subsystem as its image goes. Order: the car first (its state is typed and held
  already: readers off `Runner::image()`, direct calls, then built from the game's files without an image), then
  the entity world (dispatch by kind in Rust, collision grids, pools and lists as collections), then `Mem`, the
  bindings by address and the `layout` modules ([physics.md](physics.md), "Store seam").
- 2026-12-03 (user): the retail look (the renderer with `lighting` off) is removed: our lighting is the only way the
  renderer draws. Its passes, shader branches, cloud faces and shadow light maps went; `--enhance lighting,cabin,
  anisotropy,decals,water` and the saved `lighting` key are accepted and ignored ([renderer.md](renderer.md),
  "Enhancements"; [standalone.md](standalone.md)).
- 2026-12-03 (user): the windscreen's reflection of the cabin is removed (its mirror pass, about 1.2 ms a frame at
  1080p, and the bulkhead drawn only in it): over a dark dash it barely showed, and the pass mirrored the printed sun
  strip into itself. A curved-glass proof of concept (depth march, branch `render/windscreen-reflection-bake`) looked
  the same to the eye ([renderer.md](renderer.md), "Windscreen and wipers").
- 2026-12-01 (user): files identical across installs are read only from the embedded copy, never from disc
  (embedded-only: `prime.lsp`, `nice_w`/`bad_w`/`track_w`/`times.ini`, `ai/ai.ini`, `aidrv.ini`; `TrackSettings.ini` until phase 6e, which stopped reading it); files installs modify stay install-first with the embedded copy as fallback
  (`Cars/Cars.ini`, `bstrings.eng`, `track-41_M.fnc`). What the retail file holds decides: used geometry is an
  asset and is never embedded.
- 2026-12-03: `bstrings.eng` is embedded-only: the 1.02/RSF table differs from retail only in keys we never show
  (`notes/standalone.md` "Standalone data layer").
- 2026-12-01 (user): generated tables of small functional game data may be committed, with a generator script and a retail test (`prime_lsp.rs` first, `scripts/gen-prime-lsp.py`); assets (textures, models, animations, sounds, speech, binaries) are never committed.
- 2026-11-03 (user): ReRBR needs no 1.02 patch: the 1.02 exe's data words it reads are committed, generated
  (`rbr_formats::exe_data`, `scripts/gen-exe-data.py`, [physics.md](physics.md#exe-data)); the patch's
  `audio.ini` amps and its one script change are built in. The disc setup asked for the disc and NGP only (retired 2026-12-03 for the DVD import, [sources.md](sources.md)).
- 2026-11-01 (user): development runs on one Linux x86_64 PC: no test machine, no ssh; the harness runs the original
  locally under Wine, its folders in `dev.env` ([verification.md](verification.md#dev-setup)).
- 2026-11-01 (user): dawn and golden hour keep part of the low sun's warmth: the eye's white balance adapts less to
  warm light ([renderer.md](renderer.md#time-of-day-and-night)).
- 2026-10-21 (user): ReRBR runs either on an existing RBR/RSF install, read-only, or without RSF (retail, patch,
  NGP and locally installed content). Downloaded packs are copied into ReRBR's user content directories; existing
  RSF content is read in place; player settings, saves and edits always belong to ReRBR.
- 2026-10-20 (user): the porting workbench (the exe's function map, worklist, progress tracking, rename tables) moves
  to rbr-recomp's `rerbr/`. ReRBR keeps the Rust, the layouts and addresses that key the vectors and bindings, and
  the checks.
- 2026-10-19 (user): the repository becomes ReRBR, Rust only; the C++ reconstruction moves to rbr-recomp.
- 2026-10-19: the documentation is cut to one note per area; detail as of the split stays in rbr-recomp under the
  same paths.
- 2026-10-17 (user): HUD modern and simple with every feature of the original; sound and visuals may be better than
  the original; macOS and Linux first, Windows later. (English only until 2026-12-30: also Spanish, by the system's language.)
- 2026-10-16 (user): particles aim to look good, not to match 1.02; the windscreen gets a modern water-on-glass
  system ([renderer.md](renderer.md)).
- 2026-10-16 (user): a new basic launcher starts the Rust game; it is not the 1.02 frontend.
- The reference is the official 1.02 binaries, not the RSF build. Never modify a player's RSF install; runs of the
  original use a separate vanilla 1.02 install.
- Existing crates over hand-written parsers.
- Contributors work on a branch or worktree each and merge into the local `main`, the integration branch, once the user
  approves.
