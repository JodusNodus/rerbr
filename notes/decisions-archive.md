# Replaced and finished decisions

Moved from [status.md](status.md) as written: history, not rules. What holds today is there. Paths, crates and tools named here may
be gone.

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
- 2026-12-10 (user): NGP's end state is frozen, not kept. Until our physical car passes its bar (the first milestone,
  [physical-car.md](physical-car.md)), NGP and the world stay bit-exact against the recordings and the gate holds every
  change, since it proves the refactors and is what the closeness tests measure against. At the milestone, the last exact build is tagged
  (NGP play and old records and replays run on it), the main line drops the bit-exact rule and our tests take over the
  gate's role; NGP stays an importer (packs to specs) and its code a reference while it runs without effort. Not
  chosen: NGP bit-exact for good beside our car, which freezes the world's behaviour too.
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
- 2026-12-01: the volumetric fog lands as an opt-in experimental first step (`Enhance::volumetrics`, `--enhance
  volumetrics`; since 2026-12-02 it is the only fog of `lighting`, the opt-in and the old shafts' pass gone; [renderer.md](renderer.md)): one lit froxel volume composited per
  pixel, replacing the height fog's near part and the light shafts when on, byte-identical off. Review fixed the
  clear-weather whiteout (the tables' up-irradiance overstated the horizon 8x: horizon ambient), the night beige
  (the stage lamps' share), the red night sky (no tail-lamp halo), the thin fog veil (the horizon read back from
  the sky's tables) and the dust smear (tile overlap, extinction-scaled scatter); clear on-vs-off is 0.002-0.049,
  fog carries god-rays and the trail; the cockpit liner keeps a +11 glare lift (open). The launcher's Graphics switch waits for the look follow-ups
  (per-froxel sky-LUT ambient, the shaded air's dimming of the frame).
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
- 2026-10-21 (user): ReRBR steps NGP physics only; the viewer and launcher run through `rbr-standalone --boot
  --ngp-physics`, the oracle is drive2 attempt 5. The 1.02 branches in `rbr-physics`/`rbr-step` and the `Variant`
  type are gone: the x87 precision is the thread's (`fpu::precision()`), and the `ngp` flags of gameplay, render,
  recording and standalone went with it (the 1.02 quantizer path is gone with `ControlPath`; a replay entry still
  goes through `NotifyFilt`, as NGP calls the original in replay mode).
- 2026-10-19: the repository holds no private paths or hosts: the harness reaches the test machine through
  `RBR_REMOTE_*` variables (replaced 2026-11-01 by `dev.env`), and the test data comes from the
  player's disc and patch (`rerbr --extract-test-data`).
- 2026-10-17 (user): the goal is RBR with NGP 7 physics and its NGP cars, on the original and the modded stages, all
  in live play ([rust-plan.md](rust-plan.md)). NGP and force feedback are the user's code.
- 2026-10-16: the headline metric is how far `rbr-standalone` runs pure and equal on every drive, and its stop list.
- 2026-10-15: the C++ physics is frozen; Rust is ported a group at a time, bound whole and checked against the
  original directly ([rust-plan.md](rust-plan.md#order)). Rust matches every word the gate compares.
- 2026-10-15: the gameplay loop is written directly in Rust and checked against recordings; original `.rpl` playback
  deferred. ReRBR's own `.rrp` replays are supported.
- 2026-10-13: no matching or coverage work for UI, menus, rendering code, HedgeHog3D or LocoMotion.
