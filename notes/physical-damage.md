# Physical car damage (ours, design)

Design (2026-12-18); milestone step 4 of `physical-car.md`. Nothing here is built. Value rule as elsewhere: D cited, G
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
- Physical car: none. Hits become sound and particle emits only (`physical/payload.rs`, 1400 per m/s of speed drop);
  CDM1 and DMG1 read the parked NGP car (always healthy). The Drive page's damage level reaches the run but changes
  only the call-for-help penalty.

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
   the same crash (same order of severity, not equal).
2. Alignment, drive, brakes and starter effects.
3. Engine heat and the cooling parts.
4. Punctures and rim running.
5. Tyre wear on grip (`GRIP_FROM_WEAR`, now off) once it is validated.

## Decisions

- Punctures from impacts only: no random cuts (user, 2026-12-18).

## Open

- Where the per-car zone tables live for pack and spec cars (phase 1 finds out).
