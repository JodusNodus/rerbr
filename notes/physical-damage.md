# Physical car damage (ours, design)

Design (2026-12-18); milestone step 4 of `physical-car.md`. Phases 1 to 4 are built (below); the rest is design. Value rule as elsewhere: D cited, G
labelled guess, S setup; the game's damage rules are taken as data and rules (the convergence decision), not as
physics to fit.

## Today

- NGP path: the game's damage, ported bit for bit (`notes/physics.md` "Damage", `rbr-physics` `car_body/damage*`):
  an impact on the car's collision samples raises one of 64 body zones (spread to linked zones) and runs that zone's
  part tables with `level threshold x impact` drawn ±10 %; a part fires above its own threshold (radiator 1500/2000,
  differential 1400, driveshaft 2000, starter, water pump, brake circuit, top mount 3000, oil pressure 5000, gearbox
  wear 1000-2000, lamps 50, windscreen 10/100). Engine kill above 11000 (NGP x a per-car factor) at level 3. Plus NGP's
  over-rev health, the head gasket roll, hub and top-mount loads, gear wear per shift. Levels Off/Safe/Reduced/
  Realistic (thresholds 0/0.2/0.7/1.0). No punctures (NGP's "lost" tyre is tread wear).
- Gameplay reads the handler's carried words (`rbr_gameplay::car_damage`: 64 zones, the part words, severities 0-5
  by part id, wheel parts `101 + 20 w + part`): the HUD's car status (CDM1), the dents (CAR1's damage zones), the damage sounds, the
  service park's repairs (`repair.ini` times), `--damage-in/out`, the season save, the drivable gate.
- Physical car, before phase 1: none. Hits became sound and particle emits only (1400 per m/s of
  speed drop); CDM1 and the zones read the parked NGP car (always healthy). The Drive page's damage level reached the run but
  changed only the call-for-help penalty.

## Design

1. State: a new pure crate `rerbr-car-damage` holds the damage as the game's carried words (typed), so it converts
   to and from `CarriedDamage` losslessly: the HUD, dents, sounds, service park, `--damage-in/out`, championship carry
   and the end page's drivable check work unchanged once the physical car's state is what they read.
2. Inputs per step from the physical car's glue: each contact's point (body frame), impulse and source (ground, hull,
   prop, brake wall); per wheel the rim's impact load and the hub's torque; the engine's speed against the limiter.
   The impact's magnitude is the game's own quantity (what `ImpactScale`'s "contact length x 0.08" measures on the NGP
   path), computed from our contact solver by definition, not fitted.
3. Zones: the car model's 64 zone vertex lists (the renderer's dent data) give each zone's centroid in the body
   frame; a contact goes to the nearest zone. A car without zone data takes the hull's octants (G).
4. Rules: the game's zone tables and part thresholds as data (per car where the car's files carry them, else the
   defaults), scaled by the damage level; the ±10 % draw from the race's seeded random, so a replay repeats it.
5. Effects on our physics, part by part (each a physical change, cited where it is a number):
   - top mount deformed: camber (the strut's top point moved, `kinematics` `StrutPoints.top_mount`); steering rod:
     toe (`rod_trim`); hub: the axle inclined plus a wobble;
   - driveshaft: the wheel leaves the drive; differential: open; gearbox and clutch: clutch capacity, lost gears;
     brake circuit: one circuit's pressure lost; starter: no restart;
   - radiator, water pump, oil: coolant and oil loss into an engine heat model (ours: coolant mass, heat from the
     engine's losses, the radiator's rejection by speed), and the `realistic` engine's power and friction from its
     temperature (`rbr_engine::Inputs` has `engine_temperature` and `damage`, unused by the physical car today);
     over-rev: the engine's health as NGP's;
   - body zones: dents only (no change to the hull's collision shape or the body's mass).
6. Punctures (ours, new physics): a tyre cut by a wheel impact over its carcass's limit (the rim load spike or a
   sharp-edge hit), deflating over seconds: radius, vertical stiffness and cornering stiffness fall, the rim touches
   at full deflation (rim on the road: its own friction, sparks, sound). The severity words are the wheel's tyre part.
7. Outputs: CDM1 and CAR1's damage zones from this state, the drivable gate, the end page, `--damage-out`; the co-driver's damage
   calls from the same emits as NGP's.

## Phases

1. State, impacts, zones, rules and outputs, with the level setting: the HUD, dents, sounds, service park and saves
   work on the physical car; no effect on its physics yet. Check: a crash run's zone and part levels against NGP's on
   the same crash (same order of severity, not equal). **Done 2026-12-18**, below.
2. Alignment, drive, brakes and starter effects. **Done 2026-12-18**, below.
3. Engine heat and the cooling parts. **Built 2026-12-18**, below.
4. Punctures and rim running, and the wheel-load rules. **Done 2026-12-18**, below.
5. Tyre wear on grip: audited 2026-12-18, **built 2026-12-24** (0.1.33; the size is a guess), below.

## Decisions

- Punctures from impacts only: no random cuts (user, 2026-12-18).
- Physical leaves the game's damage rules where they are not real (user, 2026-12-23). The levels stay a scale: Off no
  damage (dents only), Safe and Reduced for fun (the same things break, later than in reality), Realistic close to
  reality. One strength per level for the body, the suspension and the tyres: 5 at Safe, 1.4 at Reduced, 1 at Realistic
  (the game's softer wheel shares are not used). The state's words, tables and links stay the game's.

## Crush: how big a hit is (since 0.1.28, replaces phase 1's impulse per point)

- **Measure** (`rerbr_contacts::crush`): the step's normal impulses that push the same way are one hit. Its energy on the
  effective mass there goes into a structure of stiffness 0.70 MN/m² x (contact width + 0.28 m), D: the barrier tests'
  stiffness per width and the Festiva's pole test (0.35 MN/m on 0.219 m), sources in the module. 0.05 m springs back (D).
  Sides, rear and roof take the front's law (G). The width is what the object and the body share across the push.
  Since 0.1.42 the body gives to a hit over some 50 ms; the measure stays the rigid hit's, taken once as it begins, so the
  table below holds. Until the object has gone through the body's give it can reach the wheel: a pole at 20 km/h or a 0.3 m
  kerb sideways now bends that wheel's rod and arm.
- **Where**: every body sample the object reaches takes its own depth; a face turned away only dents.
- **Parts** (`rules::crush`): the game's tables, thresholds read as pole hits (`depth x sqrt(k m)`). A part takes the
  deepest blow that reaches it, once. The shift actuator sits at 0.32 m (G). The engine can die from Reduced up.
- **Dents**: full at 0.105 m, the most the dent data move a bumper.
- **Doors** (`physical/doors.rs`): a broken latch lets the door swing by the car's acceleration, the air shuts it.
  Picture only; a torn-off door still hangs at its stop.

Fiesta Rally2, `damage_probe::matrix`, speed at which the engine dies (probe steps 5, 10, 20, 30, 40, 60, 80, 100 km/h):

| Object | Before, Realistic | Realistic | Reduced | Safe |
| --- | --- | --- | --- | --- |
| Pole, centre | 30 | 40 | 60 | never |
| Pole, front corner | 30 | 40 | 60 | never |
| Wall, 40 % offset | 40 | 60 | 60 | never |
| Wall, full width | 60 | 80 | 100 | never |
| Pole, door | 60 | 60 | 100 | never |
| Wall, backwards | never | never (rear diff from 20) | never (rear diff from 30) | never (rear diff from 80) |

On stages (542 hits, RSF 504 and 345, `sweep`) the engine dies in 2 % of the hits that change the speed by 6-9 m/s (19 %
before), 49 % at 12-15 (64 %), 94 % from 18.

## Wheels against rocks and kerbs (since 0.1.28)

- **Finder** (`rerbr_contacts::wheel`): the wheel as a cylinder against the fixed scenery's hulls and the ground's steep
  faces. What stands over the wheel's ground by 2 cm meets the tread or one of the wheel's faces, whichever the wheel came
  past last, and keeps that kind while it touches. Props (movable objects) are left to the body. It is met in the middle of
  what the tread or the face presses, by depth (since 0.1.41; one end of it before, which turned the wheel the wrong way
  and bent hubs on a square hit).
- **A flat face met at an angle** (a wall it brushes, since 0.1.46): the wheel's shoulder against the face, pushed off along the
  face's own normal where that is the shorter way out (nearly straight on it stays the tread's, a kerb at up to about 35
  degrees is the face's). Before, the tread's way out was taken, back and up: at 8 m/s and 4 degrees the wheel climbed the
  wall, the car lost 2.3 m/s and rolled over. Now 0.8 m/s and no roll (the body alone 0.65); 20 m/s at 12 degrees 3.0 m/s
  and 2 degrees (7.5 and over; the body alone 2.6).
- **A wheel slid onto a wide solid** (since 0.1.47): once the solid's edge is further in than the wheel is wide, its top
  pushes the wheel up and its edge no longer pushes back. By the way back to the edge (up to 1.6 m) a sideways slide over
  a slab 2 m wide or more ended with over 105 % of its energy at 79 of 720 speeds, and the car was thrown past the slab's
  middle. Now at none, at three step sizes, and no slide over 5-15 cm slabs rolls the car over (up to 175 degrees before).
- **Sloped kerbs and banks** (`rerbr_contacts::slope`, since 0.1.47): a face of up to 60 degrees is ground, and the ground
  under a wheel was the one plane under its hub, so at the foot of a bank the wheel was suddenly centimetres deep in it, and past
  a crest the bank's plane still pushed. Where faces near the wheel turn 15 degrees or more (G) from that plane, the tyre is a
  ball of its radius against the faces: it touches a bank at R tan(a/2) before the foot and rolls over the crest's edge. The
  part under the hub takes the plane's place (grip and load as before); the others push as obstacles do. 10 cm at 8 m/s, most
  force on the Golf: 44 / 47 / 47 / 48 / 48 kN at 30 / 45 / 59 / 61 / 90 degrees (59 / 80 / 103 / 48 / 48 before). Up and down
  5-15 cm at 10-90 degrees, 3-30 m/s, three step sizes: no run over the start's energy (114 of 792 before, by up to 4.4 kJ).
  Ground that turns less is unchanged to the bit; the autopilot's drives on RSF 504 and 345 take the same time, the rod's
  highest load 0.61 to 0.37 and 0.89 to 0.55 of its threshold (Fiesta Rally2). Cost: 0.2 us a wheel where nothing turns, 0.4-1.3 us more where it does.
- **Force** (`rerbr_car_physics::obstacle`, each hub substep): the tyre's own vertical curve and damping along the push
  (it stops rising at half the tyre's radius: 63 kN a wheel on the Golf, 1.7 times the arms' strength, after they gave),
  friction 0.6 (G), moments on the hub and the spin included. The existing rules read it: mount, rod and hub from the
  loads, a cut from the closing speed.
- **Steering** (since 0.1.41): the push's moment about a front wheel's steering line goes to the column with the tyre's
  (`Car::steering`, on the ground or in the air), so the wheel kicks to the struck side. The left front on a kerb,
  `damage_probe::obstacles`: 5 cm at 40 km/h 107 N m for 18 ms, 10 cm at 60 km/h 476; the wheel gives what its strength allows.
- **Arm**: carries 32 N per kg of car across the car (40 kN on 1250 kg, G: two Group A arms are calculated to
  yield first at 11 to 20 N per kg pushed back and 25 to 50 sideways, `obstacle.rs`). Past it the wheel goes back in the
  body, up to 0.15 m (G).
- **Damage**: the game's control arm word (`0x3C10 + 0x38 w`, wheel part 2, which no game rule writes) grows by the give
  over 0.12 m (G) at Realistic, 1/1.4 and 1/5 of it at Reduced and Safe. One hit can take at most 0.25 at Safe and 0.88 at
  Reduced. Bent, the ball joint sits up to 0.06 m back and 0.02 m in (G). At 1 the arm is broken: the wheel folds (front
  out 0.25 rad, top in 0.2 rad, G), its driveshaft is gone and it rubs in the arch with 500 N m (G).
- **Multilink** (guess) moves the lower pair's body joints together for an arm bend. A mount's rise lifts the wheel
  and its lean moves both upper mounts in proportion to the pairs' vertical separation. Rod damage shortens the
  fifth link. Repair restores the original table (`tests/multilink.rs`).
- **One-arm rear axles** (twist beam, swing axle, semi-trailing arm; since 0.1.41): the arm is the link, so its wheel turns
  with the bend. Bent whole: 5.9 cm back and 4.7-7.1 degrees of toe-out (Sierra, Golf, Alpine, Saxo), and the car drifts
  2.0-4.3 m in 1.5 s from 15 m/s (`damage_effects.rs`, `a_bent_trailing_arm_...`). A live axle does not bend (no car of ours has one).

Fiesta Rally2, `damage_probe::obstacles`, the left front's arm (Safe / Reduced / Realistic), one hit, straight on:

| Object | 20 km/h | 40 | 60 | 120 |
| --- | --- | --- | --- | --- |
| Kerb 5 cm | whole | whole | whole | whole |
| Rock or kerb 10 cm | whole | whole, cut from Reduced | whole, cut from Reduced | whole, cut from Reduced |
| Rock or kerb 15 cm | whole, cut at Realistic | 0.08 / 0.25 / 0.31 | 0.25 / 0.84 / broken | 0.25 / 0.88 / broken |
| Rock 20 cm | 0.05 / 0.15 / 0.20 | 0.25 / 0.88 / broken | 0.25 / 0.88 / broken | 0.25 / 0.88 / broken |

- 10 km/h does nothing to an arm; a 20 cm kerb meets the bumper first. Sideways into a 10 or 15 cm kerb: nothing at 10 km/h;
  from 20 km/h rods bend fully at Realistic and arms by 0.2-0.5; the far wheels' arms break at 15 cm and 40 km/h.
- What it does (`effects`): 0.3 gives 3 degrees of toe-in, a broken front arm -11 degrees of camber. On half throttle from
  3 m/s for 5 s: 17.7 m/s whole, 14.3 with either left arm broken. The C2 (front drive) does not move with a broken front arm.
- On stages (530 hits into objects, RSF 504 and 345, 30-100 km/h, `sweep`, Realistic) 2-13 % of the hits bend an arm and
  0-5 % break one, by stage and speed. Drives that hit nothing are byte-identical with and without the wheels' obstacles (19 of 21 stages).
- Every installed car's linkage (102) closes with all arms, mounts and rods fully damaged (`every_installed_car_bent`).
- Cost: about 10 us a step, 0.3 ms at most when the faces near the wheels are fetched (every 2 m or more); a step that
  bends an arm rebuilds its table, 1 ms.
- Limits: one bend direction whatever the push; a wheel never leaves the car; no spring or damper damage. The top mount
  wears from a 15 cm rock at 60 km/h (0.53) and a 20 cm one at 40 (1.00) at Realistic; until 0.1.55 a 15 cm edge at 20 wore it out.

## Phase 1: built

`crates/rerbr-car-damage` (pure; state, tables, rules, zones, impact, all against the port: `tests/port.rs` runs the state
at every level, 24000 impacts at two car factors with the unscaled hook too, `drivable`, the zone probe) and
`rbr-standalone` `physics/physical/damage.rs` (`Damage`, on `Physical` like the contacts).

- **Per step**: `Contacts::impulses` (each contact's world point and impulse, N s) go to the body frame, to (functor
  table, zone) by the zone map, and through `rerbr_car_damage::collision` on the state at the race's level word
  (`Race::damage_level`, so `--damage` and a championship's). Level Off raises the zones (dents, the emit) and runs no functor, as the original does: NGP's car into the same tree at each level
  (`ngp_s_damage_at_each_level`, ignored) raises 10 zones and wears no part but 29:1 at Off, 9-11 zones and parts at the
  other levels; `tests/port.rs` pins the rules against the port at Off (zones raised, no part).
- **The impact's size was the contact's impulse** (until 0.1.28, "Crush" above; the port's `collision` keeps it): the game has two hooks, the collision solver's events
  (`Slot1` itself, the event's normal impulse `size`) and the penalty contacts (`ImpactScale`, force x 0.08, at most 5 g of
  mass x 0.08 = 4900 on one point). NGP's tree crash (Fiesta Rally2 1252 kg, 14.2 m/s) emitted a strongest impact of 21380
  = 1.2 m v: the first. The design's "contact length x 0.08" was the second and is dropped. Ours: |j| of each point's
  impulse per step (not divided by the step; no cap). A rigid stop in one of our steps is `m v (1 + e)`: the 30, 60, 100,
  140 km/h head-on tree hits give strongest impacts 12120, 23399, 38722, 53641 against m v of 10.4k, 20.9k, 34.8k, 48.7k.
  The functor growth is the port's, `(a - b) c` per event with no step in it (`apply_impact`): each of our contact impulses
  is one event, weight 1. NGP's `MaxTimeStep` is 1/720 s, our step (`notes/ngp.md`, Stepping), so a contact makes the
  events per second the game's does; the 7 ms is 1.02's, not the cars' this runs on (an earlier `dt / 7 ms` weight made a
  one-step hit grow the growth-type parts 5x less than an event does, and is gone).
- **The seed** of the draws is 1 (the game's reset leaves it so), so one drive's damage repeats exactly; a carried state
  carries its own.
- **Zones: the car model's maps** (below), `ModelBody.zones` from `car_model_body` (the collision body `c_e_body`'s faces, its
  vertex samples and the two byte maps); the point goes to the model's frame by the hull fit's offset
  (`HullFit::offset`). The hull fit is the physical car's body already.
- **Outputs**: CAR1's 64 damage zones and CDM1 (the carried words) from `Damage` (`physical/state.rs`, `Picture::physical`); the end page,
  the school's verdict, `--damage-out` (live, and the headless physical autopilot) read `Live::carried_damage`/`drivable`
  (`Physical`'s damage where it has one, else NGP's handler); `--damage-in` is `Race::damage` into `Damage::new`; a restart
  restores the stage's start (`Physical::place`). `--damage-out` and (live) `--result-out` are taken by `--physics physical`
  (`args.rs`), `--damage-in` was; the launcher passes `--damage` for a physical drive (`command.rs`), and the service park
  and `--damage-in` are the championship's, which the physical car runs since 2026-12-18 (`physical-car.md`, "Championship"). The engine fire and the damage speech (code 8, the co-driver's call) reach
  SIG1's `fires` and `speech` from the same outcome as NGP's; the PEV1 `CSigCarDamage` emit keeps its proxy force (the
  sound is tuned to it) and takes the best part's code and tag from the rules, so the glass cracks, and a hit that cracked
  or chipped a window emits below the sound's threshold too.
- **Not carried**: the wheels' (+0x3c18) wear words in `CarriedDamage` stay as they came in, and (until phase 4) the tyres' (+0x3d04; they
  are the puncture's now, phase 4); NGP's over-rev health, head gasket, hub and top-mount loads and gear wear per
  shift are NGP's engine and wheel code, not the impact rules.

### Where the zone tables live (answer)

In the car's model, not in a table of ours: the `.sgc`'s collision body carries the two byte maps and the vertex samples
(`rerbr_car_damage::zones`). A scan of all 102 installed RSF packs (`damage_runs::the_zone_maps_of_every_installed_car`,
`--ignored`) found maps in all of them (a 24-face body, 32 for the Escort Mk V). A pack car uses its pack's model; a spec car
(`--car-spec FILE --car-model PATH`) the model it is given, so it has zones whenever that model does (the RSF Golf's does). Only a model with no collision body falls back (it already keeps the box hull): the hull's
octants about its centre, `zones::OCTANTS` (G: each octant's zone read off the Fiesta Rally2's and the C2's maps and made to
agree with the zones' links, table 0), so the nose's two zones carry the radiator and lamp links. No installed car takes the
fallback.

### The check against NGP

The Fiesta Rally2 (RSF 504, Realistic, auto gears) driven straight on from the start at full throttle, under NGP's car and
under ours (`live::tests::the_crash_table_of_both_cars`, `--ignored`), and ours head-on into the sweep's trees at fixed
speeds (`damage_runs::the_impacts_of_head_on_hits_by_speed`, `--ignored`). The straight drives leave the road at different
places (NGP into the front, ours glancing a bank at 28.7 m/s), so the zone and part rows are not the same hit:

| Crash | Strongest impact | Zones (level; dent is min(level, 1)) | Parts (id:severity 0-5) |
| --- | --- | --- | --- |
| NGP, straight on, first damage at 14.2 m/s + 401 steps | 21380 | 8:10.47 13:0.85 9:0.45 3:0.42 14:0.42 7:0.31 10:0.22 26:0.22 | 10:4 28:2 29:1 30:4 31:4 33:4 36:3 50:5 |
| ours, tree head-on, 60 km/h (16.7 m/s) | 23399 | 8:13.09 14:0.69 27:0.41 1:0.01 7:0.01 10:0.05 | 10:4 11:4 29:1 30:1 31:4 33:4 36:3 |
| ours, tree head-on, 100 km/h | 38722 | 8:21.66 14:0.73 10:0.07 7:0.01 | 10:4 29:1 30:2 31:4 33:4 36:3 |
| ours, tree head-on, 140 km/h | 53641 | 8:30.00 14:0.78 10:0.07 7:0.02 | 10:4 11:4 29:1 30:3 31:4 33:4 36:3 |
| ours, straight on, first damage at 28.7 m/s + 401 steps (a bank, glancing) | 1544 | 27:0.86 15:0.38 | 28:2 29:1 |

Same order: the nose's engine-bay zone 8 saturates in both, the radiator (10), speech (31), starter (33) and electrics (36)
parts break; the windscreen and body state (28, 50) only in NGP's and the water pump (11) only in ours (other hits, other
objects), and the gearbox wear (30) rises with speed in ours (1 to 3 over 60 to 140 km/h; NGP's 4 at 14 m/s: not the same hit). Not equal, as designed;
not verified: other speeds and objects on NGP (no NGP teleport exists, so NGP's crashes are the ones its drive reaches).

## Phase 2: built

Effects of the words on `rerbr-car-physics` (`damage::Effects`, set by the glue's `Damage::effects()` through
`Car::set_damage_effects` after each step with a contact and at `place`; `Effects::NONE` leaves the car bit-identical: the
physical autopilot trace on RSF 504, 2000 steps, is byte-identical before and after). Level Off: no part wears, `Effects::NONE`.
`Physical::place` clears damage and effects; `--damage-in` effects apply at the next start (`live::set_physical_damage` re-settles).

| Part (id, word) | Severity / word → NGP's effect (port) | Ours | Value |
| --- | --- | --- | --- |
| Top mount (wheel part 9; side word `0x3C08 + 0x38w`, tagged by functor tables 16/19/20/23; up word `+0x3C04`) | `deformed_top_mount`: mount + up axis x 0.05 m x up + side axis x 0.05 m x side (`wheel/axes.rs`); the side axis points inboard on all four wheels of every installed pack | strut table rebuilt from the original recipe with the body-side top point moved (`Kinematics::damaged`): camber, and toe/steer follow; Golf LF full side: -1.75 → -7.77 deg | 0.05 m D (`TopMountMaxDeformUp/Side`, all 102 packs) |
| Steering rod (part 3, `+8`) | rod shortened by 0.015 m x word (`wheel/refresh.rs` `STEERING_DAMAGE_SCALE`) | rod length less 0.015 x word; the rack's nodes beyond reach copy the nearest (the shortened rod binds the lock); Golf toe 0 → -7.98 deg at 1 | 0.015 D |
| Hub (part 10, `+0x10`, ±1) | axle wobble tilt 0.07 x clamp(2 x word) (`wheel/axes.rs` `WOBBLE_TILT`); inclined by word x `AxisInclinationDamageAngle` | the same wobble tilt on the spin axis, turning with the wheel | 0.07 D; the angle: **no effect** (key `AxisInclinationDamageAngle_NGP` absent in every installed pack, no default found in the port) |
| Driveshaft (4 words `0x3A30 + 0xC w`) | wheel's enable 0: latch bound and offset zeroed, free wheel step (`drive_leaf.rs`, `drive_wheels.rs`, `axle.rs`) | that wheel gets no drive and the shaft's stub turns in its place at the differential (`Driveline::stub`, since 0.1.54), so the axle's other wheel gets what the lock holds against it: nothing through an open one, twice the preload through plates, all through a locked one. Past an open centre nothing drives; a viscous one shears the other axle its drive. Pulling away, one shaft gone: Saxo 2.0 m/s after 6 s, Golf 0.1, Volvo stands; the Sierra and 205 drive on, a front one pulling to the side that is left | mechanics (`validation_driveline.rs`); the stub's 0.002 kg m² G |
| Differential (3 words `0x3A1C + 8 g`, centre/front/rear) | enable 0 and type not locked: lock scale 0, open (`diff.rs`) | the diff is open (a built Locked diff is kept) | rule from the port |
| Clutch (float `0x3A9C`) | drive block `torque_gain` multiplies the clutch capacity (`drive_step.rs` `clutch_input`) | clutch capacity x the word (test: peak torque ≤ 0.3 x capacity at 0.3) | rule from the port |
| Gearbox (float `0x3AA0`) | gear drops out when the clutch torque leaves ±10000 x the word (`drive_worker.rs` `gear_band_guard`, band from `layout/construct.rs`) | gear to neutral at the same band, 10000 x the word | 10000 D |
| Gear actuator (`0x3A90`, repair id 31, "speech" in the handler's naming) | enable 0: no gear trim, no shift (`drive_worker.rs` line 109) | no shift while 0 | rule from the port |
| Starter (`0x3A94`) | ready 0: the starter turns nothing (`starter.rs`) | no restart after a stall | rule from the port |
| Brake circuit (`0x3A98`) | released = front axle and word 0: pressure 0 (`brake.rs` `brake_step`) | front brake torque 0 | rule from the port |

The control arm (wheel part 2, `+0xC`) has no reader in the port; ours is "Wheels against rocks and kerbs" above. Left without effect (reported, not invented): damper fade pair
(part 0), brake caliper (wheel part 7, `0x3A34`, no functor writes it), engine gate and electrics (`0x3B20`, `0x3C00`; the gate stops the engine in phase 3), radiator,
water pump, oil (phase 3, built below), head gasket, tyres (phase 4/5). Hub, steering rod and top-mount up words are raised in NGP by wheel loads, not by impact
functors; phase 1 raises only the top mount's side word, so these acted only from carried NGP damage until phase 4's load rules.
A one-arm rear axle takes the rod's word as its arm bent inboard by as much and the mount's up word as the wheel sitting higher; the
mount's side word moves nothing (since 0.1.41). A live axle or a straight table is refused with a message, the rest applies.

Checks: one unit test per effect in `rerbr-car-physics/tests/damage_effects.rs` and `damage.rs`; glue tests in `physical/damage.rs`
(words → effects, Level Off none, carried damage gives the same effects); `damage_runs::a_hard_front_left_hit_...` (Fiesta Rally2 on
RSF 504, Realistic, 40000 N s at the left front's top mount zone, then 2 s coasting at 15 m/s in neutral): the undamaged car turns
-0.001 rad and drifts -0.01 m, the hit car -0.123 rad and -1.55 m, the left front axle's z (camber lean) 0.023 → 0.101; the repeat and
the carried-damage start end at the identical pose. The exe's `ResetDamage(30)` (`CGearboxDamage::Vf04`, 0x5005f0) sets the gears' words and the flag, not the factor `+0x3aa0`, so a gearbox the crash wore to its floor would stay dead through a service. **Intended deviation from the exe, ours only**: on `--physics physical` the championship's park runs `Rules::Physical` (`rbr_gameplay::car_damage`, NGP's rules plus `reset_damage` setting `+0x3aa0` to 1.0 with part 30; `ChampionshipPage::open_park` picks it from the run's physics profile), so a repaired gearbox is whole. `repair` itself, NGP and 1.02 are unchanged (`car_damage::tests::the_physical_rules_mend_the_gearbox_factor_the_exe_leaves_worn`; `live::tests::a_championship_stage_on_the_physical_car_carries_its_damage_through_a_service`: part 30 gone, SS3 effects `Effects::NONE`). It changes the car after a service, not the step: no physical version bump. Not checked: against an NGP crash (no NGP teleport), effects at Safe/Reduced, a gearbox word
that only bites near full wear (the band edge at 10000 x word).

## Phase 3: built (engine heat)

`rerbr-car-physics` `driveline/heat.rs` (pure; `EngineHeat`, `Cooling`, `Failure`), held by `DriveState` and stepped with the
engine; the glue (`physics/physical/car.rs`, `damage.rs`) sets the damage's cooling words before each car step and kills
the engine through the damage state after one.

- **Model**: the coolant with the block's metal (one lump) and the oil (another), each heated by the engine and cooled
  by the radiator (coolant) or the oil cooler (oil) and the engine's outside; an oil-water exchanger between them. The
  radiator is a crossflow core by effectiveness-NTU at the air's flow (the car's speed through a duct, or the fan), behind
  the thermostat's opening; a leak drains the coolant (orifice flow under the system's pressure), the level takes the
  core's circulation and the lump's capacity with it, a boil holds the coolant at its boiling point and boils it away.
  The engine model's fuel energy flow is the input, the share that fires (`rbr_engine::Telemetry::fuel_power`, fuel flow
  x LHV, less its `cut`: on the limiter in neutral about a fifth burns, and the coolant holds the fan's 100 °C; a model
  with no fuel accounting, the `curve` engine, is its brake power over an efficiency).
- **Start**: both lumps at the thermostat's rating, 361 K (88 °C; NGP's engine runs 358-363 K); the radiator is shut at
  that temperature, so a stage starts at its operating point and rises only as the fan and ram air let it.
- **Reads**: the oil's temperature is the realistic engine's `engine_temperature` (was `T_OIL_REF`, 363 K); the ECU
  derate (`Inputs::damage`) from the coolant's; the starved crank's friction torque (`Inputs::friction`).
- **Damage to physics**: radiator word (0 to 0.9): the share of the core's NTU lost, and over 0.3 (`RADIATOR_SPLIT`, G, the product's call:
  a bent core runs hot and holds as NGP's word does, a split one leaks) a leak of the share (word - 0.3) / 0.7 of a 0.3 cm2 hole; water pump word 0: the radiator's rejection is 0, only the engine's outside (convection) takes heat; oil pressure
  word (1 whole): the oil leaks at (1 - word) x 0.075 kg/s and the bearings' supply is the lower of the word and the
  sump's level; oil cooler word: its conductance lost. Overheat: the coolant over 423 K or the oil over 453 K, or the
  bearings dry for 60 s, ends the engine (a `Failure`): the engine stops and does not restart, and the damage's engine
  gate word clears (`DamageState::kill_engine`), so the HUD's car status, the drivable gate, `--damage-out` and the end page
  show it as the engine kill does. The other way too: the gate word cleared by the rules' engine kill (level 3, an impact)
  fails the engine the same way (`Failure::Impact`, `Physical::step` before each car step): it stops, does not run or crank
  again until a restart.
- **Not modelled**: the engine seizing (it stops as a dead engine does; with the `curve` engine a dead engine in neutral
  has no braking at all, a property of that model's stalled torque, not of this); intake temperature (the engine's input
  air stays its curve's, 293 K); the heat to the cabin, the turbo's oil and water cooling. The dash's and the sound's water read the
  coolant (`EngineHeat::coolant`), so the gauge rises and the co-driver calls the heat over 120 °C as under NGP.
- **Gauges**: the oil's temperature and its pressure (`EngineHeat::oil_pressure`) go to the dash (CAR1's engine).
  The pressure is a read only: the bearings follow the supply, not it. The voltage is three states (`rest::volts`: 13.8
  charging, 12.4 stopped, 10.5 cranking), all over the battery lamp's 10 V.

### Values (D cited, G a labelled guess; none fitted to NGP)

| Value | Number | Basis |
| --- | --- | --- |
| Share of fuel energy to coolant and oil | 0.27 (oil's tenth) | D: 16-35 % (Heywood p. 674-675 as tabulated in COBEM 2009), 27.2 % for a 1.5 L at full load (zenodo 24663169); oil share G |
| Thermostat | opens 88 °C, full 101 °C | D: road cars' open at 87-92 °C, rally cars' at 78-85; fully open at 87 (C3 Rally2) to 101 (306 Group N, Renault) |
| Fan | on 98-103 °C, 3 m/s through the core | G |
| Sizes per kW of peak power | metal 200 J/K, coolant 30 g (3.4 kJ/kgK D), oil 25 g (2.0 kJ/kgK D) + 100 J/K, core face 2.0 cm2 | coolant and oil D (a 200 kW car: 5.6 and 5.9 L, as the Lancer Evo V and the i20 R5); metal and core face G (0.4 m2) |
| Core | NTU 0.75 at 10 m/s, UA ~ flow^0.6; air = 0.3 x the car's speed | NTU range D (Kays and London); the 0.6 exponent D (compact-core film); the rest G |
| Engine's outside | 0.12 W/K per kW | G (textbook convection, 20 W/m2K on 0.006 m2/kW) |
| Oil cooler | 1.0 W/K per kW at 10 m/s, thermostat 85-100 °C; oil-water exchanger 0.6 W/K per kW | G |
| System pressure, boil | 1.1 bar cap, 129 °C boil, 2.1 MJ/kg | cap G (makers' are 0.65 to 1.6 bar); boil D (50/50 glycol at that pressure), the latent heat G |
| Radiator hole | 0.3 cm2 at word 1, Cd 0.6; none under word 0.3, linear to the full hole at 1 (0.9 gives 6/7) | G size and split point, D orifice |
| Oil leak | 0.075 kg/s at pressure word 0 | D orifice (2.5 mm at 4 bar), G size |
| ECU derate | from 110 °C, 60 % of the torque lost at 150 °C | G |
| Failure | coolant 150 °C, oil 180 °C, dry bearings 60 s | G |
| Starved friction | 15 % of the peak torque at dry | G |
| Oil pressure (gauge) | 1.5 bar per 1000 rpm at 95 °C, e-folding over 50 K, relief 4.7 bar, times the supply | pump D (C2 Challenge: 3 bar at 2000 rpm, 90 °C); e-folding and relief G (makers' 4.0 to 5.5 bar at speed) |

### Check

Tests: `heat.rs` (the warm start holds through a stage of 45/85/5 % loads, the thermostat band and the fan, a leaking
radiator's time to boil and fail (word 0.6), small against large leaks (0.4, 0.9), a bent core (word 0.3) that runs hot without
leaking, an impact's kill, the dead pump, the dry bearings, the oil cooler, the
oil pressure over speed, temperature and supply, the restart);
`damage_runs::a_hit_radiator_overheats_the_engine_over_a_drive` (the same neutral rev on the Fiesta: whole it
holds, a radiator word of 0.9 runs 12 K hotter in 40 s and the engine fails inside 240 s, the damage state not drivable);
`damage_runs::a_killed_engine_does_not_run_or_start` (the gate word cleared: the Fiesta does not pull away, the starter turns
nothing, a restart gives the engine back); the telemetry packet's temperature words (`physical_telemetry_packets_carry_the_cars_own_state`).

Closeness (8 cars, plain, flat, noise 0, pad-tarmac, `--ct-engine realistic`; `curve` ignores the oil's temperature, its
`car-tests.csv` is byte-identical): the oil input at the model's temperature (361 K at the start, a few kelvin up over
the manoeuvres) against the constant 363 K: pass 280 -> 281/512, 336 of 512 metrics move by a median of 0.1 % of their
tolerance, at most 8.6 % (the Escort's understeer gradient, 0.1434 -> 0.1448, fail -> pass at its edge), none over 10 %. No
noise-floor run (noise 0 is this table's protocol); the moves are far under any tolerance.

### Against NGP (order of magnitude)

The same drive on both cars, the Fiesta Rally2 stood still on the brakes revving in neutral at 60 % throttle (the fan's
air only), the radiator's damage word at 0, 0.3, 0.9 (NGP: `--damage-in`'s word, `live::tests::ngp_s_radiator_overheat`;
ours `damage_runs::physical_s_radiator_overheat`, both `--ignored`); temperatures in K:

| Word | NGP engine / coolant | Ours oil / coolant |
| --- | --- | --- |
| 0 | 380 / 353 held from 20 s | 363 -> 377 / 373 held from 40 s (the fan's band) |
| 0.3 | 384 -> 401 / 358 -> 373 over 280 s, then flat: no failure | no leak, settles hot by construction (`RADIATOR_SPLIT`; the NTU loss only; unit test `a_bent_core_runs_hot_and_holds_without_leaking`) |
| 0.9 | 441 / 413 by 60-80 s; the engine's temperature runs away from 240 s (470, 543, 617) | 372 / 406 at 80 s, dry at 40 s, engine failed at 160 s (measured with the hole at 1 x the word; now 6/7 of the full hole, so a little slower; not re-run) |

Same order at the top word: both reach 130-140 °C coolant within a minute or two and the engine is lost in a few minutes.
Below the split point (word 0.3) ours holds hot without leaking as NGP's does; above it ours also drains the coolant,
which NGP's word never does, so a split core is fatal in minutes under load in ours. A whole radiator holds the warm
start in both.

## Phase 4: built (wheel-load rules, punctures, rim running)

**A. The wheel-load rules: built, tested, switched on 2026-12-18** (`physical/damage.rs` `WHEEL_LOAD_RULES = true`, after the ground fixes: "Why the load rules were off" and "Switched on" below). (`rerbr-car-damage/src/wheel.rs`; the pure functions are NGP's own, `rbr_physics::wheel::axes::{top_mount_up_damage, steering_damage}`
and `apply_hub_torque`, which `wheel_step`'s tail now calls: same operations, test `tests/port.rs` `wheel_loads`: bit-equal over 4000 random loads,
four levels, two car factors). Per wheel and step: top mount up `min(((v-t)/(m-t))^2 + up, 1)` for `v = share x strut` above `t`; hub `clamp(-(v-t)/(m-t) + hub)`
for `v = share x torque`; steering rod `max(old, (x-low) slope)`, 1 above `high`, `x = share x axle pull`; share = the level's wheel share (0 / 0.5 / 0.8 / 1; ours since 0.1.28 the level's threshold, 0 / 0.2 / 0.7 / 1).
Limits NGP's (`car_init`, `wheel_init`), times the car's factor `0.000714 / InverseMass`: top mount 32000 to 70000 N, hub 8000 to 60000 N m,
rod 28000 to 60000 N (no installed pack of 102 sets a `TopMountDamage*` or `HubDamage*` key). Our car feeds the same physical quantities (`Car::wheel_loads`, from the step's own solve):

| Rule | NGP's quantity | Ours, by definition |
| --- | --- | --- |
| top mount up | `damper_sum`: spring and stop force + breakpoint offset + velocity x damping, no roll bar; the velocity is positive extending, so the damping comes off a compressing strut's sum | the same sum (`Corner::mount_load`), averaged over the hub substeps; until 0.1.55 the strut's force, the damping added ("The top mount's input" below) |
| hub | the tyre contact's torque in the car frame on the wheel matrix's second row (the longitudinal axis) | the contact's force (tangential + normal load) at its point about the wheel centre, plus the normal's aligning moment, on the wheel's longitudinal axis |
| steering rod | `-(axle . hub force)` | `-(spin axis . the contact's force on the wheel)` |

Our step is `STEP` 7 ms; NGP's is 1/720 s (`MaxTimeStep`). The rules are per game step, so a step of `dt` applies them `dt / GAME_STEP` times (a load held over the step grows the
words as the game's ~5 steps would; unit test `a_step_of_many_game_steps_...`). Phase 1's note says our contact events are one per step "as NGP's": they are not at 7 ms (a hit
weighs 5 times less in count than NGP's per second); unchanged here, a point for the next calibration of phase 1. The signs (inboard force on the outer wheel for hub and rod) follow the
port's axle frame (right wheels' axle turned about z); not compared against an NGP drive.

**B. Punctures and rim running** (`rerbr-tyre-model/src/flat.rs`, `pressure.rs` `Factors::flat`, `Brush`; the rule `rerbr-car-damage/src/puncture.rs`; glue `physical/damage.rs`). A tyre with a rim (the catalogue's: `Built.rim_radius`,
spec rim size) takes this extra load when compressed to the flange.

| Value | Number | Basis |
| --- | --- | --- |
| Section height `h` | `R - r_rim` | spec |
| Crushed layer bottoms at | `h - 45 mm`: the flange's 17.5 mm and a 27.5 mm layer (`0.75 h` until 2026-12-27, which left the flange out: 78 mm where the measured tyre has 57-62) | Rim flanges stand 17.5 mm over the bead seat (`gent-walter-2006` ch. 5). A rallycross 225/640 D17 on a plate, 140-160 kPa, meets its rim at 57-62 mm of its 104 mm section (`kth-2015-rallycross-jump-simulation` Fig. 3, read off the plot; the plate narrower than the tyre). No gravel tyre measured |
| Layer stiffness | 5 x the tyre’s vertical stiffness at calibration pressure (about 1.8 MN/m) | G: confined rubber 20-25 mm thick under a 0.1 x 0.02 m flange line at 20 MPa |
| Cutting energy | 220 J (1950 in lb) in the layer, `E = K (d - d_b)^2 / 2` | D: DOT 139's least plunger energy (1950-5200 in lb, `gent-walter-2006`); taking the least is G (a rim edge cuts harder than a plunger) |
| Energy the wheel brings | `m_unsprung x (fastest closing speed on the ground since the layer's first touch)^2 / 2`; the pinch is the less of it and `E` | G, from a drive: without this a plane that jumps (a ground ledge on 345, a bank on 615) puts the layer 100-180 mm deep in one step with no closing speed (v_n 1.4 m/s at 255 kN) and cut 2-4 tyres per gravel run; the cap makes a cut need a closing speed of 3.5 m/s (the unsprung 35 kg), as a drop of 0.6 m |
| Rule | `a = (draw x 1e-5 x 0.2 + 0.9) x level threshold x pinch > 1` | the impact rules' own draw (seed, +-10 %); none at Off (threshold 0), pinch 5 times the limit at Safe, 1.3-1.6 at Reduced, 0.91-1.11 at Realistic; the seed steps only for a pinch that could cut |
| Leak | gauge pressure `p = p0 exp(-t / tau)`, `tau = 20 s / (1 + 2 (pinch - 1))`, at least 4 s; a carried tyre 20 s | G: choked flow, mass flow proportional to pressure (isothermal, gauge pressure above 0.9 bar); from a tyre of about 31 l, 20 s is a hole of about 2.7 mm and 4 s one of 6 mm |
| Vertical stiffness, cornering and longitudinal slip stiffness, lateral carcass stiffness | MF 6.1's pressure factors in their range (`Factors::at`); below it: vertical and carcass-lateral on the MF linear form to 0 (`1 + PFZ1 dpi`: 12 % of the nominal vertical at zero), slip stiffnesses linearly from the range's edge to 30 % (`1 - PCFY3`) | D: the MF set's linear terms; zero-pressure carcass share bracketed by the 713.9 N/m/kPa + 60.9 kN/m regression of `lee-yoon-kim-2021-tire-stiffness-pressure` (26-28 %) and ETRTO's load formula's P0 term (`etrto-2015-malinverni-standardisation`, section 8); the 30 % and the loose tyre's use of them are G |
| Contact patch half length | held at its value at the range's edge | G (`p0/p` would grow without bound) |
| Rolling radius | the whole tyre's, less 2 % with no air (`ROLLING_LOSS`; it was the loaded radius until 0.1.46) | a tyre rolls its belt's length: 0.9 % lost for 46 % of the pressure, measured on a car tyre, carried on in a line |
| Rolling resistance | 0.06 of the load with no air (`FLAT_ROLLING`), MF's pressure power down to half the pressure | cars coasting in drive on one flat front tyre slow at 0.03-0.07 g, whole ones at 0.024-0.048 (SAE 2017-01-1427) |
| Rim friction | by NGP's material class: 0.5 fallback, 0.45 gravel, 0.55 tarmac, 0.25 snow, 0.5 rock, 0.08 ice, 0.4 grass, times (1 - 0.3 wet); Coulomb smoothed below 0.3 m/s | G, no metal rim is measured: cars on their roof slide at 0.3-0.4 on hard roads and 0.5-0.7 on gravel, bare sheet at 0.4 on asphalt and 0.2 on dirt (`warner-1983-sae830612`) |

State: the puncture is the tyre part's eight floats (`0x3D04 + 0x20 w`) as the share of the pressure lost (`DamageState::tyre_deflation`), so the HUD (the part's level counts thresholds
0.2 to 1.0 of the mean, 4 = lost), `--damage-out` and the end page see it; a service repair zeroes
them. `--damage-in`: a carried deflation starts that tyre low and leaking on at 20 s; a restart gives the stage's start state back (carried or whole); level Off leaves the words and
the tyres whole. The sound's record carries each wheel's lost air and rim load (`notes/sound.md`, "A flat tyre").

[Matched landing trials](gt86-replay.md#rim-strikes) use the peak pinch ratio before any cut.
The setup gives the intact starting pressure. A leak scales the current temperature-dependent pressure
by the remaining fraction. Only the fraction lost to damage carries. The crushed layer keeps its
stiffness at every fill, including when the tyre is completely flat.

**Rim sparks** (`Car::rim_reads` -> `RimRead { load, point, velocity }`, `payload.rs` `rim_grinds`, PEV1 kind 7 `RimGrind`, `rbr-render` `particles/car.rs` `CarEffects::rim`). The wheel's rim load is the crushed layer's mean force over the step's
hub substeps (`Tyre::rim_force`, summed only while the layer is squeezed, so a whole tyre costs nothing; capped at the wheel's normal load), 0 for a whole tyre and a wheel in the air; the contact point and its velocity over the ground
(world, z up) come with it. The live picture sends one PEV1 event per wheel whose rim carries load (the physical car's PTC1 stays empty, so the viewer's dust and marks keep coming from the poses; NGP never emits kind 7). The renderer
throws sparks from the contact while it carries load on tarmac (`wheel_spray::ground` kind Tarmac; none on gravel, dirt, snow, grass, water), at `900/s x min(load / 2 kN, 1) x smoothstep(1..20 m/s)` (G: a mean grind of 0.8 kN and the
3.6 kN peak of a flat-front Fiesta Rally2 on RSF 504, autopilot, 25 % of 10500 steps on the rim), 0.3 of the contact's velocity plus 3 m/s backwards along the ground. Evidence: `flat_tyre.rs` (a flat tyre under a 1.2 t car's corner, 2.5 kN,
puts a fifth of it on the rim, a 0.7 t car's sags on its sidewall and puts none; until the rim's flange was counted, 2026-12-27, the rim touched from about 2.5-3 kN),
`payload.rs` (a whole tyre makes no event), `particles/car.rs` (tarmac yes; gravel, grass, snow, water and a whole tyre none; load and speed set the rate; the sparks trail the wheel).

Checks: `rerbr-tyre-model` flat tests (whole tyre bit-equal, soft, radius, rim force, pinch needs the layer, energy cap, carried); `rerbr-car-physics/tests/flat_tyre.rs` (a cut tyre leaks to 98 % in 70 s, its corner sits lower, the car stays);
`puncture.rs` (Off never, the level scales, repeats, seed untouched by small pinches); `damage_runs::a_hard_landing_cuts_a_tyre_...` (a drop from 0.15 m cuts none, from 2.5 m one, repeats, Off none, the carried puncture starts the next stage low);
the NGP gate `scripts/gate.sh --quick`. Undamaged drive, RSF 504 Fiesta Rally2, 2000 steps, `--trace-speed --trace-wheels`: byte-identical to main.
Normal driving (autopilot, `--damage realistic`, `--steps 60000`; Fiesta Rally2 pack and the Golf spec car filled from the Golf pack, `ngp-car fill --keep-core`; tyres cut / the pinch's most as a share of the cutting energy; the load rules off):

| Stage | Fiesta Rally2 | Golf |
| --- | --- | --- |
| 504 (tarmac) | 0 / 0.00, finished | 0 / 0.00, finished |
| 345 (gravel) | 0 / 0.63 | 0 / 0.37 |
| 615 (the autopilot leaves the road) | 1 / 3.59 (a hard compression at 21 m/s, step ~26000) | 0 / 0.00 (ends at step 27244, "fell through the ground") |

Earlier runs (rules on, the drive differs): 615 Golf cut 3 tyres in one landing (4 m drop at 8-9 m/s down). Before the energy cap the same gravel runs cut 2 to 4 tyres each (pinch 46-138 of the limit) from jumps of the contact's plane (row 3 of the table).

**Why the load rules were off (until the ground fixes).** NGP's own quantity on the same drive (`wheel_step`'s `damper_sum`, `torque_dot` and the axle force, peaks and steps over the thresholds, Fiesta Rally2, Realistic, NGP's autopilot; temporary instrument, not committed):

| Stage | NGP: top mount, hub torque, rod (peak as a share of the threshold; steps over) | Ours at 7 ms (peak; wheel-steps over) | Ours at 1/720 s |
| --- | --- | --- | --- |
| 504, whole stage (NGP 6306 m, ours 5.4 km) | 24.6 kN = 0.75; 6.2 kN m = 0.76; 20.4 kN = 0.71; none over | 0.47, 0.35, 0.35; none over | not run |
| 345, first 4.6 km (NGP) / ours 60000 steps | 10.0 kN = 0.30; 2.6 kN m = 0.32; 8.1 kN = 0.28; none over | 2.12, 0.64, 2.09; [8, 0, 2] over | 10.1, 0.70, 3.05; [34, 0, 11] over (5.3 km) |

On tarmac ours is below NGP's (the quantities are the same, even smaller); on gravel ours has rare spikes (6 to 34 wheel-steps in a drive, the top mount's 10 times the threshold at 1/720 s) where NGP's peak is 0.3. They are at fixed places: RSF 345 at 2477 m (x -937, y -1393), the same at both step sizes, so not the step size: the ground under the wheel steps up by about 0.15 m in one step with the car at 7 m/s (deflection 0.02 to 0.17 m on a flat plane); the tyre force rises to 70-150 kN, the wheel is thrown up at 7-14 m/s relative to the body, and the damper makes the strut force
(31-63 kN). NGP's drive of the same metres has no such step (its wheel contact does not see it, or rolls over it). A spike one game step long saturates a word (`w^2` times 5 at 7 ms). The cause is our contact's ground, not the quantity's definition (the strut force is the same physical quantity; NGP applies no filter: `MAX_STRUT_VEL` 100 m/s), and no definition by which the input
becomes NGP's was found; so the rules stayed off rather than scale their input, until the step on gravel was explained: the ground's query (below).

**Switched on** (`notes/physical-car.md` "Ground steps on gravel"). The ground steps were the query's, not the contact's: the probe tree's branch boxes lost the leaves under a wheel's ray, and the centre ray had no edge rays to fall back on. Whole-stage autopilot runs at Realistic with the rules acting (`--damage realistic`, Fiesta Rally2 pack and the Golf spec car), the peaks as shares of the thresholds (top mount / hub / rod) and the wheel words at the finish (the most of the four wheels; `physical: the wheel words at the end`):

| Stage | Fiesta Rally2 | Golf |
| --- | --- | --- |
| 504 (finished) | 0.47 / 0.35 / 0.35, none over; words 0.000 | 0.57 / 0.36 / 0.38, none over; 0.000 |
| 345 (finished) | 0.49 / 0.24 / 1.00, over [0, 0, 1]; rod 0.004, the others 0.000 | 0.66 / 0.27 / 0.71, none over; 0.000 |
| 615 (snow, 500000 steps, not finished) | 1.02 / 0.51 / 2.66, over [1, 0, 16]; top mount side 0.76, rod 1.00, 0 tyres cut | 2.29 / 0.57 / 2.84, over [7, 0, 6]; top mount up 1.00, rod 1.00, 2 tyres cut |

Clean drives end with every word under 0.05 (the Fiesta's one rod step on 345: 0.004). On 615 the autopilot drives its line at 18-24 m/s (0.3-1 m off it; at (-964, -74) no body contact yet in the run) into the ledges the plane steps list (a ditch about 1 m wide and 0.3 m deep across the line near (-964, -74) and (-970, -53), a step at (-982, 63): 0.09-0.23 m), and lands from the air (vertical speed 3.6 to 8.8 m/s at (-983, 117) and (-978, 102)): wear from the car meeting real ledges and landings, not from driving on the surface. NGP's own wheel quantities on 615 were not measured.


**The top mount's input** (since 0.1.55, issue 37). NGP's sum is not the force through the mount: on the bump rubber (21 kN s/m on the Fiesta Rally2's
front) a landing's damping is most of the strut's force and NGP's sum has it the other way round. Ours read the force against the same limits, so clean
landings wore the mounts. Now the two agree within 0.5 N over travel and speed (`damage_effects.rs`, `the_top_mount_s_rule_reads_our_strut_as_ngp_s_step_does`).
RSF's Chirdonhead (`track-22_N`), Realistic, 720 Hz, peaks as shares of the limits; NGP's by a temporary print in `wheel_step`:

| Drive | Top mount | Hub | Rod | Top mounts' words |
| --- | --- | --- | --- | --- |
| NGP, `--race 5,4,0.5` (90 km/h), Fiesta / i20 | 0.87 / 0.90 (the strut's force 1.61 / 1.74) | 0.66 / 0.57 | 0.59 / 0.79 | 0 |
| Ours, `--plan 5,4` (75 km/h), Fiesta / i20 | 0.66 / 0.70 | 0.31 / 0.31 | 0.45 / 0.44 | 0 |
| Ours, `--plan 6,5` (79 km/h, once 13 m off the road), Fiesta / i20 / Fabia | 0.68 / 0.85 / 0.60 | 0.68 / 0.68 / 0.66 | 0.91 / 0.90 / 0.86 | 0 |
| The same before 0.1.55 | 1.15 / 1.39 / 0.96 | | | 0.03 / 0.11 / 0 |

Measure these loads at the live step (`RERBR_DRIVE_HZ=720`): the headless 7 ms averages a landing's spike away. The table above is of the old input at 7 ms.
Not compared: our car at NGP's race pace (`--race` does not take it).

**Open (phase 4)**: the load rules are on (above); the hub's and rod's signs against an NGP drive; the `dt / GAME_STEP` repeat is exact for a load held, not for a spike one step long; the loose tyre takes the flat factors (G); no random cuts (decision).

## Phase 5: tyre wear on grip (audit 2026-12-18; built 2026-12-24, 0.1.33)

**Built (user decision 2026-12-24, over the 2026-12-18 one to leave wear without effect)**: a worn tread loses grip, the soft compounds
wear faster, the wear carries between a championship's stages until a service, and the HUD shows it. The law, the sizes and what is a
guess: `notes/tyre-catalogue.md` "Tyre wear". The audit below stands as the evidence: it found none for a rally tyre's grip against its
wear, so the grip loss is ours (G). The tables of 1 are at the abrasion of then (1.9e-10 for every type; now 0.6e-10, the soft types 0.9e-10).

**1. What wears, and how fast** (`--physics physical --autopilot`, the 0.5 g plan unless noted, % of the tread's depth over the stage, per 20 km in
brackets; front left / right, rear left / right; `rbr-standalone` gate build of main 4316f173a; NGP's: its own autopilot over the same stage, the
game's tyre wear words at its finish, `autopilot: NGP's ... tyre: ... worn`):

| Stage, car | Ours | NGP's (its length) | Published |
|---|---|---|---|
| RSF 504 tarmac, Fiesta Rally2 | 1.47 / 1.48 / 1.16 / 1.22 (5.5 / 5.5 / 4.3 / 4.5) over 5.4 km | 0.75 / 0.74 / 0.49 / 0.50 over 7.0 km (2.1 / 2.1 / 1.4 / 1.4) | none for tarmac |
| RSF 504, Fiesta, `--plan 10,8` (a person's pace) | 2.20 / 2.27 / 1.39 / 1.49 (8.2 / 8.4 / 5.2 / 5.6) | | |
| RSF 504 tarmac, Golf spec car (FWD) | 3.74 / 3.62 / 0.43 / 0.51 (13.9 / 13.4 / 1.6 / 1.9) | not run (no Golf NGP drive) | |
| RSF 111 gravel, Fiesta | 2.14 / 2.15 / 1.96 / 1.95 (8.4 / 8.4 / 7.7 / 7.6) over 5.1 km | 0.34 / 0.31 / 0.33 / 0.32 over 5.3 km (1.3 / 1.2 / 1.2 / 1.2) | |
| RSF 345 gravel, Fiesta | 14.8 / 14.8 / 13.0 / 13.0 (15.4 / 15.4 / 13.5 / 13.6) over 19.2 km | 0.23 / 0.23 / 0.25 / 0.25 over 19.5 km (`tyre-catalogue.md`, 2026-12-17) | Hankook, Sardinia (abrasive gravel, stages averaging 20 km): "usually around 13 to 14 percent per stage" |
| RSF 345 gravel, Golf spec car | **73.6 / 74.4 / 5.4 / 5.5** (76.6 / 77.4 / 5.7 / 5.7), the fronts 10.6 MJ of frictional work against the Fiesta's 3.1 | not run | |
| RSF 615, 389 snow, both cars | none: the snow type (`rally-snow`, studded) has no thermal state, so no wear (`catalogue.rs` test) | | studs' wear: not modelled (`tyre-evidence.md` "Ice") |

(RSF 615 is a snow stage, tyre 6, not gravel.) Reading it: the abrasion coefficient is set to the one published figure (Fiesta, 345), so that row is by
construction. NGP's wear is a cosmetic scale (1.8e-8 per unit of its work: a quarter of a percent over 345, 60 times smaller than ours, 2.6 to 6.5 times
smaller on the shorter stages), so it is no cross-check of ours. The Golf's front tyres on gravel are the finding, and it is the autopilot's driving, not a fault in the car (diagnosed 2026-12-18 with a temporary
per-step split of each tyre's slip work by pedal state, and the traces' wheel rim speeds against the car's speed; not committed):

| RSF 345, work per tyre, MJ (long / lat) | Throttle | Braking | Total | Steps under throttle at slip ratio over 0.1 / 0.3 |
|---|---|---|---|---|
| Golf front left / right | 8.42 / 0.50, 8.54 / 0.50 | 1.38 / 0.28, 1.37 / 0.29 | 10.6, 10.7 | 121 000 / 61 000 of 185 000 (65 % / 33 % of the throttle time) |
| Golf rear | 0.21 / 0.13, 0.22 / 0.13 | 0.40 / 0.04, 0.38 / 0.05 | 0.78, 0.79 | 600 / 4 |
| Fiesta front | 1.51 / 0.34, 1.52 / 0.34 | 0.94 / 0.29, 0.94 / 0.29 | 3.1 | 28 700 / 3 000 of 155 000 (19 % / 2 %) |
| Fiesta rear | 1.90 / 0.13, 1.91 / 0.13 | 0.61 / 0.06, 0.61 / 0.06 | 2.7 | 27 600 / 3 000 |

The Golf's fronts do 80 % of their work in longitudinal slip under throttle, 5 % in side slip under throttle and 16 % braking (the Fiesta's four tyres
59 / 8 / 33 %). Both fronts spin together (one wheel over 0.3 slip with the other 0.3 apart: 595 of 61 900 spinning steps, 1 %),
so the torque-biasing front diff (bias 2.5:1 on power, `car.json`) does what it should and the unloaded inner wheel is not running away. The cause is the
pilot: the Golf stays in first gear (`gear` column 2) for 98 % of RSF 345 at a mean 10.8 m/s with the throttle full whenever it is under the speed plan,
and first gear at the gravel final drive (200 N m x 2.727 x 4.2 x 0.92 / 0.33 m) puts 6.4 kN at the patch against the 3.4 to 4 kN the front axle's 6.2 kN
static load carries at a gravel μ of 0.55 to 0.65, so it spins whenever the plan lets it accelerate (it gains a mean 0.36 g while spinning, 4 kN on 1140 kg:
the grip limit, not the engine's). The Fiesta's four-wheel drive shares the same torque and keeps the slip under 0.3 98 % of the
throttle time. A driver would short-shift and feather the throttle; no autopilot here does. So the abrasion law gives what the work says, and the
coefficient (set on the Fiesta, 3 % spin) is not shown wrong by it: front-drive wear under a person's throttle is not measured. Since 0.1.33 it
costs a front-drive car grip (open, below).

**2. What grip depended on wear in our tyre at the audit**: nothing. The terms the removed switch
turned on were three, all one table's fits, of which the brush keeps the wet one: the slip stiffnesses × 2.6 / (d + 1.6), the dry peak and sliding friction × (1 + 0.167 (1 - d) (1 - W))
and the wet partial hydroplaning against new (`wet_loss`). All three took the one tread-left value `d` (1 new): the removed switch was not an extra
`1 - worn` factor on top, it was `d` itself, so there was nothing to double inside the brush: the dry gain fades with wetness as the wet loss takes over.
Against NGP's `WearFtr` (grip × (1 - 0.025 to 0.05 × sector wear), tyre type's own, `tyre-evidence.md`) the sign is opposite, and NGP's tyre is not in the
physical car. Values at the wear a stage gives, from these formulas:

| Tread left d | Slip stiffness | Dry μ | Wet factor against new, 100 / 130 / 160 km/h (W 1) |
|---|---|---|---|
| 0.95 (a tarmac stage) | +2.0 % | +0.8 % | 1.000 / 1.000 / 1.000 |
| 0.85 (a gravel stage) | +6.1 % | +2.5 % | 1.000 / 1.000 / 1.000 |
| 0.70 (three tarmac stages carried) | +13 % | +5.0 % | 1.000 / 1.000 / 1.000 |
| 0.50 | +24 % | +8.4 % | 1.000 / 1.000 / 0.98 |
| 0.30 | +37 % | +11.7 % | 1.000 / 0.91 / 0.81 |

The loose (gravel and snow) tyre takes only the stiffness term; its friction has no wear gain. The wet term is nil to half the tread worn, then only
past 130 km/h (the brush's 8 mm groove for a new tyre; a rally tarmac tyre's is 5.5 mm, Hankook Z215 sheet, so the real loss starts earlier: not
modelled, `wet_loss` is relative to the same tyre new, `wet_speed_factor` has no absolute depth).

**3. What the evidence says wear does to grip**

| Surface | Evidence | Verdict |
|---|---|---|
| Tarmac dry | Singh & Sivaramakrishnan (Goodyear 2023, a high-performance summer tyre on a rig, constant temperature): 60 % less tread, cornering stiffness +30 %, peak friction +10 %; the paper says other constructions can differ (net-to-gross, patch pressure). Richardson (Chalmers 2017, WTCC slick): Cα +6 % per 0.75 mm worn, "abrasive wear probably insignificant for stiffness" in motorsport, degradation 0.1-0.2 s/lap from rubber change, not abrasion. A track-day article (Grassroots Motorsports, search extract only, page not opened): a semi-slick quickest at 3/32-4/32 in of tread, 0.7 s over new, by less squirm and heat. These are dry, hard-surface and point the same way (a little more grip, stiffer, from less tread), none past 60 % worn. Against them a racing compound is 2 % under its best at 0.4 worn and 20 worn out (`west-e-thesis-2020`, Fig. 3.15). None is a rally tyre. | not built: the tyres disagree in sign and none is a rally tyre's; over a stage (0.8-2.5 % of dry grip) it is inside the guessed values' bands |
| Tarmac wet | Hydroplaning speed falls with tread depth (TRR 621, ADAC, Horne; already in `wet_loss`); our wear is nil in it until half worn | nothing to add |
| Gravel | One, a road tyre's: worn smooth it brakes 9-15 % less than new without anti-lock (`proctor-parker-2019-satc`). Otherwise qualitative: Hankook (Paraguay 2026) had soft gravel tyres "fail because of wear" and delaminate in heat on an abrasive stage: wear costing the tyre its life at the end, not a smooth grip curve; a forum post that a gravel tyre run on tarmac loses its block corners and its gravel grip (anecdote). The stiffness term is a hard-road tyre's. | left out |
| Snow | none; the studded tyre has no wear state | left out |

NGP's wear (cosmetic scale, `WearFtr` the opposite sign) and our brush's terms (the passenger tyre's) disagree in sign and both are small at a
stage's wear; neither is evidence of a rally tyre. The brush's tuning and the catalogue's values are untouched.

**4. Wear between stages** goes beside the damage, not in it. NGP's tyre wear is the damage handler's eight floats per tyre at `+0x3D04`,
which the service's refresh clears; phase 4 uses the same floats for a puncture's deflation, and one mean cannot hold both. So the physical
car's wear leaves in the stage's result (`StageReport::tyre_wear`, `--result-out`) and enters by a flag (`--tyre-wear LF,RF,LR,RR`,
`boot::Race::tyre_wear`), which a replay's header keeps. The launcher holds it in the championship's state file and passes it where the tyres
stay on (`ChampionshipPage::next_wear`: no service before the stage). A restart starts from the same wear; a quick rally on new tyres.

Open (phase 5): the front-drive wear rate (the Golf's fronts under the autopilot, 1); a rally tyre's grip against its wear, and one compound's
wear against another's (none found); a worn tyre's puncture risk (left out, owner 2026-12-24); choosing to keep worn tyres at a service (a service always fits new ones).

## Open

- Phase 5's open items are at its end; also the hub's inclination angle and the live-wheel torque rule after a lost shaft. Phase 4's open items are at the end of its section.
- Backlog: a dead engine in neutral under the `curve` engine has no braking (the model's stalled torque is 0).
