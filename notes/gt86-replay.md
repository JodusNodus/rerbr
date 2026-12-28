# A real GT86's track logs on the physical car

The physical car from a real car's numbers alone, driven by that car's recorded steering, its yaw rate against the gyro and
its tyres' temperatures against the logged ones. Scripts `harness/gt86_replay.py`, `harness/gt86_heat.py` (the car is made in it, each value graded), replay `crates/rerbr-car-physics/examples/replay.rs`.

**Why this car:** the most openly measured one found: 125 logged sessions of one Toyota GT86 (MIT licence), damper travel,
published CG height, weight split, tracks, ratios and steering ratio, and a published vehicle model on the same logs to
compare with. A road car on track tyres on tarmac: it says nothing of loose ground or rally tyres.

## Method

- 41 dry sessions, 14 days, 4,128 turns, 2025-06 to 2026-01, four named tyres and unnamed ones; one engine, before the crash of 2026-04-06.
- The steering goes in as recorded. Speed is held to the log's by the pedals, so this tests steering to yaw, not pace.
- Tyre: the catalogue's `rally-tarmac-dry` in 255/40 R17, not adapted to the real tyres. Road: the flat plane.
- Roll stiffness from the damper travel of 2025-11-01, a day that is not scored.
- Error 100 sqrt(sum of squared yaw error / sum of squared yaw) over the turns, the logs' project's measure. Its simple
  formula, fitted here to the other days' logs, and bare geometry stand beside it.
- The gyro reads 0.874 of the truth: 471 laps, each of which turns the car 360 degrees. Steering zero is each log's own.

## Result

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
  force; ours do not. 0.05-0.075 deg of road wheel per kN of front axle force closes the gap up to 0.8 g; 0.15 is taken as
  typical of a small strut car (doi.org/10.3390/wevj17120668, section 2.5). A slower steering ratio (14.5 for 13.1) scores
  the same, so the logs do not tell the two apart.
- With compliance the car then understeers too much at 1.0-1.2 g (19 and 36 deg for 16 and 29): front grip or the front's
  share of the load transfer is a little off. Not resolved.
- **Anti-lock matters.** Without it 38 of 39 big slides began on the brakes and the error was 19.9 %. The real
  car's works: in 757 s over 60 bar its worst wheel is past 10 % slip a tenth of the time, past 30 % for 0.4 %. The replay
  eases the pedal past 10 %; 5 slides are left, all on the brakes.
- No guess carries the result: over its range each leaves the total at 18.3-20.3 % (`--sweep` on every fourth session, base
  18.8 %; CG height moves it most), but for the steering ratio's 17.5 %.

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
- **Real pressure rises 13 % (absolute) from cold**, about 0.35 bar. Ours stays as set.
- Track tyres on a road car: warm-up and window carry over as mechanisms, not as a rally tyre's temperatures.

## Limits

- Anti-lock and compliance were added after seeing the first results. Compliance is off in the main column.
- Guessed, for want of data: suspension points, camber, tyre spring rate, differential, damping, mass with driver.
- Not in the replay: banking, crests, road grip by track, tyre pressure and wear, the real car's stability control.
- The logs' project reports 14.0 % for its own fitted model on other sessions and turns: not comparable directly.
