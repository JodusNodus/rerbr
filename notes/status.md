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
  (the `ngp-frozen` build runs them); `--physics` takes `ngp` or `physical` only.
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
  ([verification.md](verification.md#drives-and-the-gate-matrix)).
- **NGP 7.4.778:** physics, load path, force feedback and the H-shifter in Rust ([ngp.md](ngp.md)).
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
| Extras (ours, our set only: handbrake, brake squeal, fan, windows, loose bodywork, burst tyre and rim, mud, cabin air, rain outside, thunder, woods, crowd) | wired (`notes/sound.md` "Extras, cues and the frame context") | not judged by ear; whether NGP's status 4 is a flat tyre |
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
2. Extend the NGP gate matrix ([verification.md](verification.md#drives-and-the-gate-matrix)) to whole stages for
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

- 2026-12-27 (user): Physical's wheels ride our own bumps, a real road's spread of lengths, always, with no switch (0.1.51).
  Each surface is as rough against the others as NGP has it, the gravels at 0.6 of its height. Replaces the same day's
  choice of NGP's own bumps (0.1.48) ([physical-car.md](physical-car.md) "The ground's bumps").
- 2026-12-24 (user): gameplay is no longer held bit-exact to the original: a rule of the game's that is wrong for our
  play is changed, named in its area's note, and pinned by our own test. The NGP port stays frozen and exact
  (`ngp-gate`); a drive under the original's gameplay plays on `ngp-frozen`. Closes the open end of the 2026-12-08
  entry below. First changes, for both physics unless said: the race clock keeps time (`f64`), records are written at the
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
- 2026-12-22 (user): NGP frozen at tag `ngp-frozen`; the NGP gate is drive2 alone, the poison build and the refactor and
  recording tools are retired (they run on the tag). Players choose NGP 7 or Physical.
- 2026-12-17 (user): the physical car is to replace the experimental profile for players: the choice becomes NGP or
  physical, experimental retires (its records stay under their versions). The milestone and its order of work are in
  [physical-car.md](physical-car.md) "Milestone: physical replaces experimental".
  Step 5, the all-car sweep, is done (2026-12-18): [physical-car.md](physical-car.md) "All-car sweep".
  Step 7 (2026-12-20) replaces the gated launcher switch with a choice of NGP 7 or Experimental (Physical).
  Old experimental settings select Physical. Existing records and replays keep their own profiles.
- 2026-12-16 (user): the simplification pass stops after the runner's host-call deletion (`simplify/runner`). The
  first slices showed little to delete (solids +138/-133: the original's frame addresses and the stack-keyed caches
  hold the address views in place), and the NGP port freezes as a reference at the physical car's milestone. The
  effort goes to the physical car's bar and a clean world interface (the stage, ground and objects behind
  `WorldQuery`, the part of `rbr-physics` that outlives the freeze). Not done: the car and core views, `SolidView`,
  the bulk `Mem` signatures, the poison deletion (it goes with the freeze). Revises the 2026-12-15 entry below.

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

- 2026-12-10 (user): NGP's end state is frozen, not kept. Until our physical car passes its bar (the first milestone,
  [physical-car.md](physical-car.md)), NGP and the world stay bit-exact against the recordings and the gate holds every
  change, since it proves the refactors and is what the closeness tests measure against. At the milestone, the last exact build is tagged
  (NGP play and old records and replays run on it), the main line drops the bit-exact rule and our tests take over the
  gate's role; NGP stays an importer (packs to specs) and its code a reference while it runs without effort. Not
  chosen: NGP bit-exact for good beside our car, which freezes the world's behaviour too.

- 2026-12-11 (user): the tyre is not part of the car. It is a model of our physics library, and every car runs on our
  brush or on NGP's tyre, interchangeably: the car spec states the wheel it fits (size), the run picks the tyre model
  and compound. Replaces [physical-car.md](physical-car.md) decision 2's "derived at import, kept with the car".
  Revised the same day (user): our physics builds only our engine and tyre models; bare RBR+NGP physics stays separate
  and working, so NGP's tyre is not offered to our car (`rbr_tyre::ngp` removed).

- 2026-12-22 (user): each physics has its own setups, `.lsp` for NGP and `.json` for Physical; neither lists, reads or
  converts the other's ([physical-car.md](physical-car.md), "Setups").

- 2026-12-22 (user): NGP's boot reads a pack's own files again; only a car with no pack is made from its spec
  ([car-model.md](car-model.md)). Replaces the next entry's pack -> spec -> init files, and the 2026-12-10 plan below to
  give the car's startup the spec as its input.

- 2026-12-10: a pack car's init files are built from its car spec in memory (`rbr_ngp_car::init_files`): `--car-spec`
  reads the spec directly (no temporary pack) and normal pack loading goes pack -> spec -> init files, proven
  bit-equal on all 42 RSF packs × 3 surfaces with the gate passing on the spec path ([car-model.md](car-model.md),
  step 3). The spec -> pack writer stays for the launcher and other tools.

- 2026-12-15 (user): after the imageless boot (slices S1–S8: car inputs, globals, definitions captured at their
  writers, stage blocks, the construct pass on typed state, setups and registry as parsed values, exe and NGP data as
  a read-only view, the frame record from typed homes), a simplification pass: the typed state stops being keyed by
  address. The routing views (`CarView`, `SolidView`, `DriveView` and the `Raw` word interface) go where nothing
  needs an address; address-keyed homes (`word(at)` with exclusion lists, such as the damage handler's) become named
  fields per subsystem, and the ports take those structs. Addresses stay only as ids where the original compares
  them (entities, cells, events). Not started mid-migration: the image and the poison gate are the safety net until
  then. The gate proves each step bit-exact; the diff should be mostly deletions.

- 2026-12-10 (user): when the car's startup is built without the memory image (the image-retirement order, car
  first), it takes the car spec as its input, replacing step 3's loader-tree seam (`rbr_ngp_car::init_nodes`)
  ([car-model.md](car-model.md), step 3).

- 2026-12-09 (user): image identity is advisory. The recordings (the gate), the presentation reads
  (`scripts/same-build.sh`'s pic, tel, steer and events lines) and the poison build are hard gates; an image word
  that differs from the base build (same-build's image lines) may be accepted when it is a dead or garbage word, with
  the reason in the merge commit. Physics stays bit-exact against the recordings. Lets records leave the image
  without being lowered word for word ([verification.md](verification.md), "Rust checks").

- 2026-12-09 (user): the crate split follows the target, not the image model. `rbr-physics` becomes the simulation
  (each subsystem's owned state and step, the entity world, `World::step`, events and the read API); loading from the
  game files replaces the image boot, `layout` and `Mem`; `rbr-step` (bindings, runner, stand-ins) shrinks and goes.
  Rule: a subsystem whose `rbr-step` bindings reach zero moves its remaining wiring into its `rbr-physics` module and
  its `rbr-step` file goes, one subsystem at a time, checked with `scripts/same-build.sh`. No big reorganisation.
  Folded: the strut (`rbr_physics::spring_damper::car`), the tyre (`rbr_physics::tyre::layout::car`), the stage
  (`rbr_physics::stage::layout::on_stage`).
- 2026-12-09 (user): next main line, the entity world owned by Rust: the entity lists as vectors, entities and solids
  by index instead of address, the solver and the walks over those vectors. Staged, each stage bit-exact; the folds go
  on beside it.
- 2026-12-09: the physics' signal emits (`CMultiSignal1::Emit` calls by address) are typed events
  (`crates/rbr-step/src/events.rs`, one `Host::event` method): each port call site stores a plain payload into the
  runner's `Watch` captures, which every `Runner::take_*` drains unchanged. Empty emits are `ran_direct` only;
  signals with no host consumer (body state/detach/event, position, car state, respawn, replay, car init,
  gear change, engine/exhaust noise, checkpoints, control) are dropped. The emit bindings, the `Watch::watch` path,
  the signal-callee machinery and the NGP emit-wrapper rows are gone; `car_body::Frame` forwards `event`.
  Bit-exact: the gate and the read check pass.
- 2026-12-08 (user): the goal is a more general rally simulation that slowly moves away from being an RBR clone.
  Bit-exactness against the original was there to be sure everything is modelled right, and is to be left "at some
  point"; no date and no first deviation are set. Until the user decides one, physics and gameplay stay bit-exact
  against the recordings. Proposed order, not yet agreed: finish the structure refactor under the original as
  oracle, then pin our own run as the oracle (as the brush profiles are pinned), then deviate one named change at a
  time.
- 2026-12-08 (user): the memory image is not kept: the goal is a modern game system. The physics' state lives in
  Rust structs that own their parts (a car with its wheels, drive, engine and VCU; the world's bodies and props as
  Rust collections), functions call each other directly, and presentation reads that state through a read API, not
  the image. The recordings stay the oracle (the gate); "every non-stack word of the image equal" was a refactoring
  check and goes subsystem by subsystem as its image goes. Order: the car first (its state is typed and held
  already: readers off `Runner::image()`, direct calls, then built from the game's files without an image), then
  the entity world (dispatch by kind in Rust, collision grids, pools and lists as collections), then `Mem`, the
  bindings by address and the `layout` modules ([physics.md](physics.md), "Store seam").
- 2026-12-09 (user): one ReRBR experimental physics, the engine and the brush tyre together: `--physics experimental` is
  both (version 0.2.0; 0.1.0 was the engine alone and its times stay under it), the launcher has one Physics switch in
  Settings > Experimental, `experimental-brush` is an alias of `experimental`, and the engine alone (`experimental-engine`
  0.1.0) and the tyre alone (`ngp-brush`) stay hidden dev profiles (2026-12-10, user: the hub's own force path joined `experimental`, 0.3.0, `experimental-path` an alias; `ngp-path` is it alone, [physics.md](physics.md), "Force path"). Its stage records, personal bests and circuit laps
  are kept per line in `SavedGames/physics/<id>/` beside its times and ghosts (2026-12-11 below) (`rbr_standalone::saves`,
  `SaveDir::physics`), the player's input filter still read from the profile file; a replay's finish only compares.
  Championships and school verdicts stay NGP's only (school results are kept per line since 2026-12-24). Old 0.1.0 `experimental` replays re-run with
  the tyre now and drift ([cameras-hud-launcher.md](cameras-hud-launcher.md), "Settings page, Physics").
- 2026-12-08 (user): NGP is the only physics path. The physics is built as one codebase, 1.02's functions with
  NGP's changes in place, not as 1.02 with NGP beside it: code that only runs on a 1.02 image without NGP (the
  `is_ngp()` branches, the stock tuning values, the fallbacks to 1.02's bindings) is removed as it is met
  ([physics.md](physics.md), "Store seam").
- 2026-12-03 (user): the retail look (the renderer with `lighting` off) is removed: our lighting is the only way the
  renderer draws. Its passes, shader branches, cloud faces and shadow light maps went; `--enhance lighting,cabin,
  anisotropy,decals,water` and the saved `lighting` key are accepted and ignored ([renderer.md](renderer.md),
  "Enhancements"; [standalone.md](standalone.md)).
- 2026-12-03 (user): the windscreen's reflection of the cabin is removed (its mirror pass, about 1.2 ms a frame at
  1080p, and the bulkhead drawn only in it): over a dark dash it barely showed, and the pass mirrored the printed sun
  strip into itself. A curved-glass proof of concept (depth march, branch `render/windscreen-reflection-bake`) looked
  the same to the eye ([renderer.md](renderer.md), "Windscreen and wipers").
- 2026-12-01: the volumetric fog lands as an opt-in experimental first step (`Enhance::volumetrics`, `--enhance
  volumetrics`; since 2026-12-02 it is the only fog of `lighting`, the opt-in and the old shafts' pass gone; [renderer.md](renderer.md)): one lit froxel volume composited per
  pixel, replacing the height fog's near part and the light shafts when on, byte-identical off. Review fixed the
  clear-weather whiteout (the tables' up-irradiance overstated the horizon 8x: horizon ambient), the night beige
  (the stage lamps' share), the red night sky (no tail-lamp halo), the thin fog veil (the horizon read back from
  the sky's tables) and the dust smear (tile overlap, extinction-scaled scatter); clear on-vs-off is 0.002-0.049,
  fog carries god-rays and the trail; the cockpit liner keeps a +11 glare lift (open). The launcher's Graphics switch waits for the look follow-ups
  (per-froxel sky-LUT ambient, the shaded air's dimming of the frame).
- 2026-12-01 (user): files identical across installs are read only from the embedded copy, never from disc
  (embedded-only: `prime.lsp`, `nice_w`/`bad_w`/`track_w`/`times.ini`, `ai/ai.ini`, `aidrv.ini`; `TrackSettings.ini` until phase 6e, which stopped reading it); files installs modify stay install-first with the embedded copy as fallback
  (`Cars/Cars.ini`, `bstrings.eng`, `track-41_M.fnc`). What the retail file holds decides: used geometry is an
  asset and is never embedded.
- 2026-12-03: `bstrings.eng` is embedded-only: the 1.02/RSF table differs from retail only in keys we never show
  (`notes/standalone.md` "Standalone data layer").
- 2026-12-01 (user): generated tables of small functional game data may be committed, with a generator script and a retail test (`prime_lsp.rs` first, `scripts/gen-prime-lsp.py`); assets (textures, models, animations, sounds, speech, binaries) are never committed.
- 2026-11-21: the step-replay and snapshot stack is retired (`replay.py`, `replay-fpu`, `snapshot_reference.py`, `load_*_refs.py`, `compose_load.py`, `ngp_init_diff.py`, the snapshot data set, the Rust snapshot reader and its tests, the `round_trip` tool, the load tests' `RBR_LOAD_OUT` patches, `rbr-standalone --dump-image`). The recorded-drive gate is the oracle. The plugin's snapshot code (`RBRRecompSnapshot.txt`, `RBRRecompSessionSnaps.on`) is removed too; the committed load vectors (`crates/rbr-physics/tests/vectors`) stay as frozen references.
- 2026-11-07 (user): an opt-in experimental physics, "ReRBR experimental (built on NGP 7)" (ours; the launcher's
  Settings > Experimental, `--physics experimental`): NGP 7's physics with some systems replaced by ours, one crate and one
  seam each. The first is the engine model (`rbr-engine`): a mean-value engine from each car's data in place of NGP's
  torque formula, in NGP's engine wrapper only ([engine-model.md](engine-model.md); explained in
  [docs/experimental-physics.md](../docs/experimental-physics.md), which the launcher links). Since 2026-11-11 (user)
  the profile also carries the aero fitted on the 2017-21 World Rally Cars' telemetry (`wings+downforce`: the downforce
  devices' drag, half the files' downforce) and a four-wheel-drive drivetrain loss of 17 % in place of the files' 12
  ([engine-model.md](engine-model.md), "Wheel power"; [tyre-evidence.md](tyre-evidence.md), "The experimental profiles'
  aero"). NGP 7 stays the default and bit-exact. While experimental, a run with it keeps its times, stage records,
  personal bests and ghosts per version, apart from NGP's (2026-12-09), and no championship results; its replays carry the choice. It replaces the input-side throttle model, which is not merged.
  The tyre model (`rbr-tyre`): brush-v1 in place of NGP's model of the contact patch on hard surfaces down to
  standstill, loose-v1 on soil, NGP's grip level (gravel's 0.9 of it along the wheel and 1.10 sideways, falling with the
  loose layer's depth, with NGP's soil force held from 10 m/s of sideways speed, and a wet road's loss with speed half
  the drums', a tarmac tyre's by its type (dry 0.0050, wet 0.0014 per m/s; no damp tarmac tyre, NGP's kind 1 runs
  the dry one): user 2026-11-11 and 2026-12-13, the 1.10 the user's of 2026-11-12, the 10 m/s ours on the user's
  drives; snow's 0.782 of
  it along the wheel and 0.878 sideways: user 2026-11-13 (closer to the Arctic's stages, 5 % above them at most, then
  1.02 of that after driving the snow pad by hand and 1.05 after RSF 615 by hand), the values ours on the 2017-21 World
  Rally Cars' snow telemetry, NGP's soil force on snow held from 6 m/s (ours, 2026-11-14: the fast slides within 5 % of
  the crews); snow's force along the wheel in two stages and no berm, ours on VTI's trailer curves of packed snow and
  the crews' braking by slip; driving 0.85 of its braking level: user 2026-11-14, on the crews' standing starts (thrust
  over braking 0.82-0.83 on snow, 0.93-0.96 on gravel, the car's gravel at its crews'); [tyre-evidence.md](tyre-evidence.md));
  in development until 2026-12-09 (user 2026-11-07): the hidden `--physics experimental-brush` ran it alone; it is now
  part of `experimental` (below).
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
- 2026-10-21 (user): ReRBR steps NGP physics only; the viewer and launcher run through `rbr-standalone --boot
  --ngp-physics`, the oracle is drive2 attempt 5. The 1.02 branches in `rbr-physics`/`rbr-step` and the `Variant`
  type are gone: the x87 precision is the thread's (`fpu::precision()`), and the `ngp` flags of gameplay, render,
  recording and standalone went with it (the 1.02 quantizer path is gone with `ControlPath`; a replay entry still
  goes through `NotifyFilt`, as NGP calls the original in replay mode).
- 2026-10-20 (user): the porting workbench (the exe's function map, worklist, progress tracking, rename tables) moves
  to rbr-recomp's `rerbr/`. ReRBR keeps the Rust, the layouts and addresses that key the vectors and bindings, and
  the checks.
- 2026-10-19 (user): the repository becomes ReRBR, Rust only; the C++ reconstruction moves to rbr-recomp.
- 2026-10-19: the repository holds no private paths or hosts: the harness reaches the test machine through
  `RBR_REMOTE_*` variables (replaced 2026-11-01 by `dev.env`), and the test data comes from the
  player's disc and patch (`rerbr --extract-test-data`).
- 2026-10-19: the documentation is cut to one note per area; detail as of the split stays in rbr-recomp under the
  same paths.
- 2026-10-17 (user): the goal is RBR with NGP 7 physics and its NGP cars, on the original and the modded stages, all
  in live play ([rust-plan.md](rust-plan.md)). NGP and force feedback are the user's code.
- 2026-10-17 (user): HUD modern and simple with every feature of the original; sound and visuals may be better than
  the original; macOS and Linux first, Windows later; English only.
- 2026-10-16 (user): particles aim to look good, not to match 1.02; the windscreen gets a modern water-on-glass
  system ([renderer.md](renderer.md)).
- 2026-10-16 (user): a new basic launcher starts the Rust game; it is not the 1.02 frontend.
- 2026-10-16: the headline metric is how far `rbr-standalone` runs pure and equal on every drive, and its stop list.
- 2026-10-15: the C++ physics is frozen; Rust is ported a group at a time, bound whole and checked against the
  original directly ([rust-plan.md](rust-plan.md#order)). Rust matches every word the gate compares.
- 2026-10-15: the gameplay loop is written directly in Rust and checked against recordings; original `.rpl` playback
  deferred. ReRBR's own `.rrp` replays are supported.
- 2026-10-13: no matching or coverage work for UI, menus, rendering code, HedgeHog3D or LocoMotion.
- The reference is the official 1.02 binaries, not the RSF build. Never modify a player's RSF install; runs of the
  original use a separate vanilla 1.02 install.
- Existing crates over hand-written parsers.
- Contributors work on a branch or worktree each and merge into the local `main`, the integration branch, once the user
  approves.
