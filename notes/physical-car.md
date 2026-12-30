# Physical car design and implementation history

For the current implementation start with the [engineering reference](../docs/physical-reference.md)
and [physics decisions](physics-decisions.md). The milestones below include earlier designs.

Our own car physics, built from the car spec's physical core alone ([car-model.md](car-model.md), "Modules": "our
physics, the core only, never reads a namespace"). NGP's faithful car (the port) stays as the reference.

## Goal

- First milestone: NGP pack -> spec (core plus `ngp.*`, `rbr-ngp-car`) -> the core only -> our physical car -> it drives
  close enough to NGP's faithful physics on every installed NGP car. Not bit-exact: NGP is the reference, "close
  enough" is the bar, measured by the closeness tests below.
- At that milestone NGP is frozen (`notes/decisions-archive.md` 2026-12-10): the last bit-exact build is tagged, the main line
  drops the bit-exact rule, and `rerbr-car-tests` with our own traces becomes the gate. Until then NGP and the world
  stay bit-exact.
- Then the physical car is improved deliberately away from that baseline (one named change at a time, measured), and AC
  and other cars run on it from their core directly, with no NGP filling.

Non-goals (first milestone): bit-exactness; damage, detachable parts, fluids (tyre temperatures and wear came later, below); NGP's quirks
(they stay in `ngp.*`); a new world: stage, ground, objects and their step stay `rbr-physics`'s; changing NGP's port or
the gate; championships and school (NGP only, `notes/decisions-archive.md` 2026-12-09).

Second reference: rustyAC (`~/Projects/rustyAC`, Assetto Corsa 1.16's physics in Rust: `crates/rustyac-physics`, its
oracles `tools/car_oracle`, `chassis_compare`, `tyre_oracle`) shows how a complete physical car models each subsystem
(linkage suspension, driveline, tyre, integration), already distilled in the `ac-physics-*` notes. Reference only:
read it and run its tools beside ours, port no code (`notes/status.md` 2026-12-09).

## Milestone: physical replaces experimental (user, 2026-12-17)

The physical car replaces the experimental profile for players: the launcher's choice becomes NGP or physical, and
experimental retires (its records, bests and replays stay under their versions; its tyre and engine crates live on in
the physical car). The bar is the game around the car, not closeness to NGP: the physical car is judged on realism,
and NGP's closeness stays a cross-check.

Until the switch, experimental gets no physics of its own: bug fixes only, and what reaches it through the crates it
shares with the physical car (`rerbr-tyre-model`, `rbr-engine`; a change there still raises its version). New
physics goes to the physical car. The convergence runs the other way: the physical car takes NGP's game features as
data and rules (setups from the packs' files, NGP's damage rules as the design reference, the profiles' record
versioning), not by moving NGP's code or swapping our subsystems into NGP's step (user, 2026-12-17).

What the physical car lacks today (2026-12-17; circuit and school since 2026-12-18, "Circuit and school" below; UDP
telemetry since 2026-12-18): damage's effects (phase 1 keeps the game's damage state, `notes/physical-damage.md`; no
mechanical effects, punctures or parts yet; the championship since 2026-12-18, "Championship" below), NGP's
stand-still messages and overload retire. Measured on 3-4 cars only.

Order of work:

1. The refactor: done 2026-12-17, no behaviour change (physical autopilot traces on RSF 504/345/615 with the Fiesta
   and 504/345 with the Golf, and a closeness CSV, byte-identical to main before it): `physics/physical/` (`build`,
   `place`, `car`, `ffb`, `payload`, `game`; the car builder out of `car_tests.rs`), `driveline/` (`clutch`, `diff`,
   `shift`, `state`; `DriveState::step` in ten stages), `rerbr-contacts` (`scenery`, `find`, `solve`).
2. Setups (done 2026-12-17, "Setups" below): the packs' setup files mapped onto the physical car's spec (springs,
   dampers, bars, ride height, bias, diffs, gearing, camber, toe); since 2026-12-18 the launcher's page on the Physical
   profile edits the spec's own values and saves spec setups (JSON).
3. Saves, records, replays and ghosts, versioned per `physical@version` as experimental's (done 2026-12-18, "Records" below).
4. Damage, after a design pass (design: `physical-damage.md`): suspension and steering alignment, punctures, engine
   and radiator first.
5. A sweep over every installed pack car (closeness, stage autopilot, crash runs): done 2026-12-18, "All-car sweep" below;
   the failing cars are listed by cause.
6. Circuit, school and championship on the physical car (done 2026-12-18, "Circuit and school" and "Championship"
   below; the championship runs on the damage words phases 1-2 carry, and phases 3-4's parts ride the same words).
7. The launcher offers NGP 7 and Experimental (Physical) in Settings > General > Physics (2026-12-20).
   The older NGP-based experimental profiles were retired 2026-12-22; the `ngp-frozen` build runs them.

### Milestone: no NGP at runtime (planned 2026-12-18)

The physical car boots and drives without NGP's `physics.rbz` or NGP's car (user, 2026-12-18). The shared world
collision code in `rbr-physics` stays; NGP stays as the player's other choice and the reference the closeness tests
boot by design. Today (map of 2026-12-18): `--boot` refuses without `--ngp-physics` (`args.rs`); `Live::boot` builds
NGP's car (car files, damage host, meshes, tyre copies, `car_init`), runs UpdateA720 and the 1500-substep load settle
on it (`live/start.rs`), and only then builds ours, placed at the settled NGP car's pose (`place.rs`); the world is
reached through NGP's car state (`StageWorld` via `CarTyped.collision`); the frame is `Picture::parked` with ours
written over it, and DET1, DOR1, NSD1, the SND1 base, the dash's idle words and the FFB surface index stay the parked
car's; the world's definitions come from NGP's `physics.lsp` (Ground, material manager, solver, registry) and NGP.dll's
stage table (materials, gravity, MaxTimeStep).

1. The frame from our car alone (done 2026-12-18): every record `Picture::physical` keeps comes from our car or its
   pack/spec data (`rest.rs`: DET1, DOR1 at the renderer's rest angle, NSD1, the SND1 base, the dash's idle words, the
   FFB surface index and sensitivity); NGP still booted. Autopilot traces byte-identical to main (Fiesta RSF 504, 345,
   615, the Golf spec on 504); the only picture word that changed is SND1 word 15, the diff teeth (Fiesta 25 to 29, C2
   62 to 25, Golf 21 to 12: the pinion's from the final drive).
2. Our car without NGP's car (done 2026-12-18; the physical version bump is the merger's): `--physics physical` boots
   the stage alone (`boot::build_world`, `physics::boot_world`, `Live::boot_physical`): no car files, damage host, car
   meshes, placements, tyre copies, NGP runtime, `car_init`, UpdateA720, settle or first picture. The world is held
   apart from `CarTyped` (`Runner::set_world`: the entities, the solid and physics definitions, the start, the drive
   line; the stage's words stay in the boot's store, the runner is never stepped); `StageWorld`, `read::scenery`,
   `max_time_step` and `drive_line_point` answer from it where no typed state is held. The load's settle is the game's
   frames over a standing sample (`Standing`, the 1.02 count of 150 substeps, not NGP's 1500); restart restores only our
   car. Start pose: the `.lbs` StartLocation, our car's own settle. Test
   `a_stage_without_a_car_answers_as_the_boot_with_one`: 1599 of 1600 rays hit, equal in every field with the NGP boot's
   world, the 6199 scenery objects and every surface tag's values equal. The car-less boot walks the embedded world
   trees (`prime_lsp::nodes`, `world::nodes`) and loads no NGP data: nothing of NGP's archive or DLL (the key lookup
   takes NGP's names only once NGP's car loaded its DLL, `ngp::current`; the gate drives next to an unsupported one). Start pose against the NGP boot's settled car (Fiesta,
   trace step 0): 504 x -0.05 m, z -0.08 m, yaw +0.004 rad; 345 z -0.01 m; 615 z -0.01 m, yaw -0.0003 rad. The autopilot's
   drives diverge from there (a drive is chaotic): finish at 37589 to 37255 steps (504), 238258 to 238262 (345); 615
   (123704 steps before) rolled over at step 111866 and ended stuck at 112517.
3. The world without NGP's or the retail disc's physics files at runtime (user, 2026-12-18: no dependence on 1.02
   retail either; the values copied into our code as generated tables, as `exe_data.rs` and `prime_lsp.rs`): the
   material table (per material id the stages' faces carry: the words NGP.dll's stage table writes over
   `physics.lsp`'s placeholders, `notes/tyre-evidence.md` "Grip chain") and the props' solid definitions (mass, inertia)
   as generated Rust tables with their generator in `scripts/`; gravity and the step as constants. Same values, so no
   physics change: the physical traces stay byte-identical. What stays from an install is content: the stage
   (geometry, the faces' material ids, the placements) and the car (pack or spec).
4. The launcher and arguments (done 2026-12-18): `--physics physical` boots without `--ngp-physics` (NGP's path still
   requires it; `Race::ngp_physics` is empty and never read); a spec car without an `ngp` namespace drives
   (`car_spec::from_spec` asks for it on NGP's boot only; a spec setup is not turned into NGP text); a retail slot car is
   refused before the boot (since 2026-12-21 it drives, "Retail slot cars" below); the launcher passes no `--ngp-physics` and asks for no NGP.dll for the physical
   profile. RSF 504, Fiesta Rally2, no `--ngp-physics`, `RBR_NGP_PHYSICS` unset: the 6000-frame live capture (4114
   pictures) is byte-identical to the same drive with it set, and the 20000-step autopilot trace is too.

Step 3 state (2026-12-18, branch `phys-world-tables`): generated, none of it read at runtime from a game file.
`rbr_formats::world_tables` (`scripts/gen-world-tables.py [--write]`, which runs the example
`rbr-formats/examples/gen_world_tables.rs` on `$RBR_NGP_PHYSICS`, NGP's `physics.rbz`, and `$RBR_NGP_DLL`, 7.4.778's DLL;
778's and RSF's 779 `physics.lsp` differ in the revision line only) holds: `MATERIALS`, all 256 manager entries after
the DLL's `stage[0]` (what `stage_init` writes over `physics.lsp` for revisions 778 and 779): the 19 reals, the surface
class and the flags, with the entry's `physics.lsp` name (`REAL_KEYS` names the reals; the unnamed ones, entry 254 and
the 15 surfaces NGP appends to the key table, `Bendable_01_NGP` among them, have values the stage table gives and no
`physics.lsp` key); `SOLIDS`, the scenery solids' definitions in `prime.lsp`'s order (mass, inertia, sleep, `VerySoft`;
0 where the file has no tweak); `GRAVITY` and `MAX_TIME_STEP` (1/720); and `TOKENS`, `physics.lsp`'s root group as
tokens with the manager's entries left to `MATERIALS`. `rbr_formats::world` (hand written) is the reader:
`material(tag)` (`Tag520940`'s lookup: flag bit 0, tag 0 and out of range read entry 0), `solids()` and
`nodes()`, the tree for `load::physics_file` in place of `physics.lsp` (final values in the manager, `MaxTimeStep` as
the table has it, the car group and everything else as in the file). `StageWorld::surface` and the ground hit's
wetness and soil depth (`world.rs`) and `read::scenery` (mass, inertia, sleep of a placed prop) read the tables:
the manager and the registry's solids are no longer read by our car, NGP's step is untouched. A prop's table row is
its definition's position among the held solid definitions plus one (`GROUND`'s entry is the Ground factory's), which the
equality test pins.
Tests: `rbr-physics/tests/world_walk.rs` (no game file: `prime_lsp::nodes()` and `world::nodes()` walked on a new
physics definition give the tables' words and solids, the time step and gravity); `rbr-formats/tests/world_tables.rs`
(`nodes()` is `physics.lsp` but for `MaxTimeStep` and the manager's values, the unwritten entries' values equal);
`live::tests::world_tables` (`the_generated_world_tables_equal_the_booted_stage`: every manager word of the 256 entries
and every scenery solid's words, gravity and the time step, on NGP 778's `physics.rbz` and RSF's 779, tracks 11 and 54
in good and bad weather, equal the booted stage's). For a stage boot with no `physics.rbz`: the walk takes
`world::nodes()` as `physics.lsp`'s root group, and NGP.dll's `stage_init` is not needed for the world (its material,
time step and gravity words are in the tree; the manager's unnamed words and the 15 NGP-only surfaces are not, and our
world reads the tables, not the manager).

### Retail slot cars (2026-12-21)

A retail slot car drives on the physical car: its spec is its physics folder in NGP's `physics.rbz`, imported as NGP's
boot imports it (`rbr_ngp_car::import_retail`, `physical::race_car`), so the profile reads the archive (`--ngp-physics`)
for a slot car only (`PhysicsProfile::reads_ngp_archive`); the Physical setup page imports it the same way. Only slots an
NGP car was installed into are drivable: 1.02's stock files state no engine, and NGP 7.4.778's own archive has only
those, so the launcher lists the slots with NGP data alone (`catalog::ngp_cars`) and the standalone refuses a stock slot
by name. Check (dev archive: slots 2 BMW M3 E30 Gr.A, 4 Fiesta Rally4, 5 Fiesta Rally3, 6 Celica ST185; autopilot,
tracks 54 gravel, 41 tarmac, 10 snow): 11 of 12 physical runs finish (the M3 leaves the road on 10 at step 34101); NGP on the same runs 10 of 12 (the Rally4 and the Celica stuck on 10).

### Circuit and school (milestone step 6, first part)

`--physics physical --live` takes `--laps N|open` (a closed drive line, `notes/session.md`) and `--school 0-16`; the
headless `--autopilot` trace still refuses both and the championship. No physics change: the session's and the
lesson's rules are `Format`s on the gameplay loop, and read only what `PhysicalStep` hands the step's sample: the pose's
position and velocity (speed), the drive-line parameter (`Physical::parameter`, from `DriveLine::progress`, which wraps
at the seam of a closed line as NGP's search does), the walls' emit flags (`Physical::walls`), the elapsed clock and the
player's control (the filter bank's inputs). Nothing is read from NGP's parked car: the lesson's verdict takes the
physical car's damage (`Live::carried_damage`), the pilot's sense is `physical::sense`.
The lesson's car: `--school` keeps car 5 with the lesson's setup only for the retail car 5 (`Race::school_setup`); the
physical car drives the lesson in the player's chosen car with its own default setup (the lesson's setups are NGP's `.lsp` files, made for car 5).
The launcher's Circuit and School pages start with the Drive page's car. Verdicts and
lap times are the profile's per physics line: a circuit's best lap and, since 2026-12-24, a lesson's result
(`Saves::school`) are kept under `physical@version`; the School page shows the chosen physics' results.
Tests (`live::tests`, with `RBR_DATA`, `RBR_PATCH`, `RBR_RSF`, `RBR_NGP_PHYSICS`; the Fiesta Rally2 pack):
`a_school_lesson_runs_on_the_physical_car_to_its_verdict` (lessons 0 and 2 on the live pilot to the lesson's end),
`lessons_end_by_the_school_whatever_the_verdict_on_the_physical_car` (lessons 5 and 11 on the pack and the Golf), `a_lesson_s_lane_walls_latch_on_the_physical_car` (lessons 1, 3, 6), `a_lesson_s_speed_band_trips_on_the_physical_car`,
`a_circuit_session_completes_laps_on_the_physical_car` (a 628 m ring built on the tarmac pad, two laps with times and the
end rule); the args and launcher refusal tests.

In 0.1.66 school uses the same [35 °C warmers](tyre-catalogue.md#stage-temperatures-0133) as a normal start.
All 34 pilot runs ended with a verdict. The Fiesta passed lessons 0, 2, 5, 10 and 11 and the Golf 0, 1, 5 and 10.
Lesson 11 took 8.00 and 10.40 s respectively. The 10 s limit is unchanged.

Earlier school sweep (2026-12-18, `every_school_lesson_runs_on_the_physical_car`, `#[ignore]`, one line a lesson and car; `RBR_SWEEP_LESSONS`,
`RBR_SWEEP_NGP=1` and `RBR_SWEEP_STEPS` narrow it; the Golf is the checks' car,
`docs/cars.md`): all 17 lessons on the Fiesta Rally2 pack and on the Golf spec car boot with the physical car, take the brief
and its confirm, drive on the lesson's own stage and end by the school's rules (the box, the finish marker, a latch) with a
verdict; none stopped the physical drive, panicked, stuck under the stage or ran on past the 150 000 steps (the longest, 4 and
16 on 2.5 km, 98 000 to 105 000). The pilot is lesson-aware but no lesson driver, so most end in a failed verdict, as on NGP.
Ends (Marker = the finish line, Format = the school's own end: the box, the stop box, a latch; verdict of 4):

| Lesson | Fiesta (ours) | Golf (ours) | NGP, Fiesta, same pilot |
| --- | --- | --- | --- |
| 0, 10 | box, 4 | box, 4 | box, 4 |
| 1 | latch (201.3, 936.9), 0 | not re-run (spec car absent) | latch at 51 s (201, 937), 0 |
| 2 | stop box, 4 | stop box, 3 | stop box, 4 (3 in the test harness) |
| 3 | latch (416.2, 746.6), 0 | not re-run (spec car absent) | latch at 14 s (415, 742), 0 |
| 4, 16 | finish, 0 | finish, 0 | finish, 0 (NGP's step stopped at ~250 m, a water mesh's tag words read from the retired image; fixed, below) |
| 5 | the ride, 4 | the ride, 4 | the ride, 4 |
| 6 | latch (-248.9, 72.8), 0 | not re-run (spec car absent) | latch at 18.6 s (-249, 73), 0 |
| 7, 8, 9, 12, 13, 14, 15 | finish, 0 | finish, 0 | finish, 0 |
| 11 | box, 4 (8.26 s) | box, 0 since 0.1.44: 10.41 s, 10.00 passes (9.84 s before). The lesson's tyre is the dry tarmac one and its first 110 m are gravel, where that tyre now drives at 0.69 of its load (0.77 before); the braking is on tarmac | box, 4 |

What differs from NGP is the pilot's driving. Lessons 1, 3 and 6 end on both by the bank's trip latch (`latched_a`, set by
`Checkpoint` on a wall's crossed emit, flags 6): the pilot's car leaves the lesson's lane (lesson 3's: two thin emitting brake
walls, a corridor 5 m wide, 290 m along from the start). NGP's rule, traced in its own run of lessons 1, 3 and 6 (`wall_crossing`'s
two ends, one body's collision ray each: its box centre and a vertex of the collision body, the same ray over the whole
`VfD8` loop, at the body's current placement; no step-to-step history):
- the wall's latch word (+0x214) is set in the step's collision pass when a ray straddles the crossing edge of a wall segment
  (`v1`-`v3` of its quad, one long side only; `sweep` drops a ray under 0.32 m in the ground plane, `edge_cross` needs its ends
  strictly either side and the crossing within the edge);
- the next raycast of the centre of gravity reads it and clears it (every raycast does), and `flags` 2 plus the emit bit 4 is
  the trip, only where that point is inside an emitting segment: the word is the wall's, not the segment's (lesson 3's trip
  was a 0.33 m ray at the front crossing one quad's edge while the centre stood in the neighbouring quad);
- the start's gates are quads 6.5 m by 2.3 m along the road: the car drives through their short ends, no ray straddles the
  tested long side, they never latch (the centre entering any emitting wall, tried first, latched them and lesson 13's).
Ours (`Walls::lane`, `WorldQuery::brake_wall_crossed`, `collision::wall::spokes_cross`, read only): the same rays from our body's
centre (the collision box's) to each vertex of our hull (the box's corners without one), in world at the step's pose, through
NGP's `sweep` and `edge_cross` over the leaves under their box, ORed into `crossed` at the centre's read of the same step
(NGP's reads one step later). Not carried: the small boxes' rays (0.3 to 0.4 m, near the 0.32 m floor; the wheels', taken so
from their size and place) and the latch word itself. The car's motion is untouched. Test
`a_lesson_s_lane_walls_latch_on_the_physical_car`. Physical 0.1.11 with the Fiesta box and the same pilot as NGP crosses at
(201.1, 936.7) in lesson 1 and (-248.9, 72.8) in lesson 6, within 0.21 m of NGP. Lesson 3 trips an earlier edge
at (337.6, 646.8), 122.6 m from NGP's (414.9, 742.0). One of eight box rays crosses there while the centre is
inside an emitting wall. The former offset also crosses at this pose. The gate is not
immune: a pilot flat out from the standstill (`a_lesson_s_speed_band_trips_on_the_physical_car`, now flat only past x 225) drives the
physical car 1 m toward the gate's tested long edge and latches at (220, 912) by the same rule, where NGP's flat pilot hugs the other
side and reaches the lane; a line difference of the cars, not of the rule.

NGP's lessons 4 and 16 (the 2.5 km stage, maps 80 and 74) stopped at about 250 m (-34, 275), on a quick race on track-80_M
too, with any car (`read of unmapped address` in `StepForward`): the wheel's ground probe hit a water mesh and
`mesh_tag` read its +0xb0 words (the level words `construct_water` writes) from the image, where the held mesh
(`HeldMesh`, bounds and vertices only) had retired them. `HeldMesh` holds the tag words now and the collision view's
`mesh_tag` reads them through it. Test `ngp_s_car_drives_through_the_water_of_the_long_school_stage`.

### Championship (milestone step 6, second part)

`--physics physical --live --championship ...` runs a championship stage (flow mode 3, the start waits for the confirm) on
the physical car; the headless trace still refuses it. No physics change. The stage's result (`--result-out`) and its
carried damage (`--damage-out`) are read from the physical car (`Live::stage_out`: `Physical`'s damage state, its drivable
gate); `--damage-in` is `Race::damage` into `Damage::new` and `Live::set_physical_damage` re-settles the car on damaged
parts, so a carried top mount, rod, hub, driveshaft or starter acts at the next stage, and the words of phases 3-4 ride
the same file (nothing is special-cased). The field's times are the pace model's, physics-independent.
- **Service**: the park (`rbr-season` `service`, NGP's rules, the pack's `repair.ini`, else the archive's slot tree, else the built-in one) edits the
  carried words; a part repaired there is whole at the next start. Test
  `live::tests::a_championship_stage_on_the_physical_car_carries_its_damage_through_a_service` (Fiesta Rally2, RSF 504,
  Realistic): SS1 straight on into the roadside, retired (parts 10, 11, 29, 33, 36, 41, 50 worn, not drivable, result and
  damage files written); SS2 started from the file has the same zones, floats and part levels and the starter gone; the
  park repaired every worn part; SS3 started from the repaired words has no effect. Not verified: a finished stage's
  result (the retire is the result checked; the finish path is the generic one), the launcher driving the whole rally in
  a window.
- **Setup**: the stage's setup is the Physical page's, per the stage's surface: `SetupPage::choose` on the Physical page takes
  the season's Default (no `--setup`, including Physical's gravel defaults), Current (what Start drives with) or a saved
  setup (`<surface>_<name>.json`) and `current_file` hands it to `--setup` as JSON.
- **Saves**: a season keeps the physics line it started on. `rbr_season::event::Event::physics` (a `PhysicsId` line) is
  saved as an `L|physical@0.1.0` line; NGP's season writes none (its save is as before) and a save without one reads as
  NGP's. The launcher stamps a new season with `PhysicsProfile::season_physics` (the physical car's line, else NGP's: a
  season built on the experimental profile is NGP's, since that profile drives none). Continue is disabled, and a stage
  does not start, when the season's line is not the drive's (`championship_page::launch::other_line`: a message on the
  page, the season is never switched); a trial (practice, not recorded) is not gated. `keeps_championship` is NGP's and the
  physical car's; the experimental profile stays NGP-only (a user decision). A patch release of the physical car keeps the
  season (the line is `major.minor.0`); a minor one starts a new line, so a season of the old one is refused.
- Tests: `args` (allowed with `--live`, refused headless), the launcher's refusal, command, setup choice and season line
  tests, `rbr-season`'s save round trip with the stamp.

### Records (milestone step 3)

`--physics physical --live` takes `--saves`/`--profile`, `--replay-out` and `--replay` (not the headless autopilot's
saves, `--frames-out`, championships). The launcher's `keeps_records()` is gone: a physical
drive writes `--save-replay`, `--saves`, `--best-ghost`/`--save-ghost` and logs its time as any physics, under
`PhysicsId::current("physical")` (0.1.69 since [our cars state their engine's hardware](engine-model.md#class-classrs), 0.1.68 since [individual throttles](engine-model.md#individual-throttles) fill their cylinders in pulses,
0.1.67 since [anti-lag](part-throttle.md#anti-lag-release-in-0167) releases its air and spark together, 0.1.66 since [rally warmers in all modes](tyre-catalogue.md#stage-temperatures-0133),
0.1.65 since [starting pressure](tyre-catalogue.md#starting-pressure), 0.1.64 since [the turbo intake](engine-model.md#intake-temperature)
began conserving air through temperature changes, 0.1.63 since [launch control](engine-model.md#launch-control) became exclusive to standing starts, 0.1.62 since [intake heating](engine-model.md#intake-temperature) reduced the effect of cold air, 0.1.61 since full wets gained braking and drive grip on damp tarmac, 0.1.60 since they gained side grip there (`notes/tyre-realism.md` "Speed, wetness and standing water"), 0.1.59 since a light wheel grips hard ground as published tyres do (`notes/gt86-replay.md` "Held on the real motion"), 0.1.58 since a dry tarmac tyre's side grip falls later past its peak (`notes/tyre-evidence.md` "The fall past the side peak"), 0.1.57 since a dry tyre corners harder on a wet road (`notes/tyre-realism.md` "Not at the middle, and why"), 0.1.56 since our own cars' hulls stand at their models' height ("Body contacts"), 0.1.55 since a landing no longer wears the top mounts (`notes/physical-damage.md` "The top mount's input"), 0.1.54 since a broken driveshaft leaves its stub turning in the differential (`notes/physical-damage.md`, the driveshaft's row), 0.1.53 since each of two grounds under a wheel holds its share of the load with its own grip (`notes/tyre-realism.md` "Where two grounds meet"), 0.1.52 since the bumps under the wheels are a real road's spread of lengths, averaged over the tyre's patch and with their slope ("The ground's bumps"), 0.1.51 since a tyre's grip is one table (`data/tyres/SOURCES.md` "Grip"): the same but where two grounds meet, 0.1.50 since the ground mesh no longer pulls the car in from behind a face ("Crashes and the outside assistance", cause 6), 0.1.49 since studded tyres grip snow 20 % more (`notes/tyre-realism.md`), a tyre rolls on its own type's radius and a flat stands on its rim's flange (`notes/data-hunt.md`), 0.1.48 since the wheels ride NGP's bumps and the engine and the aero take [the air at the car](#spec-fields-from-the-evidence-round-physicscar-spec-fields), 0.1.47 since the audit's faults are mended: the tyres' side grip falls past its peak as measured ones' (`notes/tyre-evidence.md` "The fall past the side peak"), trail, turn slip, rolling radius, snowbanks and water in the front wheels' track (`notes/physical-realism.md`), proud wall panels and sloped kerbs (`notes/physical-damage.md`), a dead engine turned backwards and the handbrake's size, 0.1.46 since a brushed wall no longer lifts a wheel (`notes/physical-damage.md`), standing water pushes the car, not the wheel's spin (`notes/water.md`), and side grip on loose ground no longer collapses at heavy load (`data/tyres/SOURCES.md`), 0.1.45 since [the wheels start a stalled engine](#crashes-and-the-outside-assistance-physicscar-crash-rescue), 0.1.44 since [every tyre grips inside its published range](tyre-realism.md), 0.1.43 since [every system steps the same bits](#the-same-on-every-system-0143), 0.1.42 since the body [gives where it is hit](#body-contacts-contract-item-5-stage-1-physicscar-contacts), 0.1.41 since a rock or kerb [meets a wheel at the middle of the edge and kicks the steering, and one-arm rear axles bend](physical-damage.md#wheels-against-rocks-and-kerbs-since-0128), 0.1.40 since the Sierra's [semi-trailing arms](#semi-trailing-arm-0140) and rated viscous couplings, 0.1.39 since the [wall check](#brake-walls-phys-brake-walls-2026-12-17) counts 0.7 s samples, 0.1.38 since [tyres wear half as fast](tyre-catalogue.md#tyre-wear-2026-12-17-physicstyre-wear), 0.1.37 since a setup states its dampers' fast rates and bump stop packers (`physical-setup.md`) and a rear axle can be a [live one](#live-axle), 0.1.36 since a restart settles on the start's tyres and rally school starts on 60 °C ones, 0.1.35 since the [Golf's drag](physical-car-validation.md#road-cars-the-golfs-drag-and-circuit-gears-0135), 0.1.34 since [an overheated tread wears faster](tyre-catalogue.md#tyre-wear-2026-12-17-physicstyre-wear), 0.1.33 since [the air, the road and the start have a temperature, dry tarmac a soft tyre](tyre-catalogue.md#stage-temperatures-0133) and [worn tyres lose grip](tyre-catalogue.md#tyre-wear-2026-12-17-physicstyre-wear), 0.1.32 since the [A110's tarmac dampers, brakes and engine inertia](physical-car-validation.md#alpine-a110-tarmac-dampers-and-brakes-0132), 0.1.31 since [swing axles](#swing-axle-0131) and their jacking, 0.1.30 since the [Golf's gravel ride](physical-car-validation.md#golf-gravel-ride-0130), 0.1.29 since [the brakes turn their knuckles and the static camber stands at rest](#braked-wheels-and-the-stance-at-rest-0129), 0.1.28 since [a hit's size is its crush](physical-damage.md#crush-how-big-a-hit-is-since-0128-replaces-phase-1s-impulse-per-point) and [wheels meet rocks and kerbs](physical-damage.md#wheels-against-rocks-and-kerbs-since-0128), 0.1.27 since [double wishbones run on their own arms](#double-wishbone-0127), 0.1.26 since [the collision hull stands at the model's origin](physical-car-validation.md#hull-ride-height-0126), 0.1.25 since [NGP's diff locks are converted at import](physical-car-validation.md#ngp-locks-at-import-0125), 0.1.24 since the [quattros' gravel lock](physical-car-validation.md#quattro-gravel-lock-0124), 0.1.23 since [each surface's own wheel pose](physical-car-validation.md#wheel-pose-per-surface-0123), 0.1.20 since [matching imported packs by physics](physical-car-validation.md#gvrc-gravel-comparison-0120), 0.1.19 since the [Physical gravel defaults](physical-car-validation.md#physical-gravel-defaults-0119), 0.1.18 since the [pack wheel and engine input changes](physical-car-validation.md#ngp-pack-defaults-0118), 0.1.17 since the stage-coordinate precision fix, 0.1.16 since gravel displacement and the implicit viscous differential, 0.1.15 since the Golf gravel and tarmac setups, 0.1.14 since the ground seam correction, 0.1.13 since low-speed rolling heat follows the applied torque, 0.1.12 the hub, brake work and gravel changes, 0.1.11 the wheel spin reaction and brake wall frame fixes, 0.1.10 the coupled driveline and chassis integration changes below, 0.1.9 the wheel, driveline and collision fixes; 0.1.8 the road roughness removed (the car moves as at 0.1.6), 2026-12-19; 0.1.7 the road's roughness under the stage mesh; 0.1.6 the Golf's rally top mount, 2026-12-18; 0.1.5 the boot without NGP, the start at the stage's StartLocation, 2026-12-18; 0.1.4 the kinetic grip on hard surfaces; 0.1.3 the ground query's true tree bounds and edge rays and the wheel-load damage rules, 2026-12-18; 0.1.2 damage phases 2-3 and the prop manifold; its line `physical@0.1.0` holds records, times and ghosts, a replay runs only on
its exact version). The frame digest of a physical drive is `Physical::digest` (NGP's parked car never changes). A replay
rebuilds the car from the header's `--car-pack` or `--car-spec` and from its own `.rrp.setup` copy of the drive's setup file
(any kind of file: `keep_setup` copies bytes; the loader `race::setup_root` reads it), runs the drive's frames and compares
each frame's digest: a changed pack, spec or setup differs at the first frame it moves the car and stops the replay with an
error, as a changed pack does for NGP, which names the stage's or the car's files when those changed (`.rrp.fingerprint`). Test `live::tests::a_physical_drive_replays_bit_for_bit_on_a_fresh_boot_and_after_a_restart`
(Fiesta Rally2, RSF 504, 10 000 steps of launch, swerves, lift and braking): a fresh boot and a restarted one give every
frame's substeps and digest and the final pose to the bit; a changed input is found at its frame. It found that a restart
left the brake discs hot (`Physical::place` now restarts them at `START_C`: `Car::restart_discs`), which made a restarted car brake differently.
Unverified: a finished stage's records through the live drive (the generic path, as experimental's), a replay played back
through the viewer window.

### The same on every system (0.1.43)

A drive steps to the same bits on Linux, macOS and Windows, x86-64 and ARM, so a replay plays on any of them. Before, the
floats' `sin`, `powf`, `hypot` and the like came from the system's maths library, and glam's `f32` `Quat` is SSE2 on x86 and
NEON on ARM, with sums in another order. Now they come from the `libm` crate (in Rust, the same everywhere) and the
turns are `DQuat`s (`rerbr-car-physics`' `turn`, `rerbr-contacts`). `sqrt`, `mul_add` and `powi` by a constant stay.

- Evidence (2026-12-26): six Playground drives of 9000 frames (`scripts/same-drive.sh`: gravel dry and wet, wet tarmac,
  washboard, jumps, snow) recorded with glibc on x86-64 and replayed with musl on x86-64 and on ARM Linux (qemu): every
  frame equal. On 0.1.42 musl differed from frame 514 to 541, ARM at frame 0. Eight of a player's drives' inputs (8 cars, 8 stages,
  up to 43 000 frames) likewise equal. macOS and Windows themselves are CI's to check (`ci.yml`, `same-drive`).
- The car drives as before: the gate's mixed course 242.389 → 242.382 s. Its `braking_g` went 1.143 → 1.371 with it: one
  step's peak at 137.5 s, which on 0.1.42 was 1.02, 1.14 or 1.38 by the maths library alone. No measurable cost in speed.
- `rbr-standalone`'s test `same_everywhere` keeps the system's maths out of the crates the drive runs through.
- NGP's port is not covered (`rbr-physics` keeps the system's maths).

### All-car sweep (milestone step 5, 2026-12-18)

Every pack car installed (102 in `rsfdata/cars`, `--car-tests --boot`, plain pairing, `--ct-tyre catalogue`, `--ct-engine
realistic`, noise 1) on main with `phys-split-impulse` (the contacts' depth worked off by a push on the pose). One process per car,
17 side by side (`scripts/heavy.sh`). The stage test's NGP playback (about 3 GB a car and stage) goes to `/dev/null` unless
`RBR_CT_KEEP_PLAYBACK` is set; `RBR_CT_STAGES=504,345` picks the stages.

| Run | Cars | Outcome |
| --- | --- | --- |
| Boot, build, pad tests | 102 | all build and run: no build error, no non-finite value, no explosion; rest load within 0-4 % of NGP |
| Pad: rest, accel, brake, circle | 102 | 2039 of 3438 closeness metrics inside their bands (the bands are NGP-tight; the table below is the spread) |
| RSF 345 gravel, first 5 km | 102 | 102 finish (time over NGP's median 0.991, 0.954-1.012; off the line 1.3 m, NGP 1.2) |
| RSF 504 tarmac, first 5 km | 102 | 96 finish (time over NGP's median 0.990, 0.896-1.077); 4 stuck at the hairpin; 1 never leaves the start; 1 not compared |
| RSF 615 snow, first 5 km | 17 sampled | 13 finish; 4 stuck or rolled in the hairpin at 1.5 km (NGP stops short on 8) |

Pad, ours over NGP, median and range by layout (51 AWD, 29 FWD, 22 RWD): load at rest 1.00 (0.99-1.04), CG height 1.02;
0-60 km/h AWD 1.08 (0.88-1.17), FWD 0.86 (0.65-0.93), RWD 0.75 (0.24-0.93); 0-400 m AWD 1.02, FWD 0.96, RWD 0.94; brake
distance from 100 km/h 0.89-0.91, from 150 km/h 0.94-0.97, threshold brake 0.98-1.00; peak lateral g 1.01-1.03 (1.00-1.14);
understeer gradient 0.94-1.05; peak body slip angle AWD 1.37, FWD 1.44, RWD 0.64. Ours stops 10 % shorter than NGP from 100 km/h in every layout and
launches quicker with two driven wheels; no car stands out but the NGP-side oddities of 5. They are the cross-check; the bar is the game around the car.
Both read in `notes/physical-car-validation.md` "Braking and launch against NGP and the evidence": the stop is the locked wheel's
sliding level (threshold stops agree within 3 %; the car feeds the catalogue types a kinetic level 21 % over their fitted one), and the
launch split by layout was the test driver's 4 s clock running out while NGP's gearbox was still in neutral (fixed in `rerbr-car-tests`; the 0-60 figures above are the old driver's).

Failing cars by cause:

1. **Hairpin on RSF 504 at 4 km** (3.1 km from the start), a turn the cars do not make: the driveline's radius there is 7.4 m over 90-120 degrees, the cars' full-lock circle at walking pace 8-11.5 m, and brake walls 3.5-4.5 m off the line pin them. The autopilot braked to 4.4 m/s, ran wide and wedged (ours stuck on 4 cars, NGP on 18). Fixed in the autopilot (`autopilot/hairpin.rs`, `mod.rs`), as general rules: (a) the plan finds tight, turning stretches in the driveline (radius under 8 m over 3 m, 1.4 rad of turn) and takes them at 3.5 m/s; (b) a car at full lock over 1.5 m off the line and under 1.5 m/s for 0.3 s starts the reverse recovery at once, while there is room for a three-point turn; (c) a recovery brakes to a stop before it selects reverse; (d) under NGP a dead engine (idle under full throttle, standing, in reverse) is restarted as a stall is, and the engine is revved before reverse engages; (e) no 1.5 m of progress in 6 s counts as stuck, whatever the car did before. Handbrake turns (50 degrees of turn before the speed is gone) and a swing to the outside (the walls are there) were tried and dropped.
   Launch (cause 4 below): a standing start's wheelspin (a wheel 3 m/s over the car under 2 m/s, before the car has moved) lifts the throttle in proportion and holds the steering under 0.4 lock, and upshifts wait.
   Before/after, six cars (Fiat 500 R3T, Škoda 130 LR, DS3 R3-MAX, Stratos, Trabant, Golf II), RSF 504 first 5 km, time in s, ours / NGP (`-` stuck): Fiat 263.4 / 244.2 to 239.6 / 240.6; Škoda `-` / `-` to 247.6 / 255.5; DS3 282.9 / 249.4 to 235.2 / 238.7; Stratos 251.6 / `-` to 235.1 / 238.5; Trabant 260.9 / `-` to 251.1 / 257.6; Golf II 245.3 / 260.0 to 240.3 / 242.1. All 12 finish. RSF 345 (same six): every car 0.5-1.8 s slower, all finish. Not covered: the other 96 cars, and the 17-car sample on 615.
2. **Hairpin on RSF 615 at 1.5 km**: Alpine A110, Porsche 911 SC RS, Impreza GC8 (rolled), VW Golf II (stuck). Same wedge on snow; NGP
   stops short on Fiat 126, 500 R3T, Escort Mk II, 911 SC RS, Celica TCT, Trabant, Golf II and Škoda 130 LR. The 17 sampled: Alpine A110, Audi Sport
   quattro, BMW M1, Fiat 126, Fiat 500 R3T, Escort Mk II, Fiesta Rally2, Stratos, Evo IX N4, 205 T16, 911 SC RS, Clio IV R3T, Škoda 130 LR, Impreza GC8, Celica TCT, Trabant, Golf II.
   Not fixed by the 504 rules, which are gated to leave it alone (the early K-turn runs only inside a detected hairpin, and 615's is not one: its radius is 9.6 m smoothed). Six cars before / after: ours Fiat 279.4 to 243.1, Trabant 239.3 to 256.1, DS3 243.2 to `-` (fell through the ground at 3924 m), Golf II 246.4 to `-` (4001 m), Stratos `-` (1494 m) to `-` (on its roof, 4185 m), Škoda `-` to `-`; NGP DS3 344.7 to 350.5, Fiat, Stratos, Trabant, Golf II and Škoda stuck before and after except Stratos (321.0 to stuck at 3972 m). The DS3 and Golf II stops are at 4 km, past the hairpin, in the body hull's ground contacts (cause 3): a different launch moves which cars hit it, the autopilot is not the cause. The sample is too small to call the net, and 615 got no new hairpin handling.
3. **Body hull against the ground at speed (fixed on main)**: before `phys-split-impulse` six of the 17 on 615 failed (at 1.5 km: Fiesta Rally2 rolled,
   Stratos "fell through the ground", Evo IX N4 stuck, Clio IV R3T off the road, Golf II rolled; Škoda 130 LR "fell through the ground" at 4.0 km). A trace of
   the Fiesta: one step at 20.4 m/s on a road with 12.5° of cross slope, the hull's ground contacts at 1-3 mm depth gave 15 kN s,
   speed 20.4 to 10.7 m/s (NGP's car passes the spot at 20 m/s). After the merge the Fiesta finishes (231.1 s against NGP's 240.4)
   and so do Stratos, Evo IX N4, Clio IV R3T and Škoda 130 LR; Golf II still stops, and Alpine, 911 SC RS and Impreza GC8, which finished before, now stop in 2
   (13 of 17 finish, 11 before). Not traced to the line of code: the before/after is two runs of the same cars.
4. **Fiat 500 R3T never leaves the start on RSF 504** (fixed in the autopilot, cause 1's launch rule): with the realistic engine and the catalogue tyre the fronts spun at several times the car's speed through the launch, the car went to full lock at 0.2 m/s, wandered 3 m off the line into a prop and stayed. The throttle lift and the held steering end it: 239.6 s, NGP 240.6.
   The autopilot never recovers from it: its stuck rule needs 5 m/s once (`MOVING`), and that is the autopilot's, shared with NGP's drive.
   Re-run 2026-12-18 on main (`--ct-pairing plain --ct-tyre catalogue`, noise 0): it finishes, `realistic` 263.4 s, `curve` 260.8 s (NGP 244.2), after a stand-still of
   15-23 s at the start with both engines (a launch that spins the front wheels at 17 m/s, full lock at 0.2 m/s, the car at rest 2.5 m off the line, throttle 1.0, wheels at 22-51 m/s). Both engines exhibited the same problem at full pedal.
   See the [launch trace](engine-model.md#fiat-launch-on-rsf-504-2026-12-18) and the separate [part-throttle checks](part-throttle.md).
5. **NGP's side**: Renault Clio III R3 on 504: fixed. A stage prop's hit (zone id 0xf4, step 110 719) made `Slot1` read the zone's words past
   the 64-zone table, in the damage host's next handler, which the held handler did not hold (`DamageHandlerOwn` now holds the host's handlers 1-3
   read only; NGP's run now ends at 5000 m, 264.7 s). Still open: Ford Escort Mk II RS (NGP 0-60 km/h 10.3 s against ours 2.5 s), Lada Kalina RC2 and
   Škoda 130 LR and RS (NGP never reaches 60 km/h in the pad test); Fiat 126, Trabant and Wartburg do not reach 150 km/h (no
   150 km/h brake row).

Fixed: nothing in the physical car's code. The sweep found no cause in it that is generic and not already fixed; the failures
sit in the autopilot's hairpin and recovery rules (`autopilot/mod.rs`), which NGP's drive shares, and one launch on the edge.
Added: the two environment switches above and no behaviour change. Open: the autopilot's hairpin entry (it brakes to 4.4 m/s and runs
wide, where a driver would use the reverse or the brake: a plan change, which also moves NGP's autopilot drives) and its
launch recovery.

## Crates and dependency rules

```
rbr-math
   ^
rerbr-car-contract (traits + plain types)          rerbr-tyre-model (brush, loose, thermal: pure)
   ^         ^                ^                       ^                 ^
rbr-world    rerbr-car-tests  rerbr-car-physics ------+                 rbr-tyre (NGP's hook, fit)
(the world, shared)           (+ rbr-car-spec, rbr-engine)              (+ rbr-physics)
   ^   ^                        ^
   |   +------ rbr-standalone --+  wires a car to the world, picks by profile
   +--- rbr-physics (NGP's port + the step/runner)
```

| Crate | Holds | May depend on | Never |
| --- | --- | --- | --- |
| `rerbr-car-contract` (new) | the contract (below): `CarPhysics`, `WorldQuery`, the plain values (`CarControl`, `CarPose`, `WheelPose`, `WheelRead`, `GroundHit`, ...), SI, the game's frame (z up, body -Y forward) | `rbr-math` at most | any other workspace crate |
| `rbr-world` (split from `rbr-physics`) | the world both cars share: the stage, its entities and collision grids, the collision solver, the drive line, `WorldHandle`/`StageWorld` (the `WorldQuery` implementation over a booted stage) and the scenery, plus the foundation the ports share (`mem`, the store seam, the exe view, math, `ntweak`) | `rbr-math`, `rerbr-car-contract`, `rbr-formats`, `rbr-recording` (frame types) | `rbr-physics` |
| `rbr-physics` | NGP's faithful car (the port, bit-exact, gated, unchanged), the step (the runner) and the car's typed state and definitions (`Defs`), which hold the world's parts (`WorldDefs`) | `rbr-world`, `rerbr-car-contract`, `rbr-recording` | `rerbr-car-physics`, `rerbr-tyre-model` |
| `rerbr-car-physics` (new) | the physical car: body, suspension, steering, driveline, brakes, aero; the tyre and engine through the model crates | `rerbr-car-contract`, `rbr-car-spec`, `rerbr-tyre-model`, `rbr-engine`, `rbr-math` | `rbr-physics`, `rbr-tyre`, `rbr-ngp-car`; `car.namespaces` |
| `rerbr-tyre-model` (new, split from `rbr-tyre`) | the tyre models' physics: `brush`, `loose`, `thermal`, `bore` and their calibration types, over their own inputs (`brush::EvalInput`) | `rbr-math` at most | `rbr-physics` |
| `rbr-tyre` | deleted 2026-12-22 with the experimental profiles it hooked into NGP's step (the `ngp-frozen` tag keeps it) | | |
| `rbr-engine` | the engine models (no `rbr-physics` dependency today) | as today | `rbr-physics` |
| `rerbr-contacts` (new) | body contacts: the car's box against triangles and convex hulls, the impulses that resolve them (contract item 5) | `rerbr-car-contract`, `glam` | `rbr-physics` |
| `rerbr-car-tests` (new) | the closeness tests: manoeuvres, metrics, noise floor, report; generic over the contract | `rerbr-car-contract`, `rbr-car-spec` | either car's crate |
| `rbr-standalone` | selects the car by profile, hosts NGP's car behind the contract (it owns the boot) | all of the above | |

Rules, by construction:
- The compiler keeps the physical car off NGP's port: `rerbr-car-physics` has no path to `rbr-physics` (decision 4,
  revised). `cargo tree -p rerbr-car-physics` naming `rbr-physics` fails `rust-check.sh`.
- The physical glue in `rbr-standalone` (`physics/physical/`, `world_boot.rs`, `contacts.rs`, `autopilot/physical.rs`)
  names no `rbr_physics` item, and no crate it names depends on `rbr-physics` (`rust-check.sh`,
  `no-rbr-physics-in-glue`), but `rbr-ngp-car`: NGP's importer, which turns a pack into a spec once at load with
  NGP's suspension geometry. `rbr-ffb` holds the force-feedback models with no NGP state; NGP's car is fed into them
  by `rbr-standalone`'s `ngp_ffb` (2026-12-22).
- The physical car calls `rerbr-tyre-model` directly with its own inputs; NGP's tyre-model hook is gone with the
  experimental profiles.
- `rerbr_car_physics::build(&Car)` takes the spec and drops `namespaces` at the entry (`Car { namespaces: Default::default(),
  ..car.clone() }`) before anything reads it. Test: every RSF pack's import built with and without its namespaces gives
  the same state, bit for bit, after 1000 steps on a pad. Lint in `rust-check.sh`: no `namespaces` under
  `crates/rerbr-car-physics/src`. The measure "values read from `ngp.*`" is 0.
- A value the core lacks is added to the core (with `rbr-ngp-car`'s mapping both ways, the round trip kept), never read
  from `ngp.*` and never hard-coded per car. A gap with no core field yet is a documented default with `Source::Guess`.

## The world–car contract

What exists (2026-12-10):

| Need | Today | Car-neutral? |
| --- | --- | --- |
| Controls | `rbr_gameplay::control::CarControl` (the `CSigCarControl` payload decoded: pedals, steering -1..1, flags, gear); the step takes the 32-byte payload (`Playback::step(Option<&[u8; CONTROL_BYTES]>, substeps)`) | yes (the typed form) |
| Step | `Playback::step` runs the whole `StepForward` on the image: the car is slots of the world's walk (`notes/physics.md` "Step"); no `World` type yet (`notes/decisions-archive.md` 2026-12-09 names `World::step` as the target) | no |
| Pose | `rbr_physics::step::read::frame_bytes` -> `rbr_recording::pose::{car_pose, wheel_pose}` (`CarPose` position, quaternion, velocity; `WheelPose` anchor, orientation, axle, hub offset, roll, strut travel): image bytes parsed; the renderer, cameras and the autopilot's `Sense` read it | types yes, source no |
| Reads | `rbr_physics::step::read`: `car_state`, `car_speed`, `wheel_speeds`, `gearbox`, `drive_gear`, `drive_engine_speed`, `rev_limit`, `hud_gear`, `steer_state`, `ffb_inputs`/`ffb_force`, `damper_payloads`, `carried_damage`, `door_angles`: plain values; `car_record` the whole car in SI units | partly |
| Ground | the wheel's probe `E51Wheel::M3D520` (`wheel/layout/probe.rs`) casts its rays through `collision::mesh::mesh_ray_query` (generic over `CollisionStore`, by address); the hit is a `SurfaceRecord` (point, normal, two surface tags and their blend); materials and wetness from the stage's `.mat` table (`wheel::tag_blend`, `notes/physics.md` "Scenery") | geometry yes, entry no |
| Stage progress | the car's drive-line parameter (`CCar` +0x17c, `drive_line_position_at`), computed inside the car; timing, splits and the autopilot read it | no (the car owns a world fact) |
| Objects | the car is a `CSolid` in `CollideWork`/the solver (`notes/physics.md` "Collision and contacts", "Entity world"), its boxes in the car's files | no |
| Model seams | `step::models::Models` (engine, tyre, aero, drive loss, force path) swap parts inside NGP's car | NGP's car only |

The contract (`rerbr-car-contract`, plain values, SI, the game's frame as `CarPose` is (z up, body -Y forward); `CarControl`, `CarPose` and
`WheelPose` move there from `rbr_gameplay::control` and `rbr_recording::pose`, which re-export them):

```rust
pub trait CarPhysics {
    fn step(&mut self, dt: f32, control: &CarControl, world: &mut dyn WorldQuery);
    fn place(&mut self, pose: CarPose);              // start, restart, call for help: at rest on the ground
    fn pose(&self) -> CarPose;                       // rbr_recording::pose::CarPose (angular velocity is in body())
    fn wheels(&self) -> [WheelRead; 4];              // WheelPose + spin, rim speed, load, slips, surface, on_ground
    fn drive(&self) -> DriveRead;                    // gear, engine speed, clutch, rev limit, throttle, Gearbox
    fn steering(&self) -> SteerRead;                 // rack, steering torque about the column (FFB's input)
    fn body(&self) -> BodyRead;                      // mass, inertia, cg, angular velocity, collision shape: what the world's contacts need
    fn apply_impulse(&mut self, at: [f32; 3], impulse: [f32; 3]); // the world's contact response
}
pub trait WorldQuery {
    fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit>; // point, normal, tags, blend, wetness, soil depth, standing water
    fn surface(&self, tag: u32) -> SurfaceRead;      // the material's class, friction levels, wetness: the world's, not the tyre's
    fn surface_at(&self, tag: u32, hit: &GroundHit) -> SurfaceRead; // the read at a hit: a road's at the water map's wetness
}
```

The stage's water map (`notes/water.md`, 2026-12-21) reaches the car through `GroundHit::water_depth` and `surface_at`:
the car takes both tags' reads at the hit and passes the depth to the tyre (partial hydroplaning, displacement drag).

Stage progress is the world's (`DriveLine::progress(position, hint)` on the typed drive line,
`stage::typed::DriveLine`; there is no `World` type yet, so it does not live on one). NGP's car keeps computing
+0x17c for the gate; the typed line's progress is the same search on the same points, equal to +0x17c except
where the pose step sampled an intermediate window position (measured over the recorded drives in
`crates/rbr-physics/tests/drive_line_progress.rs`).

Missing now (each a slice of its own, bit-exact for NGP, `scripts/same-build.sh` reads SAME):
1. Typed pose reads: done — `read::car_pose`/`read::wheel_poses` (`crates/rbr-physics/src/step/read/pose.rs`);
   the autopilot's `Sense`, the trace body columns, `replay_trace` and `events_out` use them; the frame bytes
   stay for the recording-format picture the viewer process parses, and for recordings.
2. A ground query entry on the typed collision state (`CollisionView`): done — `CollisionView::ground_hit`
   (`crates/rbr-physics/src/collision/layout/typed.rs`) runs `mesh_ray_query` plus the probe's material blend;
   `StageWorld` (`step::read::world`) is the `WorldQuery`. NGP's probe keeps its own path. `StageWorld::new(runner)`
   is a reusable context: one image clone held across calls (re-taken only when it stops sharing bytes) and the
   ground scratch mapped zeroed once, not per call (every scratch byte a call reads it wrote earlier in the call).
   Measured on booted track-11/track-54 (`ground_query_cost` in `rbr-standalone`'s live tests): ground 10.4 us/call
   -> ~0.9 us (the 64 KiB scratch zeroing was ~8.7 us), surface 0.05 -> 0.02 us; at 4 wheels x 720 Hz about
   30 -> ~2.4-3.0 ms per simulated second. Results bit-identical (`ground_and_surface_queries_are_bit_identical`).
3. The world's progress beside NGP's +0x17c: done — `stage::typed::DriveLine::progress` (above).
4. NGP's car behind `CarPhysics` (`rbr-standalone`): done — `NgpCar` (`crates/rbr-standalone/src/physics/ngp_car.rs`),
   a `Playback` wrapper; `place` unimplemented (no placement path from `Playback`). This is what
   `rerbr-car-tests` runs NGP through.
5. The world step with a foreign car: the car's body as an entity the world's contacts see (shape, mass, inertia from
   `BodyRead`, response through `apply_impulse`). Stage 1 done (body against the ground mesh and the fixed scenery,
   "Body contacts" below); stage 2 the movable props ("Props"); fence cloth left as the original's (no car contact);
   car-car open.
6. Car-neutral presentation reads: telemetry, dash, sound and FFB inputs as `WheelRead`/`DriveRead`/`SteerRead`, with
   NGP-only extras (FMOD block, damper payloads, damage) as `Option`s the physical car leaves `None`.

## Selection, records

- `rbr-standalone --physics physical` (profile `physical`, `Profile` gets a `car: Ngp | Physical` field; the engine,
  tyre and aero names stay meaningful for both). Headless and `--autopilot` first; `--live` after contract item 5.
- Records and bests kept per line, replays per exact `profile@version`, as today (`rbr_recording::physics::VERSIONS` gets `physical`
  0.1.0, `SaveDir::physics`). Launcher switch later (Settings > Experimental, beside `experimental`).

## Closeness tests (`rerbr-car-tests`)

Why not replay recorded controls open loop: a car on a road is chaotic; a millimetre or a 0.1 % force difference grows
until the car leaves the line and the run means nothing (old 0.1.0 `experimental` replays drift once re-run with the
tyre, `notes/decisions-archive.md` 2026-12-09; the recordings' own word noise needs masks, `notes/verification.md` "Masks"). Even
NGP against a perturbed NGP diverges that way. So the comparison is (a) open-loop manoeuvres short enough to stay below
divergence, from a fixed steady state on a flat pad, and (b) closed-loop autopilot stage runs, where the driver absorbs
the differences and the outcome (time, speeds) is compared, as a driver's would be (`ngp-path` on RSF 345's first 2 km:
time -0.01 %, `notes/physics.md` "Force path").

| Test | Start | Metrics | Proposed tolerance |
| --- | --- | --- | --- |
| Straight-line acceleration | pad, standing, full throttle, the race shift points | 0-60, 0-100, 0-150 km/h times; 400 m time | ±4 % |
| Top speed | flat-out on a long straight (`car_pace.py`) | top speed; time from 90 to 98 % of it | ±2 %; ±10 % |
| Braking | pad, 100 and 150 km/h, declutched, locked and threshold (`brake_test.py`) | stopping distance; mean decel at 32/64/100 km/h | ±5 % |
| Coast-down | pad, declutched (`coast_test.py`) | rolling resistance, drag term | ±10 % |
| Steady-state circle | pad, r 40 m, speed ramp (`handling.py ramp`, `--circle`) | peak lateral g; steer at 0.4 g; understeer gradient; sideslip at peak; US/OS at the limit | ±5 %; ±10 %; ±0.5 deg/g; ±1 deg; same verdict |
| Roll in a corner | the circle at 0.4 g and 0.8 g | roll and pitch angle; front/rear strut travel | ±15 %; ±5 mm |
| Step steer | ISO 7401 (`handling.py step`) at 80 km/h | yaw gain; t90 yaw; overshoot; steady sideslip | ±10 %; ±20 %; ±5 points; ±1 deg |
| Single bump | a bump pad (new: `rbr_btb::pad` builds flat ones only), a 30 mm x 1 m bump, 40 and 80 km/h, one axle then both | body heave and pitch peaks; settling time; wheel-load peak | ±20 % |
| Lift and brake in a turn | ISO 9816/7975 (`handling.py lift, brake`) | yaw rate and sideslip change at 1 s | ±20 % |
| Rest | placed, 3 s settle | ride height per corner; static wheel loads | ±5 mm; ±2 % |
| Stage run | autopilot, closed loop, RSF 504 (tarmac), 345 (gravel), one snow stage, first 5 km | stage time; speed profile RMS against distance; min speed per corner; off-line maximum | ±2 %; ±5 km/h; ±5 %; under 1.5 m |

- Cars: every installed NGP car (42 RSF packs, plus the added-cars folder on request); each from its pack's import, NGP's
  run through the contract (item 4), the physical car from the same spec with namespaces dropped.
- Noise floor, per test and metric: NGP against NGP perturbed, 8 runs: the start pose ±5 mm across and ±0.05 deg in
  heading, the steering one payload step (2/255) for the first 0.1 s, on stages the autopilot's line ±0.05 m. The floor
  is the metric's spread; a tolerance is `max(engineering band above, 3 x floor)`. Sanity check: perturbed NGP passes
  every band.
- Attribution: the physical car is also compared with `ngp-brush` (NGP's car on the same brush tyre) and with
  `experimental` (same tyre and engine model); the report gives physical-vs-`ngp` and physical-vs-`ngp-brush`, so
  chassis error is told apart from the tyre's known difference (`notes/tyre-evidence.md` "NGP against the targets").
- Report: per car x test x metric the value, NGP's, the delta, the floor, pass/fail; a summary per subsystem (which tests
  load it: launch and top speed -> engine and driveline; braking -> brakes; circle, step, roll -> suspension and
  steering; bump -> dampers and unsprung mass). "Furthest off" = the subsystem with the most failing metrics, weighted by
  delta over tolerance.
- Reuse: the manoeuvre schedules are `rbr-standalone/src/autopilot/pad.rs`'s (move them into `rerbr-car-tests`, the
  autopilot calls them), the pads `rbr_btb::pad`, the metric definitions `harness/handling.py`, `car_pace.py`,
  `brake_test.py`, `coast_test.py` (ported, same definitions; the scripts stay until replaced).

### The bar: closeness to NGP on the experimental physics (user, 2026-12-13)

The first comparison in the default `--ct-pairing paired` uses `experimental`, NGP through `NgpCar` on `Profile::EXPERIMENTAL` (the `realistic`
engine, the brush tyre at `Tuning::MODEL`, `wings+downforce` aero, 17 % four-wheel-drive loss, rate-preserving path)
against our car on the `realistic` engine and the calibrated brush (`brush-ngp`: the same `rbr_tyre::pack` wheel and
`Tuning::MODEL`, the pad's tyre kind, brush plus loose-v1). `--ct-engine` overrides our engine; `plain`, `brush`,
`both` (plain+brush) and `all` remain, and the report's headline is the first pairing run's. Our car takes its aero
and drivetrain loss from its own spec, which the pairing does not align with the profile's.

42 cars, `pad-tarmac`, flat, noise 0, pass by test, plain (bare NGP, `curve`) -> experimental: rest 404 -> 384/420,
accel 81 -> 72/168, top 60 -> 52/84, brake100 0 -> 1/168, brake150 3 -> 8/210, brake-threshold 149 -> 156/168, coast
105 -> 84/126, circle 165 -> 251/294, roll 171 -> 311/504, step-low 104 -> 145/168, step-high 107 -> 127/168, lift
21 -> 66/84, brake-turn 56 -> 55/126; total 1426 -> 1712/2688 (53.1 -> 63.7 %). The 8 cars of the straight-line round on
`pad-gravel`: 216/512 (42.2 %). Largest remaining gaps (median over failing cars; causes are likely, not bisected):
accel t60/t100 (ours 0.5 s quick: drive loss or wheel power path), brake100/150 distance (ours 7-13 m long, 1.4 m/s^2
low: locked-wheel deceleration of the brush), roll/pitch gradients (ours about 30 % low in roll), coast b_free (ours
half NGP's: aero drag), brake-turn dr1/db1 (NGP yaws 23 deg/s, ours -2: trail-braking rotation).

## Slice 3 state: the closeness tests (built on `physics/car-slice3-tests`)

`rerbr-car-tests` holds the pad manoeuvres (moved from `autopilot/pad.rs`; the autopilot calls them, gate and
same-build unchanged), the straight-line schedules (launch, locked and threshold braking, coast, rest), the
ported metrics and the report, all over `&mut dyn CarPhysics`/`&mut dyn WorldQuery` only (no `rbr-physics`,
`rbr-tyre`, `rbr-ngp-car` or `rerbr-car-physics` dependency; in `rust-check.sh`'s no-`rbr-physics` list).
`rbr-standalone --car-tests --boot --stage pad-tarmac --ngp-physics "$RBR_NGP_PHYSICS"` (the stage defaults to the pad) runs every pack in
`RBR_CAR_PACKS`, else `RBR_RSF/rsfdata/cars`, against both full experimental and bare NGP by default
(`--ct-pairing paired`). For a single car, `--car-pack DIR_OR_ZIP --car-model FILE.sgc` keeps that
pack and model on all three builds, including GVRC cars outside the RSF catalog. Pass the launcher's
`--car-group` and `--car-year` where present. Both pad and stage runs take the same physical build (`--ct-engine realistic`,
`--ct-tyre brush-ngp` unless overridden). Use `--ct-tyre catalogue` to test the physical game's catalogue.
Explicit `plain` and `brush` still default to `curve`. The latter isolates NGP's tyre swap with the calibrated
brush on both cars. `both` means plain and brush, `all` adds experimental.
`brake-lock.csv` records each wheel's first loaded lock above 5 m/s and minimum rear load over the first
0.5 s. In `brake-turn.csv`, `selected` marks the closest deceleration trial. The separate `reference_inputs`
trial copies the reference's steering amplitude and brake pedal, with independent speed control on entry.
Check both steady flags. The `ngp` columns always refer to the profile named by `pairing`.
When the pad tests run a steering ramp, `ramp.csv` gives each pairing and model's peak lateral specific
force and time, maximum absolute sideslip in the three seconds from that peak and over the full run, and the
first spin (over 60° absolute sideslip above 3 m/s). Spin time is relative to ramp start, steering is a
fraction of lock positive left, throttle a fraction of full pedal. No spin leaves the four event fields
empty. This diagnostic adds no scored rows.
NGP runs through `NgpCar` with the pairing's profile fitted at boot. Each manoeuvre restores the boot
snapshot and restarts the fitted engine and tyre models, whose state lives outside the snapshot.
Before this reset, earlier manoeuvres could change Experimental results for the same car and test.
The physical car is built from the same pack's spec core by one `build_physical_car` function in
`physics/physical/build.rs` (`build_with` with the pairing's tyres and engine). `--out DIR` (default
`/tmp/rerbr-car-tests`) writes `car-tests.csv` (a `pairing` column) and `car-tests.md` (the bar and the
subsystem ranking per pairing); `--ct-cars`, `--ct-tests`, `--ct-world stage|flat`, `--ct-noise N`,
`--ct-tyre` and `--ct-engine` narrow a run; `--ct-spec FILE` builds the physical car from that spec file (ours, with `--ct-cars` naming the NGP pack to compare against; rerbr-cars' `cars/vw-golf-ii-gti-16v-gra`, built from public sources only). `NgpCar::place` stays unimplemented: no boot, pad-start or restart path places the car at an
arbitrary pose (the snapshot restart is bit-exact to the pad start only), so the noise floor's start-pose
perturbation is omitted and the steering perturbation (one payload step, alternating sign, first 0.1 s of the
run/motion) stands alone: 8 runs per test on the first car of each layout (Alpine A110 RWD, Audi quattro A2
AWD, Citroën C2 FWD in the first run), the floor per test × metric the largest per-car spread.

World: the physical car drives through `StageWorld`, measured at 4.5–8.2 µs per `ground` call over 2000 calls on
the pad (projected 123 s for the full run's ~15.1M calls); `--ct-world flat` switches to the pad's flat plane at
its own surface tag 37 values (friction 1.300/1.040) when a machine is slower. Aids are the runner's
(`--auto-gears`, `--gear-guard`, `--neutral-lock`, `--clutch-help`; defaults off/on/off/on, recorded in the
report); braking and coast boot NGP with clutch help off, as `brake_test.py` drives them, so `--clutch-help`
changes the launch/handling runs only — whether NGP's launch clutch should be off for the comparison is the
open question (decision 6's aids are gameplay's to come). Slice simplifications, documented in the code:
brake-in-turn at a fixed 0.4 pedal (not `handling.py`'s per-car sweep), the lift probe per car (not shared
across physics), roll's strut travel as a change from the straight datum signed to compression (the cars'
absolute travels sit on different datums and signs), the understeer gradient in fraction-of-lock per g (the
note's deg/g has no per-car lock in the contract), and the flat-out/coast runs stop at the pad's edge
(1400 m from the start) or the top-speed plateau.

First full run (42 RSF packs × 2 pairings, 5292 car × metric pairs): plain passes 30.0 %, brush 28.6 %,
against the bar (90 %, no whole-test failures; 502 whole-test failures combined). The attribution pairing
separates the tyre's share: locked braking is +27 %/+32 % (100/150 km/h median distance) in plain but
+12 %/+10 % in brush — about half the plain locked-brake gap is the brush's locked-wheel grip against
NGP's sliding model (the known tyre difference), the rest is the car's brakes. Everything else is nearly
identical across the pairings and so is the car's: launch (8/168 in both, 0–100 median +18 %/+21 %, the
known gap), coast (0/126 in both, our rolling coefficient ≈0 against NGP's ≈0.006), roll (36–33/504),
rest (346–343/420), top speed (median +0.1 %/−0.4 %) and peak lateral g (−7.4 %/−6.8 %). One verdict flips
in plain (Fiat 131) and four RWD verdicts flip in brush (Alpine, Lada, both Porsches). The steering-only
noise floors are mostly zero (straight-line tests) to small in both pairings (circle βpeak 1.6° in plain,
the one chaotic metric), so the bands, not the floor, set most tolerances. Recalibrate the bar after the
fidelity rounds, as decision 1 says.

## Slice 4 state: stages (`physics/car-slice4-stages`)

`--physics physical` (dev profile `physical` 0.1.0, `Profile::car: Physical`) runs our car headless on a
booted stage: `rbr-standalone --autopilot OUT --boot --rsf-stage 504 --rsf-car Ford_Fiesta_Rally2_ngp7
--ngp-physics FILE --physics physical --steps N [--top-speed M/S] [--flat-out] [--trace-speed FILE]`.
`args` refuses it everywhere else but `--live` ("Live drive" below: recordings, headless saves, school and
laps and championship (live only), the measurement modes, `--tyre-tuning`, `--aero`), and the headless
loop steps no `Game` (its own 7 s countdown hold, driveline-end/stop-distance/gave-up/off-road/fall ends).
`OUT` is then the trace text (the `--trace-speed` columns), not a playback. The stage boots as today; the
car is built pack -> spec -> core (`--rsf-car`/`--car-pack` or `--car-spec`; a retail slot car is refused) with the surface's variant
and default setup (`variant_for(surface)`), the tyre catalogue's type for the race's tyre kind sized per axle by the spec (`notes/tyre-catalogue.md`), the `realistic` engine (`Profile::PHYSICAL`; the closeness tests keep `curve` unless `--ct-engine`); placed at the boot's start pose (x/y/orientation, its init height over the
sampled ground). `live` is never stepped, so NGP's car sits parked and frozen at the start: it cannot
interfere (no car-car contact exists yet, item 5; the ground queries run over the stage's static meshes,
as on the pads). The autopilot's `Driver` runs at the car's 7 ms step (`per == 1`, so none of its
NGP-only launch/declutch/stall logic), reading pose/wheels/drive through the contract and progress from
`DriveLine::progress` (`autopilot/physical.rs`'s `PhysicalCar: SenseCar`; `geared` from the spec's ratios
and the driven wheels' rim speeds, `held` false). The NGP drive reads the same `Sense` through `NgpSense`
(`NgpRef`'s contract reads; +0x17c, the gearbox's geared speed and the race clock's hold stay the adapter's
NGP-side extras) — gate and same-build unchanged (SAME). What the autopilot still reads outside the
contract: on the NGP path those three adapter extras, the trace's ffb torque and (flat-out only) the
torque knots; on the physical path only the boot pose and start ground (placement, before the drive).

The stage runs join `--car-tests` as test `stage`, named only (`--ct-tests stage`; the default all-tests
run stays the pads). First run `scripts/playground-stage.sh` to unpack the default mixed Playground
route. Set `RBR_PLAYGROUND_STAGE` to its printed stem to use a separate build. The comparison ends
one metre before the finish for interpolation. Use `RBR_CT_STAGES=504,345,615` for the original
RSF tarmac, gravel and snow comparisons over the first 5 km. Both paths use the physical car through
`StageWorld` and NGP through its own autopilot drive on the same boot (ours first, the boot unstepped),
3 cars by default (`Ford_Fiesta_Rally2_ngp7`, `Citroen_C2_GT_S1600_ngp6`, `Alpine_A110_Rally_RGT_ngp6`;
`--ct-cars` overrides). Rows in the same report (pairing `plain`, subsystem `whole-car`, floor 0 — no
perturbed stage runs yet): `time` (±2 %), `speed_rms` (RMS of the 1 m-binned speed profiles, km/h against
0, ±5 km/h), `off_line_max` (delta ±1.5 m) and `corner_<m>m_min_speed` per corner (±5 %; corners are the
ranges of curve limit < 25 m/s at 5 m/s², widened 15 m and merged, in `autopilot::corner_ranges`).
First run (5 km; ours vs NGP seconds, RMS km/h): 504 — Alpine 250.0/240.8 (+3.8 %, 9.8), Citroën C2
253.9/264.0 (−3.8 %, 1.9; NGP stuck and recovered three times near 3.1 km), Fiesta 261.4/237.5 (+10.1 %,
16.0); 345 — Alpine 415.5/385.4 (+7.8 %, 10.0), Citroën 413.6/396.6 (+4.3 %, 3.4), Fiesta 401.6/380.4
(+5.6 %, 10.7); 53/84 rows pass, no whole-test failures. Off-line maxima track NGP's closely on gravel
(1.25-1.37 m both) and sit 0.6-1.7 m wider on 504. On gravel the brush ran at the world's friction then (loose-v1
since, "Loose tyre" below): all three cars complete the 5 km and the Citroën the whole 19.2 km stage
(`--physics physical --autopilot`, 260085 steps, finish reached) with no spin, off-road or fall end, but
corner minima sit well under NGP's (e.g. Fiesta at 360 m: 65 vs 83 km/h) — there is less lateral grip
than NGP's loose model gives, and the tracking guard does the rest. Full-stage `--physics physical` runs
finish too (Fiesta/504: 47037 steps). The near-zero corner minima (a car nearly stopped in a corner)
make the relative band dominate the worst list; an absolute floor for that metric is a bar decision.

## Setups (`phys-setups`, spec format `phys-spec-setup-files`)

Each physics has its own setups and takes only those (user decision 2026-12-22): Physical a JSON
`rbr_car_spec::car::Setup` (`{"variant": ..., "patch": {core path: value}}`), NGP its `.lsp` files. Nothing converts
between them. `rbr-standalone --setup` tells them by what the file holds (the replay's kept copy has no extension) and
refuses the other's with an error (`race::tests::each_physics_takes_only_its_own_setups`).

A Physical setup is the full patch over the car's core and its surface's variant: the car's default setup for the
surface (`Car::setup_over_default`) with the player's edits on top, saved as
`setups/<car folder>/<surface>_<name>.json`. `rbr_ngp_car::player::with_spec_setup` inserts it as the setup `player`
(an unknown path or another variant is an error), then the car is built and its tyres prepared with it. The launcher's
Physical page edits the paths (`notes/cameras-hud-launcher.md`). Both the drive and garage
[migrate starting pressures](physical-setup.md) before applying a saved setup. Tests: `rbr-ngp-car` `tests/player.rs`,
`physical::build::tests` (spring, final drive, steering lock, pressure), the launcher's `setup_page` tests.

### Setup ranges of a car with no NGP data (`golf-ship-physical`, 2026-12-18)

A spec car with no `ngp` namespace (our Golf as published) gets its Physical page from the spec's own `setup` table: `Physical::new` takes the import of a namespace only where there is one, and
the spec's ranges win path by path. The Golf states all 29 rows (springs, the four dampers' bump and rebound, the front bar, the spring free length
(ride height) per variant, camber, toe, pressures, the front share, the front diff's preload and power lock, the final drives), every range **S**, from
the hardware and the library's parts catalogues, none from a pack (`sources.md` "Setup ranges", the table with the reasoning; test
`the_golf_without_ngp_data_lists_its_own_ranges_on_every_surface`: each range holds the default of tarmac, gravel and snow, nothing widened). The
spec's own range for an axle's camber or toe or the front share is the row (before, a camber came from a namespace's axle inclination range and a toe
and the share were ±1.5° and ±10 points guesses). The catalogue lists such a car (`Car::no_ngp`); NGP and the older experimental profile refuse it
before the start with "This car has no NGP data: it drives on ReRBR experimental physics only" (`PhysicsProfile::refusal`).

What the physical car reads of the namespace: nothing of the core (`rerbr_car_physics::build_with` drops it before the build); the frame's two words
`Rest::of` (`rbr-standalone` `physics/physical/rest.rs`): `ForceFeedbackSensitivity_NGP` (the wheel force curve's sensitivity; without it the core's `steering.assist`, 100 with neither) and
`MaxTorque_NGP` (the torques the gearbox and the final drive whine loudest at, 1.3 and 13 times it; the core's peak torque without: 217 against 200 on the RSF-filled Golf). Nothing
else on the physical path reads it (`rbr_ngp_car::key_value` has the one caller). Headless (`--physics physical
--autopilot`, the Golf, the installed model): RSF 504 38102 steps (266.7 s) and retail 54_E 41985 steps (293.9 s), the trace text byte-identical for
the filled folder, the same folder with its namespace removed and the spec as published. Test: rerbr-cars' `golf_spec::a_namespace_changes_nothing_of_the_built_car`.

Where a pack's default setup lands in the core (the import's mapping, Fiesta Rally2; `rerbr-car-physics` reads all
those fields):

| Setup key (per wheel / map unless said) | Core field | |
| --- | --- | --- |
| `FrontRollBarStiffness`, `RearRollBarStiffness` | `axles.<a>.anti_roll_bar` | mapped |
| `MaxBrakePressureFront/Rear` | `brakes.max_pressure` (brake torque by `Brakes::max_torque`) | mapped |
| `SpringStiffness`, `HelperSpringStiffness`, `HelperSpringLength` | `corners.<w>.spring_rate`, `helper_spring_rate`, `helper_spring_span` | mapped |
| `SpringLength` | `corners.<w>.spring_free_strut_length` (with `StrutPlatformHeight`) | mapped |
| `DampingBump`, `DampingRebound`, `DampingBumpHighSpeed`, `BumpHighSpeedBreak` | `bump_damping`, `rebound_damping`, `fast_bump_damping`, `fast_bump_threshold` | mapped |
| `StrutPlatformHeight` (ride height) | `suspension.<w>.platform_height` and the pose views at init | mapped |
| `WheelAxisInclination` (camber) | `suspension.<w>.axle_inclination` and the pose views | mapped |
| `SteeringRodLength` (toe) | `suspension.<w>.tie_rod_length` and the pose views | mapped |
| `TopMountSlot` | `suspension.<w>.top_mount_choice`; the geometry views and the element rates follow | mapped |
| `FrontDiffMaxTorque`, `RearDiffMaxTorque` | `driveline.diffs.<d>.preload_torque` | mapped |
| `CenterDiffMaxTorque` | `diffs.centre` torque | mapped where the car's centre diff has a range (not the Fiesta's) |
| `CenterDiffHandbrakeRelease` | `driveline.diffs.centre.handbrake_release` | mapped |
| `<Centre/Front/Rear>DiffThrottle_00..10`, `DiffBrake_00..10`, `SpeedMapVelocity_00..10`, `SpeedMapFactor_00..10` | `diffs.<d>.lock_throttle`, `lock_power`, `lock_brake`, `lock_coast`, `lock_speed` curves | mapped |
| `DropGearId` | `driveline.final_drive` (the final drive row over the drop gear row; gears themselves are not editable) | mapped |
| `MaxSteeringLock` | `steering.steering_wheel_lock_rad` (turns x 2π; the rack travel at full lock follows, and with it the road wheels' angle through the linkage; a patching bind since 2026-12-17, no installed pack's default setup differs from its body's, so no default changes) | mapped |
| `<Tyre>Pressure` | `corners.<w>.tyre_pressure` | NGP and conversion of older cars. Physical uses `tyre_start_pressure` in Pa at departure. |
| `LeftFootBrakeThreshold` | none: a control-unit input, no core field | no effect |
| `LFCenterDiff*` (the fourth map, the left-front centre) | none: no such part in the car (one centre diff) | no effect |

The pose views (`at_init`, `motion_ratio_at_init`) are each surface's own: the base is tarmac's, and the gravel and snow
variants carry theirs where their stops, links or default setup differ (`derive::patch_surface_poses`; ignored on export).
A saved setup states the links alone; `with_spec_setup` puts them through the exported files and moves the car's
pose by the change (`follow_links`), as the same change in the pack's own setup file does
(`an_edited_link_moves_its_wheel_s_rest_pose_as_the_pack_s_file_does`).
A namespace of plain text does not follow its core's links; its poses stay as the setup states them.

Findings: the gear ratios, the final drive, the reverse ratio and the handbrake torque are views of the surface's own default
setup and options file (`derive::surface_views`): the base holds the tarmac one, and `default-gravel`/`default-snow` carry
the others as `Derived` patches where they differ (`patch_surface_views`; ignored on export, no hole reads them), so
the physical car drives each surface's gearing as NGP does. Headless (RSF 345 gravel, Fiesta Rally2, 9000 steps): the 2 to 3 upshift at 48.5 km/h with tarmac's gearing, 52.9 with gravel's (3 to 4: 78.6, 84.7). Gearing differs by surface in 13 of the installed packs (Fiesta Rally2/3/4, i20 N Rally2, Fabia Rally2, 208 Rally4, Clio Rally3/4/5, Kalina RC2, 911 GT3 RS and others), the handbrake in most. The edited geometry (top mount, toe, ride height, camber)
also moves the strut rates through the motion ratio (the import's own conversion, `strut_rates`).

A surface's default setup is `Car::default_setup_for(surface)` (`rbr-car-spec`): its own `default-<surface>` when the spec has one, else `default-<variant_for(surface)>`; the physical build and the tyre catalogue use it (a Golf whose gravel variant covers snow can have its own `default-snow`).

## Live drive (`physics/car-live`, plan `notes/physical-live-plan.md`)

`rbr-standalone --live ... --physics physical [--ffb-tyres MM]` drives our car in the game window on a tarmac,
gravel or snow stage. Select Settings > General > Physics > Experimental (Physical), then Rally >
Start on any stage in a pack car (`cameras-hud-launcher.md`: the command, what it leaves out, the
refusals shown before Start; times, records, ghosts and replays kept per version, "Records"; `physical::drivable`; snow since `physics/snow`, "Snow" below). Build and placement are slice 4's (`physics/physical/`: `build`, `place`; shared with
the autopilot). NGP's car is booted and never stepped. `Game` steps our car once per game step at the
live clock's 1/720 s through `PhysicalStep` (a `PhysicsStep`) against a `StageWorld` made each frame.
Progress, timing and the race flow come from the 1.02 loop as for NGP (`CarState::sample`).
- Pose origin: the contract's `CarPose` for our car is at the rear axle. The live code, the autopilot's
  `sense` and the synthesised frame use the pose at the centre of gravity (`Physical::pose`), like
  NGP's. The start places our cg at the boot's position. Before this, the car stood 1.385 m back
  (Fiesta). Wheel centres in the cg frame match NGP's within 2 mm fore-aft and 6 mm in height. They sit
  36-40 mm wider per side before the hub offset; with it and the strut's kinematics, within 7 mm on every axis
  (Fiesta Rally2 settled at the start). The start's settle lets the tyres go twice (`Car::relax_tyres`): dropped
  from the init pose the wheels scrub across and the side force held the car 26 mm high. The hub offsets are sent as 0, so the wheels are drawn where
  our physics has them.
- Picture: the car's state, CAR1 (`rbr_recording::car::CarState`), filled in `physical/state.rs` (`Physical::state`) from
  contract reads alone and read by the HUD, the sound, the picture and the telemetry alike: the poses, the track word, the
  brake lamp, the ratios and shift points from the spec's (up shifts only). The gearbox turns with the engine and carries the clutch's torque, the final
  drive with the driven wheels and that times the total ratio (as NGP's drive has them, read on a Fiesta Rally2 drive), the
  teeth from the ratios (`rest::pinion_teeth`, `rest::crown_teeth`). The water is the engine heat model's coolant (`EngineHeat::coolant`, since
  2026-12-18; the co-driver's "water temperatures high" over 120 °C comes from it). Boost is the engine model's charge pressure on a turbo car (`realistic`; `curve` has none, so 0), and the sound's turbo follows the model's.
  The wheels are ours too (`state.rs`; `Car::wheel_sounds`): the slide is the brush's combined slip (1 sliding
  whole), the bump the compression speed on the bump rubber. The soil thrown (the gravel hits' rate) is ours:
  `2.92 |R w - v_fwd| + 4.87 |v_left|`, a fit to NGP's soil flow on gravel (RSF 101, autopilot, corr 0.988; the tyre's force
  magnitude only 0.35). How fast the ground presses the tread in stays 0.
  The body's hits are PEV1 `CSigCarDamage` events (`Physical::take_impacts`, picture): the step's strongest contact
  impulse over the mass (the speed it takes off the car) times `EMIT_PER_SPEED_DROP` 1400 (G; NGP's Corolla emits ran
  1030-1400 per m/s of speed lost in a step), kind 2, above 500. Until 2026-12-17 it was the impulse over dt times
  0.08: step-dependent (5x higher at the live 1/720 s than at 7 ms), 100-1000x NGP's (crash sweep on RSF 504: emits to
  2e6 against the scream's 8000; a body resting on a face emitted every step) and the scream played on each. Still
  empty: damage, particles, fires and the splash (no PTC1).
  The gear change reaches the sound as the driveline's `shift`, up for 0.03 s as the gear goes in (the 1.02 click; a
  pack's own gear sound follows the gear itself). The driver moves in the seat (`physical/seat.rs`, 2026-12-24,
  presentation): torso and head on the game's own spring rates under the car's acceleration, in the frame words the
  in-car views and the crew read (`CCar` +0x14e0, +0x14c0); 1 cm forward at 1 g of braking, at most 0.1 m.
  The starter reaches the sound as the engine's `starter` (the ignition one-shot plays on its rise): `DriveRead.cranking` (the
  starter turning the dead engine) held 0.1 s (`STARTER_HOLD`, G: a picture may be longer than the 25 ms the starter takes
  to spin the engine to 250 rpm). That 25 ms is the starter's crank
  phase: no audible cranking beyond the one-shot (a fire delay would be a physics decision, not made).
- Force feedback is only our tyres' (`rbr_ffb::tyre_ffb::physical_torque`, `FFB_SCALE` times the car's `SteerRead`).
  Since 2026-12-16 the car gives the torque about each front wheel's own steering line (`Car::steering`; table's
  `steer_axis` and `steer_point`, strut: ball joint, plain table: the stated line's foot): the ground's force at the
  patch (lateral at the trail, longitudinal at the scrub radius, load at the caster/KPI lever) plus the tyre's
  aligning moment, the tyre's parts faded under 1 m/s of `contact_forward_speed`, the load's whole (weight centres
  at a standstill). Each front wheel uses the spindle derivative projected onto the tangent about its steering
  line at the current travel and rack (`steer_gain_at_travel`). The moment arm is relative to that line before
  world translation. `SteerRead` uses rack travel per turn, so its physical torque is 2π times rim N·m.
  Tests in `validation_steer_torque.rs` cover weight centring by virtual work, split-grip braking pull, the loss
  of trail, the strut ratio through travel and the same turn translated 10 km on both axes.
  The wheel takes this torque through NGP's `ffb_curve` with the boot's `max_torque` (`--ffb-sensitivity` after the
  launcher's per-car value). The wheel-side settings act on
  the force the step record carries, whichever car made it, so they work unchanged: strength, inverse and off
  (`rbr_gameplay::ffb::magnitude`), smoothing, the model's linearity (the tyres switch: 100 %), per-surface and
  per-car sensitivity (`rbr_input::ffb::reshape` from the sensitivity the boot started with, on the surface the
  parked NGP car reports, as for NGP), a change from the pause menu, the racing gate and the pause. On this car the
  wheel's force is always the line (linearity 100) whatever the "From the tyres" switch says, without the road texture
  (its bumps are in the tyres' loads): the viewer reads `--physics physical` from the live command
  (`Options::physical`, `Model::linearity`), the launcher's per-car advice and the pause page do too (no force
  choice shown there), and NGP's curve stays only the encoding between the step and the wheel thread. The menu's FORCE
  reaches `Live::set_ffb_model`, which leaves this car's force as it is. Test: `live::tests::the_physical_car_s_force_takes_the_wheel_settings`
  (RSF 101); the sensitivity and linearity are `rbr_input::ffb`'s own tests (the curve is NGP's).
  Gaps left: the steering-load histogram (`[ffb_load]`, the controls page's "maxed out" help) is keyed by car, not
  by physics, so a car's physical drives add to its NGP ones; with the scale below they are alike, and the help
  reads about right. `muted` and the override timer are NGP's car's, not read.
- No drive shafts in the force (user, 2026-12-28: the feel of grip and slip angle counts most): a trial of what the brake
  does not hold of the road's torque about the axle, right against the jointed car to 0.12 of up to 19 units, was removed.
  It is a clean function of the front wheels' drive difference (2.8 N m at the rim per kN on the Saxo, 3.7 on the Sierra).
  Nine of the player's drives of 0.1.55 rerun with and without it, the front tyres' state fitted from the force over blocks
  held out: slip angle R2 0.01-0.04 lower in all seven with driven fronts (the fits' own spread 0.01-0.05), sliding
  the same but for the Saxo on the throttle in corners (AUC 0.94 to 0.92), the drive difference 0.02-0.12 higher, the
  037 as it was. On the throttle in corners the Saxo's straightening fell from 5.5 to 2.3 N m and it pulled into the turn 38 %
  of the time against 12, the Sierra 9 against 5; 3-30 Hz rose 25-50 %. The couple of the shafts' bent joints, not in it,
  gives back about 0.5 N m on the Saxo (an estimate from the struts' travel).
- No gyroscopic force from the front wheels' spin (user, 2026-12-28): the trial of it was removed. It tells the driver
  of the body's lean and one-sided bumps, nothing of the grip, and added 3-29 % to the force's rms.
- `--ffb-parts` names these trials in older replays' commands: read, and does nothing.
- No steering friction or column give in the force (user, 2026-12-28): a third trial, a torsion bar with friction and
  drag, was removed the day it landed. It tells the driver nothing, hides small detail, and a wheel base has friction of
  its own. A rack's real friction, 1.5 N m over 0.5 degrees of rim, buzzed at 7-10 Hz on a simulated wheel base, whose
  force comes some 10 ms late.
- No road texture on this car (user, 2026-12-27): the synthetic profile `--ffb-surface` added here is gone, since the
  wheels ride the ground's bumps and the steering read carries them unfiltered.
- `FFB_SCALE` 1.0, re-checked 2026-12-16 with the steering-line torque (headless autopilot, Fiesta Rally2 S 105, `--trace-speed`
  ffb column against NGP's `--steer-breakdown` `levers`, speed over 10 m/s, torque per g of lateral acceleration):
  at 0.2-0.5 g RSF 107 322 ours against 324 NGP's (0.99; all over 0.05 g 321 against 314), RSF 117 299 against 354
  (0.84; 319 against 331), gravel RSF 101 227 against 306 (0.74; 217 against 334: our loose tyre's own aligning
  moment and trail shrink, left as it is; the per-surface sensitivity is the knob). So the unit scale is unchanged:
  the torque now carries the car's own geometry, and the Fiesta's matches NGP's levers without a scale. The Golf
  (caster 1.5 deg guess, 7 mm) is about 0.4 of the old fixed 25 mm trail's force, by its own geometry; no NGP pack of
  it exists to compare per g.
- `WheelRead` gained `lateral_force` (N, leftward), `aligning_moment` (N·m, counter-clockwise about
  the ground normal) and `contact_forward_speed` (m/s), all 0 when airborne. `NgpCar` gives zeros
  because the signs of NGP's scratch values are not proved.
- Step rate: `--car-tests --ct-step` (pad tests at another step). At 1/720 s against 0.007 s (Fiesta
  Rally2, C2, Alpine; plain, noise 0), the car is stable. Rest metrics are equal. Acceleration times
  are within ±0.4 %, braking distances +0.35-0.86 % and the circle within ±0.9 % (β peak to −2.3 %).
  The circle's g rate is +3.7-4.5 %. In release, a step and a picture cost about 35 µs.
- Refused with `--physics physical`: recordings, `--frames-out`, headless saves, school and laps off the live drive,
  championships (headless), the measurement modes, `--tyre-tuning` and `--aero` (`--ffb-surface` is read and ignored; `--telemetry-udp` since 2026-12-18, the next bullet). The player's clutch help and automatic gears
  work in front of the car ("Live engine round"). Call for help and the fall rescue work ("Crashes and the outside
  assistance"). In the countdown, with no throttle, the car
  stands on foot brake and handbrake (`physical::start_hold`): without it, it rolled off RSF 504's start slope into the
  jump start (11 km/h, +10 s) while NGP's car stood; with throttle the control is the player's, so an early launch
  still takes the penalty. The body collides with the ground, the fixed scenery and the props ("Body contacts", "Props");
  fence cloth stays frozen and the car passes through it, as in the original.
- UDP telemetry (`--telemetry-udp`, 2026-12-18): NGP's 664-byte packet, units and sending rules (`notes/ngp.md`
  "UDP telemetry"), filled from our car (`live/physical_telemetry.rs`, one source per field in its header table): speed
  the driven wheels' rim speed, rpm, gear, pose, velocities and accelerations (the body's last step, `Car::body_acceleration`)
  in the car's axes, each strut's length, spring, damper, bar and whole force (`Car::struts`), disc and tyre temperatures
  in K. Neutral (0), as our car has no such quantity: foot and handbrake pressure, damper fade, disc
  wear, the tyre's sector in contact (the 8 sector words repeat our one tread's skin temperature and
  wear). The current gauge pressure in Pa (`Tyre::pressure`, `Car::tyre_pressures`) includes leaks and the
  [effect of carcass temperature](tyre-catalogue.md#starting-pressure). The engine's temperature is the oil's and both coolant fields the coolant's, from the engine heat model (`notes/physical-damage.md` phase 3; the dash's and the sound's water are the coolant's too). Strut force signs (positive resisting compression) are not
  checked against NGP's. Test: `live::tests::physical_telemetry_packets_carry_the_cars_own_state`.
- Test: `live::tests::the_physical_car_drives_live_in_place_of_ngp_s` (RSF 504 Fiesta: placement,
  settle, idle → first → throttle → left turn, HUD, yaw and force signs, the 100 kg prop thrown, the restart back at
  the start with no prop moved and the car still over 1 s).
- Live check (2026-12-12, lockstep captures against bare NGP, same scripted controls and autopilot; RSF 504 Fiesta
  Rally2, RSF 345 C2): ride height, pitch under braking (nose down), roll, wheels in the arches and steering, cockpit
  camera, HUD gear/rpm/speed, dust on gravel and the end of stage (504 by the autopilot: Finish 4:13.09, the result
  page) as NGP's. Fixed: the particles' pose fallback (our car sends no PTC1) read 1.02's roll scale at 7 ms, so every
  wheel "slipped" ~40-70 % of the speed (dust and marks on clean tarmac); a non-1.02 clock now reads radians over the
  samples' own time (`particles::payloads_from_poses`). Fixed since: the silent gearbox whine (SND1's drivetrain
  words were the parked car's, gain 0; now ours, "Picture" above), the dash's water (the parked car's 95°; now the
  placeholder), and a car braked to rest in gear: the driveline added the clutch's drive after the brakes' static
  hold, so the braked wheels turned a little each step and the engine ran with them (59 rpm, 0.54 km/h creep: the HUD's
  1 km/h). A braked wheel at rest now holds the drive too while the brake can, and the clutch sees it as fixed, so the
  engine stops (0 rpm, 0.005 km/h; `braked_wheels_at_rest_stall_an_engaged_engine_and_stay_at_rest`). Boost on the
  dash and in SND1 under `realistic` ("Live engine round"). Cost per step and frame: "Step and frame cost" below
  (this round's 153-170 µs against NGP's 420-617 are superseded).

## Force feedback against the reference (`ffb-compare`, 2026-12-18)

Reference (user, 2026-12-18): NGP + experimental physics with the tyre FFB (`--ffb-tyres 25`, `rbr_ffb::tyre_ffb`, each
car's own levers, wheel linearity 100 = a line, surface texture off), the user's felt-great setting (strength 1,
smoothing 0, rate 1000, per-car sensitivity: Fiesta 500 %, Golf 180/280 % tarmac/gravel). The physical car must not be
worse. Tool: `rbr-standalone --car-tests --boot --stage pad-tarmac|pad-gravel --ct-tests ffb` (`car_tests/ffb.rs`; ramp,
step, `sine-steer`, circle, brake and a standstill run per physics; `RERBR_FFB_ONLY=a,b` picks schedules), read by
`scripts/ffb-compare.py` (tables, plots, the stage-trace report). Cars: Fiesta Rally2 (pack, spec from `ngp-car`), Golf
(pack geometry, and "Golf ours" = `scripts/build-golf-car.sh` spec).

| stage | NGP | experimental | reference (exp + tyre FFB) | physical |
| --- | --- | --- | --- | --- |
| torque | sum of the steered wheels' torques, `filtered_torque` (rack ratio, 0.5-0.7 blend per step, about 1-2 ms) | same, brush tyre's force and Mz | `Levers`: pneumatic part + lateral force x the car's own caster lever, tyre part faded under 1 m/s | `Car::steering`: per wheel `steer_moment` x `steer_gain_at(rack)` x rack per turn, unfiltered; weight lever not faded |
| curve | `ffb_curve::curve(T, S)`, S = `ForceFeedbackSensitivity_NGP` x per-surface % | same | `rbr_input::ffb::shape` linearity 100: a line, `T x 156.7 / (S x %)`, capped at 1 | `curve(T, S)` in `Physical::wheel_force`; the wheel's linearity 100 (tyres bit) then makes the line |
| record | FFB1 force | same | FFB1 from `Live::wheel_force` | `Live::wheel_force` returns the car's; `--ffb-tyres` only switches (texture bit, linearity), the force is always the car's tyres' |
| wheel side | strength, dead zone, smoothing, per-surface % | same | same | same |

Same units (2 pi x N m at the rim, with the car's own lock): no scale mismatch; `FFB_SCALE` 1.0 stays (the level below is a separate presentation scale).

Measured (pad, 100 km/h ramp; torque before the curve, reference / physical):

| | Fiesta tarmac | Fiesta gravel | Golf (pack geometry) tarmac | Golf ours tarmac |
| --- | --- | --- | --- | --- |
| peak torque | 279 / 224 (0.80) | 223 / 130 (0.58; 156 before the pad fix) | 101 / 73 (0.72) | 101 / 45 (0.45) |
| end / peak | 0.55 / 0.60 | 0.77 / 0.75 | 0.31 / 0.31 | 0.31 / -0.33 |

Stage drives (RSF 504 and 345, autopilot, line force at the user's settings, physical / reference): force rms 0.223 /
0.227 (Fiesta 504), 0.145 / 0.171 (345); corner torque 126 / 132; 10-71 Hz rms 0.009 / 0.014 (504), 0.030 / 0.041 (345).
NGP's own curve at the Fiesta's S is saturated 90-95 % of a ramp (rms 0.70 on 504): the user's 500 % is what makes the
line usable, so the percentages are per car, not per physics.

Ways the physical force is worse than the reference, cause, proposal (proposals only; nothing is fitted to NGP):

1. Sign reversal and no force at the limit and at lock on Golf ours (torque -15 past 8.9 deg front slip; negative 72 %
   of the time above 0.3 g). Cause (`phys-ffb-centring`, checked term by term; no sign or size error in
   `Car::step`'s moment): the geometry of an inclined axis. A wheel turned by theta about a line with caster e and
   kingpin inclination s has its patch on a circle of radius `scrub + R tan s` about it, so the lateral force's lever is
   `R (tan e cos(theta) +- tan s sin(theta))`: the inclination turns into caster as the wheel steers, the outside wheel
   losing trail (zero at `atan(tan e / tan s)`: 6.9 deg of wheel angle for the Golf's 1.5 / 12.4 deg, 15.2 deg for the pack's
   3.4 deg with the same inclination), the inside one gaining it. The outside wheel carries 80 % of the front's lateral force (7.5 against 1.5
   kN at 1 g), the brush's Mz is nil past 8.6 deg of slip, the jacking is only 57 N m of moment at lock against -86 of the
   lateral force, so the sum reverses at 9-12 deg. The earlier "scrub x sin(steer)" was wrong: the longitudinal force's
   moment is about 1 N m (the lever `scrub + R tan s (1 - cos theta)`); the 65 mm lever is `R tan s`. The pack Golf
   (caster 3.4 deg) centres for the same reason (end/peak +0.31). Pinned by `car::tests::the_moments_about_the_inclined_axis_follow_the_steered_patch`
   (lateral, longitudinal and load levers against the closed forms, both wheels, both ways, caster 6 / kingpin 12 deg
   on the plain table). Scrub: the Golf's front is built from its hardpoints (ball joint 38 mm inboard of the hub), which give
   about +3 mm at the patch (`sources.md`'s +5 mm G); `axle_geometry[0].scrub_radius` 0.0145 is read only by the
   no-hardpoint fallback (the straight table). Scrub does not enter the lateral force's lever. Options (none taken:
   caster 1.5 deg is D, kingpin 12.4 deg G; ramp100 on the tarmac pad, physical torque, benchmark 101 peak,
   end/peak +0.31, never negative):

   | | peak | end / peak | share negative | first negative at |
   | --- | --- | --- | --- | --- |
   | caster 1.5 (the spec, D) | 45 | -0.33 | 72 % | 8.9 deg |
   | caster 3.0 (S: Group A cars' adjustable top mounts; strut slide axis and top mount moved together) | 54 | -0.06 | 54 % | 12.7 deg |
   | caster 5.0 (S) | 66 | +0.20 | 0 | |
   | kingpin 9 deg (the low end of G 9-15) | 46 | -0.27 | 72 % | 9.1 deg |

   Taken (2026-12-18, user's decision): the second front top mount, 4.0 deg (S, rule and evidence in the Golf's
   `sources.md` "Setup choices"), the default of all three setups, 1.5 deg road position as choice 0. ramp100 tarmac pad,
   physical torque: peak 45 -> 60 (benchmark 101), end/peak -0.33 -> +0.07 (benchmark +0.31), negative share 72 % -> 0;
   handling set (`--car-tests`, Golf, 64 metrics): every metric within 1.5 % except yaw gain +1.3 %; one metric
   (`circle dgdt` 0.101 -> 0.103, NGP 0.092) crosses its tolerance. Physical 0.1.6.
   Refuted 2026-12-27: the four published sets (TNO 205/60R15, Continental 225/50R18, the MF 6.1 and 5.2 examples; pure side
   slip, 3 and 5 kN) have 0.38-0.76 of their 1 deg trail at 4 deg, cross zero at 7-13 deg and go negative past it. Ours is 0
   from 10 deg; NGP's Golf keeps 20 mm at 8 and 6 mm at 12-16 deg on tarmac, more than any of them. The wheel going light in
   a slide is the tyre's: at 12 deg of front slip our Golf holds 0.34 of its peak torque, NGP's 0.62.
   (G) A small positive pneumatic trail kept past the brush's sliding point in `rerbr-tyre-model` brush `aligning`
   (the outside wheel needs about 25 mm at lock to hold its sum; Hsu 2009's road tyre has 23 mm at the peak; a cited
   figure for its value past the peak is still needed): a tyre-side change, not made here. The kingpin inclination
   alone does not fix it (9 deg: the same reversal 0.2 deg later).
2. 0.7-0.8x the reference's level with matched geometry. Not the tyre model: brush-ngp gives the same peak (Fiesta 229
   against 224) at 1.05 g against 1.125 g, 3.8 against 4.7 deg of front slip. Proposal: none in the FFB code
   (`FFB_SCALE` stays 1.0, matched per g on RSF 107); the per-car sensitivity (S) absorbs it.
3. Gravel: the peak at 3.1 deg of front slip against 7.1, 0.70x the torque. Cause: a harness bug, not the tyre. The pad's
   ground ray in `bench_stage_world` ran along the mesh edge at x = 0 and missed, so `PadPlane.soil` was 0 and the
   physical car ran the hard-ground brush (22.9 /rad) on gravel-class friction, never loose-v1. Fixed (the ray 0.3 m over
   when the first misses). Only the ffb test's start (0, -500) was on the edge: the closeness tests' own pad probe starts
   elsewhere and found the soil (`--ct-tests rest,accel,top,brake,coast,circle,roll,step,lift,brake-turn`, pad-gravel,
   catalogue tyre: every metric equal before and after, 25/64 pass both). With loose-v1 on 9 mm gravel (ramp100,
   tyre mu_y at 1.5 / 2.5 / 3.5 / 4.5 / 5.5 / 8.5 deg): 0.36 / 0.52 / 0.65 / 0.73 / 0.80 / 0.89 (before 0.55 / 0.78 / 0.90
   / 0.94 / 0.95 at 1-5 deg, flat after 4 deg); the torque peaks at 5.2 deg (the experimental brush 4.9, the reference's
   line 7.1 with its caster lever on top), 130 N m against 223 (0.58x; the tyre's Mz is 0.75-0.8x the brush's at the same
   slip, the rest is the steering geometry). The curve is inside the published gravel data (`notes/tyre-evidence.md` "Gravel
   on the pad against measurements"): no tyre change.
4. Force lags the steering 15-20 ms more on the catalogue tyre (sine 1 Hz: 28 ms against the benchmark's 10; `brush-ngp`
   7; NGP's own filtered torque 26; gravel 49 against 46 after the pad fix). Checked against published relaxation
   lengths (`notes/tyre-catalogue.md` "Slip stiffness and relaxation"): the catalogue's sigma 1.5 R (0.5 m at 4 kN) is
   inside Higuchi's 0.62 m at 4 kN and small slip (Pacejka Fig 7.8), and 0.5 m / 22 m/s is the 23 ms seen. The length's
   slip dependence is the secant's (Pacejka 7.30); the measured small-increment length follows the tangent (7.36, Higuchi
   Fig 7.7). Lab (`slip_stiffness.rs` `increment_relaxation`, 0.5 deg increments, 4 kN, 22 m/s, tarmac): ours 0.46 / 0.44
   / 0.40 / 0.31 / 0.26 m at 0.5 / 1 / 2 / 4 / 5 deg against Higuchi's 0.62 / 0.55 / 0.20 / 0.07 / 0.02 (his tyre
   saturates near 4-5 deg, ours near 8). Tried and not kept: the lag from each axis' tangent (floor 0.05, faded to the
   secant under 2 m/s): tarmac lag 28 -> 25 ms, gravel 49 -> 46, closeness tests (pad-tarmac 36/64, pad-gravel 25/64)
   unchanged, but the Golf's steady-circle test (`h1_steady_state_circle_and_understeer_gradient`) fell from a_y 0.26 g to
   0.21 g at the same steering, with the same steady tyre force (Cα identical): not explained, so not adopted.
   Re-measured 2026-12-27 (0.1.48, catalogue tyre, 720 Hz): against the torque NGP itself sends, ours lags 20 / 22 ms against
   23 / 20 (Golf / Fiesta, tarmac, 1 Hz), 53 / 51 against 45 / 51 on gravel, and at 2 Hz 4-8 ms more. Only NGP's torque rebuilt
   from the tyres (`--ffb-tyres`) is earlier, by 3-13 ms at 1 Hz and 14-20 at 2 Hz.
5. Above 10 Hz: about 0.7x the reference on stage, 0.03-0.1x in pad sines. Cause: road detail reaches the force only
   through the loads. A road roughness in
   the ground was tried in 0.1.7 and removed in 0.1.8 (felt artificial; "Force feedback detail"). NGP has it from its
   materials' bumps, and ours since 0.1.48 ("The ground's bumps" there): the column torque at 10-30 Hz was then 0.67 / 0.82 of
   NGP's own on RSF 504 and 0.65 / 0.61 on 345 (Fiesta Rally2 / Golf), 1.3-3.1x the one rebuilt from NGP's tyres.
6. Big steps and circles on Golf ours (step40 rms 0.02-0.11 against 0.41; circle 0.12 against 0.52): the cause of 1.

Richer than the reference: weight centring at standstill (0.11-0.23 of the force at full lock; the reference has none,
and NGP's own torque latches and creeps there), the torque about each wheel's own steering line (scrub pulls under
braking, jacking), unfiltered torque. Unverified: no wheel hardware; the physical stage traces are at 7 ms (to 71 Hz);
the physical Golf ours 10 km/h `slow05` never ran; "Golf ours" is our spec with a guessed caster; the reference's
stage force uses the `--steer-breakdown` levers column.

Level (`phys-ffb-level`, 2026-12-19, the user's decision: a presentation scale, one for every car, not physics):
`FFB_LEVEL` 1.15 (S) on the tyres' column torque in `Physical::wheel_torque`, on top of `FFB_SCALE` 1.0 and the car's
sensitivity; NGP, experimental and the texture untouched; no motion changes. Measured at the user's settings (line force
at each car's percentage, Fiesta 500 / 500, Porsche SC RS GrpB 280 / 175, Golf 280 / 180 gravel / tarmac; physical at
S 1.0 / 1.15 / 1.25 / 1.4 against the reference, the same drives; the torque is linear to the line, so one run gives
every S). RSF 504 (tarmac) force rms, Fiesta 0.221 / 0.254 / 0.276 / 0.309 against 0.229, Porsche 0.228 / 0.262 / 0.284 /
0.317 against 0.243, Golf 0.154 / 0.177 / 0.192 / 0.215 against 0.206; corner force Fiesta 0.381 / 0.438 / 0.476 / 0.533
against 0.401, Porsche 0.391 / 0.449 / 0.488 / 0.546 against 0.403, Golf 0.268 / 0.308 / 0.335 / 0.375 against 0.375.
RSF 345 (gravel) rms Fiesta 0.144 / 0.164 / 0.177 / 0.197 against 0.173, Porsche 0.103 / 0.117 / 0.127 / 0.141 against
0.105, Golf 0.087 / 0.099 / 0.107 / 0.118 against 0.090. Pad ramp100 peak torque (N m), Fiesta tarmac 224 / 257 / 280 /
313 against 279, Porsche 58 / 66 / 72 / 81 against 69, Golf 60 / 69 / 74 / 83 against 101; gravel Fiesta 156 / 180 / 195 /
219 against 223, Porsche 42 / 49 / 53 / 59 against 50, Golf 49 / 56 / 61 / 69 against 68. The stage drives alone want
about 1.08 (force 0.93x at S 1), the pad peaks about 1.25 (0.80x), the Golf's tarmac pad 1.7 (its own geometry,
0.59x, left to its sensitivity); 1.15 splits the first two (stage +8 to +11 % on the Fiesta and Porsche tarmac, 5 %
under to 11 % over on gravel; pad peak 0.92x of the reference on tarmac, 0.81x on the Fiesta's gravel). Saturation:
the share of |force| above 0.95 is 0.000-0.002 on every stage (the reference 0.000-0.001) and 0.00 on every ramp at
1.15 (0.02 at 1.4 on the Porsche's tarmac pad), so the saturation is not what limits S. A bigger S would move the
stage force over the reference on the Fiesta and Porsche tarmac (+30 to +35 % at 1.4) for the pad's peaks. The residual
gaps are per car (the Golf's tarmac 0.59x, the Fiesta's gravel 0.70x: the sensitivity percentage, or the tyre's
gravel stiffness above).

Golf clarity (`phys-golf-ffb`, 2026-12-19): the user finds our Golf "less clear in the tyres" than the reference (RSF Golf pack,
experimental + `--ffb-tyres`). Measured, nothing changed. Method: `--ct-tests ffb --ct-spec` (pad ramp100, sine1, step15, tarmac and
gravel; torque x `FFB_LEVEL` 1.15), the autopilot on RSF 504 and 345 at 720 Hz with `RERBR_TRACE_WHEELS=1` (physical, `--car-spec`
rerbr-cars' `cars/vw-golf-ii-gti-16v-gra/car.json` with sensitivity 115 as the installed car has it) against the reference's `--steer-breakdown`
`levers`, force at the user's percentages (ours 280 / 140, the pack 280 / 180), and the new `scripts/ffb-compare.py DIR --stage
--clarity REF` (0.3-10 Hz above 8 m/s: R2 of the column torque on the front axle's lateral force Fy, on Fy / Fz, parts' shares of the
torque's variance, longitudinal part by band). Variants are copies of the car file with `top_mounts[1]` x moved (tan caster x 0.5 m
from the ball joint at 2.4777: caster 4.5 = 2.43835, 6.0 = 2.42515) and one temporary local edit, reverted: the steering moment's
contact point moved from the sphere's (`centre - n R`) to the thin disc's lowest point (in the wheel plane), `RERBR_PATCH_SHIFT` 0
(disc) or 0.3 of the sphere's offset. Handling set: `--car-tests --boot --stage pad-tarmac --ct-pairing plain|experimental --ct-world
flat --ct-noise 0 --ct-cars Golf_II --ct-spec`, 64 metrics.

| | reference | physical 4.0 | caster 4.5 | caster 6.0 (outside the rule) | contact patch as the disc (4.0) |
| --- | --- | --- | --- | --- | --- |
| tarmac pad ramp100 peak torque, N m | 101 | 69 | 72 | 83 | |
| end / peak | 0.31 | 0.07 | 0.13 | 0.29 | |
| torque at the front lateral peak / peak | 0.72 | 0.51 | 0.55 | 0.63 | |
| front slip at the torque peak, deg | 4.19 | 3.80 | 3.86 | 4.02 | |
| sine 1 Hz lag behind the steering, ms | 5.6 | 16.7 | 16.7 | 16.7 | |
| RSF 504 force rms / corner force (line) | 0.217 / 0.379 | 0.234 / 0.402 | 0.243 / 0.419 | 0.273 / 0.471 | 0.237 / 0.407 |
| 504 R2 on Fy / on Fy/Fz | 0.93 / 0.83 | 0.88 / 0.69 | 0.89 / 0.70 | 0.90 / 0.73 | 0.85 / 0.66 |
| 504 longitudinal part's share, all / in corners on throttle | | 0.09 / 0.17 | 0.09 / 0.15 | 0.07 / 0.11 | 0.11 / 0.24 |
| gravel pad peak torque, N m | 68 | 45 | 48 | 56 | |
| end / peak, torque at the lateral peak / peak | 0.35, 0.53 | 0.57, 0.63 | 0.62, 0.65 | 0.75, 0.73 | |
| sine 1 Hz lag, ms | 48.6 | 52.8 | 52.8 | 51.4 | |
| RSF 345 force rms / corner force (line) | 0.087 / 0.197 | 0.100 / 0.194 | 0.104 / 0.203 | 0.111 / 0.227 | 0.072 / 0.168 |
| 345 R2 on Fy / on Fy/Fz | 0.89 / 0.88 | 0.35 / 0.33 | 0.36 / 0.33 | 0.43 / 0.40 | 0.90 / 0.82 |
| 345 longitudinal part's share, all / in corners on throttle | | 0.65 / 0.84 | 0.63 / 0.82 | 0.56 / 0.78 | 0.09 / 0.00 |
| handling set, pass plain / experimental (of 64), metrics moved > 1 % | | 27 / 34 | 27 / 34, 2 / 1 (pitch roll, to 5e-6) | 27 / 33, 11 / 10 (1-3 %), one flips | no effect (moment only) |

Findings:
1. Level is not the gap on stage: at the user's 140 / 280 the Golf's line force is 0.234 / 0.100 rms against the reference's 0.217 /
   0.087 (corner force 0.402 / 0.194 against 0.379 / 0.197). The pad peak (69 against 101) and the grip cue are: the torque at the
   front lateral peak is 0.51 of its peak against 0.72, end / peak 0.07 against 0.31 (the inclined axis' trail loss above). The
   torque peaks at 3.8 deg of front slip against 4.2: the same place.
2. Gravel clarity (the gap that matters): only 0.35 of the Golf's 0.3-10 Hz column torque follows the front lateral force against
   the reference's 0.89, 65 % of its variance (84 % in corners on the throttle) is the longitudinal part, 9 N m rms at 2-10 Hz, and
   95 % of that is the driven wheels' drive / brake force times the patch's sideways shift when the ground's normal tilts (regression
   of the part on Fx and Fx x tilt of the stage mesh's triangle normal across the car, R2 0.12 -> 0.95; the tilt's rms is 3.5 deg on the
   left wheel at RSF 345 and 2.8 deg on 504). Cause: the steering moment takes the patch at `centre - n R`, a sphere, so every
   triangle's tilt moves it R sin(tilt) (18 mm at 3.5 deg) against the +3 mm scrub; a real tyre's patch moves about its section's half
   height (about 0.1 m, an estimate) times the tilt, a thin disc's none. Not the front drive: the Fiesta (4WD, same fronts driven)
   shows it as much (R2 0.55 against 0.91, longitudinal 48 %). With the disc: Golf 0.35 -> 0.90 (reference 0.89), Fiesta 0.55 -> 0.89
   (0.91), longitudinal 65 % -> 9 % and 48 % -> 13 %; with 0.3 of the sphere's offset Golf 0.76. The edit changes the steering moment only
   (`steer_moment` feeds nothing but `Car::steering`): no handling effect, the line force on gravel falls to 0.072 (Golf; the
   reference's 0.087) and 0.127 (Fiesta, 0.153 against 0.144 now). On tarmac it is no gain (R2 0.88 -> 0.85): the longitudinal part
   there is a clean function of the driven wheels' Fx (R2 0.97 on their difference and sum with the disc).
3. Front drive on tarmac: the longitudinal part is 9 % of the variance of the Golf's force (17 % in corners on the throttle, 14 %
   in corners off it: it follows the driven wheels' Fx, not the pedal) against the Fiesta's 5 % (3 %); its rms is 3 N m of 9.8 in
   corners on the throttle, about three quarters of its variance below 2 Hz. The model has the patch force about the true inclined steering line, the
   brake reaction (the caliper is on the knuckle, free-body consistent) and the load's jacking lever; it has no drive shaft: the
   driven wheel's shaft torque has a component about the steering axis, so the real lever of a drive force is scrub + R tan KPI (about
   69 mm for the Golf) against our 3 mm, and the shaft joints' angles (torque steer) are absent. An estimate (column / knuckle moment
   0.27, fitted from the lateral part, and the driven wheels' Fx difference 670 N rms 0.3-10 Hz in corners on the throttle against the
   Fiesta's 235): the missing term is of the order of the whole force in corners (about 12 N m rms against 9.8). The lever is
   checked against a jointed car (`notes/physical-car-validation.md`, "Against free bodies on joints"), the size is not. So the
   real FWD car is muddier on the throttle than ours; our tarmac share is not the cause of the user's impression.
4. Caster 4.5 (the rule's top): pad peak +5 % (69 -> 72), end / peak 0.07 -> 0.13, torque at the lateral peak 0.51 -> 0.55, stage
   force +4 %, R2 0.88 -> 0.89, and no handling cost (no pass flips; pitch-roll noise only). 6.0 deg (VW Motorsport's Golf IV kit car,
   weak; outside the rule) is what the reference's end / peak takes (0.29), peak 83: 10-11 handling metrics move 1-3 % and the
   experimental pairing's understeer gradient leaves its tolerance (0.169 -> 0.167 against NGP 0.186, 0.0186).
5. Lag: 16.7 against 5.6 ms on the tarmac sine, 53 against 49 ms on gravel: the tyre's relaxation (above, 4); no setup moves it.
   Detail above 10 Hz: unchanged ("Force feedback detail").

Proposals (not taken; the user decides): (1) the steering moment's contact point at the tyre's footprint, the disc as the start
(no constant) or the section's half height times the tilt (G): the one change that makes the gravel force the tyres' (R2 0.35 ->
0.90), with a lower gravel percentage (about 235 for the reference's level); (2) caster 4.5 (S, in the rule, free in handling) for a
slightly clearer limit; (3) leave 6.0 and the lag. Unverified: the section half height; the shaft term's size; the reference's R2 is
high by construction (its torque has only the lateral state's terms); one stage and 100000 steps per surface, one run each.

Landed (`phys-golf-ffb`, 2026-12-19, the parent's decision): the steering moment's levers are taken at the thin disc's lowest point
(`car::steer_patch`: the centre less the loaded radius along the ground normal projected into the wheel plane; the sphere's point
where the projection degenerates), for `steer_moment` and `steer_parts` only. The body's contact (`contact`, `arm`, `v_contact`, the
rim read, every force on the body) keeps the sphere's point: the car moves as before, no physical version bump. Proof: the 40
non-torque columns of the autopilot trace (pose x y z, speeds, pedals, g, each front wheel's load, forces, slip, aligning moment,
travel, ground height and normal; everything but `ffb align lateral longitudinal load`), 100000 steps at 720 Hz, hash-identical
before and after on Golf RSF 504, 345 and 615 (72624 steps, stuck), Fiesta Rally2 and Porsche 911 SC RS on 504 and 345. Pinned by
`car::tests::a_drive_force_has_the_scrub_lever_on_a_cross_slope` (a drive force on a straight wheel on a 2 / 5 / -5 deg cross
slope has the flat ground's scrub lever; the sphere's differs). Rule: the moment's levers use where the tyre stands in its own
plane, not where the ground's triangle puts a sphere. Open: the body's force application point still uses the sphere's (the
patch moves R sin(tilt) sideways with the triangle, so a drive or brake force also yaws the body with the mesh's tilt; a handling
change, not done).

Measured after, user's percentages (Golf ours 280 / 140 / 280 on gravel RSF 345 / tarmac 504 / snow 615, the pack's 280 / 180 / 280;
Fiesta 500, Porsche 280 gravel and 175 tarmac). R2 of the 0.3-10 Hz column torque on the front axle's Fy, before -> after
(reference): Golf gravel 0.35 -> 0.90 (0.89), tarmac 0.88 -> 0.85 (0.93), snow 0.23 -> 0.50 (0.42); Fiesta gravel 0.55 -> 0.89 (0.91),
tarmac 0.96 -> 0.95 (0.98); Porsche (rear drive) gravel 0.58 -> 0.92 (0.89), tarmac 0.97 -> 0.97 (0.97). Longitudinal part's share of the
force's variance, gravel: Golf 0.65 -> 0.09, Fiesta 0.48 -> 0.13, Porsche 0.40 -> 0.02; snow Golf 0.62 -> 0.06. Column torque rms /
mean |.| in corners / 99.9 % peak, N m, after (reference): Golf 504 24.3 / 41.8 / 81.8 (28.7 / 50.1 / 89.4), 345 14.7 / 34.4 / 60.3
(17.9 / 40.5 / 73.3), 615 24.7 / 34.5 / 180.6 (24.8 / 37.1 / 186.3); Fiesta 504 90.0 / 150 / 283 (79.1 / 134 / 246), 345 46.7 / 96 / 193
(56.0 / 110 / 212); Porsche 504 22.1 / 37.6 / 76.8 (20.4 / 34.0 / 63.9), 345 13.0 / 24.5 / 53.2 (13.8 / 23.4 / 52.2). Before: Golf 345
21.7 / 40.5 / 208, 615 35.3 / 41.9 / 226; Fiesta 345 53.4 / 104.5 / 377; Porsche 345 16.5 / 26.2 / 123 (the mesh's steps were the peaks). The pad
(flat ground, ramp100 at 1.15, before -> after, reference): Golf tarmac peak 69 -> 70 (101), end / peak +0.07 -> -0.03 (0.30), torque at
the lateral peak 0.51 -> 0.52 (0.72), the torque goes negative (-3 N m, 32 % of the ramp's g > 0.3 samples) past 16 deg of front slip,
which it did not; gravel 45 -> 48 (68), end / peak 0.57 -> 0.47 (0.35); Fiesta tarmac 257 -> 262 (279), end / peak 0.60 -> 0.55 (0.55), gravel
149 -> 154 (224), 0.75 -> 0.68 (0.77); Porsche tarmac 66 -> 67 (69), 0.44 -> 0.42 (0.39), gravel 41 -> 42 (49), 0.77 -> 0.80 (0.87). Sine 1 Hz lag
behind the steering, ms, after (reference): Golf 18.1 (5.6) tarmac, 56.9 (48.6) gravel; Fiesta 29.2 (9.7), 51.4 (45.8); Porsche 62.5 (50.0), 58.3 (70.8);
the moment's composition changes by 1-4 ms, the tyre's relaxation is the lag. The disc costs the Golf the end / peak the caster had
bought on the pad (presumably the patch point's part in the load's jacking lever and the drive force's lever with the camber of roll and steer; not isolated): with 0.3
of the sphere's offset (a section half height of 0.1 m over R 0.3, an estimate, G; temporary env edit, reverted) the pad's end / peak is 0.00, the Golf's
gravel R2 0.76 (share 0.23), Fiesta gravel 0.84, tarmac unchanged within 0.01. Caster 4.0 stays (the user picks; 4.5 and 6.0 above).

FFB_LEVEL (1.15, `physical/ffb.rs`) against the reference after the fix, physical / reference torque at the same S (rms, corners, peak): Golf
504 0.85 / 0.83 / 0.91, 345 0.82 / 0.85 / 0.82, snow 1.00 / 0.93 / 0.97; Fiesta 504 1.14 / 1.12 / 1.15, 345 0.83 / 0.87 / 0.91; Porsche 504 1.09 / 1.11 /
1.20, 345 0.94 / 1.05 / 1.02. The level that matches (1.15 x reference / physical, rms): Golf 1.36 / 1.40 / 1.15, Fiesta 1.01 / 1.38, Porsche 1.06 / 1.22
(tarmac / gravel; Golf tarmac / gravel / snow); before the fix gravel read 1.21 (Golf), 0.95 (Fiesta), 1.20 (Porsche) with the mesh's steps in it. The
pad peaks want 1.2-1.7 (Golf 1.66 tarmac, 1.63 gravel; Fiesta 1.22, 1.67; Porsche 1.18, 1.34). Proposal: no change at 1.15: the spread between
car and surface (0.82-1.14 of the reference at 1.15) is wider than the fix's shift, and any one number moves tarmac and gravel opposite ways
(1.2 puts the Golf's gravel at 0.86 and the Fiesta's tarmac at 1.19); the gravel's 0.82-0.94 is the per-car percentage's (Golf 280 -> about 230).
Unverified: the pad's drive-force and jacking terms against a real tyre's patch shift; one run per car and surface.

Loaded linkage (2026-12-20, `validation_steer_torque.rs` and `--ct-tests ffb`). The Golf, Fiesta Rally2 and
911 SC RS on both pads (ramp100, step15, sine1) kept identical motion and tyre columns over 276541 samples.
The Golf tarmac ramp still reverses at 15.5° of front slip (previously 15.3°), end/peak −0.045 (previously −0.059).
The other five ramps held their sign. The force level stays at 1.15.

## Force feedback detail (`phys-ffb-detail`, 2026-12-19)

User: the force is "a bit too uncommunicative"; the road's detail is what tells the grip. Method: stage drives at the live
step (`RERBR_DRIVE_HZ=720`, `RERBR_TRACE_WHEELS=1` add the front wheels' load, forces, slip, aligning moment, ground
height and normal, and the column torque's parts `align lateral longitudinal load` (since 0.1.41 also `struck`, a rock's or kerb's push) to the physical autopilot trace;
`--steer-breakdown` and `--trace-wheels` on the experimental run), RSF 504 and 345, Fiesta Rally2, Porsche 911 SC RS GrpB,
Golf II, 100000 steps (139 s); Welch bands at 720 Hz above 8 m/s. The reference is `levers` (pneumatic part plus lateral
force times the caster lever); ours `align + lateral`, and the whole column torque `ffb`.

Where the reference's detail comes from (Fiesta, RSF 504, torque N m rms 0.3-2 / 2-10 / 10-30 / 30-70 Hz): `levers`
22.3 / 12.2 / 4.5 / 2.0, of which the pneumatic part 8.7 / 5.6 / 2.8 / 1.4. Its parts follow the **wheel load**: the two
fronts' fz 395 / 351 / 278 / 209 N each, the pneumatic trail 2 mm of 21 at 10-70 Hz (trail x the big mean lateral force
gives the torque), slip angle 0.05 deg. At 10-70 Hz a regression of the torque on fz, Fy and slip explains 2-12 % of it
in the reference (its aligning and trail respond to the load's fluctuation through the tyre's own state) and 41-98 % in
ours (all through Fy). Ours had fz 130 / 25 N each at 10-30 / 30-70 Hz, 0.13-0.6x of the reference's, and the torque
followed (a+l 0.2-0.5x): our ground under the wheel is the stage mesh's triangle plane, whose height holds 0.33 mm rms at
10-30 Hz and 0.06 mm at 30-70 Hz on RSF 504 (tyre vertical stiffness times that is the load, 80 and 15 N); the mesh's
median edge is 2.5 m, and NGP's 30-150 Hz is its contact buzz (`ngp.md`), the load noise we do not have. Not the cause:
the hubs' vertical dynamics (ours carry what the ground has), the tyre's vertical damping, the relaxation (force follows
fz, R2 0.98 at 2-10 Hz), the step (720 Hz in both).

The grip cue is already there and equal: on the pad ramp (100 km/h, catalogue tyre) the torque peaks at 4.4 deg of front
slip in both (Fiesta, Golf; Porsche 4.4 against 4.1), the lateral force at 7-8 deg, and the torque at the lateral peak is
0.78 / 0.66 / 0.68 of its peak (Fiesta / Golf / Porsche) against the reference's 0.81 / 0.71 / 0.81. No change.

Tried in 0.1.7 and removed in 0.1.8 (the user finds the added bumpiness artificial): an ISO 8608 roughness under the mesh
(`Car::set_road_roughness`, a plane-wave field by surface class added to each wheel's ground hit, the `--ffb-surface`
synthetic skipped for the car). Measured then: the fronts' fz at 10-30 / 30-70 Hz went from 0.13-0.6x to 0.7-1.0x /
0.5-3.3x of the reference's, the column torque above 10 Hz 0.4-0.7x to 0.6-7x (gravel too strong at 30-70 Hz, the scrub
from the driven wheel's fx), the line force at 10-71 Hz from 0.5x to about the reference's, no pace change. The car moves
as at 0.1.6 again. Tools kept: `RERBR_DRIVE_HZ`, `RERBR_TRACE_WHEELS` (research env of `drive_physical`),
`Car::steer_parts`, `Car::ground_reads`.

The ground's bumps (0.1.52, `rbr_world::bumps`): 14 plane waves over the stage, 2 m to 0.12 m long, their height's power
falling as n^-1.46 on loose ground (World Bank TP45, twelve gravel sections under 2 m) and n^-2 on tarmac and snow (ISO
8608). Each material's height is NGP's `BumpAmplitude`, times 0.6 on loose ground: by TP45's law NGP's gravels are IRI 6 to
21 m/km under 2 m, where a graded road has 4 to 6, a used one 8 and a rough one 12 to 16; they are now 4 to 13. The tyre
takes the mean height and slope over a patch 0.14 m by its width (`WorldQuery::bump` with a `Patch`), and the plane under
it leans by the slope, so a bump pushes the wheel back on its way up and forward on its way down (`ground_reads` and the
body's contacts stay the mesh's). Against NGP's one sine each (0.1.48-0.1.49), Fiesta Rally2, autopilot, 720 Hz, the first
90 s, N rms of the front left's load and N m rms of the column torque:

| RSF stage, mean speed | load 10-30 Hz | load 30-70 Hz | torque 10-30 Hz | torque 30-70 Hz |
| --- | --- | --- | --- | --- |
| 345 gravel, 53 km/h | 545 -> 226 | 36 -> 93 | 7.6 -> 3.9 | 1.7 -> 2.4 |
| 345 gravel, 72 km/h | 643 -> 317 | 165 -> 134 | 14.3 -> 9.3 | 5.1 -> 5.6 |
| 524 gravel, 52 km/h | 545 -> 260 | 373 -> 109 | 7.4 -> 3.2 | 4.3 -> 2.1 |
| 504 tarmac, 92 km/h | 265 -> 256 | 239 -> 121 | 6.3 -> 5.9 | 4.6 -> 3.3 |
| 615 snow, 93 km/h | 407 -> 408 | 148 -> 147 | 6.3 -> 6.3 | 2.4 -> 2.5 |

On 524 at 50 km/h 37 % of the load's noise was in one third of an octave at 31 Hz, NGP's wave; now the strongest third holds
28 %, at 11 Hz, the wheel's own hop. Distance covered in the time is the same within 0.1 %. The field costs 0.42 us a wheel.
Why not 0.1.7's field again: it was ISO 512e-6 to 1024e-6 on gravel, IRI 13 to 18, and in a two-mass corner at 50 km/h gives
735-1040 N of load noise, as NGP's deep gravel does (1029); a used road gives 420. Unverified: the feel.

NGP's bumps as our wheels rode them in 0.1.48 and 0.1.49: a sine of the stage's x and one of its y per material, fine
deeper gravel 4.2 mm at 0.8 m, coarse 5 mm at 0.4 m, tarmac 0.5-1 mm at 0.35-0.75 m, read at one point with no slope.
The front left's load on Playground's smooth course, autopilot, 720 Hz, rms N in the band the bumps' length falls in:

| | 36 km/h, 10-30 Hz | 89 km/h, 30-70 Hz |
| --- | --- | --- |
| NGP's Golf, gravel / tarmac / snow set | 416 / 466 / 588 | 345 / 412 / 660 |
| ours without them | 1 / 2 / 1 | 0 / 0 / 0 |
| ours with them | 218 / 291 / 218 | 212 / 277 / 210 |

Why ours is lower (2026-12-27, the load on the 0.8 m wave from 7 to 27 Hz, the smooth course's 1.5 mm fine gravel): part is
the car, our published Golf against NGP's. On NGP's own Golf ours carries 0.66-0.89 of NGP's load on the gravel set,
0.79-1.08 on tarmac's. The rest is the tyre's vertical rate, fitted with one corner on a wave (the fit reads our Golf's
stated 190 N/mm as 190): NGP's 290 / 330 N/mm on gravel / tarmac, ours 220 / 310 on the same car. Measured road tyres are
190-260 (`vehicle-dynamics-evidence.md` "Tyre vertical stiffness"), so ours stays. All of NGP's load noise at a steady
speed there is the bumps'; its tyre adds none. On stages the same cars' front load at 10-30 Hz is 0.93 / 0.96 of NGP's on
RSF 504 and 0.71 / 0.84 on 345 (Fiesta Rally2 / Golf), at 30-71 Hz 0.95 / 1.10 and 0.56 / 0.41. The four courses finish in the same number of steps
within 4, a wheel leaves the ground at speed on 647 of the verification course's steps against 491.

## Step and frame cost (`phys-step-cost`, 2026-12-18)

Method: release `rbr-standalone --live --boot --rsf-stage S --rsf-car Ford_Fiesta_Rally2_ngp7 --physics physical|ngp
--frames - --pilot autopilot`, fed an RTF1 stream of 30000 one-period frames (magic `RTF1`, then per frame 32 zero
payload bytes, `u32` 1 and 12 zero bytes), so each run is the live loop's frame (step + picture + the answer's bytes)
on the stage's first 28114 steps (1886 countdown frames included), the Golf as `--car-spec` (filled by `ngp-car fill`)
with the Fiesta's model. Wall time per part from `Instant` laps in `Car::step`, `Physical::step`, `Contacts::step`
and `find_held` (temporary, removed), the lowest of three runs, one at a time through `scripts/heavy.sh`; the machine's
load average (32 cores) at the runs was 6-22 (the first run of a series 15-22, the rest 6-14: a loaded run reads
10-40 % high, the lowest is kept). The autopilot's own cost (about 75 µs a frame) is left out; a profile of the whole
run came from `samply record --save-only --unstable-presymbolicate` (a script folds the stacks by symbol).

µs per car step (frame: per frame, 28114 steps over 30000 frames):

| | 504 Fiesta | 504 Fiesta | 345 Fiesta | 345 Fiesta | 504 Golf | 504 Golf | 345 Golf | 345 Golf |
|---|---|---|---|---|---|---|---|---|
| | before | after | before | after | before | after | before | after |
| `Car::step` | 61.7 | 60.5 | 42.8 | 41.9 | 53.5 | 50.3 | 40.6 | 39.4 |
| of it the wheels' 4 ground rays | 53.8 | 52.8 | 35.6 | 34.5 | 49.1 | 46.5 | 37.1 | 36.5 |
| contacts (`Contacts::step`) | 130.6 | 70.4 | 52.3 | 25.7 | 220.7 | 128.2 | 57.3 | 27.5 |
| of it `ground_triangles` | 43.4 | 43.3 | 10.8 | 10.6 | 46.0 | 44.4 | 12.4 | 12.2 |
| of it `find_held` | 94.4 | 29.5 | 41.7 | 15.1 | 139.9 | 42.2 | 46.9 | 15.9 |
| of it `Props::step` | 1.8 | 1.7 | 0.2 | 0.2 | 48.5 | 46.6 | 0.2 | 0.2 |
| walls and drive-line progress | 6.2 | 5.7 | 0.7 | 0.7 | 7.0 | 6.4 | 0.8 | 0.8 |
| frame, ours | 396 | 148 | 254 | 84 | 485 | 193 | 262 | 84 |
| frame, NGP's car (Fiesta) | 528 | | 382 | | | | | |

The rest of `Car::step` is small (504 Fiesta, µs): the tyres 3.2 and the surface reads 1.0, the driveline 5.3 with the
engine model and heat (the Golf's 1.6), the hubs' travel 1.8, the probes 0.5, aero 0.35, discs and heat 0.1, the
body's integration 0.07; the damage, the aids and the starter 0.5 together. Findings:
- The ground (`ground_triangles` 43 µs on RSF 504, 11 on RSF 345: 8-9 leaves and about 78 faces read a step on 504,
  0.5 µs a face through the view's layered word reads) and the four wheel rays (13 µs a ray on 504) are now over half
  of the car's step and contacts. Both are the collision walk in `rbr-physics`; left for after `phys-ground-steps`
  merges. A cache of the faces of a larger box does not give the same faces: the leaf walk tests oriented boxes on the
  world axes, so a face of a leaf the smaller box's walk skips can still meet the box (tried: 1 face in 46 differs); an
  exact cache needs the walk's tree path per leaf.
- `find_held`'s samples against the faces (307 points x the faces, each a dot product) were 90 of its 94 µs: a face's
  bounds grown by the shallow reach and the float margin (`reaches`, `scan`) skip the faces a point or its last place
  cannot reach, 94 → 30 µs; same contacts (the plain scan against it over random faces and points is a test).
- The frame was 60 % picture: `Picture::of` read the parked NGP car's body words (`frame_bytes`, 37 % of the whole
  run, `Blocks::slice` and `CellLinks::image_words`) to lay our car's body over them. `Picture::parked` leaves them
  out (`physical_picture`): 148 µs a frame on 504, 84 on 345, the answers' bytes equal.
- `Props::step` is 47 µs a step in the Golf's start only (its nose against the start line's prop); `manifold` and the
  hull samples cost as in "Props".

Checks: the physical autopilot trace (`--steps 20000 --trace-speed F --trace-wheels`, Fiesta Rally2, RSF 504 and 345)
and its playback byte-identical before and after; the lockstep answers of all four runs (30000 frames, Fiesta and
Golf, both stages) equal in md5.

## Live engine round (`physics/car-live-engine`)

Report: "slow engine" in the live drive (Fiesta Rally2 on RSF 504, C2 on RSF 345). Measured live, NGP's car and ours
through the viewer's payload (`live::tests::launch`, ignored `live_launch_measurements`; `RERBR_LAUNCH_TRACE=DIR`
writes the per-step CSVs). Both get the same `CarControl` from the game's filter and handler, so the input path is
not the difference: the pedals, deadzones and filters are `Game`'s for both. Findings:
- The engine's response is not slow: idle to 90 % of the limit 0.20 s (Fiesta) and 0.50 s (C2) against NGP's 0.20 and
  0.51 s; a lift to 1.2 x idle 1.50 s and 3.36 s against 1.44 and 3.30 s. The response does not depend on the step
  (1/720 s against 7 ms, within 1 %: `tests/engine_response.rs`).
- A manual launch with the clutch dumped at the go is as quick as NGP's with its clutch help (Fiesta 0-60/0-100
  2.46/5.09 s against 2.38/5.00; in gear 60-100 2.63 against 2.62). Our upshifts take 0.03-0.04 s without drive (Fiesta),
  NGP's 0.06 s. Top speed per gear and the straight-line closeness are the straight-line round's, unchanged.
- Fault 1: the launcher masked the player's automatic gears off for the physical car, and the car had no aid. With
  auto gears on and no gear key the car stayed in neutral at 0 km/h (no 0-60 in 12 s), where NGP's auto gears reach
  100 km/h in 4.85 s (Fiesta) and 8.89 s (C2). A manual player who stays in first stops at the limiter (Fiesta 60-65 km/h).
- Fault 2: first gear put in during the countdown (`start_hold` brakes the wheels with the clutch up) stalled the
  engine to 0 rpm before the go (Fiesta 11 rpm, C2 4 rpm at the go). The curve model gives a dead engine its full curve
  torque once the wheels turn it, so the car pulled away on a dead engine and the tacho and sound climbed from 0 to
  idle in 0.5 s (Fiesta) and 1.0 s (C2): the "slow engine". NGP's clutch help stops this by opening at idle.
Fixes, each with its tests:
- The stall is a rule of the driveline (`DriveState::running`, `defaults::STALL_SPEED_FRACTION` 0.4 of idle, guess):
  the clutch dragging the engine under it kills it; a dead engine passes no drive and no idle hold (only its own
  braking), under any throttle; it starts again on the ignition or by a push start ("Crashes and the outside
  assistance"). Before, the `curve` model's idle valve lifted a dead engine on a shut
  throttle (a side effect) and a crawling car dragged it up on an open one (no change to `rbr-engine`).
  `tests/stall.rs`. Since 0.1.47 the wheels also turn a dead engine backwards (its speed was held at 0, so the clutch
  slipped at full capacity against it: clutch up, 30 km/h backwards in second the Golf braked at 0.6 g on nearly locked
  wheels, now 0.07 g as forwards), and at rest it holds the car: with the brakes
  eased off in first the Golf stands on 25 %, the 037 on 30 %, the 205 on 20 %, nose up or down, and 5 % more turns the
  Golf's and the 205's over (so can dropping the pedal at once, the car's jerk on its tyres). Readers get 0 for a backwards engine.
- Driver aids in `rerbr_car_physics::aids` (a control layer in front of the car; the car's physics is the same with
  them off, and the closeness tests and the headless drives step the bare car): clutch help (open at idle, takes up with the
  engine from idle to its peak-torque speed, locks once the gearbox input has caught up and holds the engine over idle,
  takes up at most in 0.2 s and opens at once; the player's pedal still presses over it) and automatic gears (first from
  neutral at a standstill; up at the car's race shift point; down under 0.6 of the peak-torque speed, held under 0.9
  of where the upshift below lands the engine, and only into a gear the road's speed would not shift straight up again
  (0.1.47: a lock-up let the engine fall to idle and the box fell to first at 96 km/h, 110 % of the Golf's limit);
  0.5 s between requests; a gear key of the player goes through and keeps
  the aid quiet for 0.5 s; reverse is the player's; automatic gears imply the clutch help). Every number is the car's
  own (idle, peak-torque speed, shift points, ratios) or a labelled guess. A stalled engine stays dead under the aid
  until the ignition (the starter, "Crashes and the outside assistance"). During a shift the driveline's own phases open the clutch whatever
  the pedal is, so the aid adds nothing there. `tests/aids.rs`.
- `PhysicalStep` projects the centre-of-gravity velocity onto body −Y (forward) and +X (lateral).
  The stick uses both components for the shared slip release (`notes/steering-input.md`). The keyboard
  and wheel grid keep the physical car's previous speed input.
- `Physical` takes `aids::Settings` from the race's options (`Live::set_physical_car`), reports `vcu_enabled` for the
  automatic gears as NGP's poll does, and the launcher passes the player's settings (no longer `auto_gears &=
  keeps_records`; `rbr-standalone` takes `--auto-gears on` with it). Not done: gear guard and neutral lock.
- The engine is `realistic` in the live and headless physical car (`Profile::PHYSICAL`, `BuildOptions::default()`; user
  decision), `curve` stays in the closeness tests unless `--ct-engine realistic`. It does not fire under
  `ecu::FIRE_RPM` (150 rpm), so a dead engine needs a starter: `defaults::CRANKING_SPEED` 250 rpm and
  `STARTER_TORQUE_FRACTION` 0.4 of peak torque (the speed from a starter's 150-250 rpm, the torque a guess), on the
  player's ignition ("Crashes and the outside assistance", Starter). The stall rule, the aids and the starter are the driveline's and are tested on
  both models (`tests/stall.rs`, `tests/aids.rs`, `tests/engine_response.rs` run each under `curve` and `realistic`).
  Turbo cars show boost on the dash and in the sound (`Physical::state`;
  `the_players_aids_reach_the_physical_car_live` asserts both over 1.2 bar).
- The headless autopilot has no restart for a dead engine, so `drive_physical` runs with the clutch help: without it the
  C2 on RSF 345 stalled under the new rule and got stuck at 2571 m. With it, on `realistic`: RSF 504 finishes in
  41970 steps (HEAD on `curve`: 42036), RSF 345 in 246141 (HEAD: 251870).
Measured live (ours aided, `realistic`; before = HEAD's bare car on `curve`; NGP with its clutch help; 0-60 / 0-100 s):
| | ours before | ours after | NGP |
| --- | --- | --- | --- |
| 504 Fiesta, first at the go | 2.46 / 5.09 | 2.31 / 4.79 | 2.38 / 5.00 |
| 504, first in the countdown | 2.43 / 4.97, 11 rpm at the go | 2.37 / 4.84, idle | key not taken in this harness |
| 504, auto gears, no key | never moves | 2.37 / 4.84 | 2.23 / 4.85 |
| 504, upshift without drive; 60-100 | 0.03-0.04 s; 2.63 | 0.04 s; 2.48 | 0.06 s; 2.62 |
| 504, free rev idle->90 % limit; lift->1.2 idle | 0.20 s; 1.50 s | 0.40 s; 3.00 s | 0.20 s; 1.44 s |
| 345 C2, first at the go | 4.34 / 7.60 | 4.41 / 7.91 | bogs at 850 rpm in this harness |
| 345, first in the countdown | 4.90 / 8.16, 4 rpm at the go | 4.41 / 7.89, idle | key not taken in this harness |
| 345, auto gears, no key | never moves | 4.41 / 7.91 | 5.11 / 8.89 |
| 345, upshift without drive; 60-100; 80-120 | 0.01 s; 3.40; 3.87 | 0.01 s; 3.50; 4.10 | -; 3.78; 3.99 (auto) |
| 345, free rev idle->90 % limit; lift->1.2 idle | 0.50 s; 3.36 s | 0.49 s; 2.80 s | 0.51 s; 3.30 s |
Ours is no slower than NGP anywhere it launches; the C2 under NGP's clutch help does not launch from a manual first at
full throttle in this harness (its band closes the clutch at 0.85 idle and the engine stalls near 850 rpm). The harness
shifts at the car's shift point capped at 0.97 of the limit (the `realistic` limiter holds the C2 under its own shift
point). The closeness tests, 8 cars (plain, flat, noise 0; accel, top, coast, lift), HEAD against this branch: `curve`
accel 14/32, top 12/16, coast 16/24, lift 4/16 (46/88) both; `realistic` accel 11/32, top 12/16, coast 16/24, lift 2/16
(41/88) both; every row identical (the bare car, no aids). `realistic` passes 5 fewer rows than `curve` there.
Open for the user:
- The aids' feel on a wheel and pedals (take-up window, downshift point); the gear guard and neutral lock are not done.
- `realistic` on the turbo Fiesta Rally2 revs up in 0.40 s from idle (turbo, no boost at idle; NGP and `curve` 0.20 s)
  and hangs 3.00 s on a lift (anti-lag by the class rule, lower friction; NGP 1.44 s). The NA C2 matches NGP. This is the
  engine model's, left as is.
- The guesses: `STALL_SPEED_FRACTION` 0.4, `CRANKING_SPEED`, `STARTER_TORQUE_FRACTION`, the aids' constants (`aids.rs`).
The clutch input is the game's action as for NGP: unbound it rests at 0 (up), an axis that rests pressed is the player's
`invert axes = clutch`.

## Body contacts (contract item 5, stage 1, `physics/car-contacts`)

- Decision 5 revised, pending the user's confirmation: the world finds and resolves the contacts, but with our
  own finder and solver (`rerbr-contacts`), not NGP's. Reasons from the mapping:
  - NGP's solver works on state that lives in the image (`CollideWork`, the car's `CSolid` with grids ids 1-9,
    the event pool, the contact rows, the cell links; `notes/physics.md` "Collision and contacts").
  - A second body would need a `CSolid` built in the image and a world step around it: image writes and changes
    to ported code.
  Nothing ported changed, and NGP never runs any of the new code.
- Contract: `BodyRead.shape` (`CollisionBox`, centre and half extents in the pose's body frame) and
  `CarPhysics::apply_impulse(at, impulse)` (world point and N s; the car does `Δv = J/m`, `Δω = I⁻¹ r×J`, and
  nothing else). `WorldQuery::ground_triangles(low, high, out)` (default none) gives the ground mesh's faces in a
  box. `NgpCar` returns no shape and panics on `apply_impulse`, since its contacts are the world's own.
- The car's shape is the convex hull of its model's collision body (`c_e_body`, mesh id 1 of `car_meshes`, the mesh NGP
  builds its body grid from; 14 vertices, 17 planes on the three RSF cars checked), in place of a guessed box. The mesh is
  in the model's frame (origin near the rear axle; the fence cloth draws it at NGP's centre of gravity, which is not
  where it is). It is put where the viewer draws the model on our car: `physical::fit_body_hull` places and settles the
  car at the boot's start and moves the mesh across and along by the mean over the four wheels of our settled wheel centre
  less the model's tyre node (`sgc::wheel_nodes`, shared with the renderer's `wheel_places`; `Playback`'s one rigid
  offset), and up by its model's origin in our frame (`Race::model_origin`: 0 for a pack or retail car, since 0.1.26, and
  12 cm for our own, since 0.1.56), then
  `Car::set_body_hull`. Until 0.1.56 our own cars' hulls hung 22-66 mm too low on gravel (#42): on RSF 158 at plan 8,6 the
  Lancia 037 touched the ground on 2051 steps for 904 now, the Saxo on 382 for 338; a drive that never touches is the
  same to the bit. The offset comes out at 0-5 cm (Fiesta 0.01, -0.03, +0.03 m). Settled, the hull's lowest point
  stands 0.23-0.26 m over the ground (Fiesta 0.24, C2 0.26, Alpine 0.23) and it is 3.5-4.0 m long and 1.72 m wide against
  wheelbases of 2.3-2.5 m and tracks of 1.54-1.60 m (the tyres' outer edges at 1.8 m): its ends reach 0.6-0.7 m past the
  axles. `CarPhysics::body_hull` gives the vertices (body frame); `BodyRead.shape` is their bounding box (the broad
  phase). The aero keeps the guessed box's length and height. A car with no model mesh keeps the box:
  `BODY_OVERHANG` 0.40 m, `BODY_CLEARANCE` 0.25 m, `BODY_HEIGHT` 1.40 m over the contact level at init (`defaults.rs`,
  guesses). NGP's own boxes are in `ngp.*` and not read. With the floor at the 0.14 m sill height, the box's front and
  rear bottom edges grazed the road at slope changes on RSF 504 (8888 of 25917 steps, then the car got stuck). One box
  has one floor, so the floor sat at the bumpers' height; the hull has the body's own underside.
- World geometry, read only. The ground comes from `CollisionView::ground_triangles`: `seg_test` over the
  probe's collision tree, the `.col` ground the wheels' rays hit. The scenery comes from
  `step::read::scenery(runner)`: each entity of kind `Solid` with a grid (+0x64), its held position and
  orientation, its inverse mass, and its `ColGrid` vertices in the solid's frame. RSF 504 has 6199 such
  solids: 5391 fixed hulls (inverse mass 0) and 808 interactive props. Track-11 has 9688 solids on 25 grids,
  all 8-vertex boxes. The fixed ones become world-space convex hulls, one hull per grid moved per placement,
  in 8 m cells; a flat set is thickened 5 cm a side. This takes 6 ms on RSF 504. The hulls are built once
  (`physical::scenery`) and held by `Physical` (`with_contacts`).
- `rerbr-contacts` (pure, no `rbr-physics`; in `rust-check.sh`'s no-`rbr-physics` list) holds the hulls, the
  finder and the solver over plain shapes, one module each: `scenery.rs` (hulls, placements, the cells), `find.rs`
  (contacts, the ground and hull tests, held normals, ground friction), `solve.rs` (`Body`, the sequential impulses,
  restitution), with `body.rs` (the shape) and `props.rs` (the movable props); `lib.rs` re-exports them. `rbr-standalone`'s `physics/contacts.rs` is the glue: the world's
  reads in, the friction per ground face, the impulses out. Finder, after each car step, inside the box's swept
  bounds:
  - the box's 26 surface lattice points against the ground faces (behind a face inside its prism, either
    under 0.25 m deep with no other face in front between, or having crossed it since the last step; the nearest
    face per point, the side it was met at first: past 3 cm deep a point keeps that side, else one beside a pole goes
    round it face by face and is pushed out at its back, since 0.1.42) and against the hulls (inside every
    plane, or having crossed one since the last step). A point that came in round an edge the body reaches past by 5 cm
    or less (G) is pushed off along that side (`slide_off`, since 0.1.47): 2 m wall panels standing 1-3 cm proud of each
    other cost what a flush wall does (20 m/s at 6 degrees 1.5-1.7 m/s; 9-17 before, the panel's end stopped the
    car). From 8 cm the end stops it, 5 cm is between;
  - the faces' and hulls' vertices, and their edges clipped to the shape, inside the shape, pushed out through the
    shape's nearest plane. Ground edges project this direction perpendicular to the edge. For ground edges and
    vertices every incident triangle must lie behind the contact plane, so interior seams cannot catch the nose
    (`rerbr-contacts/src/find.rs`, `internal_road_edges_and_vertices_cannot_catch_the_nose`). The props use `manifold` with the shape as a hull ("Props").
- Solver: sequential impulses on a copy of the body's velocities, 10 iterations. The normal impulse is
  non-negative. Each contact's total goes to `apply_impulse`.
  - Restitution follows the closing speed: a body against a barrier, 0.2 to 5 m/s, 0.15 at 13, 0.08 from 21 (Monson,
    IRCOBI's misaligned hits; since 0.1.42, a bumper-to-bumper fit twice as high before). The same curve serves ground and
    scenery. It is 0 under 0.5 m/s, which is the solver's setting.
  - The body gives (`give.rs`, since 0.1.42): a hit pushes no harder than the structure there carries, `(52 kN/m + 0.70
    MN/m² x depth)(width + 0.28 m)`, the barrier tests' law, for the sides, belly and roof too (G). It stiffens without
    bound towards 0.2 m (0.4 of a thin object's thickness), where it is rigid. Before, a corner stopped in one 1.4 ms step
    and the car was snapped round. Props stay rigid. A second, rigid solve of the same contacts gives the damage and the
    sound the hit whole and once: what it does to the car (the net impulse), less what was told and is still to come.
  - Friction is one circle with an axis along the slide (since 0.1.42; per world axis before, up to 41 % too much and
    aside of the slide).
  - A rim past the energy that cuts its tyre gives back only its elastic share (`car.rs`, `rim_bend`, since 0.1.42): as a
    perfect spring it threw a car that landed at 24 m/s 4-5 m up, now 0.2-0.6 m.
  - Rolls (`physics::roll_runs`, `--ignored`, Fiesta Rally2 tripped at 20 m/s, 12 headings, 0.1.41 → 0.1.42): drag 0.52 →
    0.39 g on gravel, 0.46 → 0.44 on tarmac (real rollovers 0.44, 0.33-0.57); the most spin one step adds 391 → 68 and 369 →
    64 deg/s; the hardest 50 ms 17 → 12 and 13 → 12 g. The peak spin (560-740 deg/s) is over the 400 or so of real ones.
  - Crash sweep, 0.1.41 → 0.1.42 (422 hits): 3 → 3 "not rescued" after the placement, and one false "sunk" (`tree-212`, 504: the
    car stands at a gate under a roof with no underside, as before). On its wheels after 340 → 356.
  - Coulomb friction (the sliding value) on the ground comes from the material class under each face (a ray
    from the world): tarmac 0.4, gravel 0.55, grass on soil 0.5, snow 0.2. Ice 0.1, rock and the fallback are
    guesses. Scenery takes 0.4 (concrete's 0.3-0.4; bark and rock are guesses). Sources:
    `notes/vehicle-dynamics-evidence.md`.
  - The depth is worked off by a push on the pose, not by velocity (split impulse, Catto's pseudo-velocities,
    `phys-split-impulse`): the velocity pass's target is the bounce alone (the non-penetration row at zero), then a
    second pass from rest solves non-negative pseudo-impulses that open each row deeper than the 5 mm slop at
    `(depth - slop) / 0.05 s`, capped at 1 m/s (the solver's settings, as the old bias), no friction. The result is a
    `Push` (linear m/s, angular rad/s per body) that the caller multiplies by the step and applies to the pose for that
    step only (`CarPhysics::displace(shift, turn)`: the centre of gravity moves, the body turns about it, no velocity
    changes; a prop's `integrate` adds it to its own step). Before, the bias was real velocity: a car held against
    scenery 5.8 mm deep read 16 mm/s while not moving, and a deep hit left up to 1 m/s out of the surface (energy the
    crash did not have). The step does not matter (time-based, as before). Props' two-body rows push both bodies by
    inverse mass. `Contacts::prev` stays the shape before the push.
- Tests:
  - `rerbr-contacts`' tests: hulls, a thin post through the box's side, a crossing, the restitution curve, a flat
    landing (rebound by e, friction at most μ, energy lost).
  - `rerbr-car-physics` `an_impulse_changes_momentum_and_energy_as_a_rigid_body`.
  - `physics::contact_runs::the_physical_car_s_body_meets_the_stage` (RSF 504 Fiesta, at 1/720 s and 7 ms;
    traces in `/tmp/rerbr-contacts/`):
    - Into a tree (0.6 m across) at 20 m/s and a 1.1 x 2.0 m post at 15 m/s, no throttle: the car stops with
      its centre 1.75-1.87 m short of the near face (the box's front reaches 1.83 m). It is never faster after
      the contact, only loses energy, and moves at 0-0.05 m/s at 3 s.
    - Dropped on its roof from 1.5 m: it rests upside down, the deepest box point 4-8 mm under the ground.
    - Dropped upright from 2 m: the box stays 0.15 m clear.
  - Contact cost per car step: 5-8 µs driving into an object, 8 µs resting on the wheels (the ground faces are
    still fetched), 63-65 µs resting on the roof (every lattice point touching, one material ray per face).
  - The hull's contact points are its 14 vertices plus points on its edges and faces at `SAMPLE_SPACING` 0.5 m (a
    guess; 255-317 per car). Cost per step in the test profile on a loaded machine, box → hull: resting on the wheels
    61 → 58 µs, on the roof 338 → 197 µs, into a tree 60 → 55 µs; no cap on the points was needed (1.0 m spacing gave
    58 → 47 µs).
  - `contact_runs::the_physical_car_s_hull_sits_where_the_model_is_drawn` asserts the settled clearance (0.15-0.35 m).
    Into the tree the Fiesta stops 1.76 m short of the near face (its front reaches 1.80 m).
- Split impulse against the velocity bias (`phys-split-impulse`, 2026-12-18, both builds side by side, debug profile):
  - Unit and live: a body 5.8 mm deep stays at zero velocity (`a_body_resting_past_the_slop_is_pushed_out_without_velocity`),
    a hull dropped on or sunk 3 cm into the ground rests 0.4-5 mm deep with under 1e-3 m/s at 1/720 s and 7 ms
    (`a_hull_on_the_ground_rests_within_the_slop_without_velocity`), `displace` moves the pose and leaves the velocity
    (`a_displacement_moves_the_pose_and_not_the_velocity`). The live braked car read up to 1.25 x `push_speed` before
    (0.0545 km/h at 5.8 mm); now 0.0017 km/h with 5 mm/s of push active, drift 0.29 mm in 1 s; the test's bound is
    the 0.05 km/h creep alone.
  - Crash runs (`contact_runs`, 1/720 s and 7 ms): peak impulses equal to 0.1-1.2 % (tree 26260 → 26228, wall 19740, 19582
    unchanged), rebound maxima equal (tree 18.93 → 18.94 m/s, wall 5.62 → 5.62), rest within 5 cm of before (tree
    centre -1.76 → -1.76 m, wall -1.90 → -1.87), roof rest 0.006-0.009 m deep, drop 0.24 m clear; energy rise
    identical. Props: stake thrown 9.1 → 12.9 m at 1/720 s (34 → 27 m at 7 ms: it varies run to run, as the car's
    trajectory after the first hit does), 2000 kg post car 14.2 → 3.7 m/s in 0.1 s (4.0 before), pile 6-8 props awake.
  - Crash sweep (`crash_runs`, 222 + 207 hits): broken 1 + 1 before, 1 + 2 after (before: 504 heavy-prop-174 140 km/h
    -60°, 345 light-prop-2215 100 km/h 30°; after: 504 heavy-prop-174 100 km/h -60°, 345 heavy-prop-1379 180 km/h 0°
    rolling for 15 s on the bank, 345 light-prop-1247 180 km/h: the same "not rescued, 3 wheels down" class, a different
    pick of runs as before). Hit speeds, spin maxima, heights reached equal in the mean (504 spin -0.04 rad/s, highest +0.01 m;
    345 +0.03, -0.03 m): no launch. Runs left standing after the crash 504 9 → 9, 345 20 → 28 with "fell off the mesh"
    90 → 76 (the runs change class: 12 of the 345 runs swap stuck for fell-off or back).
  - Autopilot, full stage, `--physics physical`: Fiesta Rally2 504 finishes 37013 → 37049 steps, touches 34 → 62 steps
    (deepest 0.082 → 0.112 m, the off-road event at step 20990, 4.4 m/s); 345 at the 110000-step cap 1 touch both. Golf
    (`--car-spec`, gravel/tarmac defaults) 504 plan 5,4: before stuck at step 26672 after 4 recoveries (5793 touches, 5591
    on props), after finishes in 38874 steps (1618 touches, 1485 on props); 504 plan 10,8: before stuck at 23467 (the
    hairpin), after finishes (33390 steps); 345 plan 5,4 no touches, 110000 steps both; 345 plan 8,6 (the crest at
    step ~100800, 12.3 km) 67 → 43 touches, deepest 0.021 → 0.007 m, no beaching, no jitter. A run at the limit is
    chaotic (see "Golf" in the validation note): single runs, but the two Golf tarmac runs that jammed on props at
    the start and the hairpin no longer do.
- Hull against the box, RSF 504 Fiesta tyre 0 `--autopilot` full stage (main's binary → this): finishes both (301 → 296 s);
  body touches 727 → 28 steps (deepest 0.039 → 0.074 m), prop touches 629 → 16 steps (4 → 3 props moved). RSF 345 C2
  tyre 3: both reach the 200000-step cap at 15.96 km of 19.48 km, no touches. RSF 615 Fiesta tyre 6: both fall
  through the ground at 22.5 km (before this change), touches 2719 → 1917 steps (deepest 0.241 → 0.150 m).
- Stage closeness (3 cars x 504/345/615, plain pairing, catalogue tyres): 106/135 → 105/135 (bar 90 %), no car x test
  failing whole. Alpine 504 time 233.2 → 239.5 s (NGP 240.8) and off-line 1.52 → 4.92 m now pass; C2 504 248.5 → 273.5 s
  (NGP 263.9, fails both ways) and Alpine 615 238 → 255 s, off-line 3.3 → 8.4 m now fail. The C2 on 504 gets wedged for
  about 3850 steps near the start (step 1200, 2.3 m off the line): its nose rests on props 679 and 690 (0.4-0.7 m
  tall) under a flat floor 0.23 m up, 5° nose up; the box brushed past. The autopilot's stuck recovery frees it.
  Judged plausible (beached on a rock); not tuned.
- Crash sweep with the hull (the sweep's skip check looked for unpacked car dirs and the cars are zips, so the sweep
  had not been running; now a zip check): 504 222 hits, 0 broken (9 skipped, starting in contact); 345 207 hits, 3
  broken, all "not rescued, 3 wheels down" after the placement on the crest near progress 2176-2215. Main's code
  (box) gives 2 broken on 345 (`tree-2176-30kmh-30deg`, `tree-2176-100kmh--60deg`), the hull's code with the box
  fallback 2 others: the placement on that crest leaves a wheel hanging in some runs (history dependent: they pass
  run alone), and any change reshuffles which. Not caused by the hull; open (the placement's settle).
- RSF 504, Fiesta, `--autopilot` full stage at 7 ms, with contacts against without them: after the loose tyre
  the traces were identical up to step 20879, one step touched (1 mm deep) and the run finished in 294.44 s
  against 294.38 s. After the hub kinematics the autopilot leaves the road near step 21470 with or without
  contacts; the traces are identical up to step 21411, and off the road the body touches on 1962 steps (deepest
  0.089 m) before the off-road stop. Before the loose tyre and the sourced values, the autopilot ran wider in the 4.0 km hairpin
  and met a fixed object there (364 contact steps, +1.0 %).
- Stage closeness (`--car-tests --ct-tests stage`; 3 cars, RSF 504 and 345, first 5 km; before the loose tyre
  below and the sourced values), with contacts against without them: 41 of 84 rows are identical; rows pass
  58/84 with contacts and 67/84 without.
  - Every 504 run meets the fixed object in the 4.0 km hairpin, which NGP's car also backs off from. The
    Citroën stays stuck there after 4 recoveries (no 504 time). The Fiesta loses 3.0 s; the Alpine gains
    0.9 s.
  - On 345 the Alpine runs 6.8 m off the line after a contact (+16 s). The Citroën and the Fiesta touch on
    115-157 steps, at most 7 mm deep, and change by under 0.06 s.
  - The off-line maxima on 504 fall (5.0-5.7 m becomes 3.3-4.7 m) because the object stops the car. They now
    fail against NGP's.
- The 0.089 m off-road depth (stage 1's run): no finder error found. The stage-1 departure no longer happens (the 60°
  wheel-face rule); off-road probes at 12 m/s on RSF 504 (4 headings, 8 s) give contact depths at most 0.04 m and the box
  never more than 7 mm under the ground. `deepest` is the depth found before the solve: a crossing at closing speed
  `v` is up to `v dt` deep (0.089 m is 12.7 m/s at 7 ms), worked off by the bias, not a sink.
- Later: both cars as bodies (car-car) and damage. The brake walls are in ("Brake walls" below).

## Props (contact stage 2, `physics/car-props`)

- Read (`step::read::scenery`): each solid's inverse mass, the definition's inverse inertia diagonal
  (`vecLocalInverseInertiaDiagonal`) and sleep settings (`Sleepable`, `SleepDelay`, linear/angular sleep speeds), and
  its handle (`CSolid+0x30`, `rigid_body::layout::state_owner`, the SCN1 key). RSF 504: 808 props, all 8-vertex
  grids: fence/log poles and logs (types 28-32) 2000 kg, inverse inertia 0.002 (I 500 kg m²), sleep 1 s under 2 m/s
  and 3 rad/s; 142 thin stakes 10 kg, I 2, sleep 0.75 s under 0.5 m/s and 1 rad/s; 16 at 100 kg. Many stand sunk
  0.1-0.5 m (stakes to 1.7 m). The world's values are used as stated; a definition without an inertia would take a
  solid box of the hull's bounds. The centre of mass is the solid's origin (assumed).
- `rerbr_contacts::Props` (pure): each prop a body with its hull (one per grid), asleep at boot in 8 m cells. A step
  after the car's (`Props::step`, called by `physics/contacts.rs`):
  - the props the car's contacts touch wake; each awake prop takes gravity, its vertices against the ground faces
    (`world.ground_triangles` over its swept bounds; a vertex counts to its own size deep, so a sunk prop is pushed
    out when woken), and the fixed hulls and other props by a hull manifold (`manifold.rs`, below);
  - a sleeping prop touched by an awake one wakes only if that one is faster than its sleep speeds, else it holds
    as fixed (a stack falls asleep together);
  - the car's contacts (props by `manifold` against the shape's hull) and all the props' rows are solved together
    (sequential impulses on relative velocity, the same restitution curve, friction 0.4 on hulls and props, the
    ground's by material per face); with no prop involved the car's solve is the stage-1 solve;
  - awake props move (semi-implicit Euler, quaternion step) and sleep after their delay while touching something
    under both sleep speeds; one 30 m under its boot height is frozen out of the world.
- The hull manifold (`manifold.rs`, `phys-contact-edges`, 2026-12-18; Gregorius GDC 2013 "The Separating Axis Test
  between convex polyhedra", GDC 2015 "Robust contact creation", Catto's Box2D, Bullet's box-box), in place of the
  vertex-based `pierce` (the vertices inside the other hull, one separating normal) for props against props, props
  against the fixed hulls and a prop against the car's hull:
  - SAT over both hulls' face normals and the cross products of their support edges (a pair counts only when both edges
    are the hulls' extremes along the axis); a face wins unless an edge axis is under 0.95 of its overlap less 0.1 mm
    (the sources' relative rule, G; `b`'s face on a tie, so it does not flicker);
  - a face contact: the incident face (most against the reference normal) clipped to the reference face's side planes,
    the points under the reference plane kept at their depth, put half-way to it; that is the support polygon
    (a yawed crate on a crate stands on the overlap polygon, which vertices alone leave one-sided or short);
  - an edge contact: one point, the closest points of the two edges, along their cross product;
  - at most 4 points of a polygon (the deepest, the farthest from it, the two spanning the largest triangles; Bullet's and
    ODE's reduction, G): with the 8 points of a yawed face the sequential solver's order rocked the crate at the landing
    (a bounce at about 1 m/s read 0.07 rad/s of spin and it tipped off at 0.4 rad at 1/720 s and 0.7 rad at 7 ms); with 4
    the stack stays at every yaw.
  Not applied to the car hull against the fixed scenery: that path is the sample points (held normals per point, the
  crossing of a thin hull since the last step, the stage's vertices and edges inside the shape), which a one-axis
  manifold would lose (a car in a thin wall would leave by its nearest side, not the one it came by); the vertex finder's
  defect there (a car resting yawed on a scenery edge) was not seen in the runs and stays open.
- Picture: `Physical::prop_poses` (the props moved since the boot or the last placement) replaces SCN1's list in
  `Picture::with_physical`; the viewer keeps a prop's last pose and redraws all at their placements on a restart.
  Nothing is written to the image.
- Tests: `rerbr-contacts` (a post and a stack of two crates dropped at 1/720 s and 7 ms come to rest and sleep, under
  5 cm transient and 1 cm at rest, no energy made; the upper crate of a stack yawed 0, 0.05, 0.1, 0.2, 0.4, 0.7 rad stays
  (slid under 1 cm, tilt under 0.5 deg, at both steps; before the manifold 8 of 12 tipped or slid off) and an overhanging
  crate stays at 0.1 and 0.2 m of 0.6 m and falls off at 0.4 m; `manifold.rs`: overlap polygon, yawed support, crossed edges; a 1200 kg box at 10 m/s into a 10 kg crate: momentum conserved
  within 1 %, no energy made, the crate thrown ahead, the car keeps over 9.6 m/s; a swallowed crate leaves by one
  normal; 808 asleep 0.16 µs a step). `physics::contact_runs::the_physical_car_throws_props` (RSF 504 Fiesta coasting at
  15 m/s, traces `/tmp/rerbr-contacts/prop-*.txt`):
  - 10 kg stake: car 14.6 → 14.5 m/s over 0.1 s (car-prop impulse 198-227 N s in all, 0.15-0.17 m/s of the car's
    1300 kg), the stake thrown 8.7-11.8 m;
  - 2000 kg fence pole and log (a pile of 6-8 at -1160,3021): car 14.2 → 2.9-7.6 m/s in 0.1 s, the hit prop moves
    0.5-1.9 m, 6-8 props wake; never faster, no energy made.
- Hull manifold against the vertex finder (`phys-contact-edges`, before = the split-impulse state `cbe4a07ac`, same
  machine, both builds side by side):
  - Yawed stack (upper crate dropped 4 cm on the lower, 1/720 s and 7 ms): before 8 of 12 runs tipped or slid off (yaw 0
    included, 7 ms: spun to 90-180 deg at 0.05 and 0.1 rad), after 12 of 12 stand (slid under 6 mm, tilt under 0.5 deg).
  - `contact_runs` (1/720 s | 7 ms, before → after): stake thrown 12.9 | 26.7 → 24.3 | 27.4 m (it varies run to run),
    post: car 3.69 | 3.72 m/s 0.1 s after the hit → 3.61 | 3.72, post moved 3.50 | 2.84 → 3.08 | 3.11 m, 6-7 props awake;
    log: car 7.11 | 6.12 → 7.28 | 7.21 m/s, log moved 0.55 | 0.51 → 0.55 | 0.55 m; no energy made in any. The car's total
    impulse on the pile is higher after (post 34.9k | 38.2k → 54.4k | 52.5k N s: more support points, the pile is
    pushed longer: car end speed 1.41 | 1.00 → 0.81 | 0.79 m/s). Tree and wall (no props): peak 26228 | 25926 → 26196 | 26382 N s,
    rest -1.76 | -1.72 → -1.77 | -1.76 m, wall 19740 | 19582 equal, rebound maxima equal, roof 0.006-0.008 m deep, drop 0.24 m clear.
  - Crash sweep (222 + 207 hits): broken 1 + 2 before, 1 + 1 after (504 heavy-prop-174 140 km/h -60°; 345 light-prop-1247
    180 km/h): the same "not rescued, 3 wheels down" class as before, a different pick.
  - Autopilot RSF 504 full stage, `--physics physical`: Fiesta Rally2 finishes both (37049 → 37059 steps), body touches
    62 → 41 steps (deepest 0.112 → 0.029 m), prop touches 29 → 26. Golf (`--car-spec`, plan LAT,BRAKE): plan 5,4 finishes
    both (38166 → 38191 steps), touches 1202 → 263 steps (props 1103 → 259: the nose no longer drags the start line's
    prop for 100 m), 7,5 finishes both (1301 → 361 touches), 11,9 finishes both (1523 → 1105); 8,6 and 9,7 stick at
    the 4 km hairpin in both; 10,8 finished before (33390 steps) and sticks there after (4006 m, 4 recoveries): chaotic
    (the hairpin's hull contacts, which this change does not touch; props 1362 → 427 steps there), the same flip as
    the split-impulse note's. Finishes over the six plans 4 → 3 of 6, over a run set small enough that one flip is that.
  - Cost: contacts finder per car step on the 504 Fiesta run (release, three runs side by side on a loaded machine; the
    figures then, the current ones are in "Step and frame cost"):
    `find_held` 121.3 → 121.1 µs, `Props::step` 0.96 → 0.96 µs (Golf 149.4 → 149.0 and 2.12 → 1.18 µs): the samples against the
    hulls dominate (307 points), the manifold runs only for a prop in the car's bounds. One manifold call
    (`manifold`) costs 9-10 µs for two crates or the Fiesta-like hull against a crate (144 edge pairs x 4 spans of 8
    vertices; the bounds test drops the rest at 0 µs). Against the 1/720 s step (1389 µs) a hit with 6-7 awake props reads
    113-150 → 172-206 µs a step in `contact_runs`, only while props are touched.
- Cost per car step (release, machine under load): 808 sleeping props add nothing measurable (the stage-1 test runs
  give the same µs with and without props); during a hit with 6-8 awake props, contacts 13-35 µs against 11-19 µs
  without.
- Full stage `--autopilot` (7 ms): RSF 504 Fiesta finishes in 42208 steps against 42108 without props: at step 1142
  (5.3 m/s) it meets a prop (5.3 → 4.0 m/s, +0.7 s), 3 props moved, 2 awake at most. RSF 345 Citroën C2 finishes
  touching no prop.
- Fence cloth (`.fnc`, ported `entities/layout/fence.rs`, posts are `HeldDummy` anchors): the original's cloth never
  touches the car (`notes/physics.md` "Scenery"), so nothing is added. Options if wanted: thin fixed hulls per span
  from the `.fnc` posts (stops the car at a tape, unlike the original); a clean-room cloth pushed by our box (the
  ported cloth steps in the image). Recommended: none. Banner fences placed as solids (type 21) are props already.

## Crashes and the outside assistance (`physics/car-crash-rescue`)

- Sweep: `physics::crash_runs` (`--ignored`; `CRASH_ONLY=504|345`; one run with its contacts dumped:
  `one_crash` with `CRASH_STAGE`, `CRASH_HIT`, `CRASH_DUMP=t0,t1`). Through `Physical` at 1/720 s, contacts on: RSF 504
  Fiesta Rally2 and RSF 345 C2 into trees, large fixed objects, heavy and light props, banks steeper than 55° and gaps
  of 2-3.5 m between objects, at 30-180 km/h head-on, 30° and -60°, and drops on roof, side and nose; each run
  coasts in in a suitable gear, brakes, tries forward and reverse, calls for help, drives off. Broken: non-finite,
  energy gained, spin over 40 rad/s, a box point over 1 m under the ground for 0.5 s with no wheel down and no
  contact, or over 0.15 m at rest held by contacts, a wheel off, vibrating at rest, not placed by the assistance or
  not moving after it. Under the ground: the nearest face over the point (3 m) faces up and covers it by 5 cm (RSF
  504's thin walls' tops are slivers 2-4 cm wide; its canopies and roofs have no undersides). Summaries and broken runs' traces in
  `/tmp/rerbr-crashes/`.
- Cause 1, thin ground walls: RSF 504's ground mesh has walls and slabs of two faces back to back (0.1 m apart, by
  prop 198). A box point in front of the near face is behind the far face within `SHALLOW`, so the far face pulled it
  through: the car pinned against the wall by both sides, vibrating (2-6 kN s a step at rest), or pulled down by a
  slab's underside. Fix: a point behind a face counts only when the way out along the face's normal crosses no other
  face from its front (`shielded`).
- Cause 2, a point inside a thin wall past its middle: the far face is nearer, so the point went on through. Fix:
  each lattice point keeps the side it was pushed out by at the last step (`find_held`, `HELD_COS` 0.7, the solver's
  setting), for ground faces and hull planes.
- Cause 3, no outside assistance for our car: `PhysicalStep` ignored the payload's call-for-help flag (0x10), had no
  `assist` (the fall rescue) and no HUD signal. Now `physics/rescue.rs`, NGP's flow and constants: over 1.5 m/s the
  dash's car problem 4 ("stop first"); else the code with the step's sample (1 after over 1 s with fewer than three
  wheels down, else 3 less the lane test), the control held neutral on the handbrake 4 s, and 0.5 s on the car placed
  on the drive line at its progress (the line's point, facing its tangent, on the ground there, tilted to it) and
  settled as at the start (`Physical::place_at`; the engine at idle, neutral). The race clock takes the code and the
  penalty as under NGP. Ours, not NGP's: the props the car moved within 5 m of the placement go back to their places
  (`Props::clear`, `CLEAR_REACH`, a guess: a 2000 kg post it threw onto the line held the placed car); the others stay.
  A restart resets the assistance.
  The viewer's recovery scene (then the car-flip spectators) sees an assistance in the frame's car block, not in the race clock's events
  (`rbr_render::characters::scripted::Assist::emitted`: the countdown +0x15e4 armed with 0.5 s, the flag +0x9f0, the
  held control +0x1670): the physical frame wrote none of them, so no spectators came (the penalty did). Now
  `Physical::body` writes them from the rescue (`Rescue::assistance`), as `Assist8DF0` and the countdown do.
  Test `the_physical_car_s_call_for_help_raises_the_flip_spectators_words`. Not captured on screen.
- Script characters' boxes (2026-12-17): the original retires and assists a car that reaches the sphere of a
  `CreateCollisionMesh() == 1` item (`notes/gameplay.md` "Scripted events"). The physical car meets them in
  `Contacts` (`CHARACTER_RADIUS` 0.3 m, `BodyShape::reaches`), the game answers once per reach with retire code 3 and the
  call for help's assist (`Game::character_box`, `Rescue::assist_held` for the shut gate). `StageObjects::characters`
  is filled by `Live::boot` (`colliders`); the headless `--physics physical` runs (`main.rs`, `car_tests`) pass none.
- Cause 5, a road built twice (BTB `TM_spa26_chevron`): the ground mesh holds every road face twice, the up-facing copy
  1.6 cm *under* a down-facing one. A box point above both was behind the upper copy (a ceiling) within `SHALLOW` and
  was pushed down into the road every step (4188 of 5676 steps touching, the car stopped dead at 241 m, 5.8 to 0.4 m/s
  in 0.07 s: a point that rose through the ceiling was "crossed" 17 cm deep). Fix: `shielded` counts a floor within
  `SHEET_GAP` 5 cm below a ceiling as shielding it (also for a crossing), and `query_bounds` reaches that far under
  the box. The Porsche pack car then drives the whole stage (107408 steps); what stops the autopilot left (NGP too) is
  two solid blocks 1.2 m wide and 1.3 m tall on the line at 4030 m and 12878 m, track data.
- Cause 6, a ground face taking what comes at it from behind (2026-12-27, the user's drives, since 0.1.50): a point within
  `SHALLOW` behind a face counted even if it had never been in front of it. A trunk or box wound inside out, a wall drawn
  on one side and the road's underside pulled the car in, and the push on its pose then rolled it over at 0 m/s: six
  times in one evening, all on BTB stages (Playground, Theux, Mont Ventoux), from up to 25 cm beside the object. Fix: a
  steep face or a ceiling takes a point that touched nothing at the last step only from its front (`scan`'s `free`). A
  face looking up more than `FLOOR` 0.5 takes it from below as before, and so do the props' own contacts. The same drives
  replayed with the fix switched on before each hit: the Volvo stops upright at the tree it hit at 11 m/s and drives past
  the two it had only passed close by. Tests `a_ground_sheet_does_not_pull_in_what_comes_from_behind_it` and
  `a_trunk_of_the_ground_mesh_stops_what_hits_it_and_leaves_what_passes_it`. The solids themselves are turned round at
  the import ([btb.md](btb.md#collision)).
- Cause 4, the rescue tilted to the one face under the centre: on a crest (RSF 345, progress 2177) a wheel hung and
  the box's end rested on the ground. Fix: tilted to the least-squares plane through the ground under the four
  wheels (`on_ground`, `plane`).
- Sweep, same detector, the rescue on in both: without causes 1, 2 and the prop clearing, 504 broke 15 of 222 and
  345 3 of 207; with them 0 and 0 (504 13 runs skipped as starting in contact, 345 5). Measured then; re-run on 2026-12-17 (the sweep had been skipping, see "Body contacts"): 504 0, 345 2 on the box and 3 on the hull, a crest placement quirk.
  With cause 6 mended (2026-12-27, before 0.1.49's tyres): 504 3 of 222, 345 9 of 207. With its old rule ten of the twelve break the same way: the
  assistance leaves the car standing with three wheels down, and it drives off. The other two: 345 tree-2176 140 km/h is
  that same class at another spot of the road, and 504 tree-212 180 km/h is the detector's false alarm (the car lies on
  its side against a rock wall, 5 mm deep, under the 0.3 m its top sticks out).
- Starter (`phys-starter`): a stalled engine restarts only on the player's ignition (the control's aux bit), as NGP's
  starter takes it (`rbr_physics::engine_driveline::starter`, `WINDOW`): it cranks once the ignition has been held more
  than 0.5 s and at most 2.5 s from the ignition last clear (`defaults::STARTER_HOLD_FROM/TO`; a longer hold must be let
  go and pressed again), with no gear or clutch gate. The starter turns the dead engine at 0.4 of peak torque (G) to
  250 rpm (D, 150-250 rpm, turboford), where it fires and the engine model's own idle takes over (`DriveState::step`).
  A running engine is untouched (NGP fades its starter out over the top quarter of its idle band; ours lets go at the
  catch). No automatic restart any more: before, a stalled engine free of the wheels (neutral, clutch pressed, the aid's
  open clutch) restarted at once, which NGP does not do (its engine stalled in gear with the clutch in stays dead until
  the ignition). Evidence: `tests/stall.rs` (dead without the ignition, tap under 0.5 s starts nothing, the hold starts
  and idles it on both engine models, no crank past 2.5 s until pressed again, a running engine undisturbed) and the
  live test (stalled stop, clutch pressed alone stays dead, ignition starts it, drives off). Not ported: NGP's
  stand-still messages and overload retire (`check_retire`; its wall-contact branch is, "Brake walls" below).
  The live test had been skipped on installs with zipped packs (it looked for a folder): it runs again, launches and
  drives off with a slipped clutch (the bare car stalls under a dump at idle), and no longer asserts the prop on the
  straight is thrown (the car passes 20 m without moving it on RSF 504's data here; open).
- Push start (0.1.45): the wheels turning a dead engine over half of idle (`defaults::PUSH_START_FRACTION`, G; NGP's
  engine gives torque again over the same half, `wrapper_stall_speed`) start it, unless the heat or the damage killed it.
  Without it, a driver on their own clutch lost the engine for good after a pull on the handbrake with the clutch up:
  the 911 SC RS in fourth at 60 km/h is under the stall in 0.15 s, and stayed dead at 2080 rpm once the wheels rolled
  again. Stalled in fourth (7.8 km/h), it now starts in second. Evidence: `tests/stall.rs`.
- Tests: `rerbr-contacts` `a_thin_ground_wall_does_not_pull_the_box_through_it`,
  `clearing_an_area_puts_back_the_props_moved_into_it`; `physics::rescue` (stop first, hold and placement, code 1);
  `live::tests::the_physical_car_drives_live_in_place_of_ngp_s` (a call while moving, the crash, the stalled stop, the
  rescue on the line with its penalty, driving off, the restart, the retire).

## Brake walls (`phys-brake-walls`, 2026-12-17)

- The stage's brake walls (the `.col` wall quadtree: strips about 6.6 m wide along the stage's edge, and across the road
  past the finish) act on our car as on NGP's, after the body's step, at the centre of gravity: NGP's `step_car`
  raycasts from the car's position (x, y) and clamps the velocity along the wall's normal (`clamp_velocity_along`,
  `rigid_body::impulse::contact_impulse`), which `physics/walls.rs` calls (no port of ours), applied as
  `CarPhysics::apply_impulse`. The query and velocity use the whole car’s centre. The sprung mass times the velocity
  change acts through the sprung centre so the clamp adds no torque (`the_wall_impulse_clamps_the_whole_centre_without_torque`). The clamp is a
  distance-keyed brake: with `n` = the signed distance minus `BrakeWallBuffer` (2 m), a car going `d` m/s into the wall
  loses all of `d` within 0.01 m of the buffer, else `d²/(2n) · BrakeWallFactor (2) · dt` a step (a stop within `n / 2`).
  No value is ours: the segments, the buffer and the factor are the stage's and the physics definition's.
- World side: `WorldQuery::brake_wall(at)` (default none) gives `BrakeWallHit` (normal, perpendicular distance,
  penetration, `counts`, `emits`, `crossed`, the clamp's limit and scale). `StageWorld` answers it with
  `CollisionView::brake_wall_hit` over `collision::wall::wall_read`, which `wall_raycast` shares: no write (NGP's raycast
  clears the latch; the query leaves it), NGP's own path unchanged (`gate.sh --quick`). A wall that only emits (index bit
  14) answers no hit in NGP: no impulse, no contact time, only the school's `wall_inside` / `wall_crossed` sample flags,
  which `PhysicalStep` now fills. `Walls::lane` tests spokes from the collision box centre to the hull vertices
  (box corners without a hull), transforming both from the body origin. Its latch supplements NGP's `crossed`.
- The wall contact time (`CCar` +0x9ec) is NGP's: steps a counting wall (index bit 15) holds the car deeper than half
  the strip, unchanged when no wall answers. Its stuck check (`CCar::Update9AF0`'s wall branch, `check_retire`) runs in
  `Game` for a physics whose sample carries `wall_contact` (`rbr_gameplay::stuck`, on the game's own `TimeKeeper`:
  the still count every 0.7 s, 5 s into the timing; the game counts every 100th step, which at 1/720 s called any car under
  104 km/h still until 0.1.39, 20 km/h since): 1 s of contact with the assistance gate shut retires with
  code 4 (off the stage), open calls the outside assistance (`PhysicsStep::assist`, the call for help's words) and clears
  the time. Tests: `stuck::tests`, `physics::walls::tests`, `live::tests::the_brake_wall_query_finds_the_stage_s_wall`.
- Evidence (autopilot, Fiesta Rally2, `--physics physical`, release; the traces equal main's up to the finish): inside
  the stage the car never meets a wall on 504, 615 or 345 (0 steps in a wall's segments). Past the finish line the walls
  hold the car: RSF 504, driven on to the driveline's end as before, was held at 6677 m (0 m/s, 5432 steps in the
  segments, 3587 clamped, at most 0.37 m/s a step along the normal) where it used to run on to 7000 m. The autopilot
  therefore ends at the finish line's key as NGP's does (`drive_physical`; the driveline's end without one): 504 at
  38111 steps, 615 at 123272 (the old end, 22.5 km, was 2.3 km of run-out past the finish where the car left the
  ground at 30 m/s: the nearest wall strip there is 18 m off its heading, so no wall would have caught it), 345 unchanged.

## Loose tyre (`physics/car-loose-tyre`)

- `wheel::Brush::with_loose(compound, loose)`: on soil (`Surface::soil_depth > 0`) the wheel runs loose-v1
  (`loose::physical`: gravel's shear law and berm at the soil depth, snow's two stages, the flat brush on other soils),
  on hard ground the brush; on two materials at once each has its share of the load (`notes/tyre-realism.md` "Where two
  grounds meet"); one carcass state across the change, down to standstill. The contract already carried class, blend,
  wetness and soil depth (`GroundHit`, `StageWorld`): no contract change. Lateral gravel displacement at the patch centre
  (`wheel::gravel_drag`, 8 m/s cap, `notes/physical-car-validation.md`). Still omitted are snow displacement and the
  soil/hard friction blend by sink depth (the world gives the hard material's levels); on soil the tread's
  temperature grip acts only on the rubber share of the patch.
- Compound: the race's tyre kind (`boot::Race::tyre`, NGP's default for the surface: tarmac 0, gravel 4, snow 6), the
  catalogue's type for the kind sized by the spec (`car_tests::catalogue_tyres`), its loose tyre where the type has
  one. Before, every run took kind 0 (the dry tarmac tyre) on any surface. Pads keep kind 0
  on `pad-tarmac`; `--stage pad-gravel` now takes the pad's surface and tyre, and the flat plane carries the pad's
  soil depth.
- Rolling resistance per material class, the compound's (`wheel::ROLLING_RESISTANCE`): tarmac 0.0095 (rally tread,
  label class D; 0.0065 before the evidence round), gravel 0.018 (CRREL TR-10-11 MPG), snow 0.015 (guess in the
  packed-snow band), rock 0.02, grass (class 5 on soil) 0.05, the fallback and ice tarmac's.
  `tyre-evidence.md` "Rolling resistance".
- Snow runs on the snow type's loose levels; ice (material 116) takes the studded level (`tyre-evidence.md` "Ice").
- RSF 345, first 5 km, autopilot (ours/NGP s, speed RMS km/h, corner minima ours/NGP median, before → after):
  Alpine 400.8 → 394.6 / 385.4 (+4.0 → +2.4 %), RMS 2.7 → 1.6, 0.947 → 0.944; Citroën C2 408.3 → 406.4 / 396.6
  (+2.9 → +2.5 %), 2.0 → 1.8, 0.942 → 0.931; Fiesta 384.2 → 385.2 / 380.4 (+1.0 → +1.3 %), 1.1 → 1.0, 0.954 → 0.951.
  The corner minima sit at the autopilot's planned speeds on both tyres (e.g. Fiesta 360 m 81.4 → 81.2 against
  83.3 km/h): the stage metric does not see the grip. RSF 504 moved too (soil at the road edges, per-class rolling):
  times −0.5 → −1.6 %, −5.0 → −5.9 %, +0.3 → −0.5 %; off-line maxima 5.0-5.7 → 2.9-3.5 m (NGP 4.1-7.0).
- `pad-gravel` (plain, `--ct-world stage`, noise 0, accel/brake/coast/circle; ours before → after, NGP): passes
  16 → 29 of 81. Circle peak g 0.78/0.76/0.75 → 0.85/0.85/0.92 (NGP 0.86/0.90/0.91; Alpine/C2/Fiesta); coast crr
  0.006-0.011 → 0.0175-0.0198 (NGP 0.018-0.021); locked braking from 100 km/h 4.96-5.11 → 8.0-8.3 m/s² (NGP
  7.4-7.7: loose-v1's berm, which NGP's tyre has not), distance 76-78 → 46.5-48.3 m (NGP 50.4-52.2); threshold
  braking 6.4-7.7 → 7.3-7.8 m/s² (NGP 6.6-7.2).

## Twist-beam axle (`physics/golf-three-modes`)

`SuspensionKind::TwistBeam` (`rbr-car-spec` `parts.rs`): trailing arms joined by a torsion beam, as the Golf II's rear. The spec says it
with `suspension[w].kind = twist_beam`, the arm's pivot axis in `lower_arm_pivot` and `lower_arm_axis` (the line through the two
bushes), and per axle `axle_geometry[a].beam_torsional_stiffness` (N m/rad, the beam alone) and `beam_shear_centre` (a point on the
shear-centre line, parallel to the pivot axis). Sources: Heissing and Ersoy, *Chassis Handbook* (the twist-beam axle, roll steer from
the shear-centre height), Milliken and Milliken, *Race Car Vehicle Dynamics* ch. 19 (the beam's shear centre); the library has no
twist-beam measurement (`notes/vehicle-dynamics-suspension.md` does not cover the kind). `Kinematics::twist_beam` (`kinematics.rs`):
- Each wheel centre moves on an arc about its pivot axis (the rise fixes the angle; the spin axis turns with the arm), J from a central
  difference, in the table's travel scaled to the element by `motion_ratio_at_init` as the strut's.
- Parallel bump turns both arms alike and twists nothing. Roll twists the beam by the arms' angle difference: its torsional stiffness is a
  bar at the wheels, `K_t / track^2 x MR^2` N/m of element-travel difference (`build.rs`, added to a separate `anti_roll_bar`).
- Roll steer: the end sections turn by half the angle difference each way about the shear-centre line, the wheel centres shift along the
  car opposite ways by `(difference/2) x (height over that line)`, and the rigid beam yaws by `-(shift_left - shift_right) / track`;
  that yaw is applied to both spin axes (the centres' small shift is not applied). Zero with the line at the centres' height, flipping
  sign across it, linear in the travel difference. The table's second argument is the other wheel's travel (`Car::kin_arg`: the previous
  step's for the probe, the current for the pose); a strut or straight table reads a rack there.
- Tests (`kinematics.rs`): arc about the pivot (radius and rise), parallel bump gives no roll steer and mirrored sides, roll gives one axle
  yaw from both wheels and flips with the roll, vanishes at the centres' height and flips across it, single-wheel bump equals the same
  difference as a roll and is linear, J against a finite difference; rerbr-cars' `golf_spec.rs` builds the Golf's rear as a twist beam.
- Not modelled: the bushes' plan-view angle, the beam's camber change in single-wheel bump beyond the arc's, individual bush rates.
- Golf II values (rerbr-cars' `cars/vw-golf-ii-gti-16v-gra/sources.md`): the rear has no separate bar, the beam carries the old rear roll guess
  (20 kN m/rad, G); the gravel variant no longer has its own rear bar (a beam does not change with the surface).

## Published-figure front axle and static toe (`physics/golf-setup-defaults`)

- A front strut with no hardpoints (the straight table) reads `axle_geometry[0].caster`, `kingpin_inclination` and
  `scrub_radius` (`kinematics::SteerAxis`): the steering line leans back by the caster and in by the kingpin
  inclination, meets the ground a trail `R tan(caster)` ahead of the patch (R the hub's height at init) and a scrub radius
  inboard of it; the rack turns the spin axis and the hub about that line (so the camber change with steer, the
  outside wheel gaining negative camber from positive caster, and the scrub's lever follow). Camber change with travel
  stays out (the straight table has none). Cars with hardpoints keep their own solve; a car without the fields (every
  pack-built car today) builds the same table as before (`None` branch kept expression for expression).
- `axles[a].static_toe_deg` (new, `rbr-car-spec`): toe-in per wheel, positive. The straight and twist-beam builds turn
  the spin axis by the part it has over `at_init.toe`; a strut with hardpoints ignores it (its linkage closes on the pose).
  On a beam the arc's own toe at init (0.08 deg) comes on top.
- `axles[a].static_camber_deg` (`physical-camber`): the spin axis is tilted about the wheel's forward axis by its difference from `at_init.camber` (`-asin(spin.z)`, positive top out), on every table, before the toe; a strut's rod-trim solve then measures toe after the tilt. NGP packs state none (no change); AC imports differ from their reference pose by several degrees and now take their own. Golf front -2.0 -> -1.75; closeness (Golf, flat, noise 0) plain 13 -> 12 rows, experimental 11 -> 13, every metric within about 1 %.
- NGP side (`rbr-ngp-car` fill): a kept axle's steering-rod length is solved for the core's static toe beside the
  inclination for the camber (toe has no other key in a kept linkage; caster has no key, NGP's steering axis is its
  linkage's). Surfaces share the tarmac solve (gravel's own camber/toe patch values are not carried, as before for camber).
- Golf defaults and their sources: rerbr-cars' `cars/vw-golf-ii-gti-16v-gra/sources.md` (camber, toe, caster, KPI, scrub rows).

## Fidelity round: per-surface body values, anti-roll bars (`physics/car-variant-body`)

A surface file's restated mass, centre of gravity, inertia and per-corner unsprung mass are now its
variant's patch (`notes/car-model.md`): the boot loads the surface file after `common.lsp`, so those
are the values that run (the Audi quattro A2 runs 1200.48 kg on the tarmac pad, the common file's
1300.39 kg on gravel). The anti-roll bars are modelled (`suspension::anti_roll_bar_forces`): per axle
the core's rate times the difference of the corners' element travels (each wheel travel at its own
motion ratio), along the strut like the other strut forces, both wheels on the ground only.

Six cars (Audi quattro A2 AWD, Alpine A110 RGT RWD, Citroën C2 S1600 FWD, Fiesta Rally2 AWD, 911 SC
RWD, 208 R2 FWD; plain pairing, `--ct-noise 0`, rest+accel+roll, 156 metrics): before 46/156 pass
(rest 44/60, accel 0/24, roll 2/72; accel median +13.8 %, rest load_sum median 0.0 %, roll travels
median |delta| 12.2 mm); after the body values 51/156 (rest 49/60, the Audi's load_sum +8.0 % ->
-0.3 %, accel median +12.2 %); after the bars too 103/156 (roll 54/72, roll angles' median |delta|
0.0102/0.0200 -> 0.0023/0.0050 rad at 0.4/0.8 g, travels 12.2 -> 0.7 mm; accel and rest unchanged).

## Fidelity round: clutch and shifts (`physics/car-clutch-shift`)

The physical car solves the clutch, brakes and differential locks in angular impulses (`driveline/state/solve.rs`).
For each trial crank impulse the centre lock balances the two axle carrier speeds up to its limit. Each axle
shares both brakes when locked, otherwise each brake opposes its wheel's motion after the trial transfer.
Interpolation with a bisection fallback finds zero slip or the friction limit. A gearbox dropout solves again
in neutral from the same free motion. The engine and tyre models run once per step.

Capacity is the documented 1.6 x peak torque (the core
has no clutch figure - still the gap below) shaped by the pedal through a bite-point curve (dead travel
to 55% released, full by 85%, smoothstep between; `defaults.rs`). Shifts are phased: the torque cut
(zero throttle and `shift_cut` to the engine model) runs only while the gear is out (the core's latency
+ disengage), the engine falling on its own braking toward the next gear's speed; a downshift blips
(throttle proportional to the error to the target gear's speed, the sources' blip; no cut); at the
engage phase the gear engages with the clutch's capacity and the throttle passed to the model ramping
back together (out of neutral there is no cut phase - the pedal is the disconnection). A gear the lever
selects with the clutch pedal in, or takes out with the throttle lifted, has no phases: the driver's own hand and foot
time it (`shift.rs` `by_hand`; before 0.1.39 the simulated H-pattern driver's 0.4 s came on top). No flare past
the pre-shift speed and no bog under the next gear's speed in the unit test (margins 20/30 rad/s).
The test drivers (`support::Launch`, `rerbr-car-tests`' straight launches) now launch as a driver does:
revs held by part throttle at 72% of the limit, the clutch pedal worked to hold them under load with a
wheel-slip guard, no upshift until the launch is done (the revved engine over the fixed shift point at
a standstill otherwise climbs gears - found by the C2's trace).
The `support` acceleration and braking driver caps the upshift at 97% of the limit like the live launch
test. Waiting to exceed 9000 rpm left the C2 in second at 90 km/h. At 7 ms it now reaches 100 in 5.21 s
and stops in 39.95 m (`slice1::every_pack_accelerates_and_brakes`).

Eight cars spanning the layouts (Escort Cosworth, Evo II, quattro A2, Alpine A110 RGT, C2, Fiesta
Rally2, 911 SC RS, 208 Rally4; plain pairing, flat world, noise 0, accel+top+coast+brake), before ->
after: pass 24/176 -> 34/176 with NGP's clutch-help aid on, 35/176 with it off (before: 24/176
either way - the aid barely moved NGP's times under either driver, so the pairing choice is the main
agent's); accel 0/32 -> 10/32 (on) / 11/32 (off); 0-60 median +28.4 % -> +4.0 % (worst +71.8 % ->
+22.0 %), 0-100 median +20.2 % -> +12.6 % (worst +37.3 % -> +22.6 %), 0-150 median +13.8 % ->
+10.5 % (worst +23.5 % -> +19.8 %); the Escort and Evo II gain the ~0.9 s the old shift lost. Top
(9/16), coast (5/24) and brake100 (1/32) pass counts unchanged - their gaps are the tyre's and the
aero's, not the driveline's. Core gaps taken as documented defaults here: clutch capacity factor and
the bite curve, the blip gain (all `defaults.rs`).

## Fidelity round: straight line (`physics/car-straight-line`)

Diagnosed on per-step traces of both cars (`RERBR_CT_TRACE_DIR=DIR` makes `run_straight` write one CSV per
run: speed, gear, engine, clutch, pedals, per-wheel rim speed, load, spin). Same 8 cars and command as the
clutch round (plain, flat, noise 0; `911_sc_rs` for the 911), before -> after: pass 33/176 -> 38/176
(accel 10 -> 14/32, top 8 -> 9/16, coast and brakes unchanged).
- Shift latency: the core's `shift_latency` is "the delay between a shift request and the actuator
  starting", but the car cut and opened the gear for latency + disengage, 0.14-0.185 s of no drive a
  shift (the C2 lost 0.2-0.25 s per shift against NGP's ~0.09 s). Now the old gear drives on through
  the latency; the cut and gear-out run for the disengage only. Medians 0-60 +4.0 % -> -5.6 %, 0-100
  +12.6 % -> -1.8 %, 0-150 +10.5 % -> +0.3 %, 400 m +2.9 % -> -0.8 %.
- What is left in acceleration: the 2WD cars are now quicker to 60 (911 SC RS -26 %, 208 -10 %, C2 -9 %):
  NGP spins their driven wheels at 60-70 % slip through first and second (the 911's rears at 13 m/s at
  4 m/s), ours stays near the brush's peak - the tyre's. The AWD cars stay +5 % at 150 km/h: drag and
  wheel inertia, next two points (setting both to NGP's figures in a scratch run left them +1-2 %).
- Drag: NGP's drag is `0.5 (rho / 1.20407) Cd A v^2` (`car_body::downforce`, `REFERENCE_DENSITY`), so
  its `DragCoefficient` is Cd x 1.20407; the core takes it verbatim and ours applies 0.5 rho Cd A at
  rho 1.225: 22 % more drag. That is the coast's `b_free` +19.6 % (our larger wheel inertia offsets
  2 %) and its `crr` +28 % (the held drag is `0.5 x 1.204 x Cd A / m` for both cars, too much for NGP's
  true drag). Ours is the physical form; the fix is the import's unit (open below).
- Wheel inertia: the default `0.55 m_unsprung R^2` counts every unsprung kilo (upright, caliper, links)
  as rotating near the tread: 7.9 kg m^2 on the C2, an effective mass 6.9 % of the car's, where NGP's
  coast gives about 4.4 % (about 1.3 kg m^2 a wheel). Costs about 2.5 % in every gear.
- Locked braking: both cars lock the fronts and leave the rears torque-limited near the peak (C2 rears
  at 4 % slip). Our brush's locked front gives mu 0.68 at 24 m/s, 0.74 at 18 m/s (its TRL-fitted fall
  with sliding speed) against NGP's about 1.0: the plain gap is the tyre's. The brush pairing's
  remaining +10-13 % is not a clean car attribution: `ngp-brush` runs `rbr_tyre::car`, which carries
  NGP's temperatures and per-step static friction, not our car's tyre input. Fixed on the way: a braked
  wheel at exactly zero spin got no brake torque for a step (chattering 0 / 2.6 rad/s); it now holds
  while the brake can (distances +0.3 %).
- Decided and done (user, 2026-12-12): the core's `aero.drag_coefficient` is
  the true Cd; `rbr-ngp-car` imports `DragCoefficient / 1.2040719` and exports it back (the f32 read-back
  check holds on all 42 packs; `fill` writes Cd x 1.2040719). Downforce needs
  nothing: NGP's forces are newtons at its reference density. New core field `tyres[a].spin_inertia`
  (kg m², per wheel), from AC's `ANGULAR_INERTIA`; NGP packs state none (NGP's wheels are a fixed
  1.0 kg m², `vehicle-dynamics-driveline.md`), so they take the default, now 3 % of the car's mass as
  rotating mass (0.0075 m R² a wheel, the EU coast-down figure; a guess). The coast test's held drag
  (`0.5 x 1.204 x Cd A / m`) is NGP's drag exactly with the true Cd.
- Effect, same 8 cars (before = this round's first result on merged main): pass 38/176 -> 48/176.
  Coast 5 -> 14/24 (`b_free` +19.6 % -> +3.0 %: our air is ISA 1.225 against the pad's 1.204, 1.7 %;
  `crr` +28.0 % -> -3.2 %), top 9 -> 12/16, accel 14 -> 16/32 (AWD within +3 % at 100 and 150 km/h; the
  2WD cars faster, the launch traction above). Locked braking got longer: 100-0 median +30.2 % ->
  +35.3 % (911 SC RS 41.7 -> 50.1 m, the AWD cars +3-4 m), threshold +5.4 % -> +8.2 %: with a third of
  the wheel inertia the rears, which sit just past their peak under full pedal, now lock within the
  stop (the 911's in 0.4 s), so all four slide at the brush's locked friction. The physics is the
  intended one; the gap is the brush's locked friction (above). Why threshold braking moved is not
  traced.

## Fidelity round: hub kinematics (`physics/car-hub-kinematics`)

- Hub offset: core `tyres[a].hub_offset` (<- `HubOffset_NGP`, owned); the wheel centre is `at_init.hub + hub_offset
  * spin_axis`, NGP's hub position within 1e-5 m on all packs (`rbr-ngp-car` `tests/roundtrip.rs`). AC states none (0:
  AC's points are at the wheel centre); `fill` keeps the pack's where the source has none.
- Knuckle points at init (derived, `at_init`): `lower_ball_joint`, `strut_slide_axis`, `tie_rod_outer`. With the owned
  arm pivot and axis, top mount, rack end and tie rod they close a MacPherson linkage: tie rod within 1e-4 m, strut
  length within 1.5e-4 m, on every pack.
- `kinematics::Kinematics`: `(element travel q, rack travel) -> (centre, spin axis, J = d(centre)/dq, steering axis,
  d(spin)/dq)`, a table built in `build`. Sources: `Strut`, our own solve of the linkage (arm angle on the circle about
  its axis meeting the sphere about the top mount; knuckle turned about the joint-to-top line until the tie rod
  closes; root nearest the neighbour, swept out from init; J by central difference); `Straight` (the old vertical
  path at the motion ratio) where the points are missing. Grid 4 mm in q (a node at 0) by 17 rack nodes over
  1.05 x full lock; cubic Hermite in q (J is the exact derivative of the read), linear in rack. Past the linkage's
  reach the table runs straight on (`extrapolated`, < 4 nodes a corner on the packs). Unit tests: init pose, J
  and d(spin)/dq against finite differences, a smooth sweep with camber gain in bump, rack sign, the straight table.
- Travel in the element's metres: the table's travel is scaled so J_z at init is the core's `motion_ratio_at_init`
  (NGP: the centre's rise per metre of strut travel, now derived at the centre, not the anchor; it agrees with the
  linkage's own within 0.15 %; AC: 1, its rates at the wheel, on a strut filled from a pack).
- The step: the probe solves the travel where the centre stands a loaded radius off the ground, along the table's
  path. Normal load by virtual work at the contact point, `(N n + F_t) . J_c = F_element` with `J_c = J + (s x
  ds/dq) x (-n r)` (the knuckle's turn moves the contact point: the scrub and the roll centre are the contact
  point's), the in-plane force per newton of load from the last step (a lagged force amplified a 7 ms step-to-step
  wobble). The contact force goes whole to the body at the contact. Contact velocity includes `J_c q_dot`. The
  tyre's frame and `camber_sin = -spin . n` come from the table's spin axis (dynamic camber and toe).
- Spec v5 (`notes/car-model.md`): NGP's strut rates converted to element rates at import (`MR / c`), so rest
  height and wheel rate at init are NGP's formula's (`every_pack_runs_its_strut_linkage_with_ngp_s_rate_at_init`,
  168 corners, J_z within 1.7e-3 of NGP's motion ratio).
- Roll centres from the contact path (settled, 1/720 s): Fiesta Rally2 0.23 m front, 0.15 m rear; C2 0.19, 0.12;
  Evo II 0.20, 0.19 (from the centre's path alone 0.08-0.13).
- Closeness, same 8 cars, plain, flat, noise 0, 7 ms, pass by test, before -> after:
  - brake-threshold 6 -> 25/32, circle 14 -> 31/56, rest 70 -> 79/80, roll 78 -> 31/96; total 168 -> 167/336.
  - Medians (ours - NGP): rest cg height -9.5 -> +2.2 mm; circle dgdt +0.053 -> +0.007, understeer gradient
    -0.061 -> -0.009, steer09 -0.071 -> -0.019, peak g -0.048 -> -0.032.
  - Roll: our car rolls less than NGP's, roll08 -0.0040 -> -0.0123 rad. Without the in-plane term
    (a scratch run) it was -0.0060, with roll 71/96 and peak g -0.011. The roll centre the geometry
    gives carries the lateral transfer; NGP's travel force does not route it that way. This is not
    fitted.
  - Roll travels are now element travel (a measurement change).
- 1/720 s (`--ct-step 0.0013888889`): stable on the 8 cars. Pass 168 -> 164/336: brake-threshold
  10 -> 28/32, circle 10 -> 35/56, rest 70 -> 72/80, roll 78 -> 28/96.
  - Rest cg is +13 mm: the tyres hold the scrub of the settle at standstill, up to about 2 kN a side.
    At 7 ms the tyre lets it go.
  - At 7 ms the Lada VFTS settles into a step-to-step heave, loads +-1 %. The car before this round
    had it at +-0.01 %. `every_pack_builds_identically_..._and_settles` takes the two-step mean.
- Not done:
  - AC strut hardpoints: a converted car states them (`car::Axle`) but drives on the fill's fitted strut. The
    hook is `kinematics::StrutPoints`. Double wishbones are done (next section), so is the
    [live axle](#live-axle) and [multilink](#multilink).
  - Wheel mass as a DOF: done, `## Real wheels (physics/wheel-mass)` below.

## Multilink

- [Five rods per wheel](../docs/cars.md#multilink-suspension-in-physical), rigid joints. `kinematics/multilink.rs`
  solves the upright at build time by Newton steps in translation and rotation. It starts at rest and follows the
  previous centred and steered poses. A step over 0.5 rad is treated as a branch jump (guess). Unreachable travel
  and failed builds follow the double wishbone rules below.
- Travel is centred wheel rise at the stated motion ratio. Steering holds the first lower outer joint's height
  (spring seat guess). The steering rod moves along the car's y axis. Differentiating the constraints gives the
  virtual steering axis and its pitch. The column feels each force's moment about the axis plus pitch times axial force.
- [Published geometries, rig and joint checks](physical-car-validation.md#published-five-link-suspensions).
  A steered multilink uses 49 rack rows with four-point cubic interpolation to resolve leverage near lock.
  Hermite interpolation of the spin axis in travel uses centred slopes to keep camber rate continuous.
  The [bushing trial](#suspension-bushings) adds elastic motion. Individual link damage is absent. Existing cars have no `multi_link` axles.

## Suspension bushings

- [Experimental axle data](../docs/cars.md#experimental-suspension-bushings) only. `compliance.rs` sums
  reciprocal modes C = Σ v vᵀ/k at design height. `Car::bushing_response` holds the rack and spring,
  takes two incremental hub forces and moments and returns hub displacements and rotations.
  Independent wheels mirror the left model. Common axle modes use both loads about the track midpoint.
- `compliance/links.rs` uses the five link directions and holds the first lower outer joint in z (guess).
  Wishbone legs share a ball joint and a rigid pivot span. Both axial bushes carry a common translation.
  Radial displacement at either pivot turns the arm. Independent rods overstate lateral steer in the
  [reference cases](physical-car-validation.md#suspension-bushing-trial).
- The running car uses the last step's hub balance less the nominal static sprung weight. It includes
  contact, strikes, hub inertia, caliper and live axle reactions. The mount's own acceleration enters only
  the implicit step. Backward Euler solves x + τ v = C (load − M a) at the step end with point hub masses
  and τ = damping/stiffness. The hub substeps follow that displacement at the closing velocity.
  Tyres, steering leverage, wheel momentum, obstacles and wheel poses share the motion. Placement clears it.
- Guessed limits for impact loads scale the equilibrium target together at 20 mm or 0.08 rad at either
  end of a shared member, separately on independent wheels. The static rig stays linear. No change of
  compliance with travel, steering angle, damage, temperature or load history. No measured transient
  calibration, bush torsion, independent knuckle rotational inertia or column flex.

## Double wishbone (0.1.27)

An axle whose core has `kind` double wishbone, its hardpoints with the upper arm, and `hardpoints_origin` runs on its own
arms (`Kinematics::wishbone`, `Source::Wishbone`). Without one of them, or where the linkage does not close, it runs on
the table its other data gives, as before.

- Closed form: the lower arm's angle gives the lower joint, the upper joint is where the upper arm meets the knuckle's
  height, the tie rod turns the knuckle about the line of the two joints. Matches `rbr_ngp_car::linkage` (rigid-body
  Newton) to 1e-7 m and 1e-7 rad at the table's nodes (`tests/wishbone.rs`).
- Travel is the wheel centre's rise with the rack centred, scaled to the element by the motion ratio. It holds the lower
  arm, so steering at a held element lifts or drops the wheel: caster and kingpin jacking are in `J`.
- The points, static camber and toe are at rest. The table is swept from the rest pose, not from travel 0: hanging
  100 mm lower, 17 AC fronts cannot reach full lock and 3 rears cannot hang that far.
- Past the linkage's reach, or where the wheel's path is steeper than `STEEPEST_PATH` (1.6 m per m: the arms or the rod
  nearly in line), the last pose's path goes straight on, as a strut's does.
- Damage: the top mount's rise lifts the wheel in the body, its lean moves the upper arm's pivots by the knuckle's height
  over `TOP_MOUNT_HEIGHT` (0.6 m, chosen) so the camber change is a strut's; the rod shortens as a strut's.
- AC install, 431 cars: 585 of 589 double wishbone axles on their arms (measured with the AC car converter, removed 2026-12-24). The 4 others are
  R32/R34 Skylines whose tie rods bind between 79 % and 92 % of the stated rack travel. Settled on a plane, median
  (p5..p95) against AC's static figures: camber +0.13 (-0.04..+0.60) deg, was -2.11 (-3.64..-0.70) on the fitted strut;
  track 0 (-3..+2) mm, was -109 (-141..-78).
- `hardpoints_origin` is on the car's centre line and the rear axle; only its height is the pack's (`place_hardpoints`).
- NGP packs (102) and the Golf: every table bit-identical to 0.1.26.
- Converted AC cars also got their centre of gravity's height (it stood on the ground since `796dc065b`) and the hubs
  beside the body's inertia: the settled centre is within 5 mm (median) of AC's. 5 of the 431 cars
  diverge at rest, 20 before.
- Open: 41 of 581 wishbone axles keep the reference pack's helper spring, which softens AC's wheel
  rate (Escort Mk II rear 16 kN/m for 39).

## Braked wheels and the stance at rest (0.1.29)

- Outboard brakes: the caliper's torque works on the suspension through its knuckle's turn about the axle with travel
  (`Pose::spin_turn`, rad per m, from the linkage's own table; 0 on the straight path). `driveline/state/solve.rs` gives the
  torque each brake took, `advance_hubs` adds `T spin_turn` to the hub's push. With the tyre's force through the contact
  point's path this is the wheel held to its knuckle. Drive torque reacts at the final drive, on the body, as before.
- Check (`validation_static.rs` S2): 0.5 g with the wheels held pitches the Golf 0.301 deg, the textbook 0.330 (0.538 without the
  knuckles' turn). At a 0.5 pedal from 108 km/h the nose dips 0.59 deg (0.81 before), the tail rises 9.7 mm (19), loads unchanged.
- `static_camber_deg` and `static_toe_deg` are the wheels' with the car at rest, as the spec defines them. They were laid on
  the hanging pose, which the linkage then changed on the way down. `build.rs` solves both at `Corner::rest_travel`
  (springs and bump rubber under the corner's weight). A double wishbone's points are at rest already. A car that states
  neither (an NGP pack) keeps its pose.

| Golf at rest, front / rear | stated | stood before | stands now |
| --- | --- | --- | --- |
| tarmac camber, deg | -1.75 / -1.50 | -2.54 / -2.24 | -1.75 / -1.50 |
| tarmac toe-in, deg | 0.00 / 0.30 | -0.14 / 0.38 | 0.00 / 0.30 |
| gravel camber, deg | -1.25 / -0.80 | -2.40 / -1.97 | -1.25 / -0.80 |
| gravel toe-in, deg | 0.07 / 0.45 | -0.13 / 0.56 | 0.07 / 0.45 |

- A variant changes where the wheels hang, not where the body's points are: its centre of gravity is the body's. The Golf's
  gravel variant raised it by the ride a second time (60 mm). Pads and setups after the three:
  [Golf setups](physical-car-validation.md#golf-setups-0129).
- A rear strut's `static_toe_deg` is on its spin axis (ignored before: only a steered strut has a rod to trim).
- The installed Assetto Corsa cars, 270 strut axles settled on the pad: camber less the stated, median 0.00 deg, p5 to p95
  -0.01 to +0.15 (2.6 too negative before).

## Swing axle (0.1.31)

An axle whose core has `kind` swing axle and `suspension[w].lower_arm_pivot` and `lower_arm_axis` turns each wheel with its
half axle about that line (`Kinematics::swing_axle`, `Source::SwingAxle`): through the joint at the final drive and the
radius arm's mount on the body. The wheel stays square to the shaft, so camber follows ride height; an axle states no
static camber of its own. NGP has no such linkage: a filled pack keeps the reference pack's rear.

- Jacking: the outer wheel's side force lifts the car by the joint's height over the half axle's length, about 0.45 of it on
  an A110. The hub's push from the tyre was kept to at least half of the wheel's load, which cut this from 1.15 g:
  2 mm of lift at -3 deg of rest camber, 6 mm at 0 deg (the step steer's sideslip 28 deg for 15). The limit is now zero
  (`suspension.rs path_ratio`). The Golf's lowest is 0.79 of the load, so it is unchanged.
- The caliper sits on the half axle's casing, so its torque works through the casing's turn about the axle
  ([braked wheels](#braked-wheels-and-the-stance-at-rest-0129)); the shaft's drive torque reacts at the final drive, on the body.

## Semi-trailing arm (0.1.40)

An axle whose core has `kind` semi-trailing arm and `suspension[w].lower_arm_pivot` and `lower_arm_axis` turns each wheel with its arm
about the line through the arm's two bushes (`Kinematics::semi_trailing_arm`, `Source::SemiTrailingArm`): the swing axle's arc with the
line along the arm's bushes instead of through the final drive. The sweep of the line in plan sets the camber and toe the wheel gains
in bump. Static camber and toe are the axle's own (`axles[1]`), turned in at rest. The final drive stands on the body, so the shafts'
torque reacts there; the caliper's turns the arm.

- Checked against the arc in closed form (`kinematics.rs`, 0 to 25 deg of sweep) and on the Sierra (rerbr-cars' `sierra_spec.rs`): 0.39 deg of
  camber a centimetre, roll centre 131 mm. NGP has no such linkage: a filled pack keeps the reference pack's rear.
- Only equivalent [wheel modes](#suspension-bushings) can supply compliance steer here. The pivots have no individual rates.

## Live axle

A rear axle whose core has `kind` live axle and its links (`axle_geometry[1].axle_links`, `track`, `hardpoints_origin`) is one
rigid piece with both wheels (`Kinematics::live_axle`, `Source::LiveAxle`). No installed car states links, so no car drives
differently by it: the Golf, the A110 and the tests' synthetic car are bit-identical over a mixed drive (2026-12-24).

- Pose: a wheel's travel is its own centre's rise. The two rises set the axle's height and lean; its place along and across
  the car, its yaw and its pitch are what keeps the links' lengths (least squares, so a five-link's misfit is shared as
  soft bushes would; over 15 mm of it the links are said to bind and the axle runs straight). Each wheel's table is over both
  travels, with its path per metre of the other's (`Pose::other`).
- Step (`car.rs advance_hubs`): every force on a wheel works on both travels, and the two accelerations are solved
  together. The axle's mass is the two corners' `unsprung_mass`, at the wheels: its roll inertia is a little high for the
  share that is the housing's.
- Springs, dampers and stops work at their seats, `spring_base` apart (`suspension::mix`), so the springs' roll stiffness is
  `k b^2 / 2`. The anti-roll bar's rate is over the wheels' travels.
- The housing carries the final drive: it takes the drive's reaction on the wheels as it does the calipers', so the links
  decide the squat; and the propeller shaft's torque (the axle's over the final drive, an engine turning clockwise seen from the
  front) presses the left wheel down and lifts the right.
- Against theory (`tests/live_axle.rs`; the synthetic car, rear drive, links along the car 3 m long so their tilt adds
  nothing):

  | Check | Theory | Ours |
  | --- | --- | --- |
  | Roll at 0.25 g, springs 0.8 / 1.2 m apart | 1.18 / 0.94 deg | 1.16 / 0.93 deg |
  | Rear load transfer there, Panhard rod at 0.30 m | 353 / 441 N | 340 / 425 N |
  | Right to left by the propeller shaft at 502 N m | 218 N | 215 N |
  | Squat at 0.53 g, level links / links on the anti-squat line | 18.8 / 0 mm | 18.3 / -1.3 mm |

- With links 0.6 m long the shaft's effect is 10 % and the squat 12 % larger: the drive's force through them tilts with the
  axle's lean and the car's squat.
- Not done: a steered (front) live axle, a leaf spring's wind-up and side give, the bushes' own roll stiffness, damage to its
  links.

## Real wheels (`physics/wheel-mass`)

The corner's hub is a state: `q` (the table's element travel) and `qd`, with the spec's `corners[i].unsprung_mass`
(45 kg where none; a twist beam's corners as the spec states them, no split), generalised mass `m_u |J|^2`. Before,
`q` was solved each step so the centre stood at the tyre's loaded radius, the wheel was massless and the damper acted
through the full travel (`notes/physical-car-validation.md`, R2).

- Forces on the hub, along `q` (`car.rs advance_hubs`): the element (spring, helper, bump rubber, damper by
  direction, the droop strap, the anti-roll bars from the two hubs' `q`), its weight and the body's acceleration at it
  (`-m_u (g + a_body) . J`, the body's of the last step, so a falling body leaves the hub weightless), and the
  tyre's vertical force `N_t (n + t) . J_c` (the same path ratio as the body's load, `t` the tyre's in-plane force per
  newton of the last step). `N_t = max(0, F_z(deflection) - c_t d(gap)/dt)`: `F_z` is the tyre's own vertical curve
  (`Tyre::vertical_force`, the inverse of `loaded_radius`: NGP's carcass with tread, `wheel::vertical_force`), `c_t`
  `2 zeta sqrt(k_t m_u)` with `zeta` 0.05 at the secant stiffness at 10 mm (`defaults::TYRE_DAMPING_RATIO`, a guess:
  literature range low hundredths, a textbook example 0.35) against the step's ground plane (the ray's hit, a flat
  plane for the step) with the hub's velocity.
- Four semi-implicit hub substeps use the body's opening linear and angular velocities. For mean acceleration
  over N substeps the body advances at the mean of their end velocities, `v_end − Δv (N−1)/(2N)`, likewise for
  rotation. At 7 ms the damping floor is ζ 0.0065 heave, 0.0063 pitch (`notes/physical-car-validation.md` R2).
- The body: the sprung mass (the spec's less the hubs) with its CG and inertia less the hubs' (hubs at the init wheel
  centres; the spec's are the whole car's), gravity at its CG. Physical 0.1.12 applies the road force at the patch
  and `m_u (g − a_hub)` at each hub. Hub acceleration uses the previous body acceleration and angular acceleration,
  centripetal and Coriolis terms and the change in linkage velocity including travel stops. The free-flight impulse
  test in `wheel_momentum.rs` checks both transverse axes up to 90° roll. Rack motion within a step is omitted.
  `collision_body()` gives the solver the sprung mass, CG and inertia used by `apply_impulse` and `displace`.
  The inertia subtracts the hubs and the sprung mass’s parallel-axis term. `body().cg` keeps the spec CG for timing
  and comparisons (`tests/slice1.rs`, `validation_static.rs`).
- Golf roll impulse, front load difference averaged over 7 ms against 16 finer steps, fixed vs moving orientation
  in the hub substeps: 3045 vs 3756 N (19% low) and 3670 vs 3755 N (2.3% low, `tests/validation_wheel.rs`).
- Airborne tyres release the patch and keep exchanging heat with air and rim. In `tests/airborne_thermal.rs` the
  front skin cools 54.2 to 53.3 °C in 0.609 s with no road heat.
- The tyre model gets `N_t` (the hub's tyre force, mean of the substeps); `WheelRead.load` is `N_t`, so the loads sum
  to the whole weight. A hub with no state (after `place`) is put at the geometric travel under the ground at its first
  step (the old solve, once, at the tyre's deflection under the corner's load plus the hub's weight) so a placement
  starts as before. The droop end is a strap of 1 MN/m half critical against the hub from the droop stop's length
  (`suspension.rs STRAP_RATE`, a guess), the clamp 0.02 m past it; the damper's rate is the hub's `qd`, not a
  difference clamped at 8 m/s.
- Cost: 7-8 us a step of the Golf in-process on the plane (release; `validation_wheel step_cost`, `--ignored`).
- Closeness (8 cars, experimental, pad-tarmac, flat, noise 0; `/tmp/gb/packs8`): pass 369 -> 368/512, the Golf (sourced geometry, `--ct-spec`) 33 -> 34/64 (roll +2, coast crr -1; rest cg_height +5.5 mm as above).
  Roll 59 -> 70/96 (the hubs' weight and the sprung CG), brake-threshold +1, brake150 Porsche +3; down: rest 75 -> 68/80
  (cg_height: the spring now carries the sprung weight only, so the body rides 5-10 mm higher than NGP's, whose spring
  carries the whole wheel load: a physical difference, not a fit), brake100 -2 and C2's brake150 -3 (our car already
  stopped shorter than NGP: 40.6 -> 40.3 m against 42.7), lift -2 and circle -2 marginal. Autopilot, RSF 101 Autiovaara II,
  Fiesta Rally2, `--physics physical`: finishes, 73342 steps against 73363 before, no body touches.
- The tyre's vertical rate from the spec (`physics/physical-tyre-rate`): where `tyres[a].vertical_stiffness` is stated (variant and
  setup resolved), `build_core` sets that axle's tyres to a linear spring of it (`Tyre::set_vertical_spring`, on the
  brush: `Vertical::spring(k)` at catalogue pressure, scaled with pressure since 0.1.65), on every tyre path; the tyre damping (secant at 10 mm),
  `place_hubs` and `loaded_radius` follow as they read the tyre's own curve. None stated (all 102 RSF packs): unchanged,
  the 8 cars' `car-tests.csv` byte-identical. Before, our Golf (250 kN/m tarmac, 190 gravel stated) ran at the pack
  path's NGP-preset carcass solve (secant at the static load, front/rear: tarmac 333/354 kN/m, gravel 270/287; local
  tangent 292/325 and 235/262) or, with no pack files (`brush-default`, validation, `--ct-spec` without wheels), 500 kN/m.
  Golf `--ct-spec` (plain 25/64, experimental 35/64, both unchanged in pass count): rest cg_height 490.5 -> 487.4 mm
  (NGP 446.7), hub heights 3.5 mm lower front, 2.5 rear.
- Verified: statics, braking transfer, roll (S1-S3), R1, wheel hop at the quarter car's frequency and damping (W1),
  a drop and a 30 mm step (W2, W3): `notes/physical-car-validation.md`.

## Fidelity round: evidence fallbacks (`physics/car-evidence-fallbacks`)

Fallbacks from `notes/vehicle-dynamics-evidence.md` (source ids in each constant's doc, `defaults.rs`). Which of the
8 test cars (Escort Cosworth, Evo II, quattro A2, Alpine, C2, Fiesta Rally2, 911 SC RS, 208 Rally4) each reaches:
- Wheel spin inertia (no pack states one: all 8): `0.6 × m × R² + 0.1`, m = 22.3 kg × (R / 0.322)² (rally rim + tyre
  catalogue mass at R 0.322, scaled by R²): 1.08-1.37 kg m² on the 8 (was 0.80-1.06), Lada 0.79 (0.56).
- Efficiency by layout FWD 0.94, RWD 0.92, AWD 0.89 (none: all packs state 0.88-0.92).
- Dampers 4500/6500 N s/m, unsprung 45 kg, spring 30 kN/m gravel / 55 tarmac, anti-roll `K_φ / t²` with K_φ 17 000
  gravel / 40 000 N m/rad tarmac over the axle's track (none: every pack states all). The surface is the resolved
  variant's (`surfaces` gravel or snow and not tarmac: loose; else tarmac). The core's rates are along the element
  (v5), so a wheel-stated fallback enters as `wheel × MR²` (MR = J_z at init; 1 on a straight fallback table).
- Clutch bite `x² (2 - x)` over the same 55-85 % window (all 8 launches): slow onset, slope 1 at full (smoothstep's 0).
- Rolling: tarmac 0.0095, rock 0.02, grass 0.05 (class 5 with `soil_depth > 0`; ice keeps tarmac's): all 8 on
  `pad-tarmac`; `pad-gravel` unchanged. Only our car's `wheel::Brush` reads the table (`--physics experimental` keeps
  NGP's material torque): gate and same-build PASS.
- Aero: no change (no class field to pick the winged-WRC default by).
- Diffs (a fix, every car): the coupling gated on the step-start difference, so an axle a diff had held level passed
  nothing the next step and chattered at the step's period (Lada VFTS at rest). It now acts on the predicted
  difference every step; viscous takes `C |Δω_start| + preload` toward it, never past it.
- Unit tests: camber's sign per side (symmetric camber's thrusts cancel, tops-in pushes each wheel in, ~147 N each at
  2° and 4 kN), the bite shape, the default wheel inertia, rolling by class with the grass split.

Closeness, 8 cars, plain, flat, noise 0, `pad-tarmac`, before -> after (pass): rest 78 -> 70/80, accel 15 -> 14/32,
top 12/16, brake100 0/32, brake150 1/40, brake-threshold 27 -> 29/32, coast 9 -> 16/24, circle 31 -> 32/56, roll 30/96,
step-low 16 -> 17/32, step-high 18 -> 21/32, lift 6 -> 5/16, brake-turn 0 -> 1/16; total 243 -> 248/504. Medians (ours
vs NGP): coast crr -20.8 % -> +11.4 % (0.0063 -> 0.0089 vs 0.0082), threshold distance +3.1 -> +1.7 %, 0-150 -5.1 ->
-3.5 %, step-low yaw gain +22 -> +15 %, lift dr1 +51 -> +21 %, rest cg height +2.1 -> +16.1 mm. Three default cars on
`pad-gravel` (`--ct-world stage`): 78 -> 71/189 (rest 21 -> 18, circle 12 -> 10, lift 1 -> 0, step-low 8 -> 7).
- Rest cg rose 10-28 mm on 6 of 8 (bisected: the wheel inertia alone). The drop-settle leaves the tyres holding
  1.3-2.8 kN of lateral scrub a side at standstill, and the heavier wheels hold more; NGP's settles to its springs.
  That comparison predates the car-tests pad's two-second `Car::settle`, which now releases scrub twice as at
  the live start (`car_tests::run_physical_set`). For rolling height see `physical-car-validation.md` “Strut travel”.
- The live test's braked "creep" (0.0395 -> 0.0545 km/h, over its 0.05 limit, after dca37bf02's camber on the peak
  friction moved the crash 2 m on, tilt 6.5 -> 7.7 deg) is the contact solver's depth bias, not the tyre: the car
  leans on a hull 5.5-5.8 mm deep and reads `(depth - 5 mm) / 50 ms` along the normal (`rerbr_contacts::push_speed`,
  16 mm/s = 0.058 km/h at 5.8 mm) while its position holds to 0.01 mm over 4 s; the wheels hold at 0 rpm. The test
  asserts the speed against that push and the drift under 5 mm in a second.
- Heave at 7 ms (Lada VFTS, loads ±1-2 %): two causes. The diff gate above (anti-phase rear spins) and a step-period
  spin/fore-aft cycle of light wheels on the brush at standstill (explicit spin step against the tyre's stiff
  low-speed force; at the old 0.56 kg m² every 2 steps ±1.7 rad/s, at 0.79 none; Golf II and C2 cycle too at the old
  inertia once the diff fix is in). No ordering error in the spin step; a light AC wheel (< 0.6 kg m²) could show it
  at 7 ms (none at 1/720 s). After: no pack holds a step-period cycle at rest.

Stage departure (RSF 504, Fiesta, full-stage autopilot, off the road at step ~21470 since the hub kinematics): a
kick, not a drift. At step 21409 (4.0 km hairpin, 4 m/s, 2.9 m off the line) the rear-left ray met a near-vertical
face (normal z -0.004, tag 0); the probe solved the travel along it (q to the bump end) and `normal_load` divided the
element force by n . J = 0.021 (the gate was 1e-3, the floor half of it): 6.2 MN, the car at 29.8 m/s in one step.
The kinematics only moved the line onto the face; the camber-sign fix on main moved it off again (main finishes,
42084 steps), so neither was the cause. Fix: a hit more than 60° from the body's up is not ground (`suspension::
MIN_GROUND_COS`); the wheel hangs, the body's contacts meet the face. With it the hub-kinematics merge itself (camber
bug in) finishes 504 (42104 steps); this branch finishes 504 (Fiesta, 42108 steps, 294.8 s) and 345 (C2, 255175 steps).
Test `a_wheel_over_a_vertical_face_hangs_instead_of_taking_a_huge_load` (1.2 MN without the fix).

Roll (investigated, no change): our roll at 0.8 g is 1.0-1.9 deg/g (Fiesta 1.0, C2 1.1, Group A/B 1.8-1.9), NGP's
1.9-3.2 (ratio 1.5-1.9; the 3× is the delta's growth since the kinematics round). Roll centres from the settled
contact path: Fiesta 0.24 m front / 0.16 rear, C2 0.19 / 0.14, Evo II 0.19 / 0.22; the knuckle's camber turn adds
0.07-0.10 m over the centre's path. A planar instant-centre construction on the Fiesta's settled points gives 0.237 m,
the same. The packs' arms are steep: lower arm 7-13° down outward at the settled ride (20-28° at the init pose), ball
joint 0.18-0.21 m and inner pivot 0.23-0.27 m over the ground. Evidence: an average strut's roll centre 25-75 mm
(`chen-tsai-lai-2012-strut-sla-roll-centre`, 2); the Chalmers FF MacPherson CAD hardpoints: arm 2.3° down, ball joint
~0.18 m, inner pivot ~0.20 m, roll centre 51 mm (derived here); a K&C rig's rear 146 mm (`jing-2017-kinematic-compliance-test`,
type not stated); WRC roll rarely over 3° (2), a road FF model 4 deg/g (2). The ball joint height is road-typical; the
inner pivots sit 30-70 mm higher than a road car's, as a raised (gravel-height) body on the same knuckle would. So our
roll centres follow the packs' points correctly, but those points put them 2-4× a road strut's. Both rolls lie inside
the rally band (≤ ~2.5-3 deg/g); NGP's mechanism (the travel force not routed through the links) is not the real one,
and ours is only as good as the packs' arm heights. Nearer reality: unresolved by evidence; ours for the mechanism,
NGP's numbers are not ruled out. The question that would settle it is a measured rally strut's roll-centre height or
arm angle at ride height (not in the library).

Proposals (need spec fields; the driveline, steering, tyre and axle ones added in the next section):
`driveline.gearbox_kind` (paddle | sequential | h_pattern) for shift-time
fallbacks (s): paddle 0.01/0.015/0.025 up, ×1.5 down; sequential 0.03/0.04/0.05; H 0.3-0.5 total; `driveline.clutch_capacity`
(N m; road-based 2.0-2.5 × peak); `steering.road_wheel_lock` (rad, inner and outer; fallback 0.58/0.49) deriving the
arm from rack travel; world `altitude` (m) and weather `air_temperature` (K) setting ρ and the engine's air; `aero.lift_area`
or an aero class for the winged-WRC default (Cd A 0.85, Cl A -0.75 m², 70 % front); `corners[w].bump_stop_damping`
fallback (no figure); `tyres[a].vertical_stiffness` (N/m); `suspension[w].caster`, `kingpin_inclination` (rad),
`scrub_radius` (m).

## Spec fields from the evidence round (`physics/car-spec-fields`)

Added (optional, `notes/car-model.md` "Optional fields after v5"): `driveline.gearbox_kind`, `shift_time_up`/`_down`,
`clutch_capacity`; `steering.road_wheel_lock_rad`; `tyres[a].vertical_stiffness`; `axle_geometry[0].caster`,
`kingpin_inclination`, `scrub_radius`. The car reads: shift phases per direction (`driveline::ShiftPhases`), the
clutch's capacity, and on the straight table the steering arm `rack at full lock / lock` (a strut table's linkage
gives its own lock). Vertical stiffness and the axle angles: no physics use yet.
- Closeness, the 8 cars (plain, flat, noise 0): `car-tests.csv` byte-identical before and after, 256/504 pass (`--car-tests --boot --stage pad-tarmac --ct-pairing plain --ct-world flat --ct-noise 0 --ct-cars escort_mk_v,evo_ii_,quattro_a2,alpine,c2_gt,fiesta_rally2,911_sc_rs,208_rally4`). No NGP pack fills a field the car reads.
- Cars that change: AC conversions only, through the fill: their `CHANGE_UP/DN_TIME` set the shift length over the
  reference pack's phases, `[CLUTCH] MAX_TORQUE` the clutch (rally median 700 N·m against 1.6 x peak); the lock acts
  only on a straight table (not measured: no AC install here to re-import; the 5 installed specs carry none of the
  fields until re-added).

Air (0.1.48, `rerbr_car_physics::air`): temperature is the race's (`Car::set_air`, 20 °C without one) and constant over the
stage, pressure ISA's at the car's height, `101325 (1 - 2.25577e-5 h)^5.25588`, `rho = p / (287 T)`. `h` is the height in
stage coordinates, as in NGP: no stage format states an altitude. A stage that could would add it to `h` (WRC stages span
0.85-1.35 kg/m³, Mexico to Sweden). Drag and side drag follow rho, downforce rho over the 1.225 it is stated at, the
engine's inputs are the pressure and temperature. At 2000 m the synthetic engine burns 0.789 of its fuel per turn and the
coasting car loses 0.797 of its speed to the air, against rho's 0.785. At 45 °C the fuel per turn was 0.924
of the 20 °C value in 0.1.48, against rho's 0.921. With [intake heating](engine-model.md#intake-temperature)
in 0.1.62 it is 0.960 (`tests/air.rs`). At 20 °C and 0 m the engine is as before and the drag 1.7 % less.

Proposal, aero class (not implemented): the 0.65 m² Cd·A fallback stays for production-based bodies; a winged WRC
(1997-2016) default would be Cd·A 0.85 m², Cl·A -0.75 m², 70 % front (the 20 % WRC model, M). It applies only where
the core states no aero (an AC car always does; NGP packs too), so the class needs knowing only for synthetic or
sparse cars. Known by: the car's `group` and `year` (identity fields already in the core: `WRC` 1997-2016 -> winged;
`Rally2`/`Group A`/`N`/`B`/`R`/`Rally4` -> production), or an explicit optional `aero.class` (`production` |
`winged`) a source sets; the group rule as the fallback, the field winning.

## Aero and drivetrain loss on the experimental profile's evidence (`physics/gap-aero-driveline`)

Our car now rests on the evidence `Profile::EXPERIMENTAL` does, from the core and for a spec whose aero/efficiency source is an
NGP file (`source_of(..) == Ngp`; another source's figures stand as stated). In `rerbr-car-physics`: `aero::Aero::build` adds
the devices' drag `defaults::WING_DRAG` (0.074 m⁻²) × (lift area)² to the drag area (lift area = the file's downforce over
`0.5 ρ v_ref²` at our air; fit on the 2017-21 WRCs' telemetry, 1.74 m² against the files' 0.81 with 3.54 m² of lift) and takes
`NGP_DOWNFORCE_LEVEL` 0.5 of the file's downforce (hard-braking gain of nine rallies); `driveline` takes an NGP four-wheel-drive
file's efficiency as `min(file, 1 - AWD_LOSS)`, `AWD_LOSS` 0.17 (real WRCs lose 17-20 %; user 2026-11-11), two-wheel-drive files
keep theirs (8-10 %, as the profile). Evidence rows: `notes/engine-model.md` "Wheel power", `notes/tyre-evidence.md` "The
experimental profiles' aero". Not ported: the profile's `max(file, 17)` is the same rule; NGP's loss on the positive gain only
(ours loses on the overrun too, `1/η`, physical and untouched); the wings term's density (ours 1.225 against NGP's 1.204: 3.5 %
of the devices' drag). Measured, 8 cars, `experimental`, pad-tarmac, flat, noise 0: accel 14 -> 16/32, top 12/16 -> 12/16,
coast 14 -> 16/24; the Fiesta Rally2 (the only car with large downforce) coast `b_free` 0.00028 -> 0.00053 (NGP 0.00054), the
AWD cars' t150 -4.4 % -> -1 % median. What is left: the Fiesta's 0-60 (ours 0.6 s slow, a launch gap before this change) and
its 60-150 sections 5 % slow; the 8 cars' t60 median -15 %. Coast terms at 100 km/h (m/s²; both sides declutched, so no
driveline term on either): Fiesta Rally2 (AWD) rolling 0.093 / 0.087, aero 0.413 / 0.416 (ours / NGP); 208 Rally4 (FWD) rolling
0.090 / 0.085, aero 0.217 / 0.213: aero agrees within 1.5 %, rolling stays 5-7 % high (the tyre's).

## Fidelity round: transient handling (`physics/car-handling`)

Traces: `RERBR_CT_TRACE_DIR` now also writes each pad run (`<n>-pad-<kind>.csv`: pose, sideslip, drive, controls, body
yaw rate, per wheel load, rim speed, kinematic slips, forces, travel and contact forward speed). NGP and experimental
use the tyre's active flag to reject stale airborne samples. Spin, rim speed and longitudinal force are forward
positive on both sides. Slips use contact velocity and rolling speed at tyre evaluation, before brush camber
correction. Total aligning moment and disc work are unavailable on those two profiles (empty CSV fields).
- Test error (fixed): each car's lift probe picked its own share of peak g, so the two cars ran different circles (Escort
  Mk II: NGP steady only at 0.6, ours at 0.9; the "snap" rows, dr1 18.7 vs 0.07, were 0.9 against 0.6 of the limit).
  Ours now probes from NGP's accepted share down, and NGP re-runs at ours where ours is lower (`probe_lift`).
- Bands: lift and brake-turn are ±20 % with floors of 1 deg/s (dr1) and 0.5 deg (db1); a share of NGP's near-nil
  change left 0.013 deg/s. Brake-in-turn compares at one deceleration (ISO 7975, since
  `physics/car-live-verify`): NGP brakes at 0.4, ours at the pedal (≤4 runs, secant) giving NGP's mean deceleration over
  the first second within 2 %, row `decel1`. 8 cars (plain, flat, noise 0): ours' pedal 0.36-0.48 (NGP's 5.4-7.1 m/s²
  matched within 1.9 %); dr1/db1 passes 2/16 before and after (C2 and Escort db1 → 208 dr1 and Escort db1). The FWD/AWD
  rows stay far (Fiesta Rally2 dr1 −0.6 at 0.40, −22.2 at 0.45, NGP +3.7): the inside front's lock (below) is steep
  in the pedal. Left as they are: roll (absolute from the pose, the same sign on both;
  travels from the straight datum), the understeer gradient in fraction of lock per g.
- Engine (fixed, `rbr-engine` `curve`): the idle governor pulled at its clamp above idle, −0.35 peak torque on top of
  the coefficient's braking (C2 at 5450 rpm: −105 N·m against NGP's −35). It now only adds torque below idle.
  NGP's closed-throttle term is the same `B · peak · ω/limit` (`engine_output::torque`, ÷1.05).
- Driveline (fixed): the efficiency multiplied the overrun's torque too, so the wheels gave the engine less power than
  it absorbed; on the overrun the wheels now give the crank torque ÷ η (unit test fails without it: 131 J lost against
  137 J the engine absorbs).
- Circle `verdict`: ours 1 is understeer (no spin); NGP's seven RWD cars oversteer at the ramp's limit (β peak
  8.6-10.9° against ours 3.4-4.5°). Lateral load transfer front share at 0.6-0.9 of the limit: NGP 0.41-0.48, ours
  0.51-0.56 on 8 cars (static front shares equal). About half is the roll centres' geometric transfer (front RC above
  rear on most packs; with the jacking term zeroed in a scratch run ours is 0.47-0.51, roll 80 % of NGP's against
  55 %); the rest is NGP's own load path (traced below). No change: the mechanism is physical, the arm heights are the packs'.
- Lift after (same share): RWD within the floors (Escort II 0.46/0.07, Fiat 0.23/0.50, BMW 0.63/1.78 deg/s); FWD/AWD
  rotate 40-60 % of NGP's (C2 2.2/5.3, Fiesta Rally2 1.9/8.1). NGP's lift also slows the car 20-45 % more (C2 1.89
  against 1.39 m/s in 1 s, same engine term): its extra drag on the overrun is not found; with that and the LLTD,
  NGP's tuck-in is larger. Before the governor fix many FWD rows matched by the error.
- Brake-in-turn (FWD/AWD, ours −10..−15 deg/s against NGP's +1..+7): the inside front runs away to lock. 208 Rally4 at
  0.4 pedal: both inside fronts reach slip −0.15..−0.19 by 0.2 s; NGP's holds there, ours locks by 0.8 s (front axle
  lateral force falls, yaw 26 → 12 deg/s). Cause: the brush's force past its peak falls to the sliding friction (locked
  μ 0.75-0.79 at 12-25 m/s, below); NGP's stays near 1.0-1.1. Tyre's (`brush.rs`), not changed here.
- Locked braking (brake100 0/168), traces: all four wheels locked on the Fiesta Rally2 in both cars; decel ours 7.5-7.7
  m/s² (μ 0.75-0.79) at 25-12 m/s, rising to 0.87 at 8.5 m/s and 1.2 at 3.5; NGP 10-11.8 (μ 1.0-1.2). C2: ours μ
  0.79-0.82 against NGP 1.0-1.08; 911 SC RS: 0.75-0.78 locked (0.92 before its rears lock) against 1.08-1.16. The gap is
  the brush's sliding friction alone.
- Roll centres (no change): no measured rally strut RC or arm angle in the library (Mitsubishi's Evo IV/V
  information revises the front lower arms "to optimize the front roll center height" and lowers the rear's, no
  figure; the 208 Rally4 guide gives none). Jacking at 0.8 g on the ramp: mean
  element travel −1.1 (C2), −3.2 (Escort II), −1.8 mm (Fiesta Rally2), the body rising a few mm; NGP's struts extend
  0.7-1.1 mm. A small rise, the size a 0.15-0.25 m RC gives.

42 cars, `pad-tarmac`, plain, flat, noise 0, before (12-12 copy) -> after: 1379 -> 1386/2646 (52.4 %); lift 22 -> 21/84,
brake-turn 7 -> 16/84, step-low 105 -> 104/168, all else equal. `pad-gravel` (Alpine, C2, Fiesta Rally2, `--ct-world
stage`): 78/189. Full stages, `--physics physical --autopilot`: RSF 504 Fiesta Rally2 finishes (42033 steps), RSF 345
C2 finishes (251896).

## Lateral load transfer decomposed (`physics/car-load-transfer`)

Our car's wheel load is `N = (spring + damper + bar − F_t · J_c) / (n · J)` exactly (`Probe::normal_load`), so each
axle's `ΔN = (N_out − N_in) / 2` splits into those terms. Steering ramp at constant speed, 7 ms, flat, a scratch dump of
the step's terms (not committed). The split closes to under 1 N, and `Σ ΔN t / (F_y h)` is 1.001-1.008. NGP's split comes
from the `RERBR_CT_TRACE_DIR` ramp trace (loads, strut travel, and roll since this round), as a diagnosis only. NGP's
elastic is `(k + 2 a) Δq / MR_init` (its `k_ngp q / c` through the import's `MR / c`), and its "geo" is what is left.
Units are ΔN in N at 0.8 g, front / rear.

| Car | ours ΔN | spring | bar | geo (RC m) | damper | ours share | NGP ΔN | NGP elastic | NGP rest (RC eq m) | NGP share |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| C2 S1600 (FWD) | 1454 / 1168 | 532 / 342 | 302 / 588 | 614 / 233 (0.156 / 0.117) | 7 / 5 | 0.555 | 1099 / 1393 | 1445 / 1431 | −346 / −38 (−0.095 / −0.021) | 0.441 |
| Alpine A110 (RWD) | 1317 / 1587 | 518 / 674 | 604 / 736 | 186 / 165 (0.059 / 0.049) | 10 / 13 | 0.453 | 1153 / 1563 | 1383 / 1646 | −230 / −84 (−0.076 / −0.026) | 0.425 |
| Fiesta Rally2 (AWD) | 1653 / 1394 | 509 / 596 | 356 / 424 | 784 / 369 (0.183 / 0.138) | 5 / 5 | 0.543 | 1216 / 1628 | 1603 / 1733 | −387 / −105 (−0.086 / −0.038) | 0.428 |

- The gap (ours − NGP front share) splits as: our geometric term, then NGP's negative term, then the elastic split.
  C2 +0.111 = +0.095 + 0.069 − 0.053; Alpine +0.031 = +0.008 + 0.033 − 0.011; Fiesta +0.116 = +0.087 + 0.057 − 0.028.
- NGP's negative term is its load path. NGP loads the strut by the tyre force along the knuckle's slide axis
  (`derive::strut_rate_factor`), and that axis leans inward. So a lateral force compresses the outer strut and relieves
  the outer wheel: a roll centre below ground. The slide axis alone (`at_init.strut_slide_axis`) predicts −0.066 / −0.022
  (Alpine), −0.036 / −0.003 (C2) and −0.050 / −0.030 m (Fiesta). What is left of NGP's residual is not traced (steer,
  caster, MR over travel). Ours is the SAE roll centre (`chen-tsai-lai-2012-strut-sla-roll-centre` §II.A). The table's
  Fiesta front at q = 0, 0.365 m, matches a hand instant-centre construction from the hardpoints, 0.369 m. The roll
  centre falls about 2.9 mm per mm of element travel, and the car settles at q ≈ 0.065 m.
- Elastic split, rigid body (`k t²/2J² + a t²/J²` per axle): 0.446 (Alpine), 0.491 (C2) and 0.470 (Fiesta). Ours
  measures 0.448, 0.459 and 0.455; NGP 0.457, 0.505 and 0.479. The front tyres take ours' larger front ΔN in series, so
  the front struts see less roll. NGP's rear does the same. This follows from the geometric split, not a separate term.
- The inputs, checked: the step's spring and bar rates (Δforce/Δq) are the spec's exactly (Fiesta 62152 / 65468 and
  22851 / 24006). The MR/c conversion is applied once, at import; the build uses the core figure. The bar's wheel roll
  stiffness `a t² / J²` equals NGP's `a_ngp t² / (c MR)` at init. Bump stops and helper springs are not engaged at
  0.8 g (the rates are linear through the window). The jacking from longitudinal force is under 9 N. Unsprung mass is
  no term in either car (since `physics/wheel-mass` the physical car's hubs have mass; the unsprung share of the transfer is the hubs' weight at their height).
- Roll at 0.8 g, ours / NGP: C2 1.08 / 1.96°/g, Alpine 1.57 / 2.09, Fiesta 1.00 / 1.96. The elastic moment is
  0.59-0.86 of the total in ours and 1.12-1.17 in NGP.
- Verdict: no error found in our car and no change. The remaining gap is NGP's below-ground load path, which is not a
  physical roll centre, against our kinematic one.

## Braking decomposed (`physics/gap-braking`)

Locked braking from 100/150 km/h, `experimental` pairing, flat, noise 0, `RERBR_CT_TRACE_DIR` traces of both sides (Alpine
RWD, C2 FWD, Audi quattro A2 AWD, VW Golf). Both cars lock all four wheels within 0.1-0.7 s; the terms:

| Term (Alpine, 0.5-1 s into the 100 km/h stop) | ours | NGP | Verdict |
| --- | --- | --- | --- |
| Wheel load sum (incl. downforce) | 12.6 kN | 11.8-12.6 kN | same weight; front share 0.59 both |
| Front/rear load under braking | 3.7/2.6 kN | 3.8/2.2 kN (noisy) | pitch transfer agrees within the noise |
| Brake torque, front/rear | `max_torque` per wheel (μ_mid·P·A·R) | cold pad μ 0.38 → 0.445 over 600 K, speed fade | model difference (below) |
| Locked deceleration | 7.3 m/s² (μ 0.74) | 8.8 m/s² (μ 0.95) | **the gap: the tyre's locked μ** |
| Aero, rolling, engine (clutch open) | not a term of the gap | | declutched at 1.0 pedal on both |

- Cause 1 (fixed): the car handed the brush the world's kinetic friction (pad tag 37: 1.04) next to the static one (1.30).
  The brush's sliding μ_C is already fitted to published locked-wheel data (the pack compounds calibrate at a unit
  surface) and NGP's hook feeds the static grip to both (`notes/tyre-evidence.md` "Grip"). So the
  material's kinetic over static (0.8) was counted twice: locked μ 0.74 against 0.95, and the same fall past the peak in
  every sliding wheel. The car now passes the static level as the one grip (`car.rs`, test
  `the_tyres_get_the_surface_s_static_friction_as_their_grip`).
- Before → after, the 8 cars (Escort Cosworth, Evo II, quattro A2, Alpine, C2, Fiesta Rally2, 911 SC RS, 208 Rally4):
  brake100 0 → 23/32, brake150 4 → 13/40, brake-threshold 30 → 31/32, brake-turn 9 → 9/24 (unchanged: its cause is not
  the grip level). Distance medians 100 km/h: ours +17 % → −3 %.
- Model difference, not changed: NGP's pad friction follows the disc temperature (0.38 at 0 °C, 0.445 at 600 °C, falling
  to 0.01 at 800 °C) and fades with rolling speed (`engine_driveline/brake.rs`); our spec has the mid value only. A cold
  NGP brake makes less torque for the first 0.3-0.6 s, so the Audi's fronts roll near the peak (12.9 m/s²) while ours
  lock at 0.25 s (ours 40.2 m, NGP 37.6 m). A disc temperature model is the brakes' "later" item.
- Model difference, not changed: from 150 km/h the sign of the remaining gap goes both ways (Escort/Evo ours +5 %, Alpine/
  Fiesta/911 −6..−7 %), with ours 0.5 m/s² harder at 35-40 m/s and level at 5 m/s. The hook runs the tyre's thermal model
  (the surface heats in the slide, the rubber grip with it); the car's tyre input has no temperatures (`wheel.rs`: "left
  out against the hook"). The tyre model is shared and not changed here.

## Roll and pitch against experimental (`physics/gap-roll-pitch`)

Ramp trace at 0.4 and 0.8 g (`RERBR_CT_TRACE_DIR`; the pad dump now also carries `hz` wheel-centre heights over the
flat pad, `cx`/`cz` car-frame centres, and the straight dumps pitch, roll and travels), `--ct-pairing experimental`,
Alpine (RWD), C2 (FWD), Fiesta Rally2 (AWD) and the Golf pack. Elastic ΔN = `(k + 2a) Δq / (2 MR)` from the spec's
spring and bar rates and the traced strut travel Δq; geo = ΔN − elastic; RC equivalent = geo · t / F_y,axle (F_y by
yaw balance). Units are 0.8 g, front / rear.

| Car | roll08 ours before / after / NGP (rad) | ΔN ours / NGP (N) | elastic ours / NGP (N) | RC eq ours / NGP (m) |
| --- | --- | --- | --- | --- |
| Alpine | 0.0223 / 0.0245 / 0.0267 | 1334 / 1233, 1578 / 1536 | 1120 / 1207, 1368 / 1453 | 0.074 / 0.009, 0.056 / 0.022 |
| C2 | 0.0152 / 0.0168 / 0.0221 | 1476 / 1303, 1163 / 1233 | 766 / 1065, 865 / 1101 | 0.185 / 0.062, 0.128 / 0.056 |
| Fiesta | 0.0141 / 0.0153 / 0.0213 | 1666 / 1444, 1393 / 1467 | 824 / 1093, 972 / 1256 | 0.211 / 0.088, 0.133 / 0.067 |
| Golf | 0.0216 / 0.0238 / 0.0294 | 1615 / 1375, 1206 / 1361 | 929 / 1152, 1071 / 1298 | 0.171 / 0.056, 0.056 / 0.026 |

- Error fixed (a): the corner's loaded radius was asked at the spring force alone, so the bar's share of the load
  never deflected the tyre (outer tyre 0.5 mm too high at 0.4 g on the Golf; the tyre's roll share was 3 mm against 6).
  The radius is now also solved at spring + bar (`Car::bar_forces`, two refinement passes); test
  `the_hub_follows_the_tyre_deflection_at_the_load_with_the_bar` fails on the old code. Tyre vertical compliance now
  agrees (outer-minus-inner hub height −6.0 mm ours, about −5.9 NGP once its anchor is moved by `HubOffset`).
- Roll stiffness closes: elastic moment ratio NGP/ours equals the roll ratio within 1-2 % on all four cars (springs,
  bars, tyre in series are not the gap).
- Model difference (b), the remaining gap: NGP's equivalent RC is 0.01-0.09 m, near the hub path's (`J.y/J.z · t/2`:
  Alpine −0.007/0.021, C2 0.095/0.080, Fiesta 0.133/0.085, Golf 0.092/0.021), ours 0.06-0.21 m (contact path). NGP's
  `Q = J·F` takes the lateral force on the hub path and leaves out the contact patch's swing with camber (`turn × r`,
  `suspension::Probe::j_contact`), which the SAE roll centre (`chen-tsai-lai-2012-strut-sla-roll-centre` §II.A, as cited above) includes.
  Ours measured from the trace agrees with the kinematic table (C2 front 0.185 against 0.156 table at load).
- Pitch: absolute pitch at 0.4/0.8 g fails mainly on the rest offset (rest pitch ours −0.0016 / +0.0048 / −0.0047 /
  +0.0093 against NGP −0.0023 / +0.0041 / −0.0058 / +0.0085, inside the rest test's ±5 mm), so the metric is not a
  gradient; the cornering change is +0.0008..0.0012 ours against ≈0 NGP, ours' front axle rising 1.4 times as far as
  NGP's under jacking, the same larger-RC cause. Not changed; the metric as change from the straight datum would
  separate the two (as `travel` does).
- NGP's wheel solid sits at the spec's `hub` (the anchor after `place_hub`), 38–51 mm outboard of the
  centre `hub + hub_offset · spin`. The recording lacks that offset. `NgpRef::wheels` restores it from the
  live tyre definition for the contract's centre reads, including the rest metric and pad traces. The port
  still adds `hub_pos × hub_force` at the anchor plus the tyre's own torque. Ignoring the offset in the
  physical build worsened roll (51/96 against 60/96 on eight cars). See
  [the load-transfer comparison](physical-car-validation.md#tyre-centres-and-roll-moments-0116).
- CG and RC hand check, Fiesta Rally2: front RC at q = 0 from the hardpoints (arm pivot line ∩ perpendicular to the
  strut at the top mount, line from the patch to the centre line) 0.3757 m at our contact (0.3887 at the anchor's);
  the table's 0.3711 m. CG height at rest 0.4530 m; front hubs 0.1232 + 1.1329 · 0.0466 − 0.3094 + 0.32 = 0.4534 m.
- 8 cars, experimental, flat, noise 0, before → after: roll 57 → 60/96; circle 47/56, step-low 27/32, step-high 24/32,
  lift 15/16, rest 75/80 unchanged.

## Tyre catalogue (`physics/tyre-catalogue`, 2026-12-16)

The physical car's tyres are now the catalogue's (`notes/tyre-catalogue.md`, `data/tyres/`): the race's kind picks the type
(0, 1 dry tarmac; 2 wet; 3 gravel hard; 4, 5 gravel soft; 6 snow), the spec's per-axle width, radius, rim and tread
width size it (a pack's tread width gives the section by the type's tread ratio; a stated `vertical_stiffness` still sets the
spring; what is not stated: the type's reference size), no per-car
fit to NGP's tables. A `--car-spec` car drives gravel now. `--ct-tyre catalogue` runs the closeness with it
(plain, experimental and the stage test); the default there stays `brush-ngp` (the `brush` attribution pairing too), so
before and after compare. Snow since `physics/snow` ("Snow" below).

- Size bench (`rerbr-tyre-model` `size_response`, rim 0.19 m): peak μ, Cα and k_z now follow size (4 kN, R 0.28: μ_y 1.041 /
  1.067 / 1.094, Cα 63 957 / 68 359 / 73 046 N/rad, k_z 239 / 286 / 341 kN/m at widths 0.16 / 0.20 / 0.25; R 0.31
  1.082 / 1.109 / 1.137 and 70 979 / 75 834 / 81 000), trail falls with width (24.1 / 21.6 / 19.3 mm).
- Closeness, 8 cars (`/tmp/gb/packs8`, pad-tarmac, flat, noise 0, pairings all), `brush-ngp` → catalogue, pass of 512:
  experimental 368 → 305, plain 285 → 295 (brush pairing unchanged). Experimental by test: brake100 23 → 0/32, brake150
  15 → 0/40, circle 45 → 30/56, lift 13 → 7/16, brake-turn 9 → 8/24, step-low 27 → 25, step-high 24 → 22; rest, roll,
  accel, top, brake-threshold, coast unchanged or ±1. Mean ours/NGP (experimental): stopping distance 0.98 → 0.81 (decel
  1.02 → 1.23), circle peak g 1.009 → 1.065, steer09 1.013 → 1.127, step-low yaw gain 1.046 → 0.984, step-high 1.007 → 0.933,
  step-high overshoot 0.88 → 1.33, lift dr1 0.79 → 0.48. The braking jump is the default compound's kinetic level (1.04
  on the pad, `brush-ngp` 0.84: `notes/tyre-catalogue.md` "Open"), carried unchanged.
- Golf (rerbr-cars' `cars/vw-golf-ii-gti-16v-gra`, `--ct-spec`, 64 metrics): experimental 35 → 29, plain 25 → 20; stop 41.9 → 34.0 m
  (NGP 43.3), peak g 1.181 → 1.204 (1.19), step-low yaw gain 213 → 202 (168), overshoot 2.0 → 4.0 % (2.4).
- `pad-gravel` (plain, flat, 4 cars Alpine, Audi, C2, Golf pack; accel, brake, circle, step): 36 → 39/128 (brake100 ours/NGP
  decel 0.85 → 1.03, circle peak g 0.945 → 0.987).
- Autopilot, Fiesta Rally2 (`--physics physical`, 400000 steps): RSF 101 gravel finishes, 73352 steps (73342 before),
  no body touches; RSF 504 tarmac finishes, 42940 steps (42136 before) with 411 body touches (364 on props, deepest
  0.057 m; 11 before): the car runs the mid-stage hairpin wide (4.3 m off the line, nearly stopped at step 21875); not
  diagnosed (likely the lower slip stiffness, 85 kN/rad at 4 kN against `brush-ngp`'s 117 for the same car).
- Golf handling report (2026-12-17, `notes/physical-car-validation.md` "Golf handling, rear stepping out and tipping"): a full pedal at the Golf's front share 0.75 locked the rear first and spun the car; 0.78 now (S; 0.80 locks the fronts in a turn sooner). The headless physical autopilot takes `--plan LAT,BRAKE` and prints per-wheel tread temperature and grip, wheel-off steps by wheel and lateral g, and the body's tilt; `examples/handling_probe.rs` runs the closeness manoeuvres and a tilt table on any spec. Static rollover of the Golf (tilt table): 50-52 deg on tarmac (SSF 1.34, 1.23 g), 46-48 deg on gravel; its peak grip is 1.18 g.
- Golf `--ct-spec` on gravel (stage test RSF 345, first 5 km, catalogue `rally-gravel-soft`, the spec's 155/90-15 gravel tyre): finishes the 5 km in 408.0 s against the Golf pack's NGP 395.4 s, off-line max 1.45 m (NGP 1.41); was refused before. RSF 504 (tarmac) 246.7 s against 260.0.
- Validation suite unchanged (it runs `default_tyres`); `scripts/test.sh` on the five crates and `scripts/gate.sh --quick` PASS.

### Tyre temperature (`physics/tyre-temp`)

The catalogue's tyre tracks a temperature (`notes/tyre-catalogue.md` "Tyre temperature", `data/tyres/SOURCES.md`). The grip effect is
ON (`tread::GRIP_FROM_TEMPERATURE`, user decision 2026-12-17; off 2026-12-16): grip is the type's curve of the tread's
temperature (the makers' working windows). Stiffness stays at the calibration point. Tyre reports: `Car::tread_reports`,
printed by the physical autopilot with the discs. The tyres start at 35 °C (0.1.33, `tyre-catalogue.md` "Stage temperatures"; the closeness tests' at their type's reference,
grip 1, in 20 °C of air). Closeness 280/512 with it on and off, no flip
(`notes/tyre-catalogue.md` "Tyre temperature").

- **HUD and wear** (`physics/tyre-wear`, 2026-12-17): the HUD's tyre part reads the car's state, filled from `Car::tread_reports` (our tread's
  temperature as both the surface and the tread value, because NGP's displayed value is the temperature its grip follows
  and ours follows the tread; the grip factor; the middle of the window as the optimum; the worn share as the wear). The tyre
  has a wear (`tread::Tread::worn`, abrasion from the patch's frictional work, coefficient set to match Hankook's 13-14 %
  per WRC gravel stage), shown in the HUD and set back by `Physical::place` (a start or a restart) to what the stage started
  with. Since 0.1.33 the grip falls with it and a championship carries it. Numbers, design note and sources: `notes/tyre-catalogue.md` "Tyre wear",
  `data/tyres/SOURCES.md`. A restart now resets the tyres' temperature too (they kept it before).
- Heating (`physics/tyre-heat`): the tarmac tread ran 30-50 °C because a five-minute stage puts 385 kJ into 16 kJ/K, the skin was tied to the
  tread (203 W/K, now 25), the tread to carcass was 13 W/K (now West & Limebeer's fitted 88 W/K) and the brake discs' radiation did not reach the tyre
  (now `Tyre::rim_heat` from `Disc::radiated`, `tread::RIM_SHARE`, 0.4 since the tread deformation heat, set to match Pirelli's pressure rise; `notes/tyre-catalogue.md` "Tread deformation"). Autopilot, Fiesta Rally2, tread °C at most:
  RSF 504 45 (was 38), RSF 159 71 (49), RSF 179 72 (40), gravel 345 72 (35). Driver intensity does not heat the tread (the road takes the skin's heat); the grip reads the tread node alone (Pirelli measures in the tread). Details and the budget: `notes/tyre-catalogue.md` "Heat budget". Grip stays off.
- With the grip effect on (measured before it was switched off), autopilot, Fiesta Rally2: RSF 504 tarmac tread 30-50 °C, grip factor 0.900-1.000 (mean 0.926: below the RA7 window of
  50-90 °C, so about 7 % of grip is lost); RSF 345 gravel soft 30-35 °C, 1.000; hard 30-36 °C, 0.900-0.960. The level is
  set by what is modelled (friction and rolling heat only), see the note's finding.
- With the grip effect on from a cold start (2026-12-16, replaced by the preheated start), closeness, the 8 cars (plain, flat, noise 0, `--ct-tyre catalogue`, before the temperature → after), pass of 512: 281 →
  260 (off: 281). By test: brake-threshold 32 → 13/32 (the pad's tyre starts at 30 °C, grip 0.9: stops longer), brake100 0 → 7/32,
  brake150 12 → 18/40, circle 40 → 25/56, step-high 20 → 16/32, accel 9 → 11/32, rest 69 → 71/80; the rest equal. NGP's
  tyres on the pad start at 337 K (full grip), ours cold: the short pad tests see the start, not the tyre's steady state.

## Snow (`physics/snow`, 2026-12-17)

The physical car drives snow stages (`physical::drivable`, the launcher's refusal gone). Snow is soil: the catalogue's
`rally-snow` (kind 6) on loose-v1 with its snow share, as on gravel. On hard ground (no soil) the catalogue's brush now
takes the experimental tyre's two ice rules (`notes/tyre-evidence.md` "Ice"), in `wheel.rs`:

- A studded tyre (`studded` in its file, the snow types) has the studs' level in its ice row, 0.77 braking (0.85 until 0.1.44) where
  the others have the ice's 0.10. Inferred ([tyre-realism.md](tyre-realism.md); no rally-stud measurement open).
- Below a static friction of 0.55 the slip stiffnesses fall with it (`brush::low_mu_stiffness_factor`, Svendenius's
  fits), on the type's own stiffness (the experimental tyre's floor at NGP's slope is not used). Not on soil.
- Bare ice (0.10, the tyre at its reference size, 15 m/s): the tarmac tyre peaks at 0.0945 at 4° (measured 4-5°; at
  the tarmac stiffness it slid whole by 1°), the gravel tyre 0.099 at 4°, the studded snow tyre 0.83 at 5.75°
  (`wheel.rs` tests). No surface reaches 0.55 on tarmac or gravel: 504 and 345 autopilot traces are byte-identical
  before and after. The ice on the winter tarmac stages (565, 614) is not run on a stage: they do not boot by RSF id.

Results (Fiesta Rally2 unless named, `--physics physical`, tyre 6):

- Stage closeness (`--ct-tests stage` now 504, 345 and 615 Kaihuavaara, first 5 km, `--ct-tyre catalogue`): corner
  minimum speeds on 615 ours over NGP's median 0.993-1.002 (504 0.990-0.998, 345 0.981-0.996); times Alpine 238.2 s
  against 246.8, Citroën C2 267.8 (NGP stuck at 3941 m after 4 recoveries), Fiesta 294.9 against 240.4 (a crash at
  4.2 km, then the autopilot holds second on the limiter for the rest: its learnt-ratio wheelspin hold).
- Autopilot whole stages: RSF 162, 389 and 531 finish; 615 ends 150 m before the finish, the car going straight
  off at 30 m/s where the drive line turns and falling past the ground (an autopilot line, not the tyre).
- The 4.2 km crash on 615: braking at 0.8 locks all four wheels on the snow (no ABS), the locked fronts do not steer,
  the car runs 2-3 m wide, is thrown off the road's edge (6 g) and lands against a bank.

## Ground steps on gravel: the probe tree and the edge rays (`phys-ground-steps`, 2026-12-18)

Found by damage phase 4 (`notes/physical-damage.md`): on RSF 345 the wheel force spiked at fixed places (RSF 345 at 2477 m,
x -937 y -1393) at 7 ms and 1/720 s alike. Cause, two things on our side of the query, neither a ledge in the stage:

- **The ground tree's branch boxes do not hold their children.** `node_walk` (the leaf walk of `seg_test`) rejects a child
  whose box misses the query box; in the stage's probe tree 4.5 % of the child links (RSF 345: 330256 links, 14840 over
  1 cm, 7427 over 1 m, the worst 59 m) have a child past its parent's box, so a thin query (our ray's box is a vertical
  segment, 0 wide) loses the leaf under it: a strip of "no ground" (RSF 345 at x -1551.8..-1551.1, 0.7 m wide, 40 m long;
  at 2477 m a lattice of 1-20 cm cracks) where the faces are (brute force over all 165129 leaves finds the face, 0.62 of the
  ray down, in a leaf whose own box holds the point). The wheel then sees no ground for 13-19 steps, falls to its droop, and
  meets the same plane 0.1 m lower: the "ground step". NGP's wheel probe walks a 0.4 m box around the hub (`query_box_faces`,
  the wheel tuning's `fill`), which hides most of it, so its drive of the same metres was clean. Fix: `TreeBounds`
  (`collision/mesh.rs`, built once per `StageWorld` at its first ground query, the tree being static) holds every branch's
  true bounds (the union of its children's; leaves' boxes are exact: 0 of 165129 leaves have a face outside; kept on
  the `Runner`, so every `StageWorld` (one per frame in a live drive) shares them: 40 ms on RSF 345 once per boot, 14 ms on
  RSF 504; the live `the_physical_car_drives_live_in_place_of_ngp_s` on RSF 504 answers in 357-360 us against main's
  359-361 us, 4900 answers), and
  `node_walk_bounded` walks by them. `ground_hit` and `ground_triangles` (the body's contacts and the props use it) take it;
  NGP's own `node_walk` is untouched (`gate.sh --quick` PASS). Widening the box instead (0.1, 0.4, 1 m) shrank the strip
  (14, 6, 0 cells) and was the way the cause was found; exact bounds equal the 1000 m box (same peaks, 0 misses) with no
  constant.
- **Ground that is not one plane under a wheel** (a bank's foot and crest): `rerbr_contacts::slope`, since 0.1.47
  (`notes/physical-damage.md`, "Wheels against rocks and kerbs").
- **A wheel whose centre ray finds no face takes its tyre's edge rays' contact** (`suspension::cast`). NGP casts three
  rays from the hub and the two carcass edges (the hub moved along the axle by half the carcass width) and, with no
  centre hit, takes the mean of the two edges' contacts (one where one hits) (`ground_probe`). Ours takes the hub centre
  ray, then the same two edges at half the tread width (our corner's `width`; NGP's `CarcassWidth` is not in the core),
  mean point and mean normal of both, the one's where one. Costs nothing where the centre ray hits (the pads, the stage's
  road: byte-identical, below). NGP's half-radius quirk for a single edge hit is not copied.

Evidence (`--physics physical --autopilot --damage realistic`, Fiesta Rally2 pack and our Golf spec car, whole stage or
60000 steps; "before" is main with the phase-4 summary; peaks as a share of the load rule's thresholds, top mount / hub / rod,
and wheel-steps over them; tyre and strut peaks and the steps where a wheel's ground vanished then came back come from a
temporary instrument of `car.rs`, removed):

| Run | Before | After |
| --- | --- | --- |
| 345 Fiesta, whole stage (finish reached both) | 2.12 / 0.65 / 2.09, over on [15, 0, 6]; body touched the ground on 1 step | 0.49 / 0.24 / 1.00, over on [0, 0, 1]; 0 touches |
| 345 Fiesta, 60000 steps | tyre 303 kN, strut 63 kN, 162 vanishes | tyre 31 kN, strut 14 kN, 0 vanishes |
| 345 Golf, whole stage (finish reached both) | 3.48 / 0.64 / 1.50, over on [15, 0, 3]; 12 touches | 0.66 / 0.27 / 0.71, over on [0, 0, 0]; 0 touches |
| 345 Golf, 60000 steps | tyre 155 kN, strut 79 kN, 150 vanishes | tyre 20 kN, strut 14 kN, 0 vanishes |
| 504 Fiesta / Golf (finish reached both) | tyre 17.1 / 14.3 kN, strut 13.9 / 13.1 kN, 2 / 3 vanishes | the same peaks, 1 / 2 vanishes (37121 -> 37117 steps) |
| 615 Fiesta (the autopilot leaves the road) | 2.91 / 0.79 / 7.33, over on [15, 0, 51]; 2 tyres cut, stuck at 109239 | 1.18 / 0.51 / 2.36, over on [4, 0, 29]; 0 cut, runs the 500000 steps |
| 615 Golf | ends at step 27244 "fell through the ground" | the same (below) |

NGP's drive of RSF 345's first 4.6 km: 0.30 / 0.32 / 0.28, none over (phase 4). Ours is at 0.49 / 0.24 / 1.00 on the whole
stage: the top mount's above NGP's by 1.6 times, one rod wheel-step at 1.00. The load rules are on (`WHEEL_LOAD_RULES`;
`notes/physical-damage.md` "Switched on"): the clean runs end with every wheel word under 0.05. The steps of the plane over 5 cm that remain (615:
9 of 60000 steps, 0.05-0.23 m, at (-962,-89), (-970,-52)) are the stage's: a ditch a metre deep and a bank at 45 deg
(`MAP` of the ground by vertical rays there), where a kerb or a rock step must hit. 504 on tarmac: the physical autopilot
trace, Fiesta Rally2, 2000 steps, `--trace-speed --trace-wheels`: byte-identical to main (the pads' closeness test,
`--car-tests --stage pad-tarmac --ct-world flat --ct-noise 0`, Fiesta Rally2, Alpine A110, Citroen C2: `car-tests.csv`
byte-identical to main).

**The Golf's "fell through the ground" on RSF 615 (step 27244) is not the ground query, nor a prop.** The ground is 1.67 m
under the car at the end (a vertical ray from the centre of gravity down 600 m, and eight rings of rays around it, find faces
at 246-247.6 against the car at 248.98): the car is in a 2 s flight, and the autopilot's rule (`FALL_STEPS` 300 steps with
every wheel off the ground and sinking over 3 m/s) names the flight's descent a fall (message left as it is). The launch,
logged from the contacts at step 26936-26940 (the drive of before the load rules, which change the drive): the body's box
meets a 45 degree face of the stage's ground mesh at (-199.8, 30.9, 245.46), normal (-0.05, 0.71, 0.70), where the road's
flat faces (normal z 0.99) lie at the same point (the foot of a bank on the road's edge), at 19.4 m/s along the road (v =
4.6, -18.8, 1.3). The solver's impulse is (-4184, 14407, 9279) N s, 17.6 kN s on 990 kg: its direction is the normal's plus
the friction along the face (down the slope), the normal part 20 kN s against a closing speed along the normal of 12.7 m/s
(restitution about 0.25); the car leaves at vz +7 m/s, and a second face contact (normal z 0.96) adds 1.5 kN s. So the
launch is a ramp met at speed, and the contact response is consistent with its normal; no prop is involved (the six prop
touches of the run are 10 kg props at (-940, 607) and (-229, 1164), impulses under 150 N s). Not a contacts bug.

Tests: `rbr-physics` `tests/exact_batch.rs` `the_bounded_walk_finds_a_leaf_a_short_branch_box_hides` (a tree whose branch box
ends short of its leaf: the plain walk finds none, the bounded walk the leaf, none in the gap, the far leaf);
`rerbr-car-physics` `tests/ground_cracks.rs` (a crack 8 cm wide under a wheel's centre ray: the wheel stays on the ground at
its load for a second; a gap 1.2 m wide: off).

## Spec fields per subsystem

Core has (v5, `rbr_car_spec::car`, `parts`) / missing for the physical car. A "missing" field today sits in `ngp.*`
(name given) or nowhere.

| Subsystem | Core has | Missing |
| --- | --- | --- |
| Body | `mass`, `inertia` (roll, pitch, yaw), `cg`, `reference` (frame), `wheelbase` (derived) | collision shape (boxes, `ngp.*`); products of inertia (none in packs) |
| Suspension | per corner `suspension[w]` strut geometry (`lower_arm_*`, `top_mounts`, `rack_end`, `tie_rod_length`, `platform_height`, `axle_inclination`, `at_init` pose with the knuckle points `lower_ball_joint`, `strut_slide_axis`, `tie_rod_outer`, derived `motion_ratio_at_init`); `corners[w]` `unsprung_mass`, `spring_rate`, `spring_free_strut_length`, helper spring (span, rate), `bump_stop_length`, `droop_stop_length`, effective `bump_stop_rate`, `bump_stop_damping{,_rebound}`, bump/rebound/fast damping (strut lengths along the strut from its foot, the aligned core); `axles[a]` `anti_roll_bar`, fast rebound | the droop stop's rate and force (`DroopStiffness`, 600000 in every pack, still `ngp.*`), the bump rubber's progressive wrapper shaping, where each rate acts is settled for the strut terms and the anti-roll bar (along the strut, per metre of element-travel difference, modelled since the round above) |
| Steering | `steering_wheel_lock_rad`, `rack_travel_per_turn`, `road_wheel_lock_rad`, `rack_axis`, rack ends and tie rods; front `caster`, `kingpin_inclination`, `scrub_radius` (AC); `assist` (force feedback only) | column inertia and friction (FFB), an assist that follows the torque or the speed |
| Tyres | `tyre_radius`, `tyres[a]` size and `spin_inertia` (v4), `hub_offset` (v5), `vertical_stiffness` | pressure, mass (the wheel the car fits; the tyre's physics is the library's, decision 2); `rbr_tyre::Wheel` today is NGP's tables (`CrnMyFct_L`, ...) and its `ForceInput::grip` NGP's static friction |
| Surfaces | (world, not car) | the tyre's friction per surface class: NGP's `SFric`/`WetSlope` per tyre type; a world-or-tyre decision (questions) |
| Engine | `torque` curve, `idle_rpm`, `rev_limit_rpm`, `inertia`, `displacement`, `brake_coefficient`, `inlet_area`, `torque_cut`, `turbo` (derived view) | cylinders and compression (the engine library's class rules from folder/group/year); `rbr_engine::Params` is built from the core in `rerbr-car-physics` (the NGP runner still fills it from the image for `experimental`) |
| Driveline | `layout`, `gear_ratios`, `reverse_ratio`, `final_drive`, `efficiency`, `gearbox_inertia`, `rear_torque_split`, diffs (`kind`, `preload_torque`, `scale_torque` for a mapped diff, `lock_power`, `lock_coast`, layered `lock_throttle`/`lock_brake`/`lock_speed`), shift times (phases, whole-shift up/down, `gearbox_kind`), `clutch_capacity` (AC) | clutch inertia and bite (none in packs), wheel and shaft inertia, drop gear, shaft compliance |
| Brakes | `pad_friction`, per wheel `effective_radius`, `piston_area`, `max_pressure` front/rear (so bias) | handbrake (pressure, which wheels; `ngp.*`); disc temperature is built in (`brakes.rs`, constants graded in `vehicle-dynamics-evidence.md`), the pad curve a fixed one, not yet a spec field |
| Aero | `drag_coefficient`, `frontal_area`, `downforce` (front, rear at 150 km/h) | positions, ride height and yaw dependence (later) |
| Controllers | none | the VCU's part the player sees: clutch help, auto shift, anti-stall; ABS/TC where a car has them |

## Order of work

Growth by fidelity: a minimal complete car first, then measure, then raise the subsystem furthest off.

0. Slice 0, pure moves (bit-exact: `gate.sh` PASS, `same-build.sh` SAME): done 2026-12-10 — `rerbr-car-contract`
   (`CarControl`, `CarPose`, `WheelPose`, re-exported where they were; the traits come with slice 1; `CarControl::ngp`
   stays in gameplay as `control::ngp`, it takes gameplay's `Filtered`); `rerbr-tyre-model` (`brush`, `loose`,
   `thermal`, `bore`, `calibrate`, `tuning`), `rbr-tyre` keeping `lib`/`car`/`fit` (NGP's hook) on it; the
   `cargo tree` check in `rust-check.sh`.
1. Slice 1 (one worker): `rerbr-car-physics` with a minimal car on a flat plane, no world: rigid body (mass, inertia,
   cg), four corners with a vertical spring-damper at the `at_init` hub (the strut's rate and damping as given, bump
   stop at a guessed travel), steering by the rack travel at full lock through `at_init` toe (no linkage yet),
   `rerbr-tyre-model`'s brush with one documented default parameter set and a constant friction, a torque-curve engine, the
   gearbox and final drive, open diffs, brakes from `Brakes::max_torque`, drag and downforce. Tests: the namespace test and
   lint; settles at rest on all 42 imports (no NaN, loads sum to weight); straight-line acceleration and braking on a plane
   against NGP's `car_pace`/`brake_test` traces of the same cars. Output: a table of the 42 cars' deltas.
2. Core gaps for slice 1's worst offenders (likely ride height and the tyre): add the fields, map them in `rbr-ngp-car`
   (round trip kept: `cargo test -p rbr-ngp-car` and the init trees bit-equal).
   Alignment after slice 2 (architecture check 2026-12-11; each brings the code back to the rules above):
   - The engine through `rbr-engine`'s `Model`, as the crate table says: the car's data (curve, inertia, idle,
     limiter) from the core, the model (curve, realistic) the library's, like the tyre (decision 2). Slice 1's own
     curve engine and its idle and engine-braking guesses go. Done 2026-12-11: `curve` in `rbr-engine` (curve × throttle, the core's brake coefficient tapering from the limit, the idle hold), `Params` built from the core in `rerbr-car-physics` (`BuildOptions.engine`, default `realistic` since the live engine round); new core fields `brake_coefficient`, `inlet_area`, `torque_cut` (mapped in `rbr-ngp-car`, round trip kept) and `turbo` (derived from `EngineType_NGP` bit 0); 42-car pad median 0-100 +22.2 % -> +21.3 %, braking unchanged. The shift's flare/bog (the cut through the whole shift with the clutch open; Escort Cosworth and Evo II losing 0.9 s on 0-100) closed in the clutch round below (order item 5).
   - The core's strut terms in the core's own meaning: lengths along the strut between its mounts, not NGP's strut
     coordinate (`platform_height + travel`, the free length offset by the helper's minimum, the axle values that
     override the corner's at NGP's init); one bump-stop rate and damping per corner; a mapped diff's scale torque
     its own field, not `preload_torque` read differently by kind; the lock curves layered like the other setup
     values. NGP's coordinates convert in `rbr-ngp-car` (round trip kept), so an AC or other importer fills the
     same fields without NGP's frame. Done 2026-12-11 (`physics/align-core`):
     strut lengths from the foot (main spring zero, helper span, bump/droop lengths), the helper's minimum length
     left verbatim in `ngp.*`, one effective bump-stop rate/damping/rebound per corner, `scale_torque`, layered
     lock curves; round trip and init trees bit-equal on the 42 packs, the physical car's pace unchanged but for
     float rounding amplified at the launch (a 1e-7 m perturbation moves it as much).
   - The contract says its frames as they are: the world and body frame is the game's (z up, the car drives along
     body -Y), not ISO 8855; the spec's ISO car frame converts at the car's build. Typed shift requests in
     `CarControl` in place of NGP's flag bits come with contract item 6. Done 2026-12-11 (docs in `rerbr-car-contract` `lib.rs`/`traits.rs` now say the game's frame as `pose.rs` proves it; no type change).
3. Contract items 1-4 in `rbr-physics`/`rbr-standalone` (bit-exact, same-build SAME); `rerbr-car-tests` with the pad
   manoeuvres over the contract and the noise floor: done 2026-12-11 (see "Slice 3 state" above; items 1-4 were
   already done, `rerbr-car-tests` and `--car-tests` built here).
4. `--physics physical` headless on pads and stages (ground query, progress); the stage runs join the report.
   Done 2026-12-11 (see "Slice 4 state" below): headless `--autopilot` stage runs and the `stage` closeness
   test. `--live` waits for item 5.
5. Fidelity rounds: the strut linkage (the pose functions as kinematics tables from the core's geometry), diffs by kind,
   clutch, the VCU's player-facing part, then whatever the report ranks furthest off. The linkage goes behind one
   kinematics interface in `rerbr-car-physics`: `(element travel, rack travel) -> (hub pose, J = d(hub)/d(travel),
   steering axis)`, the force path through `J` (not a fixed direction; the force-path work measured NGP's fixed one
   7.6-16.2° off). Backed by a table built at build time from whatever the core gives: hardpoints (AC, solved), the
   fitted strut (NGP's geometry), or published figures (motion ratio, camber and toe curves); the car's step reads
   the table only.
6. Contract items 5-6, `--live`, the launcher switch; AC cars from their core.

## Slice 1 state (built on `physics/car-slice1`)

`rerbr-car-physics` drives on a flat plane through the contract: rigid body (core mass/inertia/cg), four
vertical spring-damper corners at the `at_init` hubs (core rates/damping as given), rack steering about the
init toe, the brush at one default parameter set and the surface's friction, a torque-curve engine, a
slipping clutch, gearbox/final drive, every diff open (slice 1, whatever its kind), brakes from
`Brakes::max_torque`, drag and axle downforce. Semi-implicit Euler at 0.007 s. Values the core lacks are
documented defaults in `crates/rerbr-car-physics/src/defaults.rs` (spring free length/travel limits and
bump-stop engagement, steering-arm length, clutch capacity and slip, closed-throttle braking, shift times
where absent, wheel inertia, rolling resistance, the brush set, plane friction); slice 2 turns the worst
into core fields. Tests: bit-identical with/without namespaces after 1000 steps and a 3 s settle (loads
sum to weight within 1%, no NaN) on all 42 RSF packs, plus synthetic-car accel/brake/steer; `rust-check.sh`
and `gate.sh` PASS.

Measured against NGP on the flat pad (`--stage pad-tarmac`, flat-out; brakes declutched at full pedal,
wheels locked; `car_pace.py` definitions, launch-aligned; CG height from the trace's car position):
0-100 ours is slower by a median 23% (worst Toyota Celica ST185 +49%, best ~+2%), 100-0 longer by a median
16% (worst Audi quattro A2 +41%), CG height higher by a median 18 mm (-8..+54 mm). The acceleration gap is
the launch and the open diffs (NGP's locked centre diff and slip-controlled launch are not in slice 1) and
the shift/clutch losses; braking is the locked-wheel friction level. Full per-car table from the slice-1
run is in the worker report (ours: `examples/pace`, NGP: pad traces as above).

## Slice 2: ride height (built on `physics/car-slice2-ride`)

The strut terms are core fields now, stored as the source states them along the strut, layered by surface like
`platform_height`: `corners[w]` `spring_free_length` (`SpringLength`), `helper_spring_min_length`,
`helper_spring_length`, `helper_spring_rate`, `bump_stop_pos` (`InnerBumpRubberPos`), `droop_stop_pos`
(`OuterBumpRubberPos`), `bump_stop_rate` (`BumpRubberStiffness`), `bump_stop_damping` (`DampingBumpRubber`), and
`axles[a]` `bump_stop_damping`, `bump_stop_damping_rebound` (`BumpStopDampingBump/Rebound{Front,Rear}_NGP`), all
mapped both ways in `rbr-ngp-car` (`cargo test -p rbr-ngp-car` and the init trees bit-equal on the 42 packs,
`gate.sh` PASS). `suspension[w].motion_ratio_at_init` is a derived view beside `at_init`: the hub's rise per
metre of strut travel fallen there (the pose function 10 mm either side of the rest travel; 1.05-1.30 across the
42 cars, not the strut axis's vertical component, about 0.98). The corner converts wheel travel to strut travel
by that ratio (linearised at init) and takes the strut force's vertical component (by the strut axis at init)
as the load; spring and helper follow NGP's step (the helper in series while the main force is below its
span), the bump rubber engages at its position in the `platform_height + travel` coordinate with the axle
setup's rate/damping overriding the corner rubber's where one is given, and the travel limits are NGP's clamp
(0.05 m below the bump position, 0.02 m above the droop position). The droop stop's force is not modelled
(the wheel hangs at the clamp), nor the bump wrapper's progressive and 0.3 shaping of its damping. Documented
fallbacks remain only for a core that states no strut terms (AC, synthetic cars), never per car.

Measured as slice 1 (42 cars, flat pad): CG height median +18 mm (-8..+54) becomes +4 mm (-15..+39), mean
absolute error 17 to 9 mm; 0-100 is unchanged (median +23 %, worst +49 % Celica ST185) and 100-0 nearly so
(median +17 % to +18 %, worst +40 % to +42 % Audi quattro A2), so ride height was not the acceleration or
braking gap. The remaining CG error is mostly the tyre radius the probe uses: `EffWheelRadius` where NGP's
loaded radius is its carcass plus tread less deflection, which differ by up to 45 mm (Lada VFTS, Escort Mk II,
Twingo R1 carry the worst of it, correlation 0.76 across the 42); that belongs to the tyre section, still
waiting on its decision. The linearised ratio adds about +3 mm (the true ratio falls about 6 % from init to
loaded), and the trace's CG is printed to 2 dp.

## Slice 2: diffs by kind (`physics/car-slice2-diffs`)

- Physical 0.1.12 heats each brake from the applied impulse and the mean absolute spin over a linear
  opening-to-final speed path. A locked axle shares the impulse in proportion to brake capacity. A wheel
  held stationary dissipates zero. `wheel_momentum.rs` checks the same isolated stop at half and full pedal.
- Physical 0.1.11 subtracts the change in each wheel’s spin angular momentum from the external angular impulse
  on the car, on the ground and in flight. The wheel axes follow rack and suspension travel at both endpoints.
  Body rotation transports their mean momentum at the opening angular velocity. Rolling resistance contributes
  an external couple. Engine and gearbox rotation have no modelled axis. Golf tests in `wheel_momentum.rs`
  compare braking, throttle and a steering step in flight against coasting.
- Physical 0.1.10 uses the same normalised live shares for shaft speed and impulse in both directions. A lost
  axle reduces transferable crank torque capacity by its original share (model choice). A locked axle with
  one surviving shaft keeps its full share. The coupled tests in `driveline/state.rs` exercise brake reversal,
  shared static braking, lock and clutch synchronisation, gear dropout, handbrake release and overrun energy
  across all shaft masks at 1/720 s and 7 ms.

The driveline now honours each diff's kind from the core (`DiffKind`, with the mapped lock's throttle,
brake and speed curves added to the core and claimed in `rbr-ngp-car` from the tarmac default setup's
control-unit maps; round trip and init trees bit-equal). Physical model, semi-implicit at 0.007 s: open
locks nothing; locked is rigid (the impulse that equalises its outputs' speeds that step); torque-biasing
is a slipping clutch between its outputs of `max(preload, x/2 x |carrier torque|)` (a bias ratio
`(1+x)/(1-x)`, x its power or coast share; NGP floors the transfer at the preload); viscous couples in
proportion to its end-of-step speed difference above the preload, solved with the brakes and clutch (coefficient `lock_power x peak torque x` a documented default in
`defaults.rs`). A diff that states `viscous_torque`, its torque at 100 rpm between the shafts it joins, follows the square root of the
difference instead (0.1.40; the centre's shafts turn at the final drive times the wheels); mapped locks up to its preload torque (`*DiffMaxTorque`) times
the largest of its throttle, brake and speed map values. Every coupling passes torque from the faster
output to the slower, never past equal that step (`driveline`'s unit test). Left-foot centre maps stay in
`ngp.*` (the VCU round). The centre diff's handbrake release is in the core (`driveline.diffs.centre.handbrake_release`, a setup value from `CenterDiffHandbrakeRelease`, 1 or 0.5 in the installed packs; absent: never): the centre coupling is off from that pull, as NGP's VCU zeroes the centre lock (`vcu/locks.rs`), so an AWD car's rears lock on the handbrake (Lancer Evo II; with it coupled they dragged the fronts).
Handbrake torque: a pack's import derives it (pad friction x `MaxHandbrakePressure` x the tarmac setup's `HandbrakePercentage_NGP` x rear piston area x radius, as NGP adds it to the rear pedal pressure; a gravel or snow setup's smaller percentage is not in it); a core without one gets 3x the rear service torque at its own balance, before the setup's (G: the 8 installed packs set 2.2-3.8x, `defaults::HANDBRAKE_OVER_REAR_SERVICE`). At 1x the rears sit at the tyre's grip peak and never lock (`tests/handbrake.rs`). The straight-line test driver holds the start heading
(`support::hold_straight`): without it the 911 SC RS, in 50 % rear wheelspin with its rear diff locking,
yawed into a spin no driver would leave uncorrected.

Slice 2 merged, on the same 42-car pad comparison against slice 1: CG height median +18 mm -> +4 mm
(-15..+39, mean absolute 17 -> 9 mm); 0-100 median +23.2 % -> +22.3 % (worst Celica ST185 +48.9 % ->
+48.1 %; the mapped-centre Xsara WRC and Focus improve most, +21 % -> +14 % and +29 % -> +13 %); 100-0 median
+16.6 % -> +18.4 % (worst Audi quattro A2 +39.9 % -> +29.4 %; the viscous-centre AWD cars brake longer, GC8
+18 % -> +24 %). On a uniform pad the diffs move little total force: the launch is clutch-bog limited (engine
speed falls to a few hundred rpm as the gear engages, where NGP's slip-controlled launch holds it up; that
aid is gameplay's, decision 6), so the comparison's 0-100 still measures NGP with its launch aid against
ours without.

## Slice 2: tyre (`physics/car-slice2-tyre`)

The tyre is no longer part of the car: `rerbr_tyre_model::wheel` is the car-neutral interface (`Tyre`,
`Input`/`Force`/`Surface`, signs as the car takes them), implemented by our brush (`Brush` on a
`BrushCompound`: `fit` calibration, carcass lateral stiffness, vertical solve, per-class friction); NGP's
tyre behind the same interface was measured once (the `ngp` row below) and removed by the user's revision
of decision 2 (our car runs our models only). The
car takes four tyres from the caller (`build_with`'s `BuildOptions.tyres`; `default_tyres()`, the default, is the brush on the default
compound) and queries each tyre's loaded radius at the corner's quasi-static spring force, placing the hub
there (two probes a step; carrying the deflection across steps limit-cycles). Corner radius is the fitted
outer radius (carcass + tread, derived in the core; the pack geometry `rbr-car-spec`/the Tyre blocks'
`CarcassRadius_NGP`/`TreadDepth_NGP`/`TreadWidth_NGP`, claimed per wheel in the surface files, round trip
bit-equal), else `tyre_radius`; corner width is the tread width, else `width`, else 0.20 m. A pack wheel
without a boot comes from `rbr_tyre::pack` (the pack's stated values over the DLL preset scaled by the car
ratio and `Performance_NGP`²; verified exact against probed wheels on four cars).

Pace (`examples/pace.rs --tyre brush-default|brush-ngp`, the `ngp` row from the removed wrapper, 42 cars, pad flat-out and declutched locked
braking from 100 km/h; NGP side regenerated with the slice-1 method, t100 within 0.01 s of the slice-1
table):

| tyre | 0-100 median (worst) | 100-0 median (worst) | CG median (range) |
| --- | --- | --- | --- |
| brush-default | +22.4 % (+48.4 %) | +7.9 % (+13.9 %) | -10 mm (-35..0) |
| brush-ngp | +21.7 % (+49.7 %) | +27.6 % (+33.2 %) | -11 mm (-36..-1) |
| ngp | +22.9 % (+43.4 %) | -1.1 % (+5.4 %) | -11 mm (-36..-1) |

The 0-100 error is the car's on every tyre (the launch is clutch-bog limited, above); braking error is the
tyre's: with NGP's tyre the car's brakes and weight transfer are right (-1.1 %), the brush's locked-wheel
fall is the gap (its calibration matches NGP's peaks, not its locked slide). CG sits 11 mm low (was +4 mm
with the `EffWheelRadius` hub radius): per car the shift is (Eff - outer) + penetration, so the game's hub
height lies between the fitted outer radius deflected and Eff deflected — an open question for the radius
the hub placement should query. Left out: wet behaviour (loose-v1 since `physics/car-loose-tyre`, "Loose tyre" below; the NGP adapter has no soil, thermal or wear, and its sticking state omits
the camber growth term).

Rolling resistance (`physics/tyre-rolling`): the brush returned it as a drag force on the car, which the
wheel's spin torque (`-R × forward`) then cancelled — a declutched car coasted with ~no rolling resistance
(coast 0/126 in the first full run, above). It is now the tyre's moment on the wheel
(`wheel::Force::rolling_moment`, `-coeff · load · radius` opposing the spin), added to the wheel torque in
`driveline`; NGP's own form. The coefficient is the compound's (the default and the `brush-ngp` compound
both carry 0.0065, the EU label class-A drum bound; NGP's tyre tables state none — `notes/tyre-evidence.md`
"Rolling resistance"). Six cars spanning the layouts (plain pairing, `--ct-world flat`, before/after):
coast pass 0/18 → 4/18, fitted held-drag crr median ours 0.0019 → 0.0081 against NGP 0.0064 (each car gained
0.0062..0.0065, the coefficient); top-speed median unchanged (+0.3 %), 0-100 median +17.7 % → +18.6 % (the
launch gap, unchanged in kind). What is left of the coast gap is not the tyre's: `b_free` did not move
(ours median 0.00038 against NGP 0.00032, both runs), a pre-existing aero/driveline residual for the aero
round. The experimental hook is untouched (NGP's step applies its own surface rolling torque outside the
patch forces): `rust-check.sh` and `gate.sh` PASS.

## Decisions (user, 2026-12-10)

1. The bar: the tolerances above with `max(band, 3 x floor)`; close enough = 90 % of car x metric pass and no car fails a
   whole test. Recalibrated after the first measurements.
2. Tyre: not part of the car (revised by the user 2026-12-11; was derived at import into the car's spec). The tyre
   is a model of our physics library: every car runs on any of our tyre models (the brush on any compound,
   the loose tyre later). The spec states the wheel the car fits (size); the run picks the tyre model and
   compound. Published parameters later. Revised by the user 2026-12-11: our car runs our engine and tyre models
   only; NGP's tyre and NGP's engine stay in bare RBR+NGP physics, kept separate and working (NGP's tyre wrapper
   `rbr_tyre::ngp` is removed). Car-against-car comparison on one tyre: our car and NGP's both on our brush
   (`ngp-brush`).
3. Surface friction: split. The world gives the material (class, wetness, looseness); each tyre compound gives its
   friction per material class (a pair property, as NGP has it).
4. The contract lives in its own crate, `rerbr-car-contract`, and the physical car does not depend on `rbr-physics`:
   the compiler keeps it off NGP's port, and it builds and tests without it (revised by the user 2026-12-10; was
   `rbr_physics::car` with a lint). The tyre models' physics splits from NGP's hook for it (`rerbr-tyre-model`).
5. Collisions with objects: the world's solver, the physical car as an entity (contract item 5). Revision
   proposed, pending the user's confirmation: the world's reads with our own finder and solver
   (`rerbr-contacts`), not NGP's (see "Body contacts").
6. Driving aids (clutch help, auto shift, anti-stall): car-neutral, in gameplay.
7. Metrics ported to Rust in `rerbr-car-tests` (one source, cargo-tested); run as `rbr-standalone --car-tests` for now,
   the boot to a library later.
8. `physical` stays a dev profile until it passes the bar (a hidden launcher switch to feel it early is fine).
9. Force feedback (user, 2026-12-11): the physical car drives only our own force model, the one from the tyres
   (`--ffb-tyres`, Settings > Experimental; `rbr_input::ffb`), fed from our car's tyre forces; NGP's force feedback
   is not carried to it. Its settings (strength, inverse, smoothing, linearity, per-surface and per-car sensitivity,
   the pause menu's page) and the road's texture work for it as for NGP's car (2026-12-15, "Live drive").

## Resistive forces (`physics/resistance`, 2026-12-16)

- Aero drag acts on the air's velocity across the body (no wind): forward by the core's Cd·A, sideways by a side drag area, each
  ½ρ·CdA·v|v| along its body axis at the centre of gravity (`aero::forces`). Side area = `defaults::SIDE_CD` 1.1 (a bluff body
  broadside, Hoerner 1.05-1.3, D) × `SIDE_FILL` 0.75 (a hatchback profile in its bounding rectangle, D) × the body box's length ×
  `BODY_HEIGHT` (~4.6 m² for a 4 m car); no core field. Zero sideslip: the forward term to the bit. The centre of pressure stays at the CG
  (no source for its height), and no downforce pitch/yaw tables (no data). Evidence in `notes/vehicle-dynamics-evidence.md`.
- Rolling resistance gains `f2 v²` on hard classes (`wheel::ROLLING_SPEED`, Bosch radial fit via Wong eq. 1.1, +0.0013 at 50 m/s;
  [Rolling resistance](tyre-evidence.md#rolling-resistance)); the catalogue's tyres carry it; NGP's hook does not read it.
- Closeness (8 cars `/tmp/phys-resistance-packs8`, pad-tarmac, flat, noise 0, catalogue, `all`; before -> after): experimental
  302 -> 298/512 (top 12 -> 10/16, coast 17 -> 15/24), plain 291 -> 289, brush 320 -> 318; Golf `--ct-spec` 29/64 / 24/64 / 29/64
  unchanged. The losses are marginal metrics NGP's speed-free rolling torque sets: top's t90_98 (Alpine ratio 1.02, C2 1.06 of
  tolerance, +0.01-0.03 s), coast crr +0.0002 (median ours 0.00910 -> 0.00929 against NGP 0.00818). vtop ratio to NGP 0.9985 -> 0.9984.
- Autopilot (Fiesta Rally2, physical): RSF 504 finishes in 43535 steps (42897 before; body touches 899 against 420 of the steps),
  RSF 101 in 73315 steps, off the line at most 0.5 m. The touch count is the hairpin's, not the drag's: every run touches only there (steps
  20900-22300, x -1509..-1497, y 2560..2564, 6 m/s at the first touch, then standing 4-5 m off the line against props at under 1 m/s, where
  both forces are below 0.1 N/kg) and the count is how long it sits stuck. With main merged and neither change it is 800; side drag alone 404,
  rolling speed term alone 442, both 1510 (a run off the road); scaled (side, f2): 0.01/0 519, 0.5/0 402, 2/0 439, 0/0.01 919, 0/0.5 428, 0/2 1539,
  0.5/0.5 1669, 0.01/0.01 858. No monotone trend in either: a chaotic hairpin outcome (the same unexplained wide line as the 411 above), not a fault of the forces. Gate `--quick` PASS 84084/84084.
