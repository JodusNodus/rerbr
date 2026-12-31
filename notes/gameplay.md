# Gameplay

Input, the frame loop, race flow, options, weather, scripted events, the rally school, circuits and saves around the physics
step. Code: `crates/rbr-gameplay` (its `README.md` has the module map), `rbr-school`, `rbr-session`, `rbr-input`. Each module's
comment says what it ports and where it differs; this note holds what spans modules, the choices and what is open. Addresses
are `RichardBurnsRally_SSE.exe` 1.02. The original in full: `rbr-recomp/notes/gameplay-loop.md`,
`rbr-recomp/notes/weather.md`, `rbr-recomp/notes/scripted-events.md`. Beside this note: [formats.md](formats.md) (files),
[cameras-hud-launcher.md](cameras-hud-launcher.md), [season.md](season.md) (the championship), [sound.md](sound.md).

## Control payload

Each step the car takes eight words (`CarControl`, `rbr_gameplay::control`), which the recordings hold after the filter:

| Word | Meaning |
| --- | --- |
| 0 throttle, 1 brake, 2 handbrake, 3 clutch | 0 to 1. Measured: word 0 at 1 speeds the car up |
| 4 steering | -1 to 1, positive to the right |
| 5 flags | 1 gear up, 2 gear down, 4 select the gear in word 6, 0x10 call for help, 0x20 reset |
| 6 gear, 7 aux | the selected gear; the aux byte |

The live path is NGP's handler (`control::ngp`), which passes the words unquantized. A replay's entries go through the game's
nine quantized bytes.

The NGP addresses in the code are 7.4.778's. In 7.5.779, which the RallySimFans recordings ran, the poll is at 0x10006e70 and the
direct gears at 0x1003c4d0. The strand NGP's 1000 Hz thread posts each control to is 0x10098270 -> 0x10094200; the code does not
name it.

## Device poll

`poll/` turns the devices into the raw words, `rbr_input` reads the devices.

- A pedal's `Invert*Axis` counts only once its axis has moved twice, and leaves a button alone. The game inverts an axis that
  still settles, so a pedal is pinned until it is touched.
- An axis stops settling as soon as its device has reported it (`devices::Input`). A device that reports only on change would
  otherwise need two moves before its first press counts.
- The launcher's binding capture takes an axis's rest from its first report: against the centre a pedal that rests at an end
  binds at once, perhaps the wrong way round. An analog action holds a pressed button for 200 ms, as a DualSense's trigger
  presses its button before its axis moves.
- The keyboard's state is the keys held at the frame, so a tap shorter than a frame is missed.
- The install's controls are not imported: the player sets them again (the owner's choice).

## Input filter

Every live control passes 1.02's filter grid (`filter.rs`): per channel a cell with a curve, rise and fall rates and a fade
with speed. Live play always takes the grid built into the game and never the install's `PC_InputFilter.ini`: RSF renames that
file, and with it gone the built-in keys run at a tenth of the retail file's rates, about 3 s to full lock. So the launcher
always passes our rates for keys and stick. A wheel keeps its cell without the fade. `--boot` never runs the filter: a
recording holds the payload behind it.

## Steering input

How a gamepad's stick and the keys become steering, ours, on the input side only (`rbr_gameplay::steering`,
`rbr_input::devices`, the launcher's Controls page). The 1.02 poll takes a stick for a wheel, so it goes from lock to lock in
one step.

1. The device reads the stick's round gate as square, then takes its dead zone and saturation, and marks the axis as a stick
   (`STICK_CELL`). A stick is an axis of a device that SDL or evdev calls a gamepad.
2. The filter applies the response and the rates to that cell. For the speed `v` in m/s, the slip angle `a` and the stick's
   travel `x`:

```
remaining = 1 - min(abs(sin(a)) / sin(release_angle), 1)
lock      = 1 - fade * min(v / saturation_speed, 1) * remaining
bend      = min(curve * clamp((v - 1.5) / 2, 0, 1), 1) * remaining
target    = sign(input) * lock * (x + (x*x - x) * bend)
```

So a small slide gives lock back at once and straightens the curve, and at the release angle both effects are gone. The rates
scale with the lock, but a return to the centre never takes longer than its set time.

- The feels Direct, Balanced (the default) and Smooth set the rates, fade and release together (`steering::Feel`); other
  values show as Custom. Keys take 0.4 s to full lock and 0.2 s back.
- A replay holds the payloads before the filter and the stepping arguments, so `--stick-steering` and `--key-steering` are
  arguments of the stepping program. The three-value form of old replays has no fade (`Stick::legacy`).
- The curve's shape is OpenCMR2's (`StageObject_ShapeThumbstickSteering`), its speed our fit to a wheel driver's lock
  (`harness/steer_fit.py`).
- Stronger aids need the car's state after a step: AC Advanced Gamepad Assist aims for a share of the front tyres' peak slip
  angle and countersteers by the rear's, CSP's Gamepad Force pushes a rack against the aligning torque, BeamNG limits
  understeer by grip and leaves that off on gravel.

## Race flow

| Step | Module | Ours, where it differs |
| --- | --- | --- |
| The frame's clock, whole steps, settling | `tick`, `game` | |
| Set-up, countdown, go, pause, end page | `stage`, `camera_go`, `pause_menu` | |
| Start, splits, finish on the physics clock | `markers`, `timing` | |
| The race clock and the start | `race_clock` | It sums in f64: the game's f32 at 1/720 s steps is 3.6 s long after 10 minutes and 18 s short after 30. A jump start is judged on every stage; the game skips stage numbers that end in 8 and 9 |
| The end | `flow`, `result` | No time limit; the game retires at 1800 s, which cuts off long community stages. A race left early ends as `Left`, but behind the finish line it is a finish whatever ends it |
| Records | `record` | Written at the finish line, so a restart or a closed window in the 20 s before the end keeps them. A stage without a record has none (`NO_TIMES`); the game compares with 5, 10 and 20 minutes |

A physics error ends the live process and the viewer with it, so the launcher shows the drive's log.

## Scripted events

- The call for help puts a standing car back on the road with a penalty; a moving one (over 1.5 m/s) is asked to stop. A car
  that falls off the world gets the same help once a fall (`fall.rs`), one held against a wall gets it by the original's rule
  (`stuck.rs`).
- The viewer plays our own scene of the help (`rbr_render::recovery`) from the car's words (`car::Assist`), so a physics that
  does not fill them raises none. The bird strike feeds only the sound. The original's crash-site scripts are never used.
- A script character whose load script's `CreateCollisionMesh()` is not 0 has a 0.3 m sphere at its point: marshals, media,
  mechanics, spectators and deer, in 146 of the 217 retail scripts that define it. A car that reaches it is a rally incident:
  the help, with its penalty while the assistance gate is open. This holds for the physical car only (`rbr-standalone`'s
  `colliders`, `physics::contacts`), once each time a sphere is reached; the original retires in every step of the contact.

## Rally school

`rbr-school` is a `Format` on the stage loop: `SchoolRun` feeds the lesson's filter bank as the original's listeners do and
judges at the end. Its modules hold the rules and the addresses.

- Any car can take a lesson (`--school N`), car 5 by default as in the original; only slot 5 without a pack takes the lesson's
  setup. Each physics keeps its own results in its records' folder; a lesson writes no stage record.
- A lesson has no countdown: the brief's confirm drives at once.
- The demonstration and the ride of lesson 5 play in the viewer (`rbr_render::school_demo`); the ride gives grade 4. A
  replay of a lesson races Richard's ghost (`Ghosts\rse<lesson>.gho`), which lessons 4, 10, 14 and 16 do not have.
- `SCH1` carries the step's speech ids and a failed lesson's reasons as text keys; the viewer looks them up in the game's table.
- `scripts/school-sweep.sh` drives every lesson with the autopilot. Every lesson ends; 0, 1, 2, 10 and 11 pass, the others fail on
  its time or lines, and lesson 8 (15 s in a band of 85 to 115 km/h) is out of its reach.
- Inferred: the time the failure page compares is the HUD's; a check that leads another is armed by its bounds.

## Race options

`race_options.rs` turns the menu's words into damage level, aids and penalties. Checked against the recordings: damage level 1
with the default aids and level 3, and the championship's Rookie and Champion.

## Weather

`weather.rs` draws from the season table as the game does; `--weather`, `--season-row`, `--wear` and `--wetness` choose
(`rbr-standalone/src/args.rs`).

- Any table row starts like Random with that row. The good rows come from `misc/nice_w.ini`, the bad from `bad_w.ini`.
- Map 68 has a table row but is in neither list: the original stops there on good and bad weather, ours takes the map's first
  row (`Season::unlisted`). A map without a row still stops.
- The launcher offers a rally's weather (the season's, or each stage's good or bad) and, ours, the road's wear where a
  stage's wears differ (`stage_wear.rs`): 54 of the 86 retail variants do.

## Sessions and circuits

`rbr-session` is the layer above the stage loop. It depends on `rbr-gameplay`, which calls the `Format` trait and so holds it.

| Word | Meaning |
| --- | --- |
| Course | The geometry: the drive line, its gates, open or closed |
| Format | The rules of a session: how it is timed and ends. `LapRules` for a circuit, `SchoolRun` for a lesson, none for a rally stage |
| Session | One run of a format on a course, with a car and conditions |
| Mode | What the player chooses: a stage, a circuit, a championship, the school. `FlowMode` is the original's word, not this |

- A closed drive line says so: the first `.trk` record's two words are `trk::CLOSED_LINE_WORDS`, and its last record repeats the
  first. NGP's line search wraps at the seam (`line_search::project_closed`), so the car's distance drops by a lap there. No
  recording of the original has a closed line: this is ours, checked on a ring.
- The seam is the lap line and the spawn. A converter puts the car 1 m past it, or the next step can count a lap. The stage's
  own start, finish and end keys lie at 40000 m, so the 1.02 timekeeper never fires.
- A circuit is a BTB stage with `circuit = 1` in its `track.ini`, or one whose line ends where it begins (`rbr_btb::circuit`),
  which stays a stage on the Drive page too. The Circuit page starts it with `--laps N|open`.
- Penalties count in the lap they are taken in. The off-stage retire needs the championship's flow, so a circuit never has it.
  Restart keeps the best lap.
- `LAP1` carries the laps to the HUD, whose lap clock stands in the race clock's place. A completed lap is offered to the best
  laps at once (`lap-records.ini`); a circuit writes no stage record.
- Both physics play circuits and lessons.

What is left of the plan: a ghost a lap; pace notes, scripted events and the season's pace plan on a closed line (their
keys fire once and read the distance as an open line's); the converters writing the closed ring themselves.

## Saves

Layouts are in [formats.md](formats.md). `Saves` keeps each physics' records in a folder of its own.

- `times.tsv` in the player's folder is the launcher's log of every finished stage run: a line each with the time, stage, car,
  class, road, physics and its version, penalties, splits and the replay file. Laps and lessons are left out.
- A replay (`.rrp`) has files beside it: `.physics` (the exact version, which it needs), `.fingerprint` (its stage's and car's
  files), `.damage` (what the car started with) and `.setup` (a copy of the drive's setup, which the replay builds its car from).
  Each frame's digest is compared, so a changed car, setup or build stops the replay at the first frame that differs.

## Open

- Tune the stick on a pad: the feels' rates and fades, the dead zone, and whether the curve should pass a square at speed. The
  fit has powers of 2.4 to 3.1 above 24 m/s. It rests on one driver with a G923 on tarmac and snow; gravel is missing.
- A wheel in Xbox mode is read as a stick, since it reports a gamepad's buttons. SDL's joystick type, and on Linux SDL's list of
  wheels by vendor and product, would tell them apart. Rumble, trigger effects and a slip-angle assist are not built.
- A device that reports only on change was never tried with the binding capture.
- Script characters have no box in NGP's world: the item selection lives in the renderer, and their placements would join the
  boot in the original's order.
- Race options: damage levels 0 and 2, other aids and automatic gears are unchecked.
- Never compared with the original: a school drive, its judged replay's ghost timing, a ghost with an outside-assistance
  penalty, the rule for when a record is submitted, and the pick of the state after the countdown in a championship (`M8840`
  0x4888bf, from the disassembly only).
- School: whether the physics steps during the brief, how untimed lessons start, `EndRace`'s order against the HUD's tick.
- The full replay buffer is not in our code. `E19ClsScan` (0x499ff0) keeps runs of equal controls. At run 0x20f56, after 945 s of
  controls that change every step, `E19QccFire` (0x49af10) sends no control, and after that step `TicPhysicsRecording` (0x47f4fb)
  ends the race with zero times. NGP replaces both calls (0x47f4c3, 0x47f4ce) with a buffer that grows. No recording gets there.
