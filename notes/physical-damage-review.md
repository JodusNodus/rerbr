# Physical car damage: how good, how real (research review, 2026-12-23)

Question: how good and how realistic is the Physical profile's damage, and what would improve it. Main at `a8072772d`,
nothing in the physics changed. Method: a code read, and `crates/rbr-standalone/src/physics/damage_probe.rs` (ignored
tests `matrix`, `steps`, `wheels`, `effects`, `sweep`), which drives the real car, contacts and damage glue into fixed
objects on a flat pad and off the road on RSF 504 and 345. Unless stated: Fiesta Rally2, 1252 kg, level Realistic. The
design is `physical-damage.md`.

## Verdict

What happens after a part is hurt is good (cooling loss, leaks, rim running, repair, carry, repeatable draws). What
decides that a part is hurt is weak in three places: a wheel cannot hit an object, a hit's size is one sample point's
impulse, and nothing on the suspension can fail. Head-on hits come out about right, rear and side hits too mild.

## Findings

As of 0.1.26. Fixed in 0.1.28: findings 3, 4, 6 and 8's doors (`physical-damage.md` "Crush"), 1, 2, 7's break and 8's
control arm ("Wheels against rocks and kerbs").

1. **Wheels do not touch objects.** `suspension::cast` rays meet the ground only and the contact hull is the body. A
   0.10 or 0.15 m rock in the front wheel's path: no contact at any speed 5-100 km/h. 0.20 m: a dead stop at 40 km/h,
   passed through at 30, 60, 80 and 100. The C2's hull clears 0.20 m at every speed.
2. **Square edges do not puncture.** 22 kerb runs per car (0.05-0.20 m, 30-120 km/h, and sideways), Fiesta and C2: no
   cut, pinch at most 0.35 of the limit. The ground plane jumps under the wheel, and the pinch rule gives such a jump no
   energy on purpose (`car.rs`, step's pinch block). Cuts do come from landings (2 m flat drop) and rough ground.
   Real: a 205/55R16 at 30 degrees cut at 30 km/h on a 90 mm kerb, 20 km/h on 110 mm (patent US10369849B2). Our 220 J
   with the edge's closing speed `v (1 - ((R - h)/R)^2)^0.5` gives 18 and 17 km/h: calculated, head-on, without the
   tyre's own elastic energy; right order.
3. **Severity follows the sample points.** Full wall: strongest impact 4347 N s at 10 km/h (1 point) and 4343 at
   20 km/h (3 points). Over 659 stage hits the strongest point is 0.2-1.0 of the car's whole impulse.
4. **Where the engine dies.** Centred pole 30 km/h, 40 % offset wall 40, full wall 60. Rear wall: never up to 100
   km/h, at most one rear top mount at 0.48 (C2 0.78). Pole at the door: drivable at 40 km/h (dv 12 m/s), engine dead at 60. The pole
   threshold is plausible: about 0.5 m of crush at 30 km/h (347 kN/m fitted to the Festiva pole tests, a road car).
5. **No crush.** The whole dv falls in one 1.4 ms step: 680 g at 30 km/h, where the same fit gives a peak of 14 g
   over about 0.1 s. The strongest impact moves up to 30 % between steps of 7 ms and 1/2880 s, so this costs realism of
   motion more than repeatability.
6. **Dents fill at once.** One contact point fills its zone at 1788 N s, 4-5 km/h; a 5 km/h touch looks like 100.
7. **Suspension bends but never breaks, and the commonest wear does least.** Hands off, 2.5 s from 25 m/s, lateral
   drift: top mount pushed up (the usual kerb wear) 0.8 m, pushed sideways 5.6, front rod 9.0, rear rod 17.6 with a
   54 degree spin. The worst rod is 15 mm short, the worst top mount 50 mm. No wheel jams, folds or leaves.
8. **Parts that do nothing.** Control arm, damper and brake caliper have a row in the car status (`car_damage.rs`
   `severity`), but no rule writes their words: always sound. Cooling hoses, oil cooler, hydraulics and one lamp have no
   zone table, so no hit reaches them. Doors: the rules clear latches, `Picture::physical` (`live/picture.rs`) still
   sends both doors shut and no detached part. Body damage never changes the aero.
9. **Stage hits (659, two stages, two cars).** Engine dead by the hit's dv: 0 % under 3 m/s, 19 % at 6-9, 64 % at
   12-15, all from 18. Hits over 8 m/s: 65 % hurt a wheel part, 36 % cut a tyre (landings after the hit included), 1 %
   did nothing.

## Improvements, in order

1. Wheels meet objects and edges: a wheel volume in the contact solver, its force to rod, hub and arm, its closing speed
   to the pinch rule. Most of the realism for rally, and the most work.
2. Suspension with a yield and a break: more bend past the limit, then a loose or jammed wheel.
3. Severity from the hit's total over its area, dents from crush depth. Small, removes findings 3 and 6.
4. A crushing contact, 0.35-0.4 MN/m on a pole, about 1.2 on a flat front (G beyond the tests' 34 km/h;
   `vehicle-dynamics-evidence.md` row 68). **In since 0.1.42** to 0.2 m deep, rigid past it (`physical-car.md`, "Body
   contacts"): a harder hit still ends in a step.
5. Rear and side consequences: a bent rear axle (independent and twist-beam ones bend since 0.1.41) or shell, a crash severity that can end the stage.
6. Connect finding 8: doors and panels first, then control arm, damper, hoses, aero.

Keep: the heat model, leak and rim running, seeded draws, the frontal thresholds.

Items 2, 3 and 5 leave the game's own damage rules: decided 2026-12-23 (`physical-damage.md` "Decisions"). Items 1, 2, 3
and the doors are built; 4, 5 and the rest of 6 are open.

## Limits

Two cars, two stages, one draw seed. No comparison with NGP on the same crash. No real crash data for a rally car, so
the thresholds are judged against a road car. Break rates of real suspension parts: single incidents, no statistics.
