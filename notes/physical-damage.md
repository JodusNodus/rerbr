# Physical car damage (ours, design)

Design (2026-12-18); milestone step 4 of `physical-car.md`. Phases 1 and 2 are built (below); the rest is design. Value rule as elsewhere: D cited, G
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
  by part id, wheel parts `101 + 20 w + part`): the HUD's car status (CDM1), the dents (DMG1), the damage sounds, the
  service park's repairs (`repair.ini` times), `--damage-in/out`, the season save, the drivable gate.
- Physical car, before phase 1: none. Hits became sound and particle emits only (`physical/payload.rs`, 1400 per m/s of
  speed drop); CDM1 and DMG1 read the parked NGP car (always healthy). The Drive page's damage level reached the run but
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
7. Outputs: CDM1 and DMG1 from this state, the drivable gate, the end page, `--damage-out`; the co-driver's damage
   calls from the same emits as NGP's.

## Phases

1. State, impacts, zones, rules and outputs, with the level setting: the HUD, dents, sounds, service park and saves
   work on the physical car; no effect on its physics yet. Check: a crash run's zone and part levels against NGP's on
   the same crash (same order of severity, not equal). **Done 2026-12-18**, below.
2. Alignment, drive, brakes and starter effects. **Done 2026-12-18**, below.
3. Engine heat and the cooling parts. **Built 2026-12-18**, below.
4. Punctures and rim running.
5. Tyre wear on grip (`GRIP_FROM_WEAR`, now off) once it is validated.

## Decisions

- Punctures from impacts only: no random cuts (user, 2026-12-18).

## Phase 1: built

`crates/rerbr-car-damage` (pure; state, tables, rules, zones, impact, all against the port: `tests/port.rs` runs the state
at every level, 24000 impacts at two car factors with the unscaled hook too, `drivable`, the zone probe) and
`rbr-standalone` `physics/physical/damage.rs` (`Damage`, on `Physical` like the contacts).

- **Per step**: `Contacts::impulses` (each contact's world point and impulse, N s) go to the body frame, to (functor
  table, zone) by the zone map, and through `rerbr_car_damage::collision` on the state at the race's level word
  (`Race::damage_level`, so `--damage` and a championship's). Level Off raises the zones (dents, the emit) and runs no functor, as the original does: NGP's car into the same tree at each level
  (`ngp_s_damage_at_each_level`, ignored) raises 10 zones and wears no part but 29:1 at Off, 9-11 zones and parts at the
  other levels; `tests/port.rs` pins the rules against the port at Off (zones raised, no part).
- **The impact's size is the contact's impulse** (`force.rs`): the game has two hooks, the collision solver's events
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
- **Outputs**: DMG1 (the 64 zone floats) and CDM1 (the carried words) in `Picture::with_physical` from `Damage`; the end page,
  the school's verdict, `--damage-out` (live, and the headless physical autopilot) read `Live::carried_damage`/`drivable`
  (`Physical`'s damage where it has one, else NGP's handler); `--damage-in` is `Race::damage` into `Damage::new`; a restart
  restores the stage's start (`Physical::place`). `--damage-out` and (live) `--result-out` are taken by `--physics physical`
  (`args.rs`), `--damage-in` was; the launcher passes `--damage` for a physical drive (`command.rs`), and the service park
  and `--damage-in` are the championship's, which the physical car runs since 2026-12-18 (`physical-car.md`, "Championship"). The engine fire and the damage speech (code 8, the co-driver's call) reach
  SND1's `fires` and `speech` from the same outcome as NGP's; the PEV1 `CSigCarDamage` emit keeps its proxy force (the
  sound is tuned to it) and takes the best part's code and tag from the rules, so the glass cracks, and a hit that cracked
  or chipped a window emits below the sound's threshold too.
- **Not carried**: the tyres' wear words (+0x3d04) and wheels' (+0x3c18) in `CarriedDamage` stay as they came in (the physical
  car's wear is its tyre model's, not the handler's); NGP's over-rev health, head gasket, hub and top-mount loads and gear wear per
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
| Driveshaft (4 words `0x3A30 + 0xC w`) | wheel's enable 0: latch bound and offset zeroed, free wheel step (`drive_leaf.rs`, `drive_wheels.rs`, `axle.rs`) | that wheel gets no drive; the axle's other wheel gets the axle's drive only through a locked diff, else the axle carries none; the engine runs free with no live driven wheel | G (NGP's live-wheel torque split is not derivable from the port) |
| Differential (3 words `0x3A1C + 8 g`, centre/front/rear) | enable 0 and type not locked: lock scale 0, open (`diff.rs`) | the diff is open (a built Locked diff is kept) | rule from the port |
| Clutch (float `0x3A9C`) | drive block `torque_gain` multiplies the clutch capacity (`drive_step.rs` `clutch_input`) | clutch capacity x the word (test: peak torque ≤ 0.3 x capacity at 0.3) | rule from the port |
| Gearbox (float `0x3AA0`) | gear drops out when the clutch torque leaves ±10000 x the word (`drive_worker.rs` `gear_band_guard`, band from `layout/construct.rs`) | gear to neutral at the same band, 10000 x the word | 10000 D |
| Gear actuator (`0x3A90`, repair id 31, "speech" in the handler's naming) | enable 0: no gear trim, no shift (`drive_worker.rs` line 109) | no shift while 0 | rule from the port |
| Starter (`0x3A94`) | ready 0: the starter turns nothing (`starter.rs`) | no restart after a stall | rule from the port |
| Brake circuit (`0x3A98`) | released = front axle and word 0: pressure 0 (`brake.rs` `brake_step`) | front brake torque 0 | rule from the port |

Left without effect (reported, not invented): control arm (wheel part 2, `+0xC`, no reader in the port), damper fade pair
(part 0), brake caliper (wheel part 7, `0x3A34`, no functor writes it), engine gate and electrics (`0x3B20`, `0x3C00`; the gate stops the engine in phase 3), radiator,
water pump, oil (phase 3, built below), head gasket, tyres (phase 4/5). Hub, steering rod and top-mount up words are raised in NGP by wheel loads, not by impact
functors; phase 1 raises only the top mount's side word, so these act only from carried NGP damage until the load rules are built.
A twist-beam or straight-table car has no strut recipe: top mount and rod effects are refused with a message, the rest applies.

Checks: one unit test per effect in `rerbr-car-physics/tests/damage_effects.rs` and `damage.rs`; glue tests in `physical/damage.rs`
(words → effects, Level Off none, carried damage gives the same effects); `damage_runs::a_hard_front_left_hit_...` (Fiesta Rally2 on
RSF 504, Realistic, 40000 N s at the left front's top mount zone, then 2 s coasting at 15 m/s in neutral): the undamaged car turns
-0.001 rad and drifts -0.01 m, the hit car -0.123 rad and -1.55 m, the left front axle's z (camber lean) 0.023 → 0.101; the repeat and
the carried-damage start end at the identical pose. Not checked: against an NGP crash (no NGP teleport), effects at Safe/Reduced, a gearbox word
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
  The engine model's fuel energy flow is the input (`rbr_engine::Telemetry::fuel_power`, fuel flow x LHV; a model with no
  fuel accounting, the `curve` engine, is its brake power over an efficiency).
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
  air stays 288 K); the heat to the cabin, the turbo's oil and water cooling, the dash's and sound's water (still the
  constant 90 °C).

### Values (D cited, G a labelled guess; none fitted to NGP)

| Value | Number | Basis |
| --- | --- | --- |
| Share of fuel energy to coolant and oil | 0.27 (oil's tenth) | D: 16-35 % (Heywood p. 674-675 as tabulated in COBEM 2009), 27.2 % for a 1.5 L at full load (zenodo 24663169); oil share G |
| Thermostat | opens 88 °C, full 101 °C | D: 82/88/92 °C ratings, fully open 12-15 K above |
| Fan | on 98-103 °C, 3 m/s through the core | G |
| Sizes per kW of peak power | metal 200 J/K, coolant 30 g (3.4 kJ/kgK D), oil 25 g (2.0 kJ/kgK D) + 100 J/K, core face 2.0 cm2 | G (a 200 kW car: 6 L, 5 kg oil, 0.4 m2) |
| Core | NTU 0.75 at 10 m/s, UA ~ flow^0.6; air = 0.3 x the car's speed | NTU range D (Kays and London); the 0.6 exponent D (compact-core film); the rest G |
| Engine's outside | 0.12 W/K per kW | G (textbook convection, 20 W/m2K on 0.006 m2/kW) |
| Oil cooler | 1.0 W/K per kW at 10 m/s, thermostat 85-100 °C; oil-water exchanger 0.6 W/K per kW | G |
| System pressure, boil | 1.1 bar cap, 129 °C boil, 2.1 MJ/kg | D (50/50 glycol at 15 psi), the latent heat G |
| Radiator hole | 0.3 cm2 at word 1, Cd 0.6; none under word 0.3, linear to the full hole at 1 (0.9 gives 6/7) | G size and split point, D orifice |
| Oil leak | 0.075 kg/s at pressure word 0 | D orifice (2.5 mm at 4 bar), G size |
| ECU derate | from 110 °C, 60 % of the torque lost at 150 °C | G |
| Failure | coolant 150 °C, oil 180 °C, dry bearings 60 s | G |
| Starved friction | 15 % of the peak torque at dry | G |

### Check

Tests: `heat.rs` (the warm start holds through a stage of 45/85/5 % loads, the thermostat band and the fan, a leaking
radiator's time to boil and fail (word 0.6), small against large leaks (0.4, 0.9), a bent core (word 0.3) that runs hot without
leaking, an impact's kill, the dead pump, the dry bearings, the oil cooler, the
restart); `damage_runs::a_hit_radiator_overheats_the_engine_over_a_drive` (the same neutral rev on the Fiesta: whole it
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

## Open

- Phase 4 onward unchanged; the hub's inclination angle, the load rules of the hub, rod and top-mount-up words, and the live-wheel torque rule after a lost shaft.
- Backlog: a dead engine in neutral under the `curve` engine has no braking (the model's stalled torque is 0).
- The dash's and the sound's water gauge are still the constant 90 °C; showing the model's coolant is a product call (and
  whether the HUD warns of a temperature).
