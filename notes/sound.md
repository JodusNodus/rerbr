# Gameplay sound

How `crates/rbr-sound` makes the sound of a drive, the service park and the rally school. The modules' comments hold the
rules, constants and what each number rests on; this note holds what spans modules, the choices and what is open. How
1.02 sounds: `rbr-recomp/notes/sound.md` and section 2 of `rbr-recomp/notes/marks-sound-ghost.md`. File layouts
(`audio.dat`, FMOD banks): [formats.md](formats.md). Modules and tools: the crate's `README.md`.

## Sound sources in play

- `CarBank::embedded` supplies every voice of a drive, a replay and a video, each at the gain its module gives it. Nothing
  is read from the install but the rally school's English speech (`Player::load_school`, `audio.dat`, on a lesson).
- Every car's engine is a bank of loops. `default_bank::for_car` takes the car's own loops or FMOD bank, else the kind of
  engine its spec or pack says, else the stock `Cars.ini` slot's: slot 2 the race four (MG ZR), 5 and 7 the flat four
  (Imprezas), the others the two-litre turbo four. The slot rule is a guess for a replaced slot.
- The co-driver is a pack ("Custom co-driver").
- Where each embedded file comes from, its licence and its edits: `crates/rbr-sound/sounds/CREDITS.md`.

## Architecture

The models turn a step into voice commands, the mixer turns the commands into samples, the device plays them.

- The sound reads the car from CAR1 (`rbr_recording::car::CarState`), the record the HUD, the telemetry and the wheel's
  lights read, whichever physics drives. A new thing to hear of the car is a field there and a line in each writer
  (`rbr-standalone`'s `physical/state.rs`, `rbr_physics::step::read::car_record`), not a record of its own. Fires and
  co-driver calls are SIG1's, the race clock RAC1's.
- `Contact::slide` is 0 rolling, 1 at the peak of the grip, 2 sliding. 1.02's grip word is `0.75 * slide + 0.5`.
- A step of sound is a 7 ms period in the live loop too, whatever the physics step. An answer of several periods carries
  its events in one of them (`Inputs::again`: the others have no impacts, calls, fires or speech codes).
- The window's sound hears from the frame's camera after it has followed the car, as the video export does, so a cut is
  heard on its frame. The in-car sound belongs to the bonnet and cockpit views.
- When a voice plays is 1.02's, or NGP 7.4.778's where it patches 1.02, unless the module says ours.
- Damage call 8 ("gearbox broke") follows SIG1's `speech` emits, not the handler's speech ring: about 24 damage functors
  step the ring, only the gear actuator's emits.
- The sound never writes physics or gameplay state.

## Hearing a change

- `rbr-sound --replay FILE.rrp --out WAV` renders a saved replay with the stepping program that drove it: the way to hear a
  change on a real drive. `--solo LAYER`, `--log CSV`, `--car-bank`, `--default-bank`, `--damage`, `--verge`, `--intercom`,
  `--spatial` and the rest are in the binary's doc comment. `Player::offline` gives a video its sound at 44100 Hz.
- It runs the car's own cues but hears nothing of the stage (water, glass, verge, woods, people): those need the viewer.
- `rbr-sound --recording` steps a 7 ms recording again under NGP's 1/720 s steps, so the car drifts from the recording by
  metres over tens of seconds; no pacing can close that.
- Examples: `extras`, `places`, `crash`, `menu`, `sweep`, `engine_loops` (`cargo run --release -p rbr-sound --example ...`).

## Output

`device.rs`, on cpal: the system's default output at its own rate, 48 kHz before 44.1.

- Linux queues two blocks of 512 frames, and the callback makes its own thread a realtime one (`SCHED_RR` 10). Where the
  system gives no realtime priority (`ulimit -r` under 10) the blocks are 1024. A better nice level alone leaves the
  dropouts in.
- From a command to the sink's monitor (PipeWire 1.6, 35 clicks): 37 ms (32 to 43) with 512, 73 ms with 1024. No dropout in
  15 s with 20 busy loops on the stream's two cores.
- cpal 0.18 or newer: 0.15 never recovers when its thread wakes after the queue ran dry; it repeats `POLLERR` and stays
  silent.
- The log says the rate and the block (`audio: 48000 Hz, 512 frames a block`) and counts dropouts at the 1st, 2nd, 4th and
  so on. A pause fades over 30 ms in the callback (`device::Door`).

## Places

Every sound of the car plays from its place on it (`places.rs`, `mixer/stage.rs`); the player only says what they listen
on, speakers or headphones (`spatial_sound`, `viewer --spatial`).

- The places come from the car: its wheels, and the engine and exhaust points of its model's `.ini`. A front engine's point
  is not believed on a car with under 46 % of its weight in front (Stratos, Exige, 911 GT3).
- Speakers is the default because it is right on headphones too, only flatter; the head's filters on speakers colour the
  sound, as the listener's own head filters it again.
- Speech, wind, cabin sounds, reflections, verge, siren, helicopter, birds and crowd play at a side or in the middle.
- On headphones an engine ahead can seem behind: the head's filters part ahead from behind by 1.3 dB at most up to 2 kHz,
  where the engine is, and by 3 to 4 dB from 4 kHz up. Height needs treble over 4 kHz, so a gravel road is heard left or
  right, not below.

## Volumes

Seven levers by what one tells apart by ear: overall, co-driver, engine, gears, road, knocks and crashes, surroundings.
`volumes.rs` says which voice is on which; an extra's lever is in its row. The launcher's and the pause menu's Sound pages
set them from 0 to 200 % (`volume`, `codriver_volume`, `engine_volume`, `gears_volume`, `road_volume`, `knocks_volume`,
`surroundings_volume`). A settings file without `road_volume` has the older four levers and is carried over.

- An FMOD bank's whole sound is on the engine's lever, its gears and turbo too: its events are one car's recording. A bank
  with a `transmission` event has its own whine, so ours is off (`FmodCar::mute`).
- A replay plays at the listener's volumes and places, not the drive's.
- While the Sound page is open the drive's last 8 s play over and over (`audition.rs`), at the levers as they stand.

## Rally cabin

The car's own sound: the samples and loops carry what a recording had, the cabin adds and removes the rest. `cabin/` splits
our engine loops into tone and noise and brings each octave to a real cabin's level; `mixer/cabin.rs` synthesises gears,
road, air, stones, body, studs, exhaust hits and limiter cuts; `mixer/around.rs` puts the cabin round the driver;
`mixer/open.rs` is the car from outside. Community banks (FMOD) keep their own engine as recorded.

It is measured against real cars, none of which ships: 73 onboards on gravel, tarmac and snow
(`~/rerbr-dev/references/onboards`, a script a measure), 13 roadside clips (`trackside`), studded tyres (`studs`).

| Real cabins | Median (quartiles) |
| --- | --- |
| Standing tone's share of the octave at 500 Hz and 1 kHz, tarmac | 46 % (37 to 55), 24 % (15 to 35) |
| Noise under the engine's lines on load at 250, 500, 1k, 2k, 4k Hz, dB under the whole, tarmac | -17 -18 -18 -23 -29 |
| The same on gravel at 1, 2, 4 kHz | -14 -17 -23 |
| The same on snow at 250 Hz to 4 kHz | -13 -11 -11 -15 -21 |
| 4.5 to 9 kHz against the whole, tarmac | -31 dB (-39 to -26) |
| Stones that stand out on gravel | 6 to 12 a second |
| Idle under the drive | 10 to 26 dB(A) |

What a measurement has to mind:

- A camera levels its own gain and rolls off over 8 kHz, so levels over time and the top octave are not copied. Octaves that
  rise and fall together are mostly that gain's.
- Voices sit in the octaves from 250 Hz to 1 kHz: only clips without one count there.
- `rpm.py` finds the engine's speed 93 to 98 % of the time; `measure.track` from 2500 rpm often locks to half of it.
- Measure our outside passes from 12 s on: the spoken countdown reads as a pass.

Rules that hold across modules:

- Tarmac throws no stones, whatever its name: 1.02's table mixes gravel into most tarmacs for a coarser roll, and stages lay
  those over clean roads for their grip. A ground whose first material is snow is all snow.
- Loose ground flies at the tread's speed, not the car's, so wheels that spin on the line throw stones.
- 1.02's samples the cabin replaces are not sent in the car (`cabin::replaces`): silent ones still take places under the
  sound limit.

## Engine

- The whine's pitch comes from teeth: the gears' pinions, which for the physical car come from pairs of 49 teeth
  (`physical::rest::pinion_teeth`; 49 is the median of 118 NGP packs), and the final drive's crown wheel, not its pinion.
  The nearest fraction to each ratio alone makes the pitch jump from gear to gear.
- The roadside sends the engine back: `rbr_render::roadside` probes the stage beside the car each frame, `reflections.rs`
  maps the probe to two taps. A placement counts by its footprint, a line with a thickness: by the cylinder round it a long
  wall would stand at the car. Bushes, bendable trees, spectators and cones are left out.
- 1.02's engine payload (`Sim7D30` 0x517d30): `p[2]` the turbo shaft's speed, rad/s; `p[3]` the charge over the air; `p[6]`
  the blow-off flow, `(charge - air) * lift * 0.05`; `p[7]` the blow-off valve's lift, which nothing reads. The physical
  car fills them from its engine model, scaled to the 1.02 sim's on one drive (`physical/state.rs`).
- A car has one source of anti-lag pops: under an engine model its bursts, else a turbo car's lifts (`exhaust.rs`). An FMOD
  bank plays them on its backfire event. 48 of the 57 RSF banks have that event empty: our own pops play there, unless the
  bank's overrun recordings crackle by themselves (`fmod::CRACKLE_SPREAD`).

## Tyres and surfaces

The road under a rolling wheel is the cabin's (`tyre::ground`). Three things come from the renderer each frame
(`rbr_render::sound`), and without them their voices stay silent:

- `water`: how deep a wheel stands in a puddle, and the wet; the swish. 1.02's own splash is 0 in every drive tried.
- `glass`: the wipers play as the blades move, wet by the water they sweep and dry for the rest.
- `verge`: the bushes and bendable trees the body is in, by their footprints. BTB stages have no such placements, so the
  brush never plays there; of the classic maps 33 % of the retail and 53 % of the modded have none within 8 m of the line
  (`rbr-render`'s example `verge_survey`).

NGP's road list is built in (`rbr_formats::world_tables::ROAD_SURFACES`).

## Impacts

A hit is a knock, or from a force of 3000 a blow; then the body crumpling and pieces landing (`impact.rs`). The set is built
from free recordings by `scripts/make-crash-set.py` and fitted to 31 onboard crash clips, about 450 hits
(`~/rerbr-dev/references/crashes`).

| ms after the hit | 0-15 | 20-40 | 40-70 | 70-120 | 120-200 | 200-350 | 350-550 | 550-900 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Real, dB under it | 0 | -4 | -8 | -8 | -9 | -12 | -10 | -10 |
| Ours | 0 | -2 | -5 | -8 | -7 | -10 | -9 | -9 |

- A real hit raises every octave of the driving alike and is the same on the ground as against a tree or a wall. The payload
  gives the point on the body and not what it touched, and needs no more.
- A scrape emits every step. One contact plays its first impact and then only one 1.5 times harder: 371 impacts of a Lancer
  scraping for 15 s become 22.
- To hear or count one: `crash_sound` in `rbr-standalone`'s `physics/crash_runs.rs` (ignored; `CRASH_STAGE`, `CRASH_HIT`,
  `CRASH_CSV`) and the example `crash`.

## A flat tyre

The physical car's alone, from each wheel's lost air and rim load, in the car only (`flat.rs`, `RAGS`, `PLOUGH`): NGP cuts no
tyre, its "lost" one is a worn tread. Onboards with a flat against the same car whole (`~/rerbr-dev/references/flats`):

- At racing speed (three clips) nothing changes on tarmac, and 1 to 2 dB at 4 kHz on gravel. The bang is at the hit itself.
- After some 3 km the tyre is in rags: slow and off the throttle the sound swings with every turn of the wheel, 3 to 4 dB at
  40 to 350 Hz and 4 to 8 dB over 1 kHz (one clip, tarmac).
- The bare rim on gravel adds 3 to 6 dB, the most at 4 kHz (one car).
- Between 1 and 3 km without air the way from whole to rags is a guess.

## Custom co-driver

`custom_codriver::Choice` is the one choice of a voice, from the `--codriver-*` flags; without `--codriver-mod`, or with the
voice `1.02` of an old command line, it is the built-in pack (`Choice::resolve`). The viewer loads the choice twice, for the
sound and for the HUD, which follows the fired calls without an audio device. Pack layout: `rbr_formats::pacenote`.

- A style is written for one voice's file names. The launcher pairs each voice with its best style (`codriver::coverage`) and
  calls a voice under 60 % in every style incomplete.
- The built-in voice is Kokoro-82M's bm_daniel (Apache-2.0), rendered by `scripts/codriver-tts/build_pack.py` from
  `calls.tsv`: 528 calls in five styles. The script's docstring and `README.md` have the steps; `tests/builtin_pack.rs` checks
  that every style covers every id of the plugin's English styles and that no two calls share a clip but the `TWINS`.
  Kokoro turns a final consonant before "." into a vowel, so the phrases carry no punctuation.
- The launcher installs it once (`builtin_pack` in the settings records the voice); a deletion stays deleted.
- The countdown, the go and the damage calls are always the built-in voice's (`CoDriverBank::builtin`). A jump start ends the
  countdown at once, a restart clears every latch (`Player::restart`).
- Which other text-to-speech voices may ship is the licence table of `scripts/codriver-tts/README.md`.

## School speech

`rbr_school::speech` has 1.02's rules (`E25School::OnSignal` 0x4b8200, `M80c0x` 0x4b80c0), `Speech::School` plays them at the
co-driver's volume. Inferred: a briefing plays once per lesson started, as no sender of kind 1 is reconstructed; each change of
SCH1's state stands for the flow steps' stops. The results page's emit `{2, 1, 0, lesson}` is left out: its payload contradicts
the handler.

## Service park

`menu.rs` plays the fan and the wind under metal hits and an impact wrench, on the launcher's Championship and Setup pages while a
repair stop is open and no drive runs. The wrench's rate and the levels are guesses. Co-driver previews share that output.

## Our recorded set

`scripts/make-elevenlabs-set.py` builds `sounds/elevenlabs/` from ElevenLabs takes, a row a file in
`scripts/elevenlabs-set.tsv` (cut, filters, rate, fades, loop, level, and optionally the `tone` and `shape` of the 1.02 voice
it stands for). The takes lie outside the repository (`~/Projects/rerbr-sound-sources/elevenlabs/`).
`scripts/elevenlabs-candidates.tsv` builds takes that are not embedded, for listening only.

The helicopter and the blow-off follow recordings (`~/rerbr-dev/references/world`, `heli.py`, `bov.py`): five rally helicopters
beat at 17 to 22 Hz with most of the energy from 250 Hz to 1 kHz, and nine valves heard outside stay within 6 dB of their top for
60 to 250 ms, loudest at 2 and 4 kHz.

Takes without a voice: rock, fence, barrier and snowbank hits (the payload names no object), wooden bridge and cattle grid (no
such surface).

## Extras, cues and the frame context

The sounds 1.02 has no voice for. A new one is a row in `extras.rs` and a rule in one of `cues/`; the file is built by the same
script with `--table scripts/elevenlabs-extras.tsv --out crates/rbr-sound/sounds/extras` and named in `CREDITS.md` (a test
holds every file to a row and a line).

- A cue reads `cues::Step`: the car, the step's impacts, the scene, the sky and the frame's `Context`, what the sound hears of
  the stage, which `rbr_render::sound::context` builds once a frame.
- The people are `rbr_render::people`'s: our figures on a 1.02 stage (marshals and photographers; its `.lbs` has no
  spectators, so its crowd is whistles and shutters), and on a BTB stage the placements whose material names people
  (`rbr_btb::people::groups`).
- Beds (woods, spectators, rain) play in stretches from here and there in their recording (`LoopVoice::bed`): from one end to
  the other the same birds come round some 20 times a stage.

## FMOD cars

A car's bank replaces the voices it supplies (`fmod.rs`, `mixer/fmod_mix.rs`, layout `rbr_formats::fmod`); the embedded set
fills the rest, and a missing or unreadable bank gives the default engine.

- All 63 banks looked at (57 RSF, 6 gvrc): `skid_int`, `skid_ext` and `gear_grind` are empty, and `gear` and `state` tile the
  values the shift logic sends. A downshift `state` of 0.487 to 0.497 lands in no region, as NGP's.
- Loudness is matched by the ear's weighting from 3500 to 8000 rpm (`mixer::fmod_loudness`): against Zwicker's loudness
  (ISO 532-1) the A-weighted level follows with r 0.79, the plain RMS with 0.14.
- NGP's own FMOD output is 6.8 dB (in the car) and 8.8 dB (outside) above ours.
- Three layouts, told by the `FMT` word: 0x46 Assetto Corsa's, 0x77 RSF's, 0x8c FMOD 2.03's. Versions between the last two are
  read as the newer; none was seen.
- Ours, as FMOD documents only signs and names: the bend of an automation curve (it gives the editor's crossfade shape,
  0.2547, equal power), the S-curve flag as two mirrored halves, playlist modes 1 and 2 taken alike, weights not read.
- Not played: `suspension_damage` stays 0 (the daemon never sets it); the Aston's `event:/wind 2` (no daemon slot names it).

## Imported sounds

A bank added on its own goes to the player's `sounds/<car key>/`, one a car (`car_sounds`); the car's own bank stays, and Remove
brings it back. The launcher finds the car by the bank's name or the download's (`car_sounds::fits`), else asks.

## AudioFMOD.ini

NGP's assignment of banks to car slots (`rbr_formats::fmod_ini`), for a player who names a bank as NGP does. Only
`<player>/cars/AudioFMOD/AudioFMOD.ini` is read, never an RSF install's, which RSF rewrites with the last car it started. Only
`[Car05]` counts, as every pack car races in slot 5. The bank comes from the player's `cars/AudioFMOD/`, then the game folder's
`AudioFMOD/`. Its ten volumes are linear gains (`FmodCar::set_volumes`); a missing one is 1, inferred. Not read:
`[Settings]`, `rsfcarid`, the other slots. The launcher names a bank that is not found (`Car::missing_bank`).

## Assetto Corsa banks

A car converted from Assetto Corsa plays its `sfx/<car>.bank`. `GUIDs.txt` names its events and buses in place of a strings
bank (`fmod::guids`). The mixer's groups are in the game's master bank, which we do not have, so each is a plain 0 dB group.
Of 252 cars with a bank 206 are playable: 21 end in `FSB5: short` (not looked into), 15 use Vorbis setup b62ad8df (not in our
table), 9 have no engine recordings. Not played: `limiter`, `tractioncontrol_int` and `_ext`, `horn`, `door`, `bodywork`; the
parameters `air_pressure`, `bov`, `bov_decay`, `decay`, `inflation` and `susp_travel_speed` keep their defaults.

## Default engine banks

A car without a bank plays the loops of its kind of engine, picked by `EngineType::of` (`default_bank.rs`). Eleven kinds: six
fours by turbo, RSF group and year, a turbo three, a turbo flat four, a turbo five, a race six and a crossplane V8. All are
typical engines, guessed; `scripts/engine-loops/banks/<kind>/` defines them and renders the shipped files again byte for byte.
Our own cars' loops are made the same way in rerbr-cars (`scripts/engine-loops/README.md`).

- They are fitted to 140 clips from in the car and outside (`~/rerbr-dev/references/engines`): the strong orders lie 1.9 to 4.5 dB
  from the clips' median in the car and 1.7 to 2.5 outside, where the clips themselves lie 2.4 to 4.0 and 1.0 to 2.8 from it.
  Few clips stand behind the classic four, the flat four and the V8 (three in the car each).
- Not told apart: the two-strokes (Trabant, Wartburg) and the two-cylinder Fiat 126 play a four.
- The Fiesta R2 plays the road four, as the real one has no turbo; NGP's data flags one (`NO_TURBO`), so the turbo loop, which
  follows the physics, still plays with it.
- The loops cross over in step: each holds whole engine cycles, and a silent one starts where the crank stands in the loudest
  (`mixer::voices::in_step`, our loops only).
- The noise in the in-car loops is the recordings', their road and wind with it. Under 2500 rpm no recording holds an engine
  long enough, so the voice there is the one above it.

## Decisions

| Choice | Reason, and what would change it |
| --- | --- |
| None of 1.02's driving sounds and co-driver calls, no music | Ours ship with the game and play without an install; 1.02's co-driver cannot say every pace note |
| The default engines are loops rendered beforehand, not an engine simulated while driving | The live synthesis was rejected by ear, and a car's bank plays the same way |
| The owner hears a new source, at its full quality, before anything is built on it | Whole sets of synthesised tyres, stones and world sounds were built first and then rejected |
| A missed shift is cut from recordings of a real gearbox (`grind.rs`) | A synth and ElevenLabs loops sound made. `~/rerbr-dev/references/grinds` has what cabin recordings show; none gives the tooth rate, so strikes 26 ms (dog) and 13.5 ms (synchro) apart are guesses. A recording of a rally dog box held against the gear would settle it |
| No fixed resonances in the cabin | 32 fixed modes for the stones and a room of four short delay lines both leave whistles at 2 to 6 kHz that no recording has |
| Each band of the road wanders by itself; both ears hear the same echoes | One wander for all bands pumps; separate echoes lean single bands 5 dB to a side |
| The head's filters ahead and behind are not pushed apart | `make-hrtf.py` can (7 to 8 dB); a trial, not in. A listener who cannot place the engine would bring it back |
| Anti-lag sparser than real, none without a turbo | The real rate and level are too much to listen to |
| The blow-off is not heard in the car | 17 onboards of turbo cars have no valve, whistle or flutter that tells them from 10 without a turbo |
| No puddle splash, body scrape, windscreen splat, mud, branch hit or wet-road hiss | Judged bad by ear, and 1.02 has none; a recording that fits would change it |
| No grunt of the driver on a hard hit | Heard as someone calling out in a crash |
| Grass under the wheels is silent | Short grass does not whip a car, and stages mark grass by firmness; grass by height would change it |
| A call says all its modifiers, "long" first, and the cautious one of two that contradict | The plugin says only the first; 91 notes on 44 of the 86 retail stages carry two |
| A call without a take is skipped, never filled from another voice or word | Another style's ids mean other corners |
| The speech queue has no limit, and a crash leaves the pace notes in it | 1.02 holds 10 and empties them on a hard hit |
| Sound limit 32 | On a gravel drive in the car 1431 of 1607 stone hits play at 32, 604 at 1.02's 16 |

## What has been judged by ear

- Good: turbo, driveshafts, dog rings, ignition, cooler, squeal, puddle swish, off-road rattles, brush, rain in the car, wind,
  birds, bird hit, the co-driver's numbers and damage calls, the extras but the loose panels.
- Not judged since they changed: gear and final drive whine, blow-off, pops and bangs, engine fire, body slide, squeaks,
  bump-stop knocks, wipers, siren, helicopter, loose panels, the cabin's and the outside car's levels, crashes, a flat tyre,
  places, the intercom, reflections, the default engines, the extras' levels.
- Known weak: the stones from outside are brighter than 1.02's (centroid 5.0 kHz against 3.8).

## Open

- No recording found: a car through brush, a heavy body dragged over a road, a loose panel, a clean stone on an underbody, a
  tyre scrubbing without a squeal, a limiter held long enough to measure, a rally dog box held against a gear.
- Guesses to replace: the road and the studs from outside, ice at half of tarmac's studs, the gravel scrub's levels, the
  stones' low end (the take has none under 800 Hz).
- Every car's blow-off takes the Fiesta Rally2's valve lift.
- A bank with a backfire event and crackling overrun loops (Focus Mk II WRC, outside) plays both.
- The output on macOS and Windows is not run.
- FMOD, against NGP: region ends, the async flag (`INST` byte 28), playlist modes, parameter defaults, 3D attributes, whether
  `AudioFMOD.ini`'s volumes are linear.
- 1.02, traced but not settled: which resampler mode 2 is; whether current Windows takes the tyres' software path; the sound
  limit's count (9 fits, the live list has 11); the HUD's countdown against the gameplay's start, and why a `--boot` drive
  starts below 0; what writes the splash (`+0x98`); `E31Speech +0x95` as the idle flag; Wine's 3D panning against 2D speech.
  Never seen live: ignition, dog rings, cooler, `EngineNoise` `p[5]` and `p[7]`.
