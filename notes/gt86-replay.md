# A real GT86's track logs on the physical car

The physical car from a real car's numbers alone, driven by that car's recorded steering, its yaw rate against the gyro and
its tyres' temperatures against the logged ones; and two historic race cars, on whether the steering should give. Scripts
`harness/gt86_replay.py` (makes the cars, each value graded), `harness/gt86_heat.py`, `harness/revs_replay.py`; replay
`crates/rerbr-car-physics/examples/replay.rs`.

**Why this car:** the most openly measured one found: 125 logged sessions of one Toyota GT86 (MIT licence), damper travel,
published CG height, weight split, tracks, ratios and steering ratio, and a published vehicle model on the same logs to
compare with. A road car on track tyres on tarmac: it says nothing of loose ground or rally tyres.

The [Fuji pressure check](part-throttle.md#electronic-throttle-on-a-road-car) uses measured pedal, plate and manifold pressure separately from the yaw replay.

## Method

- 41 dry sessions, 14 days, 4,128 turns, 2025-06 to 2026-01, four named tyres and unnamed ones; one engine, before the crash of 2026-04-06.
- The steering goes in as recorded. Speed is held to the log's by the pedals, so this tests steering to yaw, not pace.
- Tyre: the catalogue's `rally-tarmac-dry` in 255/40 R17, not adapted to the real tyres. Road: the flat plane.
- Suspension roll uses the wheel centres' height difference in body axes. The former projection onto a world axis
  varied by 2.7° in a steady circle. `harness/test_gt86_replay.py` checks both axles as the heading changes.
  The correction changes only the two roll channels.
- Roll stiffness from the damper travel of 2025-11-01, a day that is not scored.
- Error 100 sqrt(sum of squared yaw error / sum of squared yaw) over the turns, the logs' project's measure. Its simple
  formula, fitted here to the other days' logs, and bare geometry stand beside it.
- The gyro reads 0.874 of the truth: 471 laps, each of which turns the car 360 degrees. Steering zero is each log's own.

## Result

These original runs use rigid suspension mounts. Here “compliance” means a loss at the steering input
in the replay harness. The [front bushing trial](#front-bushing-trial) below compares the physical
suspension response with a fresh rigid run.

| Yaw error, % | Turns | Physical, from specs | Formula fitted to the logs | Geometry | Physical, compliance 0.05 |
| --- | --- | --- | --- | --- | --- |
| Gentle | 279 | 28.3 | 8.3 | 42.5 | 20.7 |
| Medium | 711 | 20.2 | 10.6 | 51.8 | 14.8 |
| Near the limit | 2,591 | 17.6 | 17.6 | 69.7 | 16.4 |
| Direction change | 432 | 17.8 | 19.3 | 68.0 | 17.2 |
| **All but slides** | 4,013 | **18.0** | 17.8 | 68.1 | 16.6 |
| Slides | 115 | 52.5 | 54.5 | 103.7 | 51.8 |

| Steering past geometry, deg of wheel | 0.2 g | 0.4 g | 0.6 g | 0.8 g | 1.0 g | 1.2 g |
| --- | --- | --- | --- | --- | --- | --- |
| Real | 2 | 5 | 7 | 10 | 16 | 29 |
| Physical, from specs | 1 | 2 | 3 | 7 | 15 | 31 |
| Physical, compliance 0.05 | 2 | 4 | 6 | 10 | 19 | 36 |

- **Near the limit the mechanics and the tyre hold**: as good as the fitted formula, with nothing fitted to these logs.
- **Below 0.8 g it understeers too little: the steering gives nothing.** Real racks, columns and bushes yield to the side
  force. This baseline stays rigid. 0.05-0.075 deg of road wheel per kN of front axle force closes the gap up to 0.8 g; 0.15 is taken as
  typical of a small strut car (doi.org/10.3390/wevj17120668, section 2.5). A slower steering ratio (14.5 for 13.1) scores
  the same, so the logs do not tell the two apart. [Two other cars](#two-revs-cars-does-the-steering-give) disagree
  on the effect of steering loss, which remains a replay-only option.
- With compliance the car then understeers too much at 1.0-1.2 g (19 and 36 deg for 16 and 29): front grip or the front's
  share of the load transfer is a little off. Not resolved.
- **Anti-lock matters.** Without it 38 of 39 big slides began on the brakes and the error was 19.9 %. The real
  car's works: in 757 s over 60 bar its worst wheel is past 10 % slip a tenth of the time, past 30 % for 0.4 %. The replay
  eases the pedal past 10 %; 5 slides are left, all on the brakes.
- No guess carries the result: over its range each leaves the total at 18.3-20.3 % (`--sweep` on every fourth session, base
  18.8 %; CG height moves it most), but for the steering ratio's 17.5 %.

## Front bushing trial

`cargo build --release -p rerbr-car-physics --example replay`, then
`scripts/heavy.sh python3 harness/gt86_replay.py --bushing-trial` with the local logs, NumPy and DuckDB.
The two runs below use the same car and 41 sessions with the recorded steering unchanged. The earlier
“compliance 0.05” column subtracts steering input. This trial instead uses a guessed [wheel mode](../docs/cars.md#experimental-suspension-bushings)
on each front corner, 0.5 mm/kN and −0.10°/kN lateral at the hub, damping time constant 20 ms.
The choice follows the earlier trial at equal wheel loads without moments. These logs informed the choice.

| Yaw error, % | Turns | Rigid mounts | Front bushings | Days improved |
| --- | --- | --- | --- | --- |
| Gentle | 279 | 27.99 | 20.24 | 12/12 |
| Medium | 711 | 19.27 | 13.58 | 12/14 |
| Near the limit | 2,591 | 17.86 | 17.39 | 7/14 |
| Direction change | 432 | 17.92 | 18.08 | 5/14 |
| Slides | 115 | 53.15 | 52.07 | 9/12 |
| All but slides | 4,013 | 18.09 | 17.44 | 8/14 |
| All | 4,128 | 22.76 | 22.09 | 9/14 |

The last column counts days with lower error among days containing that type of turn. Both
runs use the same turns. The improvement is most consistent in gentle and medium turns.
Spins fell from 6 to 1, losses of speed from 21 to 7. Extra steering wheel angle at 0.6 g went from
3.5° to 6.4° against 7.2° measured. At 1.0 g it went from 16.8° to 22.9° against 15.8° measured.
The trial improves low-load understeer and overstates it at high load. It gives no independent estimate
of the GT86's bush rates. Steering ratio, tyre response and column flexibility remain confounded.

To inspect the trial's left wheel without the logs, run the following with NumPy installed.
The inward test should give 0.5 mm inward travel and +0.10° yaw.

```sh
mkdir -p target
python3 harness/gt86_replay.py --bushing-trial --spec > target/gt86-bushings.json
cargo run --release -p rerbr-car-physics --example handling_probe -- target/gt86-bushings.json figures
```

## Tyre heat

`harness/gt86_heat.py`: 25 drives of ten minutes or more, 13 from cold tyres, in 7-36 °C air (the logs' weather record).
Real surface: infrared on the tread's middle, 10 Hz; on cold mornings it reads the valve's temperature within 2 K. Real
inside: the gas temperature the pressure gives. Session means after five minutes, °C:

| | Front left | Front right | Rear left | Rear right |
| --- | --- | --- | --- | --- |
| Real surface | 71 | 72 | 76 | 76 |
| Tread (grip, wear and the HUD read this) | 73 | 62 | 63 | 58 |
| Skin (nothing reads this) | 36 | 34 | 32 | 32 |
| Real inside, cold starts | 69 | 61 | 65 | 60 |
| Carcass, cold starts | 66 | 57 | 57 | 53 |

| Rise from a cold start, K | 1 min | 3 min | 6 min | 9.5 min |
| --- | --- | --- | --- | --- |
| Real surface | 11 | 16 | 25 | 27 |
| Tread | 5 | 12 | 21 | 25 |
| Real inside | -1 | 6 | 15 | 23 |
| Carcass | 2 | 7 | 15 | 20 |

- **Warm-up holds**, tread and carcass, with nothing fitted. Front tyres' insides are 3-4 K cold, the rears' 7-8: not explained.
- **The working window holds**: a lap's cornering stays within 2 % from 50 to 100 °C of surface (387 laps) and is 2-3 % less at
  40-50 (8 laps). No loss shows at 90-100 °C, where ours takes up to 3 %.
- **The skin is wrong by 40 K.** The road takes its heat too easily and the tread gives it too little: a tenth of
  `ROAD_CONDUCTION` and 0.67 mm of rubber to the tread for 4 mm put it at 50-66 °C, its warm-up and swings nearer the real
  ones. Fitted on half the drives in a copy of the heat step, the road's coefficient alone halves the error on the others
  (35 to 18 K). Not changed: the tread moves 0-3 K and the yaw error not at all. Do it before anything reads the skin.
- **Real pressure rises 13 % (absolute) from cold**, about 0.35 bar. Ours stays as set, the hot value. From a stage's 35 °C to a
  70 °C carcass the gas law gives 0.33 bar: by the pressure terms ([physical-setup.md](physical-setup.md)) our cold tyre's
  cornering stiffness is 7-9 % low (worked out, not measured). The carcass it would follow warms as the real gas does.
- Track tyres on a road car: warm-up and window carry over as mechanisms, not as a rally tyre's temperatures.

## Grip against slip angle

Sideslip is not logged; it is the GPS course rate less the gyro's (over 0.874), zeroed on the straights, moved to the axles from the
antenna (2.15 m ahead of the rear axle, fitted). Scripts and README: `~/rerbr-dev/hunt-analysis/scripts/slip-curve/`.

- **Can it be trusted?** The same method on the Revs cars, whose slip was measured: within 0.5° (250 LM) and 0.7° (Corvette) 90 % of
  the time, 0.2-0.3° low, up to 7° only. Beyond 8° only the GT86 itself: Doppler against positions 0.6° apart (median), against the
  accelerometer over 1.5 s slope 0.98, r 0.88.

| Front axle, side force over load | 2° | 4° | 6° | 8° | 10° |
| --- | --- | --- | --- | --- | --- |
| Real | 0.63 | 1.00 | 1.14 | 1.16 | 1.15 |
| Physical 0.1.57 | 0.77 | 1.07 | 1.17 | 1.18 | 1.13 |

| Rear axle in slides, total force over the same corner's at 5.5-8° | 8-10° | 10-13° | 13-20° |
| --- | --- | --- | --- |
| Real (80 % range; corners) | 1.00 (0.99-1.01; 74) | 0.97 (0.96-1.00; 34) | 0.97 (0.90-0.99; 9) |
| Physical 0.1.57, `slide_slip` 0.2 | 0.98 | 0.94 | 0.91 |
| 0.1.58, 0.3 | 0.99 | 0.97 | 0.93 |

- **The front's peak height holds** (the rear's does not, [below](#held-on-the-real-motion)); **past it ours fell too early.** The real rear keeps more than 0.2 gives in all eight variants of the
  uncertain inputs and all six of slip source and scale (1-6 points; three of the six leave room for none). Changed in 0.1.58
  ([tyre-evidence.md](tyre-evidence.md#the-fall-past-the-side-peak)).
- Below 5° the real front is softer: partly its steering and suspension giving, not told apart, so left alone.
- The replay on 0.1.58: gentle 28.1 %, medium 19.8, near the limit 17.6, direction change 17.8, all but slides 17.9, slides 52.4.

## What 10 % would take

The logs do not allow it. Turns but slides, days not used for the fit (2026-12-29, Physical 0.1.58):

| Yaw error, % | Gentle | Medium | Near the limit | All but slides |
| --- | --- | --- | --- | --- |
| Physical, from specs | 27.8 | 17.6 | 17.0 | 17.7 |
| Physical, 26 values fitted to the free drive | 16.7 | 12.4 | 14.5 | 15.2 |
| Boosted trees on the same inputs' last 2 s | 8.3 | 8.6 | 10.8 | 10.8 |

- Gentle and medium turns reach 9-10 % with steering give and a slower ratio (15.2), at a point's cost near the limit.
- Near the limit 8 % of the time holds 41 % of the error: the tail steps out, or the wheel moves fast. Little is won by the road's bank
  and crests (0.2), the best grip per session (0.3) or faster steering logging (about 1 at most).
- **The free drive cannot judge the rear.** Nobody catches the car, so it favours a rear that grips too well: with one set of values
  5 % less rear side grip takes it from 4 spins to 367. A better score is not a better tyre.

## Held on the real motion

The car is kept on the real yaw rate and sideslip by side forces at its axles, on the ground; what they have to be is our error in
axle force, at the real state, with nothing building up. 271 min of cornering, 41 sessions. Coasting:

| Side force over load | Real | Physical 0.1.58 |
| --- | --- | --- |
| Front, 7-9° (963 corners) | 1.29 | 1.31 |
| Rear, 7-9° (53 corners; 80 % range) | 1.26 (1.22-1.29) | 1.40 |
| Rear's extra slip at 0.6 / 0.8 / 1.0 | 0.15 / 0.18 / 0.24° | |
| Front's extra slip at 0.6 / 0.8 / 1.0 | 0.46 / 0.57 / 0.66° | |

- **The differential and the drive split hold**: each rear wheel's slip under power is within 1 point of the real one's nearly
  everywhere, 1.6 at worst.
- **The rear's stiffness holds, its ceiling is about 0.14 too high** (0.11-0.19): on every tyre and track, in both directions and on
  all days but 2025-10-04; the same in corners where the tail later steps out and where it does not, so not a matter of slippery
  moments. The real axles level off nearly alike, as four equal tyres should; ours part, because the rear carries less of the load transfer (the
  front 66 %, from the damper pots) and our tyre gains much grip as its load falls.
- **A light wheel gripped too well; changed in 0.1.59.** `N_MU_Y` 0.87 is fitted over 2-6 kN and ran on below: 1.20 of the 4 kN level
  at 1 kN, 1.31 at 0.5. Four published road sets, linear in load, give 1.06-1.14 and 1.06-1.17. Below the reference load the
  friction now goes straight on (`brush::load_factor`): 1.10 and 1.11, braking 1.05 and 1.06. Above it the
  power stays: the Goodyear sweep follows it to 10 kN (0.88), and a straight line would take 5 % from a wheel at 8 kN.
  - Held, steady slip of 4-9°, real less ours: front coasting -0.019 → -0.005, rear -0.150 → -0.131, rear on the power -0.180 → -0.160. The
    free drive is no better: all but slides 17.9 → 18.1 %, spins 4 → 6.
  - Scorecard 77 → 78 rows in band: `tarmac-peak-fx-load-exponent` 0.933 → 0.943 (band from 0.94), the side's 0.850 → 0.868.
  - Eight cars: cornering peak 0 to -1.3 %, stop from 100 km/h 0.13-0.33 m longer, 0-100 the same, speed gained out of tight
    1 g corners 0 to -1.2 %, the Peugeot 205 T16 E2 -2.4 % (sixteen radii). The grip level was not raised to make up for it.
  - Nothing was retuned after it: the grip rows are stated at 4 kN, where the factor is 1, and wet, locked and sliding shares are ratios at
    one load. The eight cars' tarmac setups (`./car drive`) behave as before on their own tyres, 22 clean runs of 32 for 23. Their grips
    on NGP rank the same before and after on the four cars tried both ways.
- The rest of the rear's 0.14 is not explained: a more even transfer (0.55) helps the rear by 0.04 and spoils the front by 0.07. The
  rear suspension is guessed, so it says nothing sure of the tyre.
- **Drive and braking in a turn: no fault found.** The real tyres lose up to 0.05 more side force than ours on moderate brakes or
  power at steady slip. A friction shape that takes part of this away (exponent 1.7 for the ellipse's 2) breaks three measured rows that hold
  now. Under hard braking the front is 0.2 low, on guessed brake balance and few corners: open.
- The front's extra slip, about 0.1° per kN, is the steering's give again.
- Of 1,626 moments where the tail steps out, 82 % come on the throttle, 11 % under braking, after no more bump than elsewhere.
- Fitting the car to this error alone gives one that loses the tail in 12 % of one-second free runs (1 % before): rejected.
- Scripts: `~/rerbr-dev/hunt-analysis/scripts/gt86-held/`.

## Two Revs cars: does the steering give?

`harness/revs_replay.py`: a 1963 Corvette Grand Sport (5 outings, 102 min, Palm Beach and Laguna Seca) and a 1965 Ferrari
250 LM (3 outings, 55 min, Palm Beach) of Stanford's Revs database, ODC-BY 1.0. Their steering was measured at the wheel
against the road wheels, so no steering ratio is guessed. Tyre: the catalogue's `classic-tarmac` in their sizes.

The rule, set before the first run: steering give goes into the physics only if both cars understeer too little below 0.8 g
without it. **It fails: the 250 LM does, the Corvette understeers slightly too much.** Front less rear axle slip at steady g,
deg (steering less wheelbase x yaw / speed; needs no sideslip sensor):

| | 0.2 g | 0.4 g | 0.6 g | 0.8 g | 1.0 g |
| --- | --- | --- | --- | --- | --- |
| Corvette, real | 0.05 | 0.09 | 0.32 | 0.54 | 1.44 |
| Physical | 0.07 | 0.19 | 0.40 | 0.74 | 1.95 |
| Physical, compliance 0.05 | 0.10 | 0.31 | 0.60 | 0.94 | 2.12 |
| Physical, compliance 0.15 | 0.19 | 0.49 | 0.93 | 1.39 | 2.58 |
| 250 LM, real | 0.09 | 0.32 | 0.61 | 1.28 | 2.40 |
| Physical | 0.02 | 0.10 | 0.23 | 0.36 | 1.08 |
| Physical, compliance 0.05 | 0.05 | 0.26 | 0.30 | 0.44 | 1.26 |
| Physical, compliance 0.15 | 0.12 | 0.38 | 0.51 | 0.85 | 1.66 |

- **The guesses do not turn it** (`--sweep`): the 250 LM stays under the real car over every range; the Corvette falls under
  its own at 0.6-0.8 g only with 270 mm front tyres for 230 or 45 % of the load transfer in front for 60, and then by 0.01-0.09 deg.
- **The tyres' stiffness is the bigger unknown.** At 0.6 g the Corvette's axles both slip 0.8 of ours, which leaves nothing for
  the steering; the 250 LM's 1.4 (front) and 1.2 (rear). Nobody published either car's tyres.
- **The yaw error is no judge here**: 54 % (Corvette) and 49 % (250 LM), because the car spins 41 and 15 times where the
  driver caught it. All that adds understeer lowers it, compliance too, also on the Corvette whose balance it spoils. A tenth more grip
  leaves 7 and 2 spins; the Corvette without its differential's lock under power 5.
- **Grip: the first real check of `classic-tarmac`'s level**, front axle side force over load at the same slip angle, 4 / 6 / 8°:
  Corvette 0.96 / 1.07 / 1.14 (Laguna Seca alone 1.07 at 8°), ours 0.94 / 1.05 / 1.07; 250 LM 0.79 / 0.92 / 1.00, ours 0.99 / 1.11 / 1.14
  and still climbing at 10° where ours is past its peak. Right for one, about 15 % high for the other. Race tyres, not named: no
  reason to move it. (Until 2026-12-28 this said 10-15 % low for the Corvette, from the most g held for 1 s, 1.19-1.24 against
  ours 1.04: a best moment, not the tyre's level. So low grip does not explain its spins.)
- **Power and brakes in a turn: no common error.** Extra rear slip at the same lateral g, scratch analysis, 80 % range by bootstrap:
  on power (0.25-0.5 g) Corvette 25 % (18-39), ours 28; 250 LM 2 % (-4-6), ours 26, and still 10 with a fifth more grip and no
  differential lock. On the brakes 8 % (1-19) and 14; -4 % (-8-2) and 10. The 250 LM's is not explained.
- **The answer to the wheel is on time**: steering to yaw at 0.8-1.3 Hz and 15-35 m/s takes 60-100 ms in all three cars, ours
  within about 20 ms of each.
- The first run had the Corvette's rear springs at 22 kN/m, stiffer than its measured roll allows; at 18 the result is the same.
- Estimated: springs, CG height, yaw inertia, load transfer split, tyres, camber, brakes. The gear is read from engine speed.

## Limits

- Anti-lock and compliance were added after seeing the first results. Compliance is off in the main column.
- Guessed, for want of data: suspension points, camber, tyre spring rate, differential, damping, mass with driver.
- Not in the replay: banking, crests, road grip by track, tyre pressure and wear, the real car's stability control.
- The logs' project reports 14.0 % for its own fitted model on other sessions and turns: not comparable directly.
