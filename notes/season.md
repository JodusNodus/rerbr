# Championship

Rallies and seasons the player builds from presets on any installed stage, against an AI field in their car's class. Ours,
on the 1.02 AI engine and service park. Code: `crates/rbr-season`, whose modules' comments hold the rules: `config` (what the
player picks), `event` (itinerary, running, standings, save), `field` and `ai` (the AI's stage), `track` (the AI's view of a
stage), `pace` and `car_pace` (a class's and a car's time on a stage), `service`, `team`. Nothing in it touches the physics: it
reads drive lines and hands the launcher times, standings and saves.

- A stage's reference time is a speed plan along the drive line (`pace`), so it needs no table of times and works on any stage.
  A BTB stage is timed on the `.trk` and `.dls` the game drives it with; over 38 stages on the boards its length is theirs within
  0.4 % at the median.
- The AI engine draws around that time with the drivers' skills. A car model is as quick within its class as its NGP specs say
  (`car_pace`); a model whose specs do not read runs at the class's pace.
- The season is driven on one physics line, kept in its save (`Event::physics`), whatever the Drive page has.
- A stage closed before its go or broken off by an error is not a retirement: it is still to drive.

## Calibration

The class table's anchor is `WRC 2.0`, 2003's cars as 1.02's, set to the 1.02 AI's best driver (level 2, dry). Everything beside
it follows the RallySimFans hot laps: 557k players' best times on 519 stages, exported by the owner, not in the repository. A
car's effect comes from `log t = stage + driver + car` per surface over each driver's times within 10 % of the car's best
(residual 2.9 to 3.3 %).

| What | How close | From |
| --- | --- | --- |
| Anchor against the 1.02 AI's best, retail stages | gravel 0.995, tarmac 1.066, snow 0.890 | `examples/pace.rs` |
| Stage times against the boards, 244 stages, standard deviation | 6.3 % tarmac, 6.1 gravel, 6.5 snow | the hot laps |
| Gravel and snow grip, share of tarmac's | 0.86, 0.85 | the hot laps' stage times; 1.02's own pars would have both slower |
| Class effects | within 1.1 % of the hot laps' | `examples/class_fit.rs`: a class's shape from its cars in the NGP sweep, its scale from the hot laps |
| Standing starts | 7.6 % RMS, 29 cars | the NGP sweep |
| Grip on a 40 m circle | 1.6 % RMS on the downforce alone | the NGP sweep; the cars' `TyrePerformancePct` and mass show no effect |
| A car's handling by drive and downforce | 1.5, 2.0, 2.3 % RMS on tarmac, gravel, snow, left out one at a time | 42 cars on the boards |

- On the retail stages the reference is some 14 % behind the boards' best time and 8 % behind the tenth.
- The NGP sweep runs every installed car: standing starts, the circle and full braking, on tarmac and gravel
  (`scripts/car-pace-sweep.sh`, read by `harness/car_pace.py`). It needs an RSF install: no retail stage has a straight long
  enough.
- `COMMIT` is what fast amateurs do in fast corners, so every class has it. The fit goes on improving up to 5e-4; 2.0e-4 is a cap
  above what the cars' own downforce gives (0.6e-4 in 2003, 1.3e-4 for a 2019 car), not an optimum.
- Tried in the plan without gain: a pace-note limit from the `.dls` severities, the grade, a standing start, other smoothing, a
  braking margin, a cap over crests, curvature smoothed after its sign is dropped (it reads the records' jitter as corners),
  another slowest corner, other top speeds.
- Not modelled per car: braking (5.5 % RMS by the brakes' hardware) and grip on gravel, whose spread on the circle does not follow
  the cars' specs.

## Decisions

| Choice | Reason |
| --- | --- |
| One championship mode; the crews are fictional | 1.02's season runs on its own stages and roster only, and its names stay out of the source |
| The road order changes no AI time | 1.02's AI has no such effect either; the player's place gives the road's wear by the 1.02 rule |
| Super Rally: a crew that retires starts again at the next leg, and each stage it missed counts as the fastest time plus 10 minutes | The WRC's rule; on in every preset. Without it a retirement ends the rally |
| A power stage pays 5 to 1 points, points go to the first ten finishers | The WRC's rules |
| A leg is a loop of stages run twice with a service between, one location a rally | As real rallies run; a small pool repeats stages |
| The AI's checks follow the stage's shape | The retail `ai.ini`'s are set by hand and barely follow it: 118 of 216 types match, and a constant would score as well |

`examples/track.rs` compares every retail map's generated track with `ai.ini` (total par 1.034 on gravel, 0.973 on snow, 1.070 on
tarmac); `tests/retail_tracks.rs` holds the bounds. `examples/season.rs` runs a season and prints it.

## Open

- A damp road costs the field a flat 4.5 %, half of the engine's wet 9 %; it is not a wet track of its own.
- The rivals' pace does not know which tyres the player drives, Pro or Classic.
- The teams' budgets and costs stay as the roster has them for a whole season.
